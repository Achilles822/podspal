use std::sync::Arc;

use crate::models::{AdapterStatus, ParsedApplePacket};
use crate::protocol::apple::{parse_proximity_pairing, APPLE_COMPANY_ID};

pub type PacketCallback = Arc<dyn Fn(u64, ParsedApplePacket, i16) + Send + Sync>;
pub type StatusCallback = Arc<dyn Fn(AdapterStatus) + Send + Sync>;

#[cfg(target_os = "windows")]
mod platform {
    use super::*;
    use std::sync::atomic::{AtomicBool, Ordering};
    use std::time::Duration;
    use windows::core::Ref;
    use windows::Devices::Bluetooth::Advertisement::{
        BluetoothLEAdvertisementReceivedEventArgs, BluetoothLEAdvertisementWatcher,
        BluetoothLEAdvertisementWatcherStoppedEventArgs, BluetoothLEScanningMode,
    };
    use windows::Devices::Bluetooth::BluetoothError;
    use windows::Foundation::TypedEventHandler;
    use windows::Storage::Streams::{DataReader, IBuffer};

    /// Wraps a WinRT `BluetoothLEAdvertisementWatcher` (agile object) so it can be shared
    /// with the auto-recovery thread when Windows suspends/aborts scanning after sleep/wake.
    #[derive(Clone)]
    struct SendWatcher(BluetoothLEAdvertisementWatcher);
    unsafe impl Send for SendWatcher {}
    unsafe impl Sync for SendWatcher {}

    pub struct BleWatcherHandle {
        watcher: SendWatcher,
        received_token: i64,
        stopped_token: i64,
        packet_cb: PacketCallback,
        status_cb: StatusCallback,
        active_mode: Arc<AtomicBool>,
        intentional_stop: Arc<AtomicBool>,
        restarting: Arc<AtomicBool>,
        burst_running: Arc<AtomicBool>,
    }

    // WinRT agile object safe to hold across threads behind a Mutex.
    unsafe impl Send for BleWatcherHandle {}
    unsafe impl Sync for BleWatcherHandle {}

    fn make_received_handler(
        packet_cb: PacketCallback,
    ) -> TypedEventHandler<
        BluetoothLEAdvertisementWatcher,
        BluetoothLEAdvertisementReceivedEventArgs,
    > {
        TypedEventHandler::<
            BluetoothLEAdvertisementWatcher,
            BluetoothLEAdvertisementReceivedEventArgs,
        >::new(move |_sender, args: Ref<'_, BluetoothLEAdvertisementReceivedEventArgs>| {
            if let Some(args) = args.as_ref() {
                if let Ok(adv) = args.Advertisement() {
                    if let Ok(mdata_list) = adv.GetManufacturerDataByCompanyId(APPLE_COMPANY_ID) {
                        let count = mdata_list.Size().unwrap_or(0);
                        let ble_addr = args.BluetoothAddress().unwrap_or(0);
                        let rssi = args.RawSignalStrengthInDBm().unwrap_or(-100);
                        for idx in 0..count {
                            if let Ok(section) = mdata_list.GetAt(idx) {
                                if let Ok(buf) = section.Data() {
                                    if let Some(bytes) = buffer_to_vec(&buf) {
                                        if let Some(parsed) = parse_proximity_pairing(&bytes) {
                                            packet_cb(ble_addr, parsed, rssi);
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            Ok(())
        })
    }

    impl BleWatcherHandle {
        pub fn start(
            on_packet: PacketCallback,
            on_status: StatusCallback,
            initial_active_mode: bool,
        ) -> Result<Self, AdapterStatus> {
            let watcher = BluetoothLEAdvertisementWatcher::new().map_err(|e| {
                AdapterStatus::Error {
                    message: format!("无法初始化蓝牙监听器: {e}"),
                }
            })?;

            // Use Active scanning while no Apple audio device is connected (e.g. case closed on
            // desk waiting for lid open) so open-case beacons arrive in <200ms; switch to Passive
            // once connected to preserve interference-free A2DP audio.
            let mode = if initial_active_mode {
                BluetoothLEScanningMode::Active
            } else {
                BluetoothLEScanningMode::Passive
            };
            let _ = watcher.SetScanningMode(mode);

            let active_mode = Arc::new(AtomicBool::new(initial_active_mode));
            let intentional_stop = Arc::new(AtomicBool::new(false));
            let restarting = Arc::new(AtomicBool::new(false));

            let received_handler = make_received_handler(on_packet.clone());
            let received_token = watcher.Received(&received_handler).map_err(|e| {
                AdapterStatus::Error {
                    message: format!("注册蓝牙广播回调失败: {e}"),
                }
            })?;

            let status_cb_for_stop = on_status.clone();
            let stop_flag = intentional_stop.clone();
            let restart_flag = restarting.clone();
            let watcher_for_retry = SendWatcher(watcher.clone());
            let stopped_handler = TypedEventHandler::<
                BluetoothLEAdvertisementWatcher,
                BluetoothLEAdvertisementWatcherStoppedEventArgs,
            >::new(
                move |_sender, args: Ref<'_, BluetoothLEAdvertisementWatcherStoppedEventArgs>| {
                    if stop_flag.load(Ordering::SeqCst) {
                        return Ok(());
                    }

                    let err = args.as_ref().and_then(|a| a.Error().ok());
                    let status = match err {
                        Some(BluetoothError::RadioNotAvailable)
                        | Some(BluetoothError::DisabledByUser)
                        | Some(BluetoothError::DisabledByPolicy) => AdapterStatus::BluetoothOff,
                        Some(BluetoothError::NotSupported) => AdapterStatus::Unavailable,
                        Some(BluetoothError::Success) => AdapterStatus::Error {
                            message: "蓝牙监听已中断，正在自动恢复".into(),
                        },
                        Some(code) => AdapterStatus::Error {
                            message: format!("蓝牙监听中断 ({code:?})"),
                        },
                        None => AdapterStatus::BluetoothOff,
                    };
                    status_cb_for_stop(status);

                    // Auto-recover after OS sleep/wake or BT adapter resets (matching AirPodsDesktop).
                    if restart_flag
                        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
                        .is_ok()
                    {
                        let retry_watcher = watcher_for_retry.clone();
                        let retry_stop = stop_flag.clone();
                        let retry_flag = restart_flag.clone();
                        let retry_status_cb = status_cb_for_stop.clone();
                        std::thread::spawn(move || {
                            while !retry_stop.load(Ordering::SeqCst) {
                                std::thread::sleep(Duration::from_secs(3));
                                if retry_stop.load(Ordering::SeqCst) {
                                    break;
                                }
                                if retry_watcher.0.Start().is_ok() {
                                    retry_status_cb(AdapterStatus::Active);
                                    break;
                                }
                            }
                            retry_flag.store(false, Ordering::SeqCst);
                        });
                    }
                    Ok(())
                },
            );

            let stopped_token = watcher.Stopped(&stopped_handler).map_err(|e| {
                AdapterStatus::Error {
                    message: format!("注册蓝牙状态回调失败: {e}"),
                }
            })?;

            if let Err(err) = watcher.Start() {
                let _ = watcher.RemoveReceived(received_token);
                let _ = watcher.RemoveStopped(stopped_token);
                let msg = err.to_string();
                return Err(if msg.contains("0x8007048F") || msg.contains("not connected") {
                    AdapterStatus::BluetoothOff
                } else {
                    AdapterStatus::Unavailable
                });
            }

            on_status(AdapterStatus::Active);

            Ok(Self {
                watcher: SendWatcher(watcher),
                received_token,
                stopped_token,
                packet_cb: on_packet,
                status_cb: on_status,
                active_mode,
                intentional_stop,
                restarting,
                burst_running: Arc::new(AtomicBool::new(false)),
            })
        }

        /// Dynamically switches between `Active` scanning (fast open-lid detection when no Apple
        /// audio headset is connected) and `Passive` scanning (interference-free during audio).
        pub fn set_active_mode(&self, active: bool) {
            let prev = self.active_mode.swap(active, Ordering::SeqCst);
            if prev == active {
                return;
            }
            self.intentional_stop.store(true, Ordering::SeqCst);
            let _ = self.watcher.0.Stop();
            let mode = if active {
                BluetoothLEScanningMode::Active
            } else {
                BluetoothLEScanningMode::Passive
            };
            let _ = self.watcher.0.SetScanningMode(mode);
            self.intentional_stop.store(false, Ordering::SeqCst);
            if self.watcher.0.Start().is_ok() {
                (self.status_cb)(AdapterStatus::Active);
            }
        }

        /// Spawns a temporary high-duty `Active` BLE scan burst (e.g. 6s after pairing,
        /// connecting, or manual refresh) to receive AirPods battery broadcasts much faster
        /// without keeping active scanning enabled permanently during audio playback.
        pub fn boost_active_scan(&self, duration: Duration) {
            if self
                .burst_running
                .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
                .is_err()
            {
                return;
            }
            let cb = self.packet_cb.clone();
            let flag = self.burst_running.clone();
            std::thread::spawn(move || {
                if let Ok(active_watcher) = BluetoothLEAdvertisementWatcher::new() {
                    let _ = active_watcher.SetScanningMode(BluetoothLEScanningMode::Active);
                    let handler = make_received_handler(cb);
                    if let Ok(token) = active_watcher.Received(&handler) {
                        if active_watcher.Start().is_ok() {
                            std::thread::sleep(duration);
                            let _ = active_watcher.Stop();
                        }
                        let _ = active_watcher.RemoveReceived(token);
                    }
                }
                flag.store(false, Ordering::SeqCst);
            });
        }

        pub fn stop(&self) {
            self.intentional_stop.store(true, Ordering::SeqCst);
            let _ = self.watcher.0.Stop();
            let _ = self.watcher.0.RemoveReceived(self.received_token);
            let _ = self.watcher.0.RemoveStopped(self.stopped_token);
            let _ = self.restarting.load(Ordering::Relaxed);
        }
    }

    impl Drop for BleWatcherHandle {
        fn drop(&mut self) {
            self.stop();
        }
    }

    fn buffer_to_vec(buffer: &IBuffer) -> Option<Vec<u8>> {
        let reader = DataReader::FromBuffer(buffer).ok()?;
        let len = reader.UnconsumedBufferLength().ok()? as usize;
        if len == 0 || len > 256 {
            return None;
        }
        let mut out = vec![0u8; len];
        reader.ReadBytes(&mut out).ok()?;
        Some(out)
    }
}

#[cfg(not(target_os = "windows"))]
mod platform {
    use super::*;

    pub struct BleWatcherHandle;

    impl BleWatcherHandle {
        pub fn start(
            _on_packet: PacketCallback,
            on_status: StatusCallback,
            _initial_active_mode: bool,
        ) -> Result<Self, AdapterStatus> {
            on_status(AdapterStatus::Unavailable);
            Err(AdapterStatus::Unavailable)
        }

        pub fn set_active_mode(&self, _active: bool) {}

        pub fn boost_active_scan(&self, _duration: std::time::Duration) {}

        pub fn stop(&self) {}
    }
}

pub use platform::BleWatcherHandle;

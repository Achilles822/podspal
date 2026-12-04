use std::sync::Arc;

use crate::models::{AdapterStatus, ParsedApplePacket};
use crate::protocol::apple::{parse_proximity_pairing, APPLE_COMPANY_ID};

pub type PacketCallback = Arc<dyn Fn(u64, ParsedApplePacket, i16) + Send + Sync>;
pub type StatusCallback = Arc<dyn Fn(AdapterStatus) + Send + Sync>;

#[cfg(target_os = "windows")]
mod platform {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::sync::Mutex;
    use std::time::{Duration, SystemTime, UNIX_EPOCH};
    use windows::core::Ref;
    use windows::Devices::Bluetooth::Advertisement::{
        BluetoothLEAdvertisementReceivedEventArgs, BluetoothLEAdvertisementWatcher,
        BluetoothLEAdvertisementWatcherStoppedEventArgs, BluetoothLEScanningMode,
    };
    use windows::Devices::Bluetooth::BluetoothError;
    use windows::Foundation::TypedEventHandler;
    use windows::Storage::Streams::{DataReader, IBuffer};

    fn epoch_ms() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64
    }

    /// Wraps a WinRT `BluetoothLEAdvertisementWatcher` (agile object) so it can be shared
    /// with the auto-recovery and boost-restore threads cleanly.
    #[derive(Clone)]
    struct SendWatcher(BluetoothLEAdvertisementWatcher);
    unsafe impl Send for SendWatcher {}
    unsafe impl Sync for SendWatcher {}

    #[derive(Clone)]
    struct SharedWatcherState {
        watcher: SendWatcher,
        mode_lock: Arc<Mutex<()>>,
        status_cb: StatusCallback,
        idle_active_mode: Arc<AtomicBool>,
        current_active_mode: Arc<AtomicBool>,
        boost_until_ms: Arc<AtomicU64>,
        intentional_stop: Arc<AtomicBool>,
        stopped_permanently: Arc<AtomicBool>,
    }

    impl SharedWatcherState {
        fn apply_effective_mode(&self, force_restart: bool) {
            let Ok(_guard) = self.mode_lock.lock() else {
                return;
            };
            if self.stopped_permanently.load(Ordering::SeqCst) {
                return;
            }
            let want_active = self.idle_active_mode.load(Ordering::SeqCst)
                || epoch_ms() < self.boost_until_ms.load(Ordering::SeqCst);
            let prev = self.current_active_mode.load(Ordering::SeqCst);
            if !force_restart && prev == want_active {
                return;
            }
            self.intentional_stop.store(true, Ordering::SeqCst);
            let _ = self.watcher.0.Stop();
            let mode = if want_active {
                BluetoothLEScanningMode::Active
            } else {
                BluetoothLEScanningMode::Passive
            };
            let _ = self.watcher.0.SetScanningMode(mode);
            self.current_active_mode.store(want_active, Ordering::SeqCst);
            self.intentional_stop.store(false, Ordering::SeqCst);
            if self.watcher.0.Start().is_ok() {
                (self.status_cb)(AdapterStatus::Active);
            }
        }
    }

    pub struct BleWatcherHandle {
        shared: SharedWatcherState,
        received_token: i64,
        stopped_token: i64,
        restarting: Arc<AtomicBool>,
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

            // Use Active scanning while no Apple audio device is connected (case closed on desk
            // waiting for lid open) so open-case beacons arrive in <200ms; switch to Passive
            // once connected to preserve interference-free A2DP audio.
            let mode = if initial_active_mode {
                BluetoothLEScanningMode::Active
            } else {
                BluetoothLEScanningMode::Passive
            };
            let _ = watcher.SetScanningMode(mode);

            let shared = SharedWatcherState {
                watcher: SendWatcher(watcher.clone()),
                mode_lock: Arc::new(Mutex::new(())),
                status_cb: on_status.clone(),
                idle_active_mode: Arc::new(AtomicBool::new(initial_active_mode)),
                current_active_mode: Arc::new(AtomicBool::new(initial_active_mode)),
                boost_until_ms: Arc::new(AtomicU64::new(0)),
                intentional_stop: Arc::new(AtomicBool::new(false)),
                stopped_permanently: Arc::new(AtomicBool::new(false)),
            };
            let restarting = Arc::new(AtomicBool::new(false));

            let received_handler = make_received_handler(on_packet);
            let received_token = watcher.Received(&received_handler).map_err(|e| {
                AdapterStatus::Error {
                    message: format!("注册蓝牙广播回调失败: {e}"),
                }
            })?;

            let shared_for_stop = shared.clone();
            let restart_flag = restarting.clone();
            let stopped_handler = TypedEventHandler::<
                BluetoothLEAdvertisementWatcher,
                BluetoothLEAdvertisementWatcherStoppedEventArgs,
            >::new(
                move |_sender, args: Ref<'_, BluetoothLEAdvertisementWatcherStoppedEventArgs>| {
                    if shared_for_stop.intentional_stop.load(Ordering::SeqCst)
                        || shared_for_stop.stopped_permanently.load(Ordering::SeqCst)
                    {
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
                    (shared_for_stop.status_cb)(status);

                    // Auto-recover after OS sleep/wake or BT adapter resets (matching AirPodsDesktop).
                    if restart_flag
                        .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
                        .is_ok()
                    {
                        let retry_shared = shared_for_stop.clone();
                        let retry_flag = restart_flag.clone();
                        std::thread::spawn(move || {
                            while !retry_shared.stopped_permanently.load(Ordering::SeqCst) {
                                std::thread::sleep(Duration::from_secs(3));
                                if retry_shared.stopped_permanently.load(Ordering::SeqCst) {
                                    break;
                                }
                                if retry_shared.watcher.0.Start().is_ok() {
                                    (retry_shared.status_cb)(AdapterStatus::Active);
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
                shared,
                received_token,
                stopped_token,
                restarting,
            })
        }

        /// Dynamically switches idle scanning mode between `Active` (no Apple audio connected)
        /// and `Passive` (Apple audio connected, interference-free playback).
        pub fn set_active_mode(&self, active: bool) {
            self.shared.idle_active_mode.store(active, Ordering::SeqCst);
            self.shared.apply_effective_mode(false);
        }

        /// Temporarily promotes the PRIMARY watcher into `Active` scanning mode for `duration`
        /// (e.g. on manual refresh, connect, pair, or panel open) and automatically restores
        /// `Passive` mode once the burst expires — far more reliable than spawning a second
        /// concurrent WinRT watcher on Realtek/Intel Bluetooth adapters.
        pub fn boost_active_scan(&self, duration: Duration) {
            let until = epoch_ms().saturating_add(duration.as_millis() as u64);
            self.shared.boost_until_ms.fetch_max(until, Ordering::SeqCst);
            // Force a clean restart when already active/passive on explicit boost so wedged
            // Windows BT scan sessions immediately emit fresh beacons.
            self.shared.apply_effective_mode(true);

            let restore = self.shared.clone();
            std::thread::spawn(move || {
                std::thread::sleep(duration + Duration::from_millis(150));
                restore.apply_effective_mode(false);
            });
        }

        pub fn stop(&self) {
            self.shared.stopped_permanently.store(true, Ordering::SeqCst);
            self.shared.intentional_stop.store(true, Ordering::SeqCst);
            let _ = self.shared.watcher.0.Stop();
            let _ = self.shared.watcher.0.RemoveReceived(self.received_token);
            let _ = self.shared.watcher.0.RemoveStopped(self.stopped_token);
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

use std::sync::Arc;
use std::time::Duration;

use crate::models::{AdapterStatus, ParsedApplePacket};
use crate::protocol::apple::{parse_proximity_pairing, APPLE_COMPANY_ID};

pub type PacketCallback = Arc<dyn Fn(u64, ParsedApplePacket, i16) + Send + Sync>;
pub type StatusCallback = Arc<dyn Fn(AdapterStatus) + Send + Sync>;

/// Pure coordination state shared between the watcher controller and asynchronous `Stopped`
/// event callbacks. Kept platform-independent so all race-condition & generation-filtering
/// invariants are deterministically unit-tested under `cargo test`.
#[derive(Debug, Default)]
struct StopSyncState {
    current_generation: u64,
    expected_stop_gen: Option<u64>,
    stopped_events_seen: u64,
    permanently_stopped: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StopCallbackAction {
    /// Stale generation, permanent shutdown, or expected mode-switch stop: absorb silently.
    Ignore,
    /// Unexpected stop on the active generation: trigger recovery workflow.
    UnexpectedStop,
}

impl StopSyncState {
    fn begin_generation(&mut self, generation: u64) {
        self.current_generation = generation;
        self.expected_stop_gen = None;
    }

    /// Arms an expected stop on `generation` and returns the target `stopped_events_seen`
    /// watermark that will be reached once WinRT delivers the matching `Stopped` callback.
    fn arm_expected_stop(&mut self, generation: u64) -> u64 {
        if self.current_generation == generation {
            self.expected_stop_gen = Some(generation);
        }
        self.stopped_events_seen.saturating_add(1)
    }

    fn clear_expected_stop(&mut self, generation: u64) {
        if self.expected_stop_gen == Some(generation) {
            self.expected_stop_gen = None;
        }
    }

    fn mark_permanent_stop(&mut self) {
        self.permanently_stopped = true;
        self.expected_stop_gen = Some(self.current_generation);
    }

    fn is_stop_confirmed(&self, target_watermark: u64) -> bool {
        self.stopped_events_seen >= target_watermark
    }

    fn on_stopped_event(&mut self, event_generation: u64) -> StopCallbackAction {
        if event_generation != self.current_generation {
            return StopCallbackAction::Ignore;
        }
        self.stopped_events_seen = self.stopped_events_seen.saturating_add(1);
        if self.permanently_stopped {
            return StopCallbackAction::Ignore;
        }
        if self.expected_stop_gen == Some(event_generation) {
            self.expected_stop_gen = None;
            return StopCallbackAction::Ignore;
        }
        StopCallbackAction::UnexpectedStop
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StopSeverity {
    /// Transient interruption (e.g. OS sleep/wake, Classic BT inquiry preemption):
    /// attempt silent grace-period recovery before surfacing a UI error banner.
    Transient,
    /// Definite radio-off or unsupported hardware error: report immediately to UI.
    Immediate,
}

fn should_report_error_immediately(severity: StopSeverity) -> bool {
    matches!(severity, StopSeverity::Immediate)
}

fn compute_want_active(
    idle_active: bool,
    panel_visible: bool,
    now_ms: u64,
    boost_until_ms: u64,
) -> bool {
    idle_active || panel_visible || now_ms < boost_until_ms
}

fn needs_watcher_reconfigure(
    current_active: bool,
    want_active: bool,
    is_running: bool,
    force_restart: bool,
) -> bool {
    force_restart || !is_running || current_active != want_active
}

#[cfg(target_os = "windows")]
mod platform {
    use super::*;
    use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
    use std::sync::{Condvar, Mutex};
    use std::time::{Instant, SystemTime, UNIX_EPOCH};
    use windows::core::Ref;
    use windows::Devices::Bluetooth::Advertisement::{
        BluetoothLEAdvertisementReceivedEventArgs, BluetoothLEAdvertisementWatcher,
        BluetoothLEAdvertisementWatcherStatus, BluetoothLEAdvertisementWatcherStoppedEventArgs,
        BluetoothLEScanningMode,
    };
    use windows::Devices::Bluetooth::BluetoothError;
    use windows::Foundation::TypedEventHandler;
    use windows::Storage::Streams::{DataReader, IBuffer};

    const STOP_WAIT_TIMEOUT: Duration = Duration::from_millis(1_200);
    const GRACE_RETRY_DELAYS_MS: [u64; 2] = [250, 750];
    const STEADY_RETRY_DELAY: Duration = Duration::from_secs(3);

    fn epoch_ms() -> u64 {
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_millis() as u64
    }

    fn debug_ble_enabled() -> bool {
        crate::ble::trace::is_enabled()
    }

    fn debug_log(msg: &str) {
        if debug_ble_enabled() {
            let ts = epoch_ms();
            eprintln!("[PodsPal][BLE][{ts}] {msg}");
            #[derive(serde::Serialize)]
            struct WatcherEvent<'a> {
                ts: u64,
                kind: &'static str,
                msg: &'a str,
            }
            crate::ble::trace::record(&WatcherEvent {
                ts,
                kind: "watcher",
                msg,
            });
        }
    }

    /// Wraps a WinRT `BluetoothLEAdvertisementWatcher` (agile object) so it can be owned inside
    /// a synchronized controller shared with mode-switch and recovery threads.
    #[derive(Clone)]
    struct SendWatcher(BluetoothLEAdvertisementWatcher);
    unsafe impl Send for SendWatcher {}
    unsafe impl Sync for SendWatcher {}

    struct ActiveWatcher {
        watcher: SendWatcher,
        received_token: i64,
        stopped_token: i64,
        generation: u64,
        active_mode: bool,
    }

    struct WatcherController {
        current: Option<ActiveWatcher>,
        next_generation: u64,
    }

    #[derive(Clone)]
    struct SharedWatcherState {
        controller: Arc<Mutex<WatcherController>>,
        stop_sync: Arc<(Mutex<StopSyncState>, Condvar)>,
        packet_cb: PacketCallback,
        status_cb: StatusCallback,
        idle_active_mode: Arc<AtomicBool>,
        panel_visible: Arc<AtomicBool>,
        boost_until_ms: Arc<AtomicU64>,
        boost_seq: Arc<AtomicU64>,
        recovering: Arc<AtomicBool>,
    }

    fn make_received_handler(
        packet_cb: PacketCallback,
    ) -> TypedEventHandler<
        BluetoothLEAdvertisementWatcher,
        BluetoothLEAdvertisementReceivedEventArgs,
    > {
        TypedEventHandler::<
            BluetoothLEAdvertisementWatcher,
            BluetoothLEAdvertisementReceivedEventArgs,
        >::new(
            move |_sender, args: Ref<'_, BluetoothLEAdvertisementReceivedEventArgs>| {
                if let Some(args) = args.as_ref() {
                    if let Ok(adv) = args.Advertisement() {
                        if let Ok(mdata_list) = adv.GetManufacturerDataByCompanyId(APPLE_COMPANY_ID)
                        {
                            let count = mdata_list.Size().unwrap_or(0);
                            let ble_addr = args.BluetoothAddress().unwrap_or(0);
                            let rssi = args.RawSignalStrengthInDBm().unwrap_or(-100);
                            for idx in 0..count {
                                if let Ok(section) = mdata_list.GetAt(idx) {
                                    if let Ok(buf) = section.Data() {
                                        if let Some(bytes) = buffer_to_vec(&buf) {
                                            if let Some(parsed) = parse_proximity_pairing(&bytes) {
                                                if debug_ble_enabled() {
                                                    #[derive(serde::Serialize)]
                                                    #[serde(rename_all = "camelCase")]
                                                    struct RawPktTrace<'a> {
                                                        ts: u64,
                                                        kind: &'static str,
                                                        ble_addr: String,
                                                        rssi: i16,
                                                        model_id: String,
                                                        raw_hex: String,
                                                        left: Option<u8>,
                                                        left_chg: bool,
                                                        right: Option<u8>,
                                                        right_chg: bool,
                                                        case: Option<u8>,
                                                        case_chg: bool,
                                                        lid_open: bool,
                                                        lid_counter: u8,
                                                        model_name: &'a str,
                                                    }
                                                    crate::ble::trace::record(&RawPktTrace {
                                                        ts: epoch_ms(),
                                                        kind: "raw_ble",
                                                        ble_addr: format!("{ble_addr:012X}"),
                                                        rssi,
                                                        model_id: format!("0x{:04X}", parsed.model_id),
                                                        raw_hex: crate::ble::trace::to_hex(&bytes),
                                                        left: parsed.left.level,
                                                        left_chg: parsed.left.charging,
                                                        right: parsed.right.level,
                                                        right_chg: parsed.right.charging,
                                                        case: parsed.case.level,
                                                        case_chg: parsed.case.charging,
                                                        lid_open: parsed.lid_open,
                                                        lid_counter: parsed.lid_counter,
                                                        model_name: &parsed.model_name,
                                                    });
                                                }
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
            },
        )
    }

    fn scanning_mode(active: bool) -> BluetoothLEScanningMode {
        if active {
            BluetoothLEScanningMode::Active
        } else {
            BluetoothLEScanningMode::Passive
        }
    }

    fn is_watcher_stopped(watcher: &BluetoothLEAdvertisementWatcher) -> bool {
        matches!(
            watcher.Status(),
            Ok(BluetoothLEAdvertisementWatcherStatus::Stopped)
                | Ok(BluetoothLEAdvertisementWatcherStatus::Aborted)
        )
    }

    fn is_watcher_started(watcher: &BluetoothLEAdvertisementWatcher) -> bool {
        matches!(
            watcher.Status(),
            Ok(BluetoothLEAdvertisementWatcherStatus::Started)
                | Ok(BluetoothLEAdvertisementWatcherStatus::Created)
        )
    }

    fn classify_winrt_stop(err: Option<BluetoothError>) -> (AdapterStatus, StopSeverity) {
        match err {
            Some(BluetoothError::RadioNotAvailable)
            | Some(BluetoothError::DisabledByUser)
            | Some(BluetoothError::DisabledByPolicy) => {
                (AdapterStatus::BluetoothOff, StopSeverity::Immediate)
            }
            Some(BluetoothError::NotSupported) => {
                (AdapterStatus::Unavailable, StopSeverity::Immediate)
            }
            Some(BluetoothError::Success) => (
                AdapterStatus::Error {
                    message: "蓝牙监听已中断，正在自动恢复".into(),
                },
                StopSeverity::Transient,
            ),
            Some(code) => (
                AdapterStatus::Error {
                    message: format!("蓝牙监听中断 ({code:?})"),
                },
                StopSeverity::Transient,
            ),
            None => (AdapterStatus::BluetoothOff, StopSeverity::Immediate),
        }
    }

    impl SharedWatcherState {
        fn want_active(&self) -> bool {
            compute_want_active(
                self.idle_active_mode.load(Ordering::SeqCst),
                self.panel_visible.load(Ordering::SeqCst),
                epoch_ms(),
                self.boost_until_ms.load(Ordering::SeqCst),
            )
        }

        fn is_permanently_stopped(&self) -> bool {
            self.stop_sync
                .0
                .lock()
                .map(|s| s.permanently_stopped)
                .unwrap_or(true)
        }

        fn create_and_start_instance(
            &self,
            generation: u64,
            active_mode: bool,
        ) -> Result<ActiveWatcher, AdapterStatus> {
            let watcher = BluetoothLEAdvertisementWatcher::new().map_err(|e| {
                AdapterStatus::Error {
                    message: format!("无法初始化蓝牙监听器: {e}"),
                }
            })?;

            let _ = watcher.SetScanningMode(scanning_mode(active_mode));

            let received_handler = make_received_handler(self.packet_cb.clone());
            let received_token = watcher.Received(&received_handler).map_err(|e| {
                AdapterStatus::Error {
                    message: format!("注册蓝牙广播回调失败: {e}"),
                }
            })?;

            let shared_for_stop = self.clone();
            let stopped_handler = TypedEventHandler::<
                BluetoothLEAdvertisementWatcher,
                BluetoothLEAdvertisementWatcherStoppedEventArgs,
            >::new(
                move |_sender, args: Ref<'_, BluetoothLEAdvertisementWatcherStoppedEventArgs>| {
                    let action = {
                        let (lock, cvar) = &*shared_for_stop.stop_sync;
                        let Ok(mut state) = lock.lock() else {
                            return Ok(());
                        };
                        let act = state.on_stopped_event(generation);
                        cvar.notify_all();
                        act
                    };

                    if action == StopCallbackAction::Ignore {
                        debug_log(&format!(
                            "absorbed expected/stale Stopped event (gen={generation})"
                        ));
                        return Ok(());
                    }

                    let err = args.as_ref().and_then(|a| a.Error().ok());
                    let (status, severity) = classify_winrt_stop(err);
                    debug_log(&format!(
                        "unexpected Stopped event (gen={generation}, err={err:?}, severity={severity:?})"
                    ));

                    if should_report_error_immediately(severity) {
                        (shared_for_stop.status_cb)(status.clone());
                    }

                    shared_for_stop.spawn_recovery_loop(status, severity);
                    Ok(())
                },
            );

            let stopped_token = watcher.Stopped(&stopped_handler).map_err(|e| {
                let _ = watcher.RemoveReceived(received_token);
                AdapterStatus::Error {
                    message: format!("注册蓝牙状态回调失败: {e}"),
                }
            })?;

            {
                let (lock, _) = &*self.stop_sync;
                if let Ok(mut state) = lock.lock() {
                    state.begin_generation(generation);
                }
            }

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

            debug_log(&format!(
                "started BLE watcher (gen={generation}, active={active_mode})"
            ));

            Ok(ActiveWatcher {
                watcher: SendWatcher(watcher),
                received_token,
                stopped_token,
                generation,
                active_mode,
            })
        }

        /// Stops `active` cleanly and waits via `Condvar` until WinRT delivers the matching
        /// `Stopped` event callback, preventing illegal `SetScanningMode`/`Start` calls during
        /// the `Stopping` transition and guaranteeing the expected `Stopped` event is absorbed
        /// before restarting in-place.
        fn stop_instance_and_wait(&self, active: &ActiveWatcher, timeout: Duration) -> bool {
            let gen = active.generation;
            if is_watcher_stopped(&active.watcher.0) {
                return true;
            }

            let target_watermark = {
                let (lock, _) = &*self.stop_sync;
                let Ok(mut state) = lock.lock() else {
                    return false;
                };
                state.arm_expected_stop(gen)
            };

            if let Err(e) = active.watcher.0.Stop() {
                debug_log(&format!("watcher.Stop() returned error (gen={gen}): {e}"));
            }

            let deadline = Instant::now() + timeout;
            let (lock, cvar) = &*self.stop_sync;
            let mut stopped = false;

            if let Ok(mut state) = lock.lock() {
                loop {
                    if state.is_stop_confirmed(target_watermark) {
                        stopped = true;
                        break;
                    }
                    let now = Instant::now();
                    if now >= deadline {
                        break;
                    }
                    let remaining = (deadline - now).min(Duration::from_millis(120));
                    match cvar.wait_timeout(state, remaining) {
                        Ok((guard, _)) => state = guard,
                        Err(poisoned) => {
                            state = poisoned.into_inner().0;
                            break;
                        }
                    }
                }
                if !stopped {
                    state.clear_expected_stop(gen);
                }
            }

            debug_log(&format!(
                "stop_instance_and_wait done (gen={gen}, stopped={stopped})"
            ));
            stopped
        }

        fn detach_instance(&self, active: ActiveWatcher) {
            let _ = active.watcher.0.RemoveReceived(active.received_token);
            let _ = active.watcher.0.RemoveStopped(active.stopped_token);
        }

        /// Ensures the watcher is running in the desired scanning mode (`Active` vs `Passive`),
        /// strictly respecting WinRT's `Started -> Stopping -> Stopped -> Started` lifecycle.
        fn apply_effective_mode(&self, force_restart: bool) -> bool {
            let Ok(mut ctrl) = self.controller.lock() else {
                return false;
            };
            if self.is_permanently_stopped() {
                return false;
            }

            let want_active = self.want_active();
            let (curr_active, curr_running) = match ctrl.current.as_ref() {
                Some(inst) => (inst.active_mode, is_watcher_started(&inst.watcher.0)),
                None => (false, false),
            };

            if !needs_watcher_reconfigure(curr_active, want_active, curr_running, force_restart) {
                return true;
            }

            // Try clean in-place stop -> mode update -> restart when watcher settles cleanly.
            if let Some(inst) = ctrl.current.as_mut() {
                let stopped_cleanly = self.stop_instance_and_wait(inst, STOP_WAIT_TIMEOUT);
                if stopped_cleanly
                    && inst.watcher.0.SetScanningMode(scanning_mode(want_active)).is_ok()
                    && inst.watcher.0.Start().is_ok()
                {
                    inst.active_mode = want_active;
                    debug_log(&format!(
                        "reconfigured watcher in-place (gen={}, active={want_active})",
                        inst.generation
                    ));
                    drop(ctrl);
                    (self.status_cb)(AdapterStatus::Active);
                    return true;
                }
                debug_log("in-place reconfigure failed or timed out; rebuilding fresh watcher");
            }

            // Fallback: detach old watcher and construct a clean replacement instance.
            if let Some(old) = ctrl.current.take() {
                self.detach_instance(old);
            }
            ctrl.next_generation = ctrl.next_generation.saturating_add(1);
            let next_gen = ctrl.next_generation;
            match self.create_and_start_instance(next_gen, want_active) {
                Ok(new_inst) => {
                    ctrl.current = Some(new_inst);
                    drop(ctrl);
                    (self.status_cb)(AdapterStatus::Active);
                    true
                }
                Err(status) => {
                    debug_log(&format!("rebuild watcher failed: {status:?}"));
                    drop(ctrl);
                    (self.status_cb)(status);
                    false
                }
            }
        }

        fn spawn_recovery_loop(&self, initial_status: AdapterStatus, severity: StopSeverity) {
            if self
                .recovering
                .compare_exchange(false, true, Ordering::SeqCst, Ordering::SeqCst)
                .is_err()
            {
                return;
            }

            let retry_shared = self.clone();
            std::thread::spawn(move || {
                let mut ui_notified = should_report_error_immediately(severity);

                // Phase 1: Silent grace-period recovery for transient interruptions so brief
                // OS/driver hiccups recover seamlessly without flashing a red error banner.
                if !ui_notified {
                    for delay_ms in GRACE_RETRY_DELAYS_MS {
                        std::thread::sleep(Duration::from_millis(delay_ms));
                        if retry_shared.is_permanently_stopped() {
                            retry_shared.recovering.store(false, Ordering::SeqCst);
                            return;
                        }
                        if retry_shared.try_recover_once() {
                            retry_shared.recovering.store(false, Ordering::SeqCst);
                            return;
                        }
                    }
                    // Grace retries exhausted: now surface the error banner to the user.
                    if !retry_shared.is_permanently_stopped() {
                        (retry_shared.status_cb)(initial_status);
                        ui_notified = true;
                    }
                }

                // Phase 2: Steady background recovery every 3s until Bluetooth returns or exit.
                while !retry_shared.is_permanently_stopped() {
                    std::thread::sleep(STEADY_RETRY_DELAY);
                    if retry_shared.is_permanently_stopped() {
                        break;
                    }
                    if retry_shared.try_recover_once() {
                        break;
                    }
                }
                let _ = ui_notified;
                retry_shared.recovering.store(false, Ordering::SeqCst);
            });
        }

        fn try_recover_once(&self) -> bool {
            let Ok(mut ctrl) = self.controller.lock() else {
                return false;
            };
            if self.is_permanently_stopped() {
                return true;
            }

            if let Some(inst) = ctrl.current.as_ref() {
                if is_watcher_started(&inst.watcher.0) {
                    drop(ctrl);
                    (self.status_cb)(AdapterStatus::Active);
                    return true;
                }
            }

            let want_active = self.want_active();

            // First try restarting the existing stopped watcher in-place.
            if let Some(inst) = ctrl.current.as_mut() {
                if is_watcher_stopped(&inst.watcher.0)
                    && inst.watcher.0.SetScanningMode(scanning_mode(want_active)).is_ok()
                    && inst.watcher.0.Start().is_ok()
                {
                    inst.active_mode = want_active;
                    debug_log(&format!(
                        "recovered watcher in-place (gen={}, active={want_active})",
                        inst.generation
                    ));
                    drop(ctrl);
                    (self.status_cb)(AdapterStatus::Active);
                    return true;
                }
            }

            // Otherwise replace with a clean watcher instance.
            if let Some(old) = ctrl.current.take() {
                self.detach_instance(old);
            }
            ctrl.next_generation = ctrl.next_generation.saturating_add(1);
            let next_gen = ctrl.next_generation;
            match self.create_and_start_instance(next_gen, want_active) {
                Ok(new_inst) => {
                    ctrl.current = Some(new_inst);
                    drop(ctrl);
                    (self.status_cb)(AdapterStatus::Active);
                    true
                }
                Err(_) => false,
            }
        }
    }

    pub struct BleWatcherHandle {
        shared: SharedWatcherState,
    }

    unsafe impl Send for BleWatcherHandle {}
    unsafe impl Sync for BleWatcherHandle {}

    impl BleWatcherHandle {
        pub fn start(
            on_packet: PacketCallback,
            on_status: StatusCallback,
            initial_active_mode: bool,
            initial_boost: Option<Duration>,
        ) -> Result<Self, AdapterStatus> {
            let initial_boost_until = initial_boost
                .map(|d| epoch_ms().saturating_add(d.as_millis() as u64))
                .unwrap_or(0);
            let effective_initial_active = initial_active_mode || initial_boost.is_some();

            let shared = SharedWatcherState {
                controller: Arc::new(Mutex::new(WatcherController {
                    current: None,
                    next_generation: 1,
                })),
                stop_sync: Arc::new((Mutex::new(StopSyncState::default()), Condvar::new())),
                packet_cb: on_packet,
                status_cb: on_status.clone(),
                idle_active_mode: Arc::new(AtomicBool::new(initial_active_mode)),
                panel_visible: Arc::new(AtomicBool::new(false)),
                boost_until_ms: Arc::new(AtomicU64::new(initial_boost_until)),
                boost_seq: Arc::new(AtomicU64::new(0)),
                recovering: Arc::new(AtomicBool::new(false)),
            };

            let inst = shared.create_and_start_instance(1, effective_initial_active)?;
            if let Ok(mut ctrl) = shared.controller.lock() {
                ctrl.current = Some(inst);
            }

            on_status(AdapterStatus::Active);

            if let Some(duration) = initial_boost {
                let seq = shared.boost_seq.fetch_add(1, Ordering::SeqCst) + 1;
                let restore = shared.clone();
                std::thread::spawn(move || {
                    std::thread::sleep(duration + Duration::from_millis(150));
                    if restore.boost_seq.load(Ordering::SeqCst) == seq
                        && !restore.is_permanently_stopped()
                    {
                        restore.apply_effective_mode(false);
                    }
                });
            }

            Ok(Self { shared })
        }

        /// Dynamically switches idle scanning mode between `Active` (no Apple audio connected)
        /// and `Passive` (Apple audio connected, interference-free playback).
        pub fn set_active_mode(&self, active: bool) {
            self.shared.idle_active_mode.store(active, Ordering::SeqCst);
            self.shared.apply_effective_mode(false);
        }

        /// Keeps `Active` scanning enabled while the user has the tray panel open so battery
        /// and charging-state changes update within ~1s, and smoothly restores `Passive` once
        /// the panel hides (unless idle or another boost window is active).
        pub fn set_panel_visible(&self, visible: bool) {
            self.shared.panel_visible.store(visible, Ordering::SeqCst);
            self.shared.apply_effective_mode(false);
        }

        /// Temporarily promotes the PRIMARY watcher into `Active` scanning mode for `duration`
        /// and automatically restores `Passive` mode once the burst expires.
        ///
        /// - When `force_restart` is `false` (panel open / connect / pair), avoids tearing down
        ///   a healthy watcher that is already scanning in `Active` mode.
        /// - When `force_restart` is `true` (explicit manual refresh), performs a clean
        ///   `Stopped`-synchronized restart so wedged Windows BT sessions emit fresh beacons.
        pub fn boost_active_scan(&self, duration: Duration, force_restart: bool) {
            let until = epoch_ms().saturating_add(duration.as_millis() as u64);
            self.shared.boost_until_ms.fetch_max(until, Ordering::SeqCst);
            let seq = self.shared.boost_seq.fetch_add(1, Ordering::SeqCst) + 1;
            self.shared.apply_effective_mode(force_restart);

            let restore = self.shared.clone();
            std::thread::spawn(move || {
                std::thread::sleep(duration + Duration::from_millis(150));
                if restore.boost_seq.load(Ordering::SeqCst) == seq
                    && !restore.is_permanently_stopped()
                {
                    restore.apply_effective_mode(false);
                }
            });
        }

        pub fn stop(&self) {
            {
                let (lock, cvar) = &*self.shared.stop_sync;
                if let Ok(mut state) = lock.lock() {
                    state.mark_permanent_stop();
                    cvar.notify_all();
                }
            }
            if let Ok(mut ctrl) = self.shared.controller.lock() {
                if let Some(inst) = ctrl.current.take() {
                    let _ = self
                        .shared
                        .stop_instance_and_wait(&inst, Duration::from_millis(500));
                    self.shared.detach_instance(inst);
                }
            }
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
            _initial_boost: Option<Duration>,
        ) -> Result<Self, AdapterStatus> {
            on_status(AdapterStatus::Unavailable);
            Err(AdapterStatus::Unavailable)
        }

        pub fn set_active_mode(&self, _active: bool) {}

        pub fn set_panel_visible(&self, _visible: bool) {}

        pub fn boost_active_scan(&self, _duration: Duration, _force_restart: bool) {}

        pub fn stop(&self) {}
    }
}

pub use platform::BleWatcherHandle;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn absorbs_repeated_in_place_expected_stops_without_reusing_watermark() {
        let mut sync = StopSyncState::default();
        sync.begin_generation(1);

        // 1st in-place mode switch (e.g. Passive -> Active)
        let w1 = sync.arm_expected_stop(1);
        assert!(!sync.is_stop_confirmed(w1));
        assert_eq!(sync.on_stopped_event(1), StopCallbackAction::Ignore);
        assert!(sync.is_stop_confirmed(w1));

        // 2nd in-place mode switch (e.g. Active -> Passive) on the SAME generation MUST require a fresh event!
        let w2 = sync.arm_expected_stop(1);
        assert!(w2 > w1);
        assert!(!sync.is_stop_confirmed(w2));
        assert_eq!(sync.on_stopped_event(1), StopCallbackAction::Ignore);
        assert!(sync.is_stop_confirmed(w2));

        // Subsequent unexpected Stopped on the same generation MUST trigger recovery.
        assert_eq!(sync.on_stopped_event(1), StopCallbackAction::UnexpectedStop);
    }

    #[test]
    fn ignores_stale_generation_and_permanent_shutdown_callbacks() {
        let mut sync = StopSyncState::default();
        sync.begin_generation(1);
        sync.begin_generation(2);

        // Late callback from replaced watcher gen 1 must not disrupt gen 2.
        assert_eq!(sync.on_stopped_event(1), StopCallbackAction::Ignore);
        // Active gen 2 unexpected stop triggers recovery.
        assert_eq!(sync.on_stopped_event(2), StopCallbackAction::UnexpectedStop);

        // Once permanently stopped, all Stopped callbacks are silently ignored AND still advance
        // the watermark so shutdown waits wake up immediately instead of timing out.
        sync.mark_permanent_stop();
        let w_perm = sync.arm_expected_stop(2);
        assert_eq!(sync.on_stopped_event(2), StopCallbackAction::Ignore);
        assert!(sync.is_stop_confirmed(w_perm));
    }

    #[test]
    fn avoids_unnecessary_reconfigure_when_already_in_target_mode() {
        // Already running Active + boost requested without force_restart -> no disruptive restart.
        assert!(!needs_watcher_reconfigure(true, true, true, false));
        // Passive -> Active needs reconfigure.
        assert!(needs_watcher_reconfigure(false, true, true, false));
        // Explicit manual refresh forces clean restart even in Active mode.
        assert!(needs_watcher_reconfigure(true, true, true, true));
        // Stopped watcher always needs reconfigure/start.
        assert!(needs_watcher_reconfigure(true, true, false, false));
    }

    #[test]
    fn transient_stops_use_silent_grace_while_bluetooth_off_reports_immediately() {
        assert!(!should_report_error_immediately(StopSeverity::Transient));
        assert!(should_report_error_immediately(StopSeverity::Immediate));
        assert!(compute_want_active(false, false, 1_000, 7_000));
        assert!(!compute_want_active(false, false, 7_000, 7_000));
        assert!(compute_want_active(false, true, 9_000, 7_000));
        assert!(compute_want_active(true, false, 9_000, 7_000));
    }

    #[cfg(target_os = "windows")]
    #[test]
    #[ignore = "requires live Windows Bluetooth adapter"]
    fn windows_live_watcher_mode_switch_stress_test() {
        use std::sync::Mutex;

        let statuses: Arc<Mutex<Vec<AdapterStatus>>> = Arc::new(Mutex::new(Vec::new()));
        let packets: Arc<Mutex<Vec<(u64, ParsedApplePacket, i16)>>> =
            Arc::new(Mutex::new(Vec::new()));

        let statuses_cb = statuses.clone();
        let packets_cb = packets.clone();

        let handle = BleWatcherHandle::start(
            Arc::new(move |addr, pkt, rssi| {
                if let Ok(mut list) = packets_cb.lock() {
                    list.push((addr, pkt, rssi));
                }
            }),
            Arc::new(move |st| {
                eprintln!("[stress] adapter_status = {st:?}");
                if let Ok(mut list) = statuses_cb.lock() {
                    list.push(st);
                }
            }),
            false,
            Some(Duration::from_millis(600)),
        )
        .expect("Windows BLE watcher should start on live adapter");

        // Exercise rapid mode switches & manual force-restarts like panel open + refresh spam.
        for round in 0..5 {
            handle.set_active_mode(round % 2 == 0);
            std::thread::sleep(Duration::from_millis(120));
            handle.boost_active_scan(Duration::from_millis(400), round % 2 == 1);
            std::thread::sleep(Duration::from_millis(150));
        }

        // Wait for boost restore & collect real nearby Apple BLE advertisements for 3s.
        std::thread::sleep(Duration::from_secs(3));
        handle.stop();
        std::thread::sleep(Duration::from_millis(200));

        let recorded_statuses = statuses.lock().unwrap().clone();
        let error_statuses: Vec<_> = recorded_statuses
            .iter()
            .filter(|s| matches!(s, AdapterStatus::Error { .. }))
            .collect();
        let recorded_packets = packets.lock().unwrap().clone();
        eprintln!(
            "[stress] total status events = {}, error events = {}, apple packets seen = {}",
            recorded_statuses.len(),
            error_statuses.len(),
            recorded_packets.len()
        );
        for (addr, pkt, rssi) in recorded_packets.iter().take(10) {
            eprintln!(
                "[stress] pkt addr={addr:012X} model={:#06X} ({}) L={:?} R={:?} C={:?} lid_open={} rssi={rssi}",
                pkt.model_id, pkt.model_name, pkt.left.level, pkt.right.level, pkt.case.level, pkt.lid_open
            );
        }

        assert!(
            error_statuses.is_empty(),
            "mode switches & restarts must never emit false AdapterStatus::Error: {error_statuses:?}"
        );
    }
}

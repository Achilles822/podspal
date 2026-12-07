pub mod audio;
pub mod ble;
pub mod models;
pub mod protocol;
pub mod settings;
pub mod state;
pub mod window;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tauri::menu::{CheckMenuItem, Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State, WindowEvent};
use tauri_plugin_autostart::ManagerExt;

use crate::ble::control;
use crate::ble::paired::{load_paired_apple_devices, DiscoveredDevice, PairedAppleDevice};
use crate::ble::watcher::BleWatcherHandle;
use crate::models::{
    AdapterStatus, AppLanguage, AppSettings, AudioVolumeState, ParsedApplePacket, PodsSnapshot,
};
use crate::settings::{load_case_cache, load_settings, save_case_cache, save_settings};
use crate::state::tracker::{DeviceTracker, GenericSyncOutcome};
use crate::window::manager::{
    configure_glass_window, focus_panel_only, hide_panel, hide_popup, is_panel_shown,
    position_panel, position_popup, prewarm_hidden_panel, resize_panel_anchored, show_panel,
    show_popup_no_activate, sync_windows_theme, PANEL_LABEL, POPUP_LABEL,
};

const TRAY_ID: &str = "main-tray";
const EVENT_STATE_UPDATED: &str = "pods://state-updated";
const EVENT_POPUP_TRIGGER: &str = "pods://popup-trigger";
const EVENT_ADAPTER_STATUS: &str = "pods://adapter-status";
const EVENT_PAIRED_UPDATED: &str = "pods://paired-updated";
const EVENT_SETTINGS_UPDATED: &str = "pods://settings-updated";
const EVENT_PANEL_TRANSITION: &str = "pods://panel-transition";

#[derive(Debug, Clone, serde::Serialize)]
struct PanelTransitionPayload {
    phase: &'static str,
    seq: u64,
}

struct TrayMenuHandles {
    open_item: MenuItem<tauri::Wry>,
    autostart_item: CheckMenuItem<tauri::Wry>,
    quit_item: MenuItem<tauri::Wry>,
}

pub struct AppState {
    pub tracker: Mutex<DeviceTracker>,
    pub settings: Mutex<AppSettings>,
    pub settings_path: PathBuf,
    pub case_cache_path: PathBuf,
    pub adapter_status: Mutex<AdapterStatus>,
    pub paired_devices: Mutex<Vec<PairedAppleDevice>>,
    pub watcher: Mutex<Option<BleWatcherHandle>>,
    tray_menu: Mutex<Option<TrayMenuHandles>>,
    pub last_panel_blur_ms: AtomicU64,
    pub suppress_panel_blur_until_ms: AtomicU64,
    pub panel_transition_seq: AtomicU64,
    pub panel_closing: AtomicBool,
}

fn suppress_panel_blur(app: &AppHandle, duration_ms: u64) {
    let state = app.state::<AppState>();
    let until = now_ms().saturating_add(duration_ms);
    state
        .suppress_panel_blur_until_ms
        .store(until, Ordering::SeqCst);
}

fn open_panel_animated(app: &AppHandle) {
    let state = app.state::<AppState>();
    let seq = state.panel_transition_seq.fetch_add(1, Ordering::SeqCst) + 1;
    state.panel_closing.store(false, Ordering::SeqCst);
    suppress_panel_blur(app, 340);

    let _ = app.emit(
        EVENT_PANEL_TRANSITION,
        PanelTransitionPayload {
            phase: "opening",
            seq,
        },
    );
    show_panel(app);
    wake_ble_for_panel_open(app);

    // Re-assert foreground WebView2 focus once Windows taskbar finishes processing tray MouseUp.
    let app_delayed = app.clone();
    std::thread::spawn(move || {
        for delay_ms in [45u64, 130u64] {
            std::thread::sleep(Duration::from_millis(delay_ms));
            let st = app_delayed.state::<AppState>();
            if st.panel_transition_seq.load(Ordering::SeqCst) != seq
                || st.panel_closing.load(Ordering::SeqCst)
            {
                return;
            }
            focus_panel_only(&app_delayed);
        }
    });
}

fn request_hide_panel(app: &AppHandle) {
    if !is_panel_shown() {
        return;
    }
    let state = app.state::<AppState>();
    if state.panel_closing.swap(true, Ordering::SeqCst) {
        return;
    }
    let seq = state.panel_transition_seq.fetch_add(1, Ordering::SeqCst) + 1;
    sync_panel_ble_mode(app, false);
    let _ = app.emit(
        EVENT_PANEL_TRANSITION,
        PanelTransitionPayload {
            phase: "closing",
            seq,
        },
    );
    hide_panel(app);

    let app_done = app.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(120));
        let st = app_done.state::<AppState>();
        if st.panel_transition_seq.load(Ordering::SeqCst) == seq {
            st.panel_closing.store(false, Ordering::SeqCst);
        }
    });
}

fn toggle_panel_animated(app: &AppHandle) {
    let state = app.state::<AppState>();
    let is_closing = state.panel_closing.load(Ordering::SeqCst);

    if !is_panel_shown() || is_closing {
        open_panel_animated(app);
    } else {
        request_hide_panel(app);
    }
}

fn refocus_panel_if_visible(app: &AppHandle) {
    focus_panel_only(app);
}

fn write_startup_log(path: &std::path::Path, msg: &str) {
    if let Some(parent) = path.parent() {
        let _ = std::fs::create_dir_all(parent);
    }
    let _ = std::fs::write(path, msg);
}

#[cfg(target_os = "windows")]
fn current_desktop_name() -> String {
    use std::ffi::c_void;

    const UOI_NAME: i32 = 2;

    #[link(name = "user32")]
    extern "system" {
        fn GetThreadDesktop(dw_thread_id: u32) -> *mut c_void;
        fn GetUserObjectInformationW(
            h_obj: *mut c_void,
            n_index: i32,
            pv_info: *mut c_void,
            n_length: u32,
            lpn_length_needed: *mut u32,
        ) -> i32;
    }

    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentThreadId() -> u32;
    }

    unsafe {
        let desk = GetThreadDesktop(GetCurrentThreadId());
        if desk.is_null() {
            return "unknown".to_string();
        }
        let mut buf = [0u16; 128];
        let mut needed = 0u32;
        if GetUserObjectInformationW(
            desk,
            UOI_NAME,
            buf.as_mut_ptr() as *mut c_void,
            (buf.len() * 2) as u32,
            &mut needed,
        ) != 0
        {
            let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
            return String::from_utf16_lossy(&buf[..len]);
        }
    }
    "unknown".to_string()
}

#[cfg(not(target_os = "windows"))]
fn current_desktop_name() -> String {
    "default".to_string()
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn process_packet(app: &AppHandle, ble_addr: u64, packet: ParsedApplePacket, rssi: i16) {
    let state = app.state::<AppState>();
    let settings = state
        .settings
        .lock()
        .map(|s| s.clone())
        .unwrap_or_default();
    let paired_list = state
        .paired_devices
        .lock()
        .map(|list| list.clone())
        .unwrap_or_default();

    let (decision, cache_snapshot) = {
        let Ok(mut tracker) = state.tracker.lock() else {
            return;
        };
        let decision = tracker.ingest(ble_addr, packet, rssi, now_ms(), &settings, &paired_list);
        let cache_snapshot = decision
            .as_ref()
            .filter(|d| d.case_cache_dirty)
            .map(|_| tracker.export_case_cache());
        (decision, cache_snapshot)
    };

    if let Some(cache) = cache_snapshot {
        let _ = save_case_cache(&state.case_cache_path, &cache);
    }

    if let Some(decision) = decision {
        update_tray_tooltip(app, Some(&decision.snapshot));
        let _ = app.emit(EVENT_STATE_UPDATED, Some(&decision.snapshot));

        if decision.should_popup {
            let _ = app.emit(EVENT_POPUP_TRIGGER, &decision.snapshot);
            show_popup_no_activate(app, settings.popup_position);
            // Boost BLE scanning to Active for 10s off the WinRT callback thread so taking
            // earbuds out of the case updates charging -> non-charging within ~1s.
            let app_for_boost = app.clone();
            std::thread::spawn(move || {
                trigger_active_battery_sync(&app_for_boost, 10);
            });
        }
    }
}

fn tray_labels(lang: AppLanguage) -> (&'static str, &'static str, &'static str, &'static str) {
    match lang {
        AppLanguage::ZhCn => (
            "打开 PodsPal 面板",
            "开机自动启动",
            "退出 PodsPal",
            "PodsPal — 未检测到已配对耳机",
        ),
        AppLanguage::En => (
            "Open PodsPal Panel",
            "Launch at Startup",
            "Quit PodsPal",
            "PodsPal — No paired headphones detected",
        ),
    }
}

fn sync_tray_language(app: &AppHandle, lang: AppLanguage) {
    let (open_lbl, autostart_lbl, quit_lbl, _) = tray_labels(lang);
    let state = app.state::<AppState>();
    if let Ok(guard) = state.tray_menu.lock() {
        if let Some(handles) = guard.as_ref() {
            let _ = handles.open_item.set_text(open_lbl);
            let _ = handles.autostart_item.set_text(autostart_lbl);
            let _ = handles.quit_item.set_text(quit_lbl);
        }
    };
    let snap = state.tracker.lock().ok().and_then(|t| t.snapshot(now_ms()));
    update_tray_tooltip(app, snap.as_ref());
}

fn update_tray_tooltip(app: &AppHandle, snapshot: Option<&PodsSnapshot>) {
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let state = app.state::<AppState>();
        let lang = state
            .settings
            .lock()
            .map(|s| s.language)
            .unwrap_or_default();
        let (_, _, _, empty_tip) = tray_labels(lang);
        let text = if let Some(snap) = snapshot {
            snap.tray_summary()
        } else {
            let connected_word = match lang {
                AppLanguage::ZhCn => "已连接",
                AppLanguage::En => "Connected",
            };
            let connected_name = state.paired_devices.lock().ok().and_then(|list| {
                list.iter()
                    .find(|d| d.connected)
                    .map(|d| match d.battery_level {
                        Some(pct) => format!("PodsPal — {} · {pct}%", d.name),
                        None => format!("PodsPal — {} · {connected_word}", d.name),
                    })
            });
            connected_name.unwrap_or_else(|| empty_tip.to_string())
        };
        let _ = tray.set_tooltip(Some(&text));
    }
}

fn trigger_active_battery_sync(app: &AppHandle, burst_secs: u64) {
    trigger_active_battery_sync_inner(app, burst_secs, false);
}

fn trigger_manual_battery_refresh(app: &AppHandle, burst_secs: u64) {
    trigger_active_battery_sync_inner(app, burst_secs, true);
}

fn trigger_active_battery_sync_inner(app: &AppHandle, burst_secs: u64, force_unlock: bool) {
    let ts = now_ms();
    if crate::ble::trace::is_enabled() {
        #[derive(serde::Serialize)]
        #[serde(rename_all = "camelCase")]
        struct SyncTriggerTrace {
            ts: u64,
            kind: &'static str,
            burst_secs: u64,
            force_unlock: bool,
        }
        crate::ble::trace::record(&SyncTriggerTrace {
            ts,
            kind: "sync_trigger",
            burst_secs,
            force_unlock,
        });
    }
    let state = app.state::<AppState>();
    if let Ok(mut tracker) = state.tracker.lock() {
        if force_unlock {
            tracker.trigger_manual_refresh(ts);
        } else {
            tracker.trigger_fast_sync(ts);
        }
    }
    if let Ok(guard) = state.watcher.lock() {
        if let Some(watcher) = guard.as_ref() {
            watcher.boost_active_scan(Duration::from_secs(burst_secs), force_unlock);
        }
    };
}

fn sync_panel_ble_mode(app: &AppHandle, visible: bool) {
    let app_handle = app.clone();
    std::thread::spawn(move || {
        let state = app_handle.state::<AppState>();
        if let Ok(guard) = state.watcher.lock() {
            if let Some(watcher) = guard.as_ref() {
                watcher.set_panel_visible(visible);
            }
        };
    });
}

/// When the user opens the tray panel while an Apple headset is connected and battery telemetry
/// is missing or older than 2 seconds, automatically wake up an 8-second non-disruptive Active
/// BLE scan so fresh battery & charging-state changes arrive right away.
fn wake_ble_for_panel_open(app: &AppHandle) {
    sync_panel_ble_mode(app, true);
    let state = app.state::<AppState>();
    let has_connected_apple = state
        .paired_devices
        .lock()
        .map(|list| list.iter().any(|d| d.is_apple && d.connected))
        .unwrap_or(false);
    if !has_connected_apple {
        return;
    }
    let needs_fresh = state
        .tracker
        .lock()
        .ok()
        .and_then(|t| t.last_seen_age_ms(now_ms()))
        .is_none_or(|age| age > 2_000);
    if needs_fresh {
        trigger_active_battery_sync(app, 8);
    }
}

fn refresh_paired_devices(app: &AppHandle, force_emit: bool) -> Vec<PairedAppleDevice> {
    let latest = load_paired_apple_devices();
    let state = app.state::<AppState>();
    let changed = {
        if let Ok(mut guard) = state.paired_devices.lock() {
            if *guard != latest {
                *guard = latest.clone();
                true
            } else {
                false
            }
        } else {
            false
        }
    };

    if changed || force_emit {
        let _ = app.emit(EVENT_PAIRED_UPDATED, &latest);
    }

    // If an unpaired headset was previously displayed, clear it immediately; if a brand-new
    // Apple headset was just paired, immediately replay any close-range pairing-mode beacon.
    let settings = state
        .settings
        .lock()
        .map(|s| s.clone())
        .unwrap_or_default();

    let now = now_ms();
    let (pruned, hydrated, cache_to_save, apple_delta, generic_outcome) = state
        .tracker
        .lock()
        .map(|mut t| {
            let (pruned, mut cache_dirty) = t.prune_unpaired(&latest);
            let hydrated = t.hydrate_newly_paired(&latest, now, &settings);
            if hydrated.as_ref().is_some_and(|d| d.case_cache_dirty) {
                cache_dirty = true;
            }
            let cache_to_save = if cache_dirty {
                Some(t.export_case_cache())
            } else {
                None
            };
            let apple_delta = t.sync_apple_connections(&latest);
            let outcome = t.sync_connected_generic(&latest, now, &settings);
            (pruned, hydrated, cache_to_save, apple_delta, outcome)
        })
        .unwrap_or((
            false,
            None,
            None,
            crate::state::tracker::AppleConnectionDelta {
                newly_connected_models: Vec::new(),
                any_apple_connected: false,
            },
            GenericSyncOutcome::NoChange,
        ));

    if let Ok(guard) = state.watcher.lock() {
        if let Some(watcher) = guard.as_ref() {
            // Active scanning when idle (case closed) gives <200ms open-lid response;
            // Passive scanning while connected preserves interference-free Bluetooth audio.
            watcher.set_active_mode(!apple_delta.any_apple_connected);
        }
    }
    if !apple_delta.newly_connected_models.is_empty() {
        trigger_active_battery_sync(app, 6);
    }

    if let Some(cache) = cache_to_save {
        let _ = save_case_cache(&state.case_cache_path, &cache);
    }

    if let Some(decision) = hydrated {
        update_tray_tooltip(app, Some(&decision.snapshot));
        let _ = app.emit(EVENT_STATE_UPDATED, Some(&decision.snapshot));
    } else {
        match generic_outcome {
            GenericSyncOutcome::Updated(decision) => {
                update_tray_tooltip(app, Some(&decision.snapshot));
                let _ = app.emit(EVENT_STATE_UPDATED, Some(&decision.snapshot));
                if decision.should_popup {
                    let _ = app.emit(EVENT_POPUP_TRIGGER, &decision.snapshot);
                    show_popup_no_activate(app, settings.popup_position);
                }
            }
            GenericSyncOutcome::Cleared => {
                update_tray_tooltip(app, None);
                let _ = app.emit(EVENT_STATE_UPDATED, Option::<PodsSnapshot>::None);
            }
            GenericSyncOutcome::NoChange => {
                if pruned {
                    update_tray_tooltip(app, None);
                    let _ = app.emit(EVENT_STATE_UPDATED, Option::<PodsSnapshot>::None);
                } else if changed {
                    let current_snap = state
                        .tracker
                        .lock()
                        .ok()
                        .and_then(|t| t.snapshot(now_ms()));
                    update_tray_tooltip(app, current_snap.as_ref());
                }
            }
        }
    }

    latest
}

fn start_or_restart_ble(app: &AppHandle, initial_boost: Option<Duration>) -> AdapterStatus {
    let state = app.state::<AppState>();

    if let Ok(mut guard) = state.watcher.lock() {
        if let Some(prev) = guard.take() {
            prev.stop();
        }
    }

    let app_for_packet = app.clone();
    let on_packet = Arc::new(move |ble_addr: u64, packet: ParsedApplePacket, rssi: i16| {
        process_packet(&app_for_packet, ble_addr, packet, rssi);
    });

    let app_for_status = app.clone();
    let on_status = Arc::new(move |status: AdapterStatus| {
        let st = app_for_status.state::<AppState>();
        if let Ok(mut guard) = st.adapter_status.lock() {
            *guard = status.clone();
        }
        let _ = app_for_status.emit(EVENT_ADAPTER_STATUS, &status);
    });

    let any_apple_connected = state
        .paired_devices
        .lock()
        .map(|list| list.iter().any(|d| d.is_apple && d.connected))
        .unwrap_or(false);

    match BleWatcherHandle::start(
        on_packet,
        on_status.clone(),
        !any_apple_connected,
        initial_boost,
    ) {
        Ok(handle) => {
            if let Ok(mut guard) = state.watcher.lock() {
                *guard = Some(handle);
            }
            AdapterStatus::Active
        }
        Err(status) => {
            on_status(status.clone());
            status
        }
    }
}

fn sync_autostart(app: &AppHandle, enabled: bool) {
    let manager = app.autolaunch();
    let _ = if enabled {
        manager.enable()
    } else {
        manager.disable()
    };
}

fn setup_tray(
    app: &AppHandle,
    initial_autostart: bool,
    initial_lang: AppLanguage,
) -> tauri::Result<()> {
    let (open_lbl, autostart_lbl, quit_lbl, empty_tip) = tray_labels(initial_lang);
    let open_item = MenuItem::with_id(app, "open_panel", open_lbl, true, None::<&str>)?;
    let autostart_item = CheckMenuItem::with_id(
        app,
        "toggle_autostart",
        autostart_lbl,
        true,
        initial_autostart,
        None::<&str>,
    )?;
    let sep = PredefinedMenuItem::separator(app)?;
    let quit_item = MenuItem::with_id(app, "quit", quit_lbl, true, None::<&str>)?;

    let menu = Menu::with_items(app, &[&open_item, &autostart_item, &sep, &quit_item])?;

    {
        let state = app.state::<AppState>();
        if let Ok(mut guard) = state.tray_menu.lock() {
            *guard = Some(TrayMenuHandles {
                open_item: open_item.clone(),
                autostart_item: autostart_item.clone(),
                quit_item: quit_item.clone(),
            });
        };
    }

    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .menu(&menu)
        .tooltip(empty_tip)
        .show_menu_on_left_click(false)
        .on_menu_event(move |app, event| match event.id.as_ref() {
            "open_panel" => {
                open_panel_animated(app);
            }
            "toggle_autostart" => {
                let state = app.state::<AppState>();
                let updated = {
                    let Ok(mut guard) = state.settings.lock() else {
                        return;
                    };
                    guard.launch_at_startup = !guard.launch_at_startup;
                    guard.clone()
                };
                let _ = save_settings(&state.settings_path, &updated);
                sync_autostart(app, updated.launch_at_startup);
                let _ = autostart_item.set_checked(updated.launch_at_startup);
            }
            "quit" => {
                app.exit(0);
            }
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click {
                button: MouseButton::Left,
                button_state: MouseButtonState::Up,
                ..
            } = event
            {
                let app = tray.app_handle();
                let state = app.state::<AppState>();
                let last_blur = state.last_panel_blur_ms.load(Ordering::SeqCst);
                if now_ms().saturating_sub(last_blur) < 320 {
                    return;
                }
                toggle_panel_animated(app);
            }
        });

    if let Some(icon) = app.default_window_icon() {
        builder = builder.icon(icon.clone());
    }

    builder.build(app)?;
    Ok(())
}

#[tauri::command]
fn get_snapshot(state: State<'_, AppState>) -> Option<PodsSnapshot> {
    state.tracker.lock().ok()?.snapshot(now_ms())
}

#[tauri::command]
async fn get_paired_devices(app: AppHandle) -> Vec<PairedAppleDevice> {
    let app_clone = app.clone();
    tauri::async_runtime::spawn_blocking(move || refresh_paired_devices(&app_clone, false))
        .await
        .unwrap_or_default()
}

#[tauri::command]
fn get_adapter_status(state: State<'_, AppState>) -> AdapterStatus {
    state
        .adapter_status
        .lock()
        .map(|s| s.clone())
        .unwrap_or(AdapterStatus::Unavailable)
}

#[tauri::command]
fn get_settings(state: State<'_, AppState>) -> AppSettings {
    state
        .settings
        .lock()
        .map(|s| s.clone())
        .unwrap_or_default()
}

#[tauri::command]
fn update_settings(
    app: AppHandle,
    state: State<'_, AppState>,
    settings: AppSettings,
) -> Result<AppSettings, String> {
    let clean = settings.sanitized();
    let (autostart_changed, lang_changed) = {
        let mut guard = state
            .settings
            .lock()
            .map_err(|_| "failed to lock settings".to_string())?;
        let autostart_changed = guard.launch_at_startup != clean.launch_at_startup;
        let lang_changed = guard.language != clean.language;
        *guard = clean.clone();
        (autostart_changed, lang_changed)
    };

    save_settings(&state.settings_path, &clean)?;
    let _ = app.emit(EVENT_SETTINGS_UPDATED, &clean);

    if let Some(popup) = app.get_webview_window(POPUP_LABEL) {
        position_popup(&popup, clean.popup_position);
    }

    if autostart_changed {
        sync_autostart(&app, clean.launch_at_startup);
    }

    if lang_changed {
        sync_tray_language(&app, clean.language);
    }

    Ok(clean)
}

#[tauri::command]
fn dismiss_popup(app: AppHandle) {
    hide_popup(&app);
}

#[tauri::command]
fn hide_panel_window(app: AppHandle) {
    request_hide_panel(&app);
}

#[tauri::command]
fn resize_panel_height(app: AppHandle, height: f64) {
    resize_panel_anchored(&app, height);
}

#[tauri::command]
fn sync_window_theme(app: AppHandle, dark: bool) {
    sync_windows_theme(&app, dark);
}

#[tauri::command]
async fn restart_ble_watcher(app: AppHandle) -> AdapterStatus {
    let app_for_refresh = app.clone();
    let _ = tauri::async_runtime::spawn_blocking(move || {
        refresh_paired_devices(&app_for_refresh, true);
    })
    .await;
    start_or_restart_ble(&app, None)
}

#[tauri::command]
async fn connect_bluetooth_device(
    app: AppHandle,
    mac: String,
) -> Result<Vec<PairedAppleDevice>, String> {
    suppress_panel_blur(&app, 10_000);
    let target_mac = mac.to_ascii_uppercase();
    let connect_res = tauri::async_runtime::spawn_blocking(move || control::connect_device(&mac))
        .await
        .map_err(|e| format!("连接任务异常: {e}"))?;

    if let Err(err) = connect_res {
        suppress_panel_blur(&app, 1_200);
        refocus_panel_if_visible(&app);
        return Err(err);
    }

    let mut latest = Vec::new();
    for _ in 0..5 {
        tokio::time::sleep(Duration::from_millis(450)).await;
        let app_clone = app.clone();
        latest =
            tauri::async_runtime::spawn_blocking(move || refresh_paired_devices(&app_clone, true))
                .await
                .map_err(|e| format!("刷新设备状态失败: {e}"))?;
        if latest
            .iter()
            .any(|d| d.mac.eq_ignore_ascii_case(&target_mac) && d.connected)
        {
            break;
        }
    }

    suppress_panel_blur(&app, 1_500);
    trigger_active_battery_sync(&app, 6);
    refocus_panel_if_visible(&app);
    Ok(latest)
}

#[tauri::command]
async fn disconnect_bluetooth_device(
    app: AppHandle,
    mac: String,
) -> Result<Vec<PairedAppleDevice>, String> {
    suppress_panel_blur(&app, 10_000);
    {
        let state = app.state::<AppState>();
        if let Ok(mut tracker) = state.tracker.lock() {
            tracker.record_manual_disconnect(now_ms());
        };
    }

    let target_mac = mac.to_ascii_uppercase();
    let disconnect_res =
        tauri::async_runtime::spawn_blocking(move || control::disconnect_device(&mac))
            .await
            .map_err(|e| format!("断开任务异常: {e}"))?;

    if let Err(err) = disconnect_res {
        suppress_panel_blur(&app, 1_200);
        refocus_panel_if_visible(&app);
        return Err(err);
    }

    let mut latest = Vec::new();
    for _ in 0..4 {
        tokio::time::sleep(Duration::from_millis(350)).await;
        let app_clone = app.clone();
        latest =
            tauri::async_runtime::spawn_blocking(move || refresh_paired_devices(&app_clone, true))
                .await
                .map_err(|e| format!("刷新设备状态失败: {e}"))?;
        if latest
            .iter()
            .any(|d| d.mac.eq_ignore_ascii_case(&target_mac) && !d.connected)
        {
            break;
        }
    }

    suppress_panel_blur(&app, 1_500);
    refocus_panel_if_visible(&app);
    Ok(latest)
}

#[tauri::command]
async fn unpair_bluetooth_device(
    app: AppHandle,
    mac: String,
) -> Result<Vec<PairedAppleDevice>, String> {
    suppress_panel_blur(&app, 10_000);
    let target_mac = mac.to_ascii_uppercase();
    let unpair_res = tokio::time::timeout(
        Duration::from_secs(8),
        tauri::async_runtime::spawn_blocking(move || control::unpair_device(&mac)),
    )
    .await
    .map_err(|_| "移除配对超时，请稍后重试或在系统蓝牙设置中移除".to_string())?
    .map_err(|e| format!("取消配对任务异常: {e}"))?;

    if let Err(err) = unpair_res {
        suppress_panel_blur(&app, 1_200);
        refocus_panel_if_visible(&app);
        return Err(err);
    }

    let mut latest = Vec::new();
    for _ in 0..5 {
        tokio::time::sleep(Duration::from_millis(300)).await;
        let app_clone = app.clone();
        latest =
            tauri::async_runtime::spawn_blocking(move || refresh_paired_devices(&app_clone, true))
                .await
                .map_err(|e| format!("刷新设备状态失败: {e}"))?;
        if !latest
            .iter()
            .any(|d| d.mac.eq_ignore_ascii_case(&target_mac))
        {
            break;
        }
    }

    suppress_panel_blur(&app, 1_500);
    refocus_panel_if_visible(&app);
    Ok(latest)
}

#[tauri::command]
async fn scan_pairable_devices(app: AppHandle) -> Result<Vec<DiscoveredDevice>, String> {
    suppress_panel_blur(&app, 12_000);
    let res = tauri::async_runtime::spawn_blocking(control::scan_pairable_devices)
        .await
        .map_err(|e| format!("扫描任务异常: {e}"))?;
    suppress_panel_blur(&app, 1_500);
    refocus_panel_if_visible(&app);
    res
}

#[tauri::command]
async fn pair_bluetooth_device(
    app: AppHandle,
    device_id: String,
) -> Result<Vec<PairedAppleDevice>, String> {
    suppress_panel_blur(&app, 15_000);
    let prev_macs: std::collections::HashSet<String> = {
        let state = app.state::<AppState>();
        state
            .paired_devices
            .lock()
            .map(|l| l.iter().map(|d| d.mac.clone()).collect())
            .unwrap_or_default()
    };
    let pair_res = tauri::async_runtime::spawn_blocking(move || control::pair_device(&device_id))
        .await
        .map_err(|e| format!("配对任务异常: {e}"))?;

    if let Err(err) = pair_res {
        suppress_panel_blur(&app, 1_200);
        refocus_panel_if_visible(&app);
        return Err(err);
    }

    // Trigger an immediate Active BLE burst scan so we catch battery beacons right away.
    trigger_active_battery_sync(&app, 10);

    let mut latest = Vec::new();
    let mut newly_paired_mac: Option<String> = None;
    for attempt in 0..8 {
        tokio::time::sleep(Duration::from_millis(450)).await;
        let app_clone = app.clone();
        latest =
            tauri::async_runtime::spawn_blocking(move || refresh_paired_devices(&app_clone, true))
                .await
                .map_err(|e| format!("刷新已配对列表失败: {e}"))?;
        if let Some(dev) = latest.iter().find(|d| !prev_macs.contains(&d.mac)) {
            newly_paired_mac = Some(dev.mac.clone());
            // Wait up to 2 extra ticks if Windows is still resolving PnP VID/PID for Apple devices
            // so `is_apple` and `model_id` populate and hydrate battery immediately.
            if dev.is_apple || attempt >= 3 {
                break;
            }
        }
    }

    // Best-effort auto-connect right after initial pairing if Windows left the headset idle.
    if let Some(mac) = newly_paired_mac {
        let already_connected = latest
            .iter()
            .any(|d| d.mac.eq_ignore_ascii_case(&mac) && d.connected);
        if !already_connected {
            let mac_for_conn = mac.clone();
            let _ =
                tauri::async_runtime::spawn_blocking(move || control::connect_device(&mac_for_conn))
                    .await;
            for _ in 0..3 {
                tokio::time::sleep(Duration::from_millis(450)).await;
                let app_clone = app.clone();
                if let Ok(refreshed) = tauri::async_runtime::spawn_blocking(move || {
                    refresh_paired_devices(&app_clone, true)
                })
                .await
                {
                    latest = refreshed;
                    if latest
                        .iter()
                        .any(|d| d.mac.eq_ignore_ascii_case(&mac) && d.connected && d.is_apple)
                    {
                        break;
                    }
                }
            }
        }
    }

    // Re-arm fast-sync after connection & registry VID/PID settle so the very next BLE frame locks.
    trigger_active_battery_sync(&app, 8);
    suppress_panel_blur(&app, 1_500);
    refocus_panel_if_visible(&app);
    Ok(latest)
}

#[tauri::command]
async fn refresh_battery_now(app: AppHandle) -> Vec<PairedAppleDevice> {
    // If passive BLE watcher dropped during Classic BT inquiry/pairing, restart it transparently.
    let need_restart = {
        let state = app.state::<AppState>();
        state
            .adapter_status
            .lock()
            .map(|s| !matches!(*s, AdapterStatus::Active))
            .unwrap_or(true)
    };
    if need_restart {
        let state = app.state::<AppState>();
        if let Ok(mut tracker) = state.tracker.lock() {
            tracker.trigger_manual_refresh(now_ms());
        }
        let _ = start_or_restart_ble(&app, Some(Duration::from_secs(10)));
    } else {
        trigger_manual_battery_refresh(&app, 10);
    }
    let app_clone = app.clone();
    tauri::async_runtime::spawn_blocking(move || refresh_paired_devices(&app_clone, true))
        .await
        .unwrap_or_default()
}

#[tauri::command]
fn open_bluetooth_settings() -> Result<(), String> {
    control::open_system_bluetooth_settings()
}

#[tauri::command]
fn get_app_version(app: AppHandle) -> String {
    app.package_info().version.to_string()
}

#[tauri::command]
fn open_external_url(url: String) -> Result<(), String> {
    if !url.starts_with("https://") {
        return Err("仅支持打开 https:// 链接".into());
    }
    #[cfg(target_os = "windows")]
    {
        use std::os::windows::process::CommandExt;
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        std::process::Command::new("rundll32")
            .args(["url.dll,FileProtocolHandler", &url])
            .creation_flags(CREATE_NO_WINDOW)
            .spawn()
            .map_err(|e| format!("打开链接失败: {e}"))?;
        Ok(())
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = url;
        Err("仅支持 Windows 平台".into())
    }
}

#[tauri::command]
async fn get_system_volume() -> AudioVolumeState {
    tauri::async_runtime::spawn_blocking(audio::get_system_volume)
        .await
        .unwrap_or_default()
}

#[tauri::command]
async fn set_system_volume(level: u8) -> Result<AudioVolumeState, String> {
    tauri::async_runtime::spawn_blocking(move || audio::set_system_volume(level))
        .await
        .map_err(|e| format!("音量调节任务异常: {e}"))?
}

#[tauri::command]
async fn set_system_mute(muted: bool) -> Result<AudioVolumeState, String> {
    tauri::async_runtime::spawn_blocking(move || audio::set_system_mute(muted))
        .await
        .map_err(|e| format!("静音切换任务异常: {e}"))?
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            open_panel_animated(app);
        }))
        .setup(|app| {
            let config_dir = app
                .path()
                .app_config_dir()
                .unwrap_or_else(|_| std::env::temp_dir().join("podspal"));
            let trace_path = crate::ble::trace::init_trace_file(&config_dir);
            if let Some(ref p) = trace_path {
                eprintln!("[PodsPal][BLE] trace file: {}", p.display());
            }
            let settings_path = config_dir.join("settings.json");
            let case_cache_path = config_dir.join("case_cache.json");
            let loaded_settings = load_settings(&settings_path);
            let initial_autostart = loaded_settings.launch_at_startup;
            let initial_popup_pos = loaded_settings.popup_position;
            let initial_lang = loaded_settings.language;
            let initial_paired = load_paired_apple_devices();
            let startup_now = now_ms();
            let loaded_case_cache = load_case_cache(&case_cache_path, startup_now);
            let mut initial_tracker = DeviceTracker::new();
            initial_tracker.seed_case_cache(loaded_case_cache);
            initial_tracker.seed_connected_generic(&initial_paired, startup_now);

            app.manage(AppState {
                tracker: Mutex::new(initial_tracker),
                settings: Mutex::new(loaded_settings),
                settings_path,
                case_cache_path,
                adapter_status: Mutex::new(AdapterStatus::Unavailable),
                paired_devices: Mutex::new(initial_paired),
                watcher: Mutex::new(None),
                tray_menu: Mutex::new(None),
                last_panel_blur_ms: AtomicU64::new(0),
                suppress_panel_blur_until_ms: AtomicU64::new(0),
                panel_transition_seq: AtomicU64::new(0),
                panel_closing: AtomicBool::new(false),
            });

            let handle = app.handle();
            let startup_log_path = config_dir.join("startup.log");
            let desktop = current_desktop_name();

            for win_cfg in app.config().app.windows.iter() {
                let mut last_err = None;
                for attempt in 0..2 {
                    match tauri::WebviewWindowBuilder::from_config(handle, win_cfg)
                        .and_then(|b| b.build())
                    {
                        Ok(_) => {
                            last_err = None;
                            break;
                        }
                        Err(err) => {
                            last_err = Some(err);
                            if attempt == 0 {
                                std::thread::sleep(Duration::from_millis(200));
                            }
                        }
                    }
                }
                if let Some(err) = last_err {
                    write_startup_log(
                        &startup_log_path,
                        &format!(
                            "PodsPal startup failed\ndesktop={desktop}\nwindow={}\nerror={err}\n",
                            win_cfg.label
                        ),
                    );
                    return Err(Box::new(err));
                }
            }
            write_startup_log(
                &startup_log_path,
                &format!("PodsPal started OK\ndesktop={desktop}\n"),
            );

            if let Some(popup) = app.get_webview_window(POPUP_LABEL) {
                configure_glass_window(&popup, true);
                position_popup(&popup, initial_popup_pos);
            }
            if let Some(panel) = app.get_webview_window(PANEL_LABEL) {
                configure_glass_window(&panel, false);
                position_panel(&panel);
                prewarm_hidden_panel(&panel);
                let panel_app = handle.clone();
                panel.on_window_event(move |event| {
                    if let WindowEvent::Focused(false) = event {
                        if !is_panel_shown() {
                            return;
                        }
                        let state = panel_app.state::<AppState>();
                        let now = now_ms();
                        let suppress_until =
                            state.suppress_panel_blur_until_ms.load(Ordering::SeqCst);
                        if now < suppress_until {
                            return;
                        }
                        state.last_panel_blur_ms.store(now, Ordering::SeqCst);
                        request_hide_panel(&panel_app);
                    }
                });
            }

            setup_tray(handle, initial_autostart, initial_lang)?;
            {
                let state = handle.state::<AppState>();
                let init_snap = state.tracker.lock().ok().and_then(|t| t.snapshot(now_ms()));
                update_tray_tooltip(handle, init_snap.as_ref());
            }

            let has_connected_apple = {
                let state = handle.state::<AppState>();
                let connected = state
                    .paired_devices
                    .lock()
                    .map(|list| list.iter().any(|d| d.is_apple && d.connected))
                    .unwrap_or(false);
                if connected {
                    if let Ok(mut tracker) = state.tracker.lock() {
                        tracker.trigger_fast_sync(now_ms());
                    }
                }
                connected
            };
            let initial_boost = has_connected_apple.then_some(Duration::from_secs(6));
            let _ = start_or_restart_ble(handle, initial_boost);

            // Background task: expire stale device snapshots & sync paired/connection status
            // every 2s so closing the lid (Classic BT drop) resets LidTracker promptly.
            let bg_app = handle.clone();
            tauri::async_runtime::spawn(async move {
                let mut interval = tokio::time::interval(Duration::from_secs(2));
                loop {
                    interval.tick().await;
                    let state = bg_app.state::<AppState>();
                    let now = now_ms();

                    let (expired, stale_connected) = state
                        .tracker
                        .lock()
                        .map(|mut t| {
                            let exp = t.expire_stale(now);
                            let stale = if exp {
                                None
                            } else {
                                t.mark_connected_stale_if_needed(now)
                            };
                            (exp, stale)
                        })
                        .unwrap_or((false, None));
                    if expired {
                        update_tray_tooltip(&bg_app, None);
                        let _ = bg_app.emit(EVENT_STATE_UPDATED, Option::<PodsSnapshot>::None);
                    } else if let Some(snap) = stale_connected {
                        let _ = bg_app.emit(EVENT_STATE_UPDATED, Some(&snap));
                    }

                    let refresh_app = bg_app.clone();
                    let _ = tauri::async_runtime::spawn_blocking(move || {
                        refresh_paired_devices(&refresh_app, false);
                    })
                    .await;
                }
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_snapshot,
            get_paired_devices,
            get_adapter_status,
            get_settings,
            update_settings,
            dismiss_popup,
            hide_panel_window,
            resize_panel_height,
            sync_window_theme,
            restart_ble_watcher,
            connect_bluetooth_device,
            disconnect_bluetooth_device,
            unpair_bluetooth_device,
            scan_pairable_devices,
            pair_bluetooth_device,
            refresh_battery_now,
            open_bluetooth_settings,
            get_app_version,
            open_external_url,
            get_system_volume,
            set_system_volume,
            set_system_mute,
        ])
        .run(tauri::generate_context!())
        .expect("error while running PodsPal");
}

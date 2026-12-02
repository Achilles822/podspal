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

use crate::ble::watcher::BleWatcherHandle;
use crate::models::{AdapterStatus, AppSettings, ParsedApplePacket, PodsSnapshot};
use crate::protocol::apple::build_demo_packet;
use crate::settings::{load_settings, save_settings};
use crate::state::tracker::DeviceTracker;
use crate::window::manager::{
    configure_glass_window, hide_panel, hide_popup, show_panel, show_popup_no_activate,
    toggle_panel, PANEL_LABEL, POPUP_LABEL,
};

const TRAY_ID: &str = "main-tray";
const EVENT_STATE_UPDATED: &str = "pods://state-updated";
const EVENT_POPUP_TRIGGER: &str = "pods://popup-trigger";
const EVENT_ADAPTER_STATUS: &str = "pods://adapter-status";
const EVENT_VIBRANCY_CHANGED: &str = "pods://vibrancy-changed";

pub struct AppState {
    pub tracker: Mutex<DeviceTracker>,
    pub settings: Mutex<AppSettings>,
    pub settings_path: PathBuf,
    pub adapter_status: Mutex<AdapterStatus>,
    pub acrylic_active: AtomicBool,
    pub watcher: Mutex<Option<BleWatcherHandle>>,
    pub last_panel_blur_ms: AtomicU64,
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as u64
}

fn process_packet(app: &AppHandle, packet: ParsedApplePacket, rssi: i16, is_demo: bool) {
    let state = app.state::<AppState>();
    let settings = state
        .settings
        .lock()
        .map(|s| s.clone())
        .unwrap_or_default();

    let decision = {
        let Ok(mut tracker) = state.tracker.lock() else {
            return;
        };
        tracker.ingest(packet, rssi, now_ms(), &settings, is_demo)
    };

    if let Some(decision) = decision {
        update_tray_tooltip(app, &decision.snapshot);
        let _ = app.emit(EVENT_STATE_UPDATED, &decision.snapshot);

        if decision.should_popup {
            let _ = app.emit(EVENT_POPUP_TRIGGER, &decision.snapshot);
            show_popup_no_activate(app, settings.popup_position);
        }
    }
}

fn update_tray_tooltip(app: &AppHandle, snapshot: &PodsSnapshot) {
    if let Some(tray) = app.tray_by_id(TRAY_ID) {
        let _ = tray.set_tooltip(Some(&snapshot.tray_summary()));
    }
}

fn start_or_restart_ble(app: &AppHandle) -> AdapterStatus {
    let state = app.state::<AppState>();

    // Stop previous handle if any
    if let Ok(mut guard) = state.watcher.lock() {
        if let Some(prev) = guard.take() {
            prev.stop();
        }
    }

    let app_for_packet = app.clone();
    let on_packet = Arc::new(move |packet: ParsedApplePacket, rssi: i16| {
        process_packet(&app_for_packet, packet, rssi, false);
    });

    let app_for_status = app.clone();
    let on_status = Arc::new(move |status: AdapterStatus| {
        let st = app_for_status.state::<AppState>();
        if let Ok(mut guard) = st.adapter_status.lock() {
            *guard = status.clone();
        }
        let _ = app_for_status.emit(EVENT_ADAPTER_STATUS, &status);
    });

    match BleWatcherHandle::start(on_packet, on_status.clone()) {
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

fn apply_vibrancy_all(app: &AppHandle, enable_acrylic: bool) -> bool {
    let mut active = false;
    if let Some(popup) = app.get_webview_window(POPUP_LABEL) {
        active = configure_glass_window(&popup, enable_acrylic, true) || active;
    }
    if let Some(panel) = app.get_webview_window(PANEL_LABEL) {
        active = configure_glass_window(&panel, enable_acrylic, false) || active;
    }

    let state = app.state::<AppState>();
    state.acrylic_active.store(active, Ordering::SeqCst);
    let _ = app.emit(
        EVENT_VIBRANCY_CHANGED,
        serde_json::json!({ "acrylicActive": active }),
    );
    active
}

fn sync_autostart(app: &AppHandle, enabled: bool) {
    let manager = app.autolaunch();
    let _ = if enabled {
        manager.enable()
    } else {
        manager.disable()
    };
}

fn setup_tray(app: &AppHandle, initial_autostart: bool) -> tauri::Result<()> {
    let open_item = MenuItem::with_id(app, "open_panel", "打开 PodsPal 面板", true, None::<&str>)?;
    let demo_item = MenuItem::with_id(app, "preview_popup", "预览液态玻璃弹窗", true, None::<&str>)?;
    let autostart_item = CheckMenuItem::with_id(
        app,
        "toggle_autostart",
        "开机自动启动",
        true,
        initial_autostart,
        None::<&str>,
    )?;
    let sep = PredefinedMenuItem::separator(app)?;
    let quit_item = MenuItem::with_id(app, "quit", "退出 PodsPal", true, None::<&str>)?;

    let menu = Menu::with_items(
        app,
        &[&open_item, &demo_item, &autostart_item, &sep, &quit_item],
    )?;

    let mut builder = TrayIconBuilder::with_id(TRAY_ID)
        .menu(&menu)
        .tooltip("PodsPal — 等待附近 AirPods / Beats 信号")
        .show_menu_on_left_click(false)
        .on_menu_event(move |app, event| match event.id.as_ref() {
            "open_panel" => show_panel(app),
            "preview_popup" => {
                let packet = build_demo_packet("airpods-pro-2");
                process_packet(app, packet, -48, true);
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
                // Avoid immediate reopen if the click itself just blurred & hid the panel.
                if now_ms().saturating_sub(last_blur) < 220 {
                    return;
                }
                toggle_panel(app);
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
    let (acrylic_changed, autostart_changed) = {
        let mut guard = state
            .settings
            .lock()
            .map_err(|_| "failed to lock settings".to_string())?;
        let acrylic_changed = guard.enable_acrylic != clean.enable_acrylic;
        let autostart_changed = guard.launch_at_startup != clean.launch_at_startup;
        *guard = clean.clone();
        (acrylic_changed, autostart_changed)
    };

    save_settings(&state.settings_path, &clean)?;

    if acrylic_changed {
        apply_vibrancy_all(&app, clean.enable_acrylic);
    }
    if autostart_changed {
        sync_autostart(&app, clean.launch_at_startup);
    }

    Ok(clean)
}

#[tauri::command]
fn get_vibrancy_state(state: State<'_, AppState>) -> bool {
    state.acrylic_active.load(Ordering::SeqCst)
}

#[tauri::command]
fn trigger_demo_popup(app: AppHandle, model_key: String) {
    let packet = build_demo_packet(&model_key);
    process_packet(&app, packet, -46, true);
}

#[tauri::command]
fn dismiss_popup(app: AppHandle) {
    hide_popup(&app);
}

#[tauri::command]
fn hide_panel_window(app: AppHandle) {
    hide_panel(&app);
}

#[tauri::command]
fn restart_ble_watcher(app: AppHandle) -> AdapterStatus {
    start_or_restart_ble(&app)
}

#[cfg_attr(mobile, tauri::mobile_entry_point)]
pub fn run() {
    tauri::Builder::default()
        .plugin(tauri_plugin_autostart::init(
            tauri_plugin_autostart::MacosLauncher::LaunchAgent,
            None,
        ))
        .plugin(tauri_plugin_single_instance::init(|app, _args, _cwd| {
            show_panel(app);
        }))
        .setup(|app| {
            let config_dir = app
                .path()
                .app_config_dir()
                .unwrap_or_else(|_| std::env::temp_dir().join("podspal"));
            let settings_path = config_dir.join("settings.json");
            let loaded_settings = load_settings(&settings_path);
            let initial_acrylic = loaded_settings.enable_acrylic;
            let initial_autostart = loaded_settings.launch_at_startup;

            app.manage(AppState {
                tracker: Mutex::new(DeviceTracker::new()),
                settings: Mutex::new(loaded_settings),
                settings_path,
                adapter_status: Mutex::new(AdapterStatus::Unavailable),
                acrylic_active: AtomicBool::new(false),
                watcher: Mutex::new(None),
                last_panel_blur_ms: AtomicU64::new(0),
            });

            let handle = app.handle();
            apply_vibrancy_all(handle, initial_acrylic);
            setup_tray(handle, initial_autostart)?;

            // Auto-hide panel when it loses focus.
            if let Some(panel) = app.get_webview_window(PANEL_LABEL) {
                let panel_app = handle.clone();
                panel.on_window_event(move |event| {
                    if let WindowEvent::Focused(false) = event {
                        let state = panel_app.state::<AppState>();
                        state.last_panel_blur_ms.store(now_ms(), Ordering::SeqCst);
                        hide_panel(&panel_app);
                    }
                });
            }

            // Start passive WinRT BLE listener.
            let _ = start_or_restart_ble(handle);

            // Background task to mark stale devices after 30s without advertisements.
            let stale_app = handle.clone();
            tauri::async_runtime::spawn(async move {
                let mut interval = tokio::time::interval(Duration::from_secs(5));
                loop {
                    interval.tick().await;
                    let stale_snap = {
                        let state = stale_app.state::<AppState>();
                        let Ok(mut tracker) = state.tracker.lock() else {
                            continue;
                        };
                        tracker.check_staleness(now_ms())
                    };
                    if let Some(snap) = stale_snap {
                        let _ = stale_app.emit(EVENT_STATE_UPDATED, &snap);
                    }
                }
            });

            Ok(())
        })
        .invoke_handler(tauri::generate_handler![
            get_snapshot,
            get_adapter_status,
            get_settings,
            update_settings,
            get_vibrancy_state,
            trigger_demo_popup,
            dismiss_popup,
            hide_panel_window,
            restart_ble_watcher,
        ])
        .run(tauri::generate_context!())
        .expect("error while running PodsPal");
}

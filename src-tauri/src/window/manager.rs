use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager, PhysicalPosition, WebviewWindow};

use crate::models::PopupPosition;

pub const POPUP_LABEL: &str = "popup";
pub const PANEL_LABEL: &str = "panel";

static PANEL_SLIDE_SEQ: AtomicU64 = AtomicU64::new(0);
static PANEL_SHOWN: AtomicBool = AtomicBool::new(false);

const OFFSCREEN_COORD: i32 = -32_000;

pub fn is_panel_shown() -> bool {
    PANEL_SHOWN.load(Ordering::SeqCst)
}

const PANEL_LOGICAL_WIDTH: f64 = 344.0;
const PANEL_MIN_HEIGHT: f64 = 180.0;
const PANEL_MAX_HEIGHT: f64 = 580.0;

#[cfg(any(target_os = "windows", test))]
fn abgr_color(r: u8, g: u8, b: u8, a: u8) -> u32 {
    (u32::from(a) << 24) | (u32::from(b) << 16) | (u32::from(g) << 8) | u32::from(r)
}

/// Configures frameless glass windows with native Windows 11 DWM rounded corners
/// (`DWMWCP_ROUND`) and live desktop Acrylic blur:
/// - Main panel uses the official Windows 11 `DWMSBT_TRANSIENTWINDOW` Acrylic backdrop +
///   full-client `DwmExtendFrameIntoClientArea(-1)` (zero white flash during show/hide or 120Hz slide,
///   with automatic fallback to `SetWindowCompositionAttribute` on Windows 10).
/// - No-activate popup uses `ACCENT_ENABLE_ACRYLICBLURBEHIND` so it stays translucent unfocused.
pub fn configure_glass_window(window: &WebviewWindow, is_tool_window: bool) {
    #[cfg(target_os = "windows")]
    {
        let dark = is_system_dark_mode();
        disable_dwm_transitions(window);
        apply_win11_rounded_corners(window);
        apply_immersive_dark_mode(window, dark);
        if is_tool_window {
            apply_acrylic_backdrop(window, dark);
            apply_tool_window_style(window);
        } else if !apply_win11_transient_acrylic(window) {
            apply_acrylic_backdrop(window, dark);
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = (window, is_tool_window);
    }
}

/// Extends the DWM glass frame across the entire client area and enables Windows 11's official
/// `DWMSBT_TRANSIENTWINDOW` Acrylic backdrop. Returns `true` on Win11 22H2+ when supported.
#[cfg(target_os = "windows")]
fn apply_win11_transient_acrylic(window: &WebviewWindow) -> bool {
    use std::ffi::c_void;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMSBT_TRANSIENTWINDOW, DWMWA_SYSTEMBACKDROP_TYPE,
    };

    #[repr(C)]
    struct Margins {
        cx_left_width: i32,
        cx_right_width: i32,
        cy_top_height: i32,
        cy_bottom_height: i32,
    }

    #[link(name = "dwmapi")]
    extern "system" {
        fn DwmExtendFrameIntoClientArea(hwnd: *mut c_void, p_mar_inset: *const Margins) -> i32;
    }

    let Ok(hwnd) = window.hwnd() else {
        return false;
    };
    let margins = Margins {
        cx_left_width: -1,
        cx_right_width: -1,
        cy_top_height: -1,
        cy_bottom_height: -1,
    };
    let backdrop = DWMSBT_TRANSIENTWINDOW;
    unsafe {
        let _ = DwmExtendFrameIntoClientArea(hwnd.0, &margins);
        DwmSetWindowAttribute(
            HWND(hwnd.0),
            DWMWA_SYSTEMBACKDROP_TYPE,
            &backdrop as *const _ as *const c_void,
            std::mem::size_of_val(&backdrop) as u32,
        )
        .is_ok()
    }
}

#[cfg(target_os = "windows")]
fn set_window_cloaked(window: &WebviewWindow, cloaked: bool) {
    use std::ffi::c_void;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_CLOAK};

    if let Ok(hwnd) = window.hwnd() {
        let value: i32 = if cloaked { 1 } else { 0 };
        unsafe {
            let _ = DwmSetWindowAttribute(
                HWND(hwnd.0),
                DWMWA_CLOAK,
                &value as *const _ as *const c_void,
                std::mem::size_of_val(&value) as u32,
            );
        }
    }
}

/// Prewarms the panel WebView2 while cloaked offscreen (`DWMWA_CLOAK = 1` + `WS_EX_TOOLWINDOW`)
/// so its DirectComposition GPU surface and Win11 Acrylic backdrop stay permanently warm.
/// Reopening later simply uncloaks the already-rendered frame -> 0ms white flash!
pub fn prewarm_hidden_panel(window: &WebviewWindow) {
    PANEL_SHOWN.store(false, Ordering::SeqCst);
    #[cfg(target_os = "windows")]
    {
        apply_tool_window_style(window);
        set_window_cloaked(window, true);
        move_window_sync(window, OFFSCREEN_COORD, OFFSCREEN_COORD);
        let _ = window.show();
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = window.hide();
    }
}

/// Disables Windows 11 DWM native show/hide transition animations which produce bright white
/// ghost frames on transparent Acrylic WebView2 windows during rapid toggle open/close.
#[cfg(target_os = "windows")]
fn disable_dwm_transitions(window: &WebviewWindow) {
    use std::ffi::c_void;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_TRANSITIONS_FORCEDISABLED};

    if let Ok(hwnd) = window.hwnd() {
        let disabled: i32 = 1;
        unsafe {
            let _ = DwmSetWindowAttribute(
                HWND(hwnd.0),
                DWMWA_TRANSITIONS_FORCEDISABLED,
                &disabled as *const _ as *const c_void,
                std::mem::size_of_val(&disabled) as u32,
            );
        }
    }
}

/// Updates DWM dark mode and Acrylic tint color on all app windows when OS theme changes.
pub fn sync_windows_theme(app: &AppHandle, dark: bool) {
    #[cfg(target_os = "windows")]
    {
        let app_handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            if let Some(popup) = app_handle.get_webview_window(POPUP_LABEL) {
                apply_immersive_dark_mode(&popup, dark);
                apply_acrylic_backdrop(&popup, dark);
            }
            if let Some(panel) = app_handle.get_webview_window(PANEL_LABEL) {
                apply_immersive_dark_mode(&panel, dark);
                if !apply_win11_transient_acrylic(&panel) {
                    apply_acrylic_backdrop(&panel, dark);
                }
            }
        });
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = (app, dark);
    }
}

#[cfg(target_os = "windows")]
fn is_system_dark_mode() -> bool {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;

    let hkcu = RegKey::predef(HKEY_CURRENT_USER);
    let Ok(key) = hkcu.open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize")
    else {
        return false;
    };
    let apps_use_light: u32 = key.get_value("AppsUseLightTheme").unwrap_or(1);
    apps_use_light == 0
}

#[cfg(target_os = "windows")]
fn apply_win11_rounded_corners(window: &WebviewWindow) {
    use std::ffi::c_void;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND,
    };

    if let Ok(hwnd) = window.hwnd() {
        let preference = DWMWCP_ROUND;
        unsafe {
            let _ = DwmSetWindowAttribute(
                HWND(hwnd.0),
                DWMWA_WINDOW_CORNER_PREFERENCE,
                &preference as *const _ as *const c_void,
                std::mem::size_of_val(&preference) as u32,
            );
        }
    }
}

#[cfg(target_os = "windows")]
fn apply_immersive_dark_mode(window: &WebviewWindow, dark: bool) {
    use std::ffi::c_void;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};

    if let Ok(hwnd) = window.hwnd() {
        let enabled: i32 = if dark { 1 } else { 0 };
        unsafe {
            let _ = DwmSetWindowAttribute(
                HWND(hwnd.0),
                DWMWA_USE_IMMERSIVE_DARK_MODE,
                &enabled as *const _ as *const c_void,
                std::mem::size_of_val(&enabled) as u32,
            );
        }
    }
}

#[cfg(target_os = "windows")]
fn set_acrylic_policy(window: &WebviewWindow, enabled: bool, dark: bool) {
    use std::ffi::c_void;

    #[repr(C)]
    struct AccentPolicy {
        accent_state: u32,
        accent_flags: u32,
        gradient_color: u32,
        animation_id: u32,
    }

    #[repr(C)]
    struct WindowCompositionAttribData {
        attrib: u32,
        pv_data: *mut c_void,
        cb_data: usize,
    }

    type SetWindowCompositionAttributeFn =
        unsafe extern "system" fn(hwnd: *mut c_void, data: *mut WindowCompositionAttribData) -> i32;

    #[link(name = "kernel32")]
    extern "system" {
        fn GetModuleHandleA(lp_module_name: *const std::ffi::c_char) -> *mut c_void;
        fn GetProcAddress(
            h_module: *mut c_void,
            lp_proc_name: *const std::ffi::c_char,
        ) -> *mut c_void;
    }

    const WCA_ACCENT_POLICY: u32 = 19;
    const ACCENT_DISABLED: u32 = 0;
    const ACCENT_ENABLE_ACRYLICBLURBEHIND: u32 = 4;

    let Ok(hwnd) = window.hwnd() else {
        return;
    };

    // Light: cool frosted white tint (~16% alpha) for airy Liquid Glass.
    // Dark: obsidian frosted tint (~28% alpha) so desktop colors shimmer softly behind white text.
    let tint = if dark {
        abgr_color(18, 20, 28, 72)
    } else {
        abgr_color(246, 249, 255, 42)
    };

    unsafe {
        let user32 = GetModuleHandleA(c"user32.dll".as_ptr());
        if user32.is_null() {
            return;
        }
        let proc = GetProcAddress(user32, c"SetWindowCompositionAttribute".as_ptr());
        if proc.is_null() {
            return;
        }
        let set_wca: SetWindowCompositionAttributeFn = std::mem::transmute(proc);
        let mut policy = if enabled {
            AccentPolicy {
                accent_state: ACCENT_ENABLE_ACRYLICBLURBEHIND,
                accent_flags: 2,
                gradient_color: tint,
                animation_id: 0,
            }
        } else {
            AccentPolicy {
                accent_state: ACCENT_DISABLED,
                accent_flags: 0,
                gradient_color: 0,
                animation_id: 0,
            }
        };
        let mut data = WindowCompositionAttribData {
            attrib: WCA_ACCENT_POLICY,
            pv_data: &mut policy as *mut AccentPolicy as *mut c_void,
            cb_data: std::mem::size_of::<AccentPolicy>(),
        };
        let _ = set_wca(hwnd.0, &mut data);
    }
}

#[cfg(target_os = "windows")]
fn apply_acrylic_backdrop(window: &WebviewWindow, dark: bool) {
    set_acrylic_policy(window, true, dark);
}

#[cfg(target_os = "windows")]
fn apply_tool_window_style(window: &WebviewWindow) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        GetWindowLongPtrW, SetWindowLongPtrW, GWL_EXSTYLE, WS_EX_TOOLWINDOW,
    };

    if let Ok(hwnd) = window.hwnd() {
        let win_hwnd = HWND(hwnd.0);
        unsafe {
            let ex_style = GetWindowLongPtrW(win_hwnd, GWL_EXSTYLE);
            let updated = ex_style | WS_EX_TOOLWINDOW.0 as isize;
            let _ = SetWindowLongPtrW(win_hwnd, GWL_EXSTYLE, updated);
        }
    }
}

pub fn position_popup(window: &WebviewWindow, position: PopupPosition) {
    let Ok(Some(monitor)) = window.primary_monitor() else {
        return;
    };
    let work = monitor.work_area();
    let scale = monitor.scale_factor();
    let win_size = window.outer_size().unwrap_or(tauri::PhysicalSize::new(
        (344.0 * scale) as u32,
        (224.0 * scale) as u32,
    ));

    let margin = (16.0 * scale).round() as i32;
    let work_x = work.position.x;
    let work_y = work.position.y;
    let work_w = work.size.width as i32;
    let work_h = work.size.height as i32;
    let w = win_size.width as i32;
    let h = win_size.height as i32;

    let x = match position {
        PopupPosition::BottomCenter => work_x + (work_w - w) / 2,
        PopupPosition::BottomRight => work_x + work_w - w - margin,
    };
    let y = work_y + work_h - h - margin;

    let clamped_x = x.clamp(work_x + 8, (work_x + work_w - w - 8).max(work_x + 8));
    let clamped_y = y.clamp(work_y + 8, (work_y + work_h - h - 8).max(work_y + 8));

    move_window_sync(window, clamped_x, clamped_y);
}

#[cfg(target_os = "windows")]
fn move_window_sync(window: &WebviewWindow, x: i32, y: i32) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        SetWindowPos, SWP_NOACTIVATE, SWP_NOSIZE, SWP_NOZORDER,
    };

    if let Ok(hwnd) = window.hwnd() {
        unsafe {
            let _ = SetWindowPos(
                HWND(hwnd.0),
                None,
                x,
                y,
                0,
                0,
                SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
        return;
    }
    let _ = window.set_position(PhysicalPosition::new(x, y));
}

#[cfg(not(target_os = "windows"))]
fn move_window_sync(window: &WebviewWindow, x: i32, y: i32) {
    let _ = window.set_position(PhysicalPosition::new(x, y));
}

fn panel_anchor_pos(window: &WebviewWindow) -> Option<(i32, i32, f64)> {
    let Ok(Some(monitor)) = window.primary_monitor() else {
        return None;
    };
    let work = monitor.work_area();
    let scale = window
        .scale_factor()
        .unwrap_or_else(|_| monitor.scale_factor());
    let win_size = window.outer_size().unwrap_or(tauri::PhysicalSize::new(
        (PANEL_LOGICAL_WIDTH * scale) as u32,
        (340.0 * scale) as u32,
    ));

    let margin = (12.0 * scale).round() as i32;
    let work_x = work.position.x;
    let work_y = work.position.y;
    let work_w = work.size.width as i32;
    let work_h = work.size.height as i32;
    let w = win_size.width as i32;
    let h = win_size.height as i32;

    let x = (work_x + work_w - w - margin).max(work_x + 8);
    let y = (work_y + work_h - h - margin).max(work_y + 8);

    Some((x, y, scale))
}

pub fn position_panel(window: &WebviewWindow) {
    if let Some((x, y, _)) = panel_anchor_pos(window) {
        move_window_sync(window, x, y);
    }
}

/// Atomically resizes and anchors the panel window to the bottom-right work area
/// so native Acrylic fits the exact card bounds with zero blank blurred margin or scroll clipping.
pub fn resize_panel_anchored(app: &AppHandle, logical_height: f64) {
    let clamped = logical_height.clamp(PANEL_MIN_HEIGHT, PANEL_MAX_HEIGHT);
    let app_handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let Some(window) = app_handle.get_webview_window(PANEL_LABEL) else {
            return;
        };
        let Ok(Some(monitor)) = window.primary_monitor() else {
            return;
        };
        let work = monitor.work_area();
        let scale = window.scale_factor().unwrap_or_else(|_| monitor.scale_factor());

        // Compensate for any Win32/DWM non-client frame overhead (e.g. shadow border)
        // so the WebView2 inner client height matches `clamped` 1:1.
        let (nc_w, nc_h) = match (window.outer_size(), window.inner_size()) {
            (Ok(outer), Ok(inner)) => (
                outer.width.saturating_sub(inner.width) as i32,
                outer.height.saturating_sub(inner.height) as i32,
            ),
            _ => (0, 0),
        };

        let phys_inner_w = (PANEL_LOGICAL_WIDTH * scale).round() as i32;
        let phys_inner_h = (clamped * scale).round() as i32;
        let phys_w = phys_inner_w + nc_w;
        let phys_h = phys_inner_h + nc_h;

        if let Ok(cur) = window.inner_size() {
            if (cur.width as i32 - phys_inner_w).abs() <= 1
                && (cur.height as i32 - phys_inner_h).abs() <= 1
            {
                return;
            }
        }

        let margin = (12.0 * scale).round() as i32;
        let work_x = work.position.x;
        let work_y = work.position.y;
        let work_w = work.size.width as i32;
        let work_h = work.size.height as i32;
        let x = (work_x + work_w - phys_w - margin).max(work_x + 8);
        let y = (work_y + work_h - phys_h - margin).max(work_y + 8);

        let _ = window.set_size(tauri::PhysicalSize::new(
            phys_inner_w as u32,
            phys_inner_h as u32,
        ));
        if is_panel_shown() {
            move_window_sync(&window, x, y);
        } else {
            #[cfg(target_os = "windows")]
            move_window_sync(&window, OFFSCREEN_COORD, OFFSCREEN_COORD);
        }
    });
}

pub fn show_popup_no_activate(app: &AppHandle, position: PopupPosition) {
    let app_handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        // Never hijack or close the main panel while the user is actively interacting with it.
        if is_panel_shown() {
            return;
        }
        let Some(window) = app_handle.get_webview_window(POPUP_LABEL) else {
            return;
        };
        position_popup(&window, position);
        let _ = window.show();
        #[cfg(target_os = "windows")]
        ensure_popup_topmost_no_activate(&window);
    });
}

#[cfg(target_os = "windows")]
fn ensure_popup_topmost_no_activate(window: &WebviewWindow) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        SetWindowPos, ShowWindow, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
        SWP_SHOWWINDOW, SW_SHOWNOACTIVATE,
    };

    if let Ok(hwnd) = window.hwnd() {
        let win_hwnd = HWND(hwnd.0);
        unsafe {
            let _ = ShowWindow(win_hwnd, SW_SHOWNOACTIVATE);
            let _ = SetWindowPos(
                win_hwnd,
                Some(HWND_TOPMOST),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
            );
        }
    }
}

pub fn hide_popup(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(POPUP_LABEL) {
        let _ = window.hide();
        #[cfg(target_os = "windows")]
        force_hide_hwnd(&window);
    }
}

#[cfg(target_os = "windows")]
fn force_hide_hwnd(window: &WebviewWindow) {
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{IsWindowVisible, ShowWindow, SW_HIDE};

    if let Ok(hwnd) = window.hwnd() {
        let win_hwnd = HWND(hwnd.0);
        unsafe {
            if IsWindowVisible(win_hwnd).as_bool() {
                let _ = ShowWindow(win_hwnd, SW_HIDE);
            }
        }
    }
}

#[cfg(target_os = "windows")]
fn focus_panel_foreground(window: &WebviewWindow) {
    use std::ffi::c_void;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        BringWindowToTop, GetForegroundWindow, GetWindowThreadProcessId, SetForegroundWindow,
    };

    #[link(name = "kernel32")]
    extern "system" {
        fn GetCurrentThreadId() -> u32;
    }

    #[link(name = "user32")]
    extern "system" {
        fn AttachThreadInput(id_attach: u32, id_attach_to: u32, f_attach: i32) -> i32;
        fn SetActiveWindow(hwnd: *mut c_void) -> *mut c_void;
        fn SetFocus(hwnd: *mut c_void) -> *mut c_void;
        fn SwitchToThisWindow(hwnd: *mut c_void, f_alt_tab: i32);
    }

    if let Ok(hwnd) = window.hwnd() {
        let win_hwnd = HWND(hwnd.0);
        unsafe {
            let fg_hwnd = GetForegroundWindow();
            let cur_tid = GetCurrentThreadId();
            let fg_tid = if !fg_hwnd.0.is_null() {
                GetWindowThreadProcessId(fg_hwnd, None)
            } else {
                0
            };

            let attached =
                fg_tid != 0 && fg_tid != cur_tid && AttachThreadInput(cur_tid, fg_tid, 1) != 0;

            let _ = BringWindowToTop(win_hwnd);
            let _ = SetForegroundWindow(win_hwnd);
            let _ = SetActiveWindow(hwnd.0);
            let _ = SetFocus(hwnd.0);

            // If Windows tray MouseUp still holds the foreground lock, SwitchToThisWindow
            // reliably hands input focus from Shell_TrayWnd to our panel HWND.
            if GetForegroundWindow() != win_hwnd {
                SwitchToThisWindow(hwnd.0, 1);
                let _ = SetForegroundWindow(win_hwnd);
                let _ = SetActiveWindow(hwnd.0);
                let _ = SetFocus(hwnd.0);
            }

            if attached {
                let _ = AttachThreadInput(cur_tid, fg_tid, 0);
            }
        }
    }
    let _ = window.set_focus();
}

pub fn focus_panel_only(app: &AppHandle) {
    if !is_panel_shown() {
        return;
    }
    let app_handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        if !is_panel_shown() {
            return;
        }
        if let Some(panel) = app_handle.get_webview_window(PANEL_LABEL) {
            #[cfg(target_os = "windows")]
            focus_panel_foreground(&panel);
            #[cfg(not(target_os = "windows"))]
            let _ = panel.set_focus();
        }
    });
}

pub fn show_panel(app: &AppHandle) {
    hide_popup(app);
    PANEL_SHOWN.store(true, Ordering::SeqCst);
    let anim_seq = PANEL_SLIDE_SEQ.fetch_add(1, Ordering::SeqCst) + 1;
    let app_handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let Some(panel) = app_handle.get_webview_window(PANEL_LABEL) else {
            return;
        };
        let Some((target_x, target_y, scale)) = panel_anchor_pos(&panel) else {
            #[cfg(target_os = "windows")]
            {
                set_window_cloaked(&panel, false);
                let _ = panel.show();
                focus_panel_foreground(&panel);
            }
            #[cfg(not(target_os = "windows"))]
            {
                let _ = panel.show();
                let _ = panel.set_focus();
            }
            return;
        };

        let slide_px = (18.0 * scale).round() as i32;
        let start_y = target_y + slide_px;
        move_window_sync(&panel, target_x, start_y);

        #[cfg(target_os = "windows")]
        {
            if !panel.is_visible().unwrap_or(false) {
                let _ = panel.show();
            }
            // Uncloak the already-rendered WebView2 surface -> 0ms white flash!
            set_window_cloaked(&panel, false);
            focus_panel_foreground(&panel);
        }
        #[cfg(not(target_os = "windows"))]
        {
            let _ = panel.show();
            let _ = panel.set_focus();
        }

        // Smooth native 120Hz whole-window slide-in (Acrylic stays permanently warm: 0 white flash).
        let anim_app = app_handle.clone();
        std::thread::spawn(move || {
            let start = Instant::now();
            let duration = Duration::from_millis(145);
            loop {
                if PANEL_SLIDE_SEQ.load(Ordering::SeqCst) != anim_seq {
                    return;
                }
                let elapsed = start.elapsed();
                let t = (elapsed.as_secs_f64() / duration.as_secs_f64()).min(1.0);
                let eased = 1.0 - (1.0 - t).powi(4);
                let cur_y = start_y + ((target_y - start_y) as f64 * eased).round() as i32;

                let step_app = anim_app.clone();
                let _ = anim_app.run_on_main_thread(move || {
                    if PANEL_SLIDE_SEQ.load(Ordering::SeqCst) != anim_seq {
                        return;
                    }
                    if let Some(win) = step_app.get_webview_window(PANEL_LABEL) {
                        move_window_sync(&win, target_x, cur_y);
                    }
                });

                if t >= 1.0 {
                    break;
                }
                std::thread::sleep(Duration::from_millis(8));
            }
        });
    });
}

pub fn hide_panel(app: &AppHandle) {
    if !PANEL_SHOWN.swap(false, Ordering::SeqCst) {
        return;
    }
    let anim_seq = PANEL_SLIDE_SEQ.fetch_add(1, Ordering::SeqCst) + 1;
    let app_handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        let Some(panel) = app_handle.get_webview_window(PANEL_LABEL) else {
            return;
        };
        let Some((target_x, target_y, scale)) = panel_anchor_pos(&panel) else {
            #[cfg(target_os = "windows")]
            {
                set_window_cloaked(&panel, true);
                move_window_sync(&panel, OFFSCREEN_COORD, OFFSCREEN_COORD);
            }
            #[cfg(not(target_os = "windows"))]
            let _ = panel.hide();
            return;
        };

        let slide_px = (14.0 * scale).round() as i32;
        let end_y = target_y + slide_px;

        // Crisp 95ms whole-window slide-down, then cloak + park offscreen WITHOUT calling
        // `win.hide()` so WebView2 never discards its GPU surface (zero white flash next open).
        let anim_app = app_handle.clone();
        std::thread::spawn(move || {
            let start = Instant::now();
            let duration = Duration::from_millis(95);
            loop {
                if PANEL_SLIDE_SEQ.load(Ordering::SeqCst) != anim_seq {
                    return;
                }
                let elapsed = start.elapsed();
                let t = (elapsed.as_secs_f64() / duration.as_secs_f64()).min(1.0);
                let eased = t.powi(3);
                let cur_y = target_y + ((end_y - target_y) as f64 * eased).round() as i32;

                let step_app = anim_app.clone();
                let is_done = t >= 1.0;
                let _ = anim_app.run_on_main_thread(move || {
                    if PANEL_SLIDE_SEQ.load(Ordering::SeqCst) != anim_seq {
                        return;
                    }
                    if let Some(win) = step_app.get_webview_window(PANEL_LABEL) {
                        if is_done {
                            #[cfg(target_os = "windows")]
                            {
                                set_window_cloaked(&win, true);
                                move_window_sync(&win, OFFSCREEN_COORD, OFFSCREEN_COORD);
                            }
                            #[cfg(not(target_os = "windows"))]
                            let _ = win.hide();
                        } else {
                            move_window_sync(&win, target_x, cur_y);
                        }
                    }
                });

                if is_done {
                    break;
                }
                std::thread::sleep(Duration::from_millis(8));
            }
        });
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn packs_rgba_into_win32_abgr() {
        assert_eq!(abgr_color(0x12, 0x34, 0x56, 0x78), 0x7856_3412);
        assert_eq!(abgr_color(246, 249, 255, 42), 0x2AFF_F9F6);
    }
}

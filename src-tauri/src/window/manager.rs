use tauri::{AppHandle, Manager, PhysicalPosition, WebviewWindow};

use crate::models::PopupPosition;

pub const POPUP_LABEL: &str = "popup";
pub const PANEL_LABEL: &str = "panel";

const PANEL_LOGICAL_WIDTH: f64 = 344.0;
const PANEL_MIN_HEIGHT: f64 = 180.0;
const PANEL_MAX_HEIGHT: f64 = 580.0;

#[cfg(any(target_os = "windows", test))]
fn abgr_color(r: u8, g: u8, b: u8, a: u8) -> u32 {
    (u32::from(a) << 24) | (u32::from(b) << 16) | (u32::from(g) << 8) | u32::from(r)
}

/// Configures frameless glass windows with native Windows 11 DWM rounded corners
/// (`DWMWCP_ROUND`) and live desktop Acrylic blur (`ACCENT_ENABLE_ACRYLICBLURBEHIND`),
/// which remains translucent and blurred even when unfocused (critical for the no-activate popup).
pub fn configure_glass_window(window: &WebviewWindow, is_tool_window: bool) {
    #[cfg(target_os = "windows")]
    {
        let dark = is_system_dark_mode();
        apply_win11_rounded_corners(window);
        apply_immersive_dark_mode(window, dark);
        apply_acrylic_backdrop(window, dark);
        if is_tool_window {
            apply_tool_window_style(window);
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = (window, is_tool_window);
    }
}

/// Updates DWM dark mode and Acrylic tint color on all app windows when OS theme changes.
pub fn sync_windows_theme(app: &AppHandle, dark: bool) {
    #[cfg(target_os = "windows")]
    {
        let app_handle = app.clone();
        let _ = app.run_on_main_thread(move || {
            for label in [POPUP_LABEL, PANEL_LABEL] {
                if let Some(win) = app_handle.get_webview_window(label) {
                    apply_immersive_dark_mode(&win, dark);
                    apply_acrylic_backdrop(&win, dark);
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
fn apply_acrylic_backdrop(window: &WebviewWindow, dark: bool) {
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
        let mut policy = AccentPolicy {
            accent_state: ACCENT_ENABLE_ACRYLICBLURBEHIND,
            accent_flags: 2,
            gradient_color: tint,
            animation_id: 0,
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

pub fn position_panel(window: &WebviewWindow) {
    let Ok(Some(monitor)) = window.primary_monitor() else {
        return;
    };
    let work = monitor.work_area();
    let scale = monitor.scale_factor();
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

    move_window_sync(window, x, y);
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
        move_window_sync(&window, x, y);
    });
}

pub fn show_popup_no_activate(app: &AppHandle, position: PopupPosition) {
    let app_handle = app.clone();
    let _ = app.run_on_main_thread(move || {
        // Never hijack or close the main panel while the user is actively interacting with it.
        if let Some(panel) = app_handle.get_webview_window(PANEL_LABEL) {
            if panel.is_visible().unwrap_or(false) {
                return;
            }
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

pub fn toggle_panel(app: &AppHandle) {
    let Some(window) = app.get_webview_window(PANEL_LABEL) else {
        return;
    };

    if window.is_visible().unwrap_or(false) {
        hide_panel(app);
    } else {
        hide_popup(app);
        position_panel(&window);
        let _ = window.show();
        let _ = window.set_focus();
    }
}

pub fn show_panel(app: &AppHandle) {
    hide_popup(app);
    let Some(window) = app.get_webview_window(PANEL_LABEL) else {
        return;
    };
    position_panel(&window);
    let _ = window.show();
    let _ = window.set_focus();
}

pub fn hide_panel(app: &AppHandle) {
    if let Some(window) = app.get_webview_window(PANEL_LABEL) {
        let _ = window.hide();
        #[cfg(target_os = "windows")]
        force_hide_hwnd(&window);
    }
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

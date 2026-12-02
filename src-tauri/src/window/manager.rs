use tauri::{AppHandle, Manager, PhysicalPosition, WebviewWindow};

use crate::models::PopupPosition;

pub const POPUP_LABEL: &str = "popup";
pub const PANEL_LABEL: &str = "panel";

/// Applies Windows 11 rounded corners and optional native Acrylic vibrancy.
/// Returns `true` when native Acrylic is active; `false` when fallen back to self-contained glass.
pub fn configure_glass_window(
    window: &WebviewWindow,
    enable_acrylic: bool,
    no_activate: bool,
) -> bool {
    #[cfg(target_os = "windows")]
    {
        if no_activate {
            apply_tool_window_style(window);
        }
        if enable_acrylic {
            // Native Acrylic requires matching Win11 8px DWM rounding so the OS backdrop aligns
            // with the frontend container radius.
            apply_win11_corner_preference(window, true);
            match window_vibrancy::apply_acrylic(window, Some((255, 255, 255, 8))) {
                Ok(_) => true,
                Err(_) => {
                    let _ = window_vibrancy::clear_acrylic(window);
                    apply_win11_corner_preference(window, false);
                    false
                }
            }
        } else {
            let _ = window_vibrancy::clear_acrylic(window);
            apply_win11_corner_preference(window, false);
            false
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = (window, enable_acrylic, no_activate);
        false
    }
}

#[cfg(target_os = "windows")]
fn apply_win11_corner_preference(window: &WebviewWindow, rounded: bool) {
    use std::ffi::c_void;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND, DWMWCP_ROUND,
    };

    if let Ok(hwnd) = window.hwnd() {
        let preference = if rounded {
            DWMWCP_ROUND
        } else {
            DWMWCP_DONOTROUND
        };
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
        (368.0 * scale) as u32,
        (248.0 * scale) as u32,
    ));

    let margin = (8.0 * scale).round() as i32;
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

    let _ = window.set_position(PhysicalPosition::new(clamped_x, clamped_y));
}

pub fn position_panel(window: &WebviewWindow) {
    let Ok(Some(monitor)) = window.primary_monitor() else {
        return;
    };
    let work = monitor.work_area();
    let scale = monitor.scale_factor();
    let win_size = window.outer_size().unwrap_or(tauri::PhysicalSize::new(
        (368.0 * scale) as u32,
        (504.0 * scale) as u32,
    ));

    let margin = (4.0 * scale).round() as i32;
    let work_x = work.position.x;
    let work_y = work.position.y;
    let work_w = work.size.width as i32;
    let work_h = work.size.height as i32;
    let w = win_size.width as i32;
    let h = win_size.height as i32;

    let x = (work_x + work_w - w - margin).max(work_x + 8);
    let y = (work_y + work_h - h - margin).max(work_y + 8);

    let _ = window.set_position(PhysicalPosition::new(x, y));
}

pub fn show_popup_no_activate(app: &AppHandle, position: PopupPosition) {
    // Keep popup and panel mutually exclusive so two translucent windows never stack.
    hide_panel(app);
    let Some(window) = app.get_webview_window(POPUP_LABEL) else {
        return;
    };
    position_popup(&window, position);
    // `popup` has `"focus": false` in tauri.conf.json, so tao shows it via SW_SHOWNOACTIVATE
    // while keeping its internal WindowFlags::VISIBLE in sync for subsequent hide() calls.
    let _ = window.show();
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

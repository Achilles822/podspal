use tauri::{AppHandle, Manager, PhysicalPosition, WebviewWindow};

use crate::models::PopupPosition;

pub const POPUP_LABEL: &str = "popup";
pub const PANEL_LABEL: &str = "panel";

/// Configures frameless transparent glass windows with crisp CSS-driven rounded corners
/// (disabling Win11's fixed 8px DWM frame rounding so corners match 1:1).
pub fn configure_glass_window(window: &WebviewWindow, is_tool_window: bool) {
    #[cfg(target_os = "windows")]
    {
        disable_dwm_rounding(window);
        if is_tool_window {
            apply_tool_window_style(window);
        }
    }

    #[cfg(not(target_os = "windows"))]
    {
        let _ = (window, is_tool_window);
    }
}

#[cfg(target_os = "windows")]
fn disable_dwm_rounding(window: &WebviewWindow) {
    use std::ffi::c_void;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND,
    };

    if let Ok(hwnd) = window.hwnd() {
        let preference = DWMWCP_DONOTROUND;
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
        (368.0 * scale) as u32,
        (540.0 * scale) as u32,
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

    move_window_sync(window, x, y);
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
    });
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

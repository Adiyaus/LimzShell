use std::mem::size_of;
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use tauri::{AppHandle, Manager, WebviewWindow};
use windows::core::GUID;
use windows::Win32::Foundation::{BOOL, HANDLE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Dwm::{
    DwmSetWindowAttribute, DWMNCRP_DISABLED, DWMWA_BORDER_COLOR, DWMWA_COLOR_NONE,
    DWMWA_NCRENDERING_POLICY, DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_DONOTROUND,
};
use windows::Win32::System::Power::{
    RegisterPowerSettingNotification, UnregisterPowerSettingNotification, HPOWERNOTIFY,
};
use windows::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos, DEVICE_NOTIFY_WINDOW_HANDLE, GWL_EXSTYLE,
    GWL_STYLE, PBT_APMPOWERSTATUSCHANGE, PBT_POWERSETTINGCHANGE, STYLESTRUCT, SWP_FRAMECHANGED,
    SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, WM_DISPLAYCHANGE, WM_MENUCHAR,
    WM_NCACTIVATE, WM_NCCALCSIZE, WM_NCDESTROY, WM_NCPAINT, WM_POWERBROADCAST, WM_STYLECHANGING,
    WS_BORDER, WS_CAPTION, WS_DLGFRAME, WS_EX_APPWINDOW, WS_EX_TOOLWINDOW, WS_EX_WINDOWEDGE,
    WS_MAXIMIZEBOX, WS_MINIMIZEBOX, WS_OVERLAPPED, WS_POPUP, WS_SYSMENU, WS_THICKFRAME, WS_VISIBLE,
};

use super::{with_overlay_core, OverlayHwndMode};

const GUID_ACDC_POWER_SOURCE: GUID = GUID::from_u128(0x5d3e9a59_e9d5_4b00_a6bd_ff34ff516548);
const GUID_BATTERY_PERCENTAGE_REMAINING: GUID =
    GUID::from_u128(0xa7ad8041_b45a_4cae_87a3_eecbb468a9e1);
const FRAMELESS_SUBCLASS_ID: usize = 0x4C49_4D5A;
const PBT_APMRESUMESUSPEND: u32 = 0x0007;
const PBT_APMRESUMEAUTOMATIC: u32 = 0x0012;
const WM_WTSSESSION_CHANGE: u32 = 0x02B1;
const WM_DPICHANGED_MSG: u32 = 0x02E0;
const WTS_SESSION_UNLOCK: u32 = 0x0008;
const NOTIFY_FOR_THIS_SESSION: u32 = 0;

#[link(name = "wtsapi32")]
extern "system" {
    fn WTSRegisterSessionNotification(hwnd: HWND, dw_flags: u32) -> BOOL;
    fn WTSUnRegisterSessionNotification(hwnd: HWND) -> BOOL;
}

static TOP_PILL_HWND: AtomicIsize = AtomicIsize::new(0);
static SESSION_NOTIFY_REGISTERED: AtomicBool = AtomicBool::new(false);
static POWER_NOTIFY_HANDLES: OnceLock<Mutex<Vec<isize>>> = OnceLock::new();
static DISPLAY_CHANGE_APP: OnceLock<AppHandle> = OnceLock::new();
static DISPLAY_CHANGE_GEN: AtomicU64 = AtomicU64::new(0);

fn schedule_debounced_reposition() {
    let gen = DISPLAY_CHANGE_GEN.fetch_add(1, Ordering::AcqRel) + 1;
    if let Some(app) = DISPLAY_CHANGE_APP.get().cloned() {
        tauri::async_runtime::spawn(async move {
            tokio::time::sleep(Duration::from_millis(120)).await;
            if DISPLAY_CHANGE_GEN.load(Ordering::Acquire) != gen {
                return;
            }
            crate::os::taskbar::refresh_work_area_on_display_change(&app);
            let _ = crate::os::window_pos::position_top_pill(&app);
            let _ = crate::os::window_pos::position_bottom_dock(&app);
            enforce_window_frameless(&app, "top-pill");
            enforce_window_frameless(&app, "bottom-dock");
        });
    }
}

pub fn enforce_frameless_style_bits(style: isize, ensure_visible: bool) -> isize {
    let strip_mask: u32 = WS_CAPTION.0
        | WS_THICKFRAME.0
        | WS_MINIMIZEBOX.0
        | WS_MAXIMIZEBOX.0
        | WS_SYSMENU.0
        | WS_BORDER.0
        | WS_DLGFRAME.0
        | WS_OVERLAPPED.0;
    let mut next = (style as u32) & !strip_mask;
    next |= WS_POPUP.0;
    if ensure_visible {
        next |= WS_VISIBLE.0;
    }
    next as isize
}

pub fn enforce_frameless_ex_style_bits(ex_style: isize) -> isize {
    let strip_mask: u32 = WS_EX_APPWINDOW.0 | WS_EX_WINDOWEDGE.0;
    let next = ((ex_style as u32) & !strip_mask) | WS_EX_TOOLWINDOW.0;
    next as isize
}

fn power_notify_handles() -> &'static Mutex<Vec<isize>> {
    POWER_NOTIFY_HANDLES.get_or_init(|| Mutex::new(Vec::new()))
}

fn unregister_power_notifications() {
    if let Ok(mut guard) = power_notify_handles().lock() {
        for raw in guard.drain(..) {
            if raw != 0 {
                unsafe {
                    let _ = UnregisterPowerSettingNotification(HPOWERNOTIFY(raw));
                }
            }
        }
    }
}

/// Registers `WM_POWERBROADCAST` power setting notifications on `top-pill`'s HWND for instant AC plug/unplug events.
pub fn register_top_pill_power_notifications(app: &AppHandle) {
    let Some(window) = app.get_webview_window("top-pill") else {
        return;
    };
    let Ok(raw_hwnd) = window.hwnd() else {
        return;
    };
    let hwnd_val = raw_hwnd.0 as isize;
    TOP_PILL_HWND.store(hwnd_val, Ordering::Release);
    let _ = DISPLAY_CHANGE_APP.set(app.clone());

    if let Ok(mut guard) = power_notify_handles().lock() {
        if !guard.is_empty() {
            return;
        }
        let handle = HANDLE(raw_hwnd.0);
        unsafe {
            for guid in [GUID_ACDC_POWER_SOURCE, GUID_BATTERY_PERCENTAGE_REMAINING] {
                if let Ok(notify) =
                    RegisterPowerSettingNotification(handle, &guid, DEVICE_NOTIFY_WINDOW_HANDLE)
                {
                    if !notify.is_invalid() {
                        guard.push(notify.0);
                    }
                }
            }
        }
    }
    if !SESSION_NOTIFY_REGISTERED.load(Ordering::Acquire) {
        let ok =
            unsafe { WTSRegisterSessionNotification(HWND(raw_hwnd.0), NOTIFY_FOR_THIS_SESSION) }
                .as_bool();
        if ok {
            SESSION_NOTIFY_REGISTERED.store(true, Ordering::Release);
        } else {
            tracing::warn!(
                target: "limzshell::hooks",
                "WTSRegisterSessionNotification failed; unlock recovery unavailable"
            );
        }
    }
}

/// Intercepts Windows non-client messages, style mutations, and instant `WM_POWERBROADCAST` events.
unsafe extern "system" fn frameless_subclass_proc(
    hwnd: HWND,
    umsg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    uid_subclass: usize,
    _dw_ref_data: usize,
) -> LRESULT {
    match umsg {
        WM_NCCALCSIZE => {
            if wparam.0 != 0 {
                return LRESULT(0);
            }
            LRESULT(0)
        }
        WM_NCPAINT => LRESULT(0),
        WM_NCACTIVATE => LRESULT(1),
        // Suppress Alt+<key> mnemonic system menu / beep in focused frameless bottom-dock switcher.
        WM_MENUCHAR => LRESULT((1 << 16) as isize),
        WM_POWERBROADCAST => {
            let wp = wparam.0 as u32;
            if hwnd.0 as isize == TOP_PILL_HWND.load(Ordering::Acquire) {
                if wp == PBT_APMPOWERSTATUSCHANGE || wp == PBT_POWERSETTINGCHANGE {
                    crate::commands::battery::notify_power_status_changed();
                } else if wp == PBT_APMRESUMEAUTOMATIC || wp == PBT_APMRESUMESUSPEND {
                    crate::os::hooks::request_keyboard_rehook(
                        crate::os::hooks::REHOOK_REASON_RESUME,
                    );
                }
            }
            DefSubclassProc(hwnd, umsg, wparam, lparam)
        }
        WM_WTSSESSION_CHANGE => {
            if hwnd.0 as isize == TOP_PILL_HWND.load(Ordering::Acquire)
                && wparam.0 as u32 == WTS_SESSION_UNLOCK
            {
                crate::os::hooks::request_keyboard_rehook(crate::os::hooks::REHOOK_REASON_UNLOCK);
            }
            DefSubclassProc(hwnd, umsg, wparam, lparam)
        }
        WM_DISPLAYCHANGE => {
            if hwnd.0 as isize == TOP_PILL_HWND.load(Ordering::Acquire) {
                schedule_debounced_reposition();
            }
            DefSubclassProc(hwnd, umsg, wparam, lparam)
        }
        WM_DPICHANGED_MSG => {
            // Let tao/WebView2 adapt to the new DPI first, then re-lock centered/clamped bounds.
            let res = DefSubclassProc(hwnd, umsg, wparam, lparam);
            schedule_debounced_reposition();
            res
        }
        WM_STYLECHANGING => {
            if wparam.0 as i32 == GWL_STYLE.0 && lparam.0 != 0 {
                let style_struct = &mut *(lparam.0 as *mut STYLESTRUCT);
                style_struct.styleNew =
                    enforce_frameless_style_bits(style_struct.styleNew as isize, false) as u32;
            } else if wparam.0 as i32 == GWL_EXSTYLE.0 && lparam.0 != 0 {
                let style_struct = &mut *(lparam.0 as *mut STYLESTRUCT);
                style_struct.styleNew =
                    enforce_frameless_ex_style_bits(style_struct.styleNew as isize) as u32;
            }
            DefSubclassProc(hwnd, umsg, wparam, lparam)
        }
        WM_NCDESTROY => {
            if hwnd.0 as isize == TOP_PILL_HWND.swap(0, Ordering::AcqRel) {
                unregister_power_notifications();
                if SESSION_NOTIFY_REGISTERED.swap(false, Ordering::AcqRel) {
                    let _ = WTSUnRegisterSessionNotification(hwnd);
                }
            }
            let _ = RemoveWindowSubclass(hwnd, Some(frameless_subclass_proc), uid_subclass);
            DefSubclassProc(hwnd, umsg, wparam, lparam)
        }
        _ => DefSubclassProc(hwnd, umsg, wparam, lparam),
    }
}

fn disable_dwm_frame_artifacts(hwnd: HWND) {
    let nc_policy = DWMNCRP_DISABLED.0;
    let corner_pref = DWMWCP_DONOTROUND.0;
    let border_none = DWMWA_COLOR_NONE;
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_NCRENDERING_POLICY,
            &nc_policy as *const i32 as *const _,
            size_of::<i32>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_WINDOW_CORNER_PREFERENCE,
            &corner_pref as *const i32 as *const _,
            size_of::<i32>() as u32,
        );
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_BORDER_COLOR,
            &border_none as *const u32 as *const _,
            size_of::<u32>() as u32,
        );
    }
}

pub(super) fn apply_frameless_win32_style(
    window: &WebviewWindow,
    force_frame_changed: bool,
    ensure_visible: bool,
) {
    let Ok(raw_hwnd) = window.hwnd() else {
        return;
    };
    let hwnd = HWND(raw_hwnd.0);

    unsafe {
        // Layer 1: Force WS_POPUP + strip all frame/caption bits; keep WS_EX_TOOLWINDOW.
        let current_style = GetWindowLongPtrW(hwnd, GWL_STYLE);
        let next_style = enforce_frameless_style_bits(current_style, ensure_visible);
        let style_changed = (next_style as u32) != (current_style as u32);
        if style_changed {
            SetWindowLongPtrW(hwnd, GWL_STYLE, next_style);
        }

        let current_ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let next_ex = enforce_frameless_ex_style_bits(current_ex);
        let ex_changed = (next_ex as u32) != (current_ex as u32);
        if ex_changed {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, next_ex);
        }

        // Layer 2: Disable DWM non-client rendering, window corner rounding, and border color.
        disable_dwm_frame_artifacts(hwnd);

        // Layer 3: Install Win32 subclass to swallow WM_NCCALCSIZE / WM_NCPAINT / WM_NCACTIVATE.
        let _ = SetWindowSubclass(
            hwnd,
            Some(frameless_subclass_proc),
            FRAMELESS_SUBCLASS_ID,
            0,
        );

        if style_changed || ex_changed || force_frame_changed {
            let _ = SetWindowPos(
                hwnd,
                None,
                0,
                0,
                0,
                0,
                SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE,
            );
        }
    }
}

fn is_window_expected_visible(app: &AppHandle, window: &WebviewWindow, label: &str) -> bool {
    if let Some(mode) = with_overlay_core(app, label, |c| c.desired_hwnd_mode()) {
        return mode != OverlayHwndMode::ExclusiveHidden;
    }
    window.is_visible().unwrap_or(false)
}

/// Applies the 3-layer frameless Win32 defense immediately on the caller (main) thread during setup.
pub fn enforce_window_frameless_sync(app: &AppHandle, label: &str) {
    let Some(window) = app.get_webview_window(label) else {
        return;
    };
    let ensure_visible = is_window_expected_visible(app, &window, label);
    apply_frameless_win32_style(&window, true, ensure_visible);
}

/// Explicitly strips native Win32 frame/caption styles, disables DWM NC rendering, and installs subclassing.
pub fn enforce_window_frameless(app: &AppHandle, label: &str) {
    let Some(window) = app.get_webview_window(label) else {
        return;
    };
    let app_handle = app.clone();
    let win_label = label.to_string();
    let _ = app.run_on_main_thread(move || {
        let ensure_visible = is_window_expected_visible(&app_handle, &window, &win_label);
        apply_frameless_win32_style(&window, true, ensure_visible);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn strip_frameless_style_bits_removes_caption_frame_and_box_flags() {
        use windows::Win32::UI::WindowsAndMessaging::{
            WS_BORDER, WS_CLIPCHILDREN, WS_CLIPSIBLINGS, WS_DLGFRAME, WS_OVERLAPPED, WS_POPUP,
            WS_VISIBLE,
        };
        let expected_popup =
            (WS_POPUP.0 | WS_VISIBLE.0 | WS_CLIPSIBLINGS.0 | WS_CLIPCHILDREN.0) as isize;
        let polluted = (WS_OVERLAPPED.0
            | WS_CLIPSIBLINGS.0
            | WS_CLIPCHILDREN.0
            | WS_CAPTION.0
            | WS_THICKFRAME.0
            | WS_SYSMENU.0
            | WS_MINIMIZEBOX.0
            | WS_MAXIMIZEBOX.0
            | WS_BORDER.0
            | WS_DLGFRAME.0) as isize;
        assert_eq!(enforce_frameless_style_bits(polluted, true), expected_popup);
        assert_eq!(
            enforce_frameless_style_bits(expected_popup & !(WS_VISIBLE.0 as isize), false),
            expected_popup & !(WS_VISIBLE.0 as isize)
        );
    }

    #[test]
    fn enforce_frameless_ex_style_bits_sets_toolwindow_and_strips_app_edge_flags() {
        use windows::Win32::UI::WindowsAndMessaging::{
            WS_EX_ACCEPTFILES, WS_EX_APPWINDOW, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
            WS_EX_WINDOWEDGE,
        };
        let polluted =
            (WS_EX_APPWINDOW.0 | WS_EX_WINDOWEDGE.0 | WS_EX_NOACTIVATE.0 | WS_EX_ACCEPTFILES.0)
                as isize;
        let expected = (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0 | WS_EX_ACCEPTFILES.0) as isize;
        assert_eq!(enforce_frameless_ex_style_bits(polluted), expected);
    }
}

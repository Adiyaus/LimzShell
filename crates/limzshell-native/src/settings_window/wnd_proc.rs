use std::time::Instant;

use windows::core::{w, HSTRING, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::Graphics::Gdi::ScreenToClient;
use windows::Win32::UI::Input::KeyboardAndMouse::VK_ESCAPE;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{
    DefWindowProcW, GetWindowLongPtrW, KillTimer, GWLP_USERDATA, HTCAPTION, HTCLIENT,
    SW_SHOWNORMAL, WM_DESTROY, WM_DPICHANGED, WM_KEYDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
    WM_MOUSEWHEEL, WM_NCHITTEST, WM_TIMER,
};

use crate::bridge::{CORE_EVENT_UPDATER, WM_APP_CORE_EVENT};
use crate::window::decode_lparam_coords;

use super::host::SettingsState;
use super::{
    HEADER_H, SETTINGS_W, TIMER_QUIT_CONFIRM_ID, TIMER_RESET_CONFIRM_ID, WM_DISPLAYCHANGE,
};

pub(super) unsafe extern "system" fn settings_wnd_proc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    let ptr = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut SettingsState;
    if ptr.is_null() {
        return DefWindowProcW(hwnd, msg, wparam, lparam);
    }
    let st = &mut *ptr;

    match msg {
        WM_NCHITTEST => {
            if !st.embedded_mode {
                let (sx, sy) = decode_lparam_coords(lparam);
                let mut pt = POINT { x: sx, y: sy };
                if ScreenToClient(hwnd, &mut pt).as_bool() {
                    let lx = pt.x as f32 / st.scale;
                    let ly = pt.y as f32 / st.scale;
                    if ly <= HEADER_H && lx < SETTINGS_W - 44.0 {
                        return LRESULT(HTCAPTION as isize);
                    }
                }
            }
            LRESULT(HTCLIENT as isize)
        }
        WM_KEYDOWN => {
            if wparam.0 as u16 == VK_ESCAPE.0 && st.visible {
                st.hide();
            }
            LRESULT(0)
        }
        WM_MOUSEMOVE => {
            let (cx, cy) = decode_lparam_coords(lparam);
            let lx = cx as f32 / st.scale;
            let ly = cy as f32 / st.scale;
            let hit = st.hit_test_control(lx, ly);
            if hit != st.hovered_idx {
                st.hovered_idx = hit;
                st.dirty = true;
            }
            LRESULT(0)
        }
        WM_LBUTTONUP => {
            let (cx, cy) = decode_lparam_coords(lparam);
            let lx = cx as f32 / st.scale;
            let ly = cy as f32 / st.scale;
            if let Some(idx) = st.hit_test_control(lx, ly) {
                let action = st.layout.controls[idx].action;
                st.apply_action(action, lx);
            }
            LRESULT(0)
        }
        WM_MOUSEWHEEL => {
            let max_s = st.max_scroll();
            if max_s > 0.0 {
                let delta = ((wparam.0 >> 16) as u16) as i16;
                let step = if delta < 0 { 36.0 } else { -36.0 };
                let next = (st.scroll_y + step).clamp(0.0, max_s);
                if (next - st.scroll_y).abs() > 0.5 {
                    st.scroll_y = next;
                    st.dirty = true;
                }
            }
            LRESULT(0)
        }
        WM_TIMER => {
            if wparam.0 == TIMER_QUIT_CONFIRM_ID {
                let _ = KillTimer(hwnd, TIMER_QUIT_CONFIRM_ID);
                if st.quit_confirm.expire_if_elapsed(Instant::now()) {
                    st.rebuild_controls();
                }
            } else if wparam.0 == TIMER_RESET_CONFIRM_ID {
                let _ = KillTimer(hwnd, TIMER_RESET_CONFIRM_ID);
                if st.reset_confirm.expire_if_elapsed(Instant::now()) {
                    st.rebuild_controls();
                }
            }
            LRESULT(0)
        }
        WM_APP_CORE_EVENT => {
            if wparam.0 == CORE_EVENT_UPDATER {
                st.updater_status = st.core.borrow().updater_status_snapshot();
                st.rebuild_controls();
            }
            LRESULT(0)
        }
        WM_DPICHANGED => {
            let new_dpi = ((wparam.0 >> 16) & 0xFFFF) as u32;
            if new_dpi > 0 {
                st.scale = (new_dpi as f32 / 96.0).clamp(0.5, 4.0);
                if st.visible {
                    st.dirty = true;
                }
            }
            LRESULT(0)
        }
        WM_DISPLAYCHANGE => {
            if st.visible {
                st.dirty = true;
            }
            LRESULT(0)
        }
        WM_DESTROY => LRESULT(0),
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

pub(super) fn open_limzshell_logs_folder() {
    let Some(base) = std::env::var_os("LOCALAPPDATA") else {
        return;
    };
    let dir = std::path::PathBuf::from(base).join("LimzShell");
    let _ = std::fs::create_dir_all(&dir);
    let wide = HSTRING::from(dir.as_os_str());
    unsafe {
        let _ = ShellExecuteW(
            HWND::default(),
            w!("open"),
            PCWSTR(wide.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        );
    }
}

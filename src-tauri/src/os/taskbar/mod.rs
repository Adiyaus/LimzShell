mod autohide;
mod restore;
mod settings;
mod workarea;

use std::time::{Duration, Instant};

use tauri::{AppHandle, Manager};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, GetMessageW, ShowWindow, TranslateMessage, CHILDID_SELF, EVENT_OBJECT_SHOW,
    MSG, OBJID_WINDOW, SW_HIDE, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS, WM_HOTKEY,
};

use crate::os::window_pos;

#[cfg(test)]
#[allow(unused_imports)]
pub use autohide::{
    evaluate_auto_hide_transition, is_cursor_in_bottom_reveal_zone, AutoHideDecision,
};
pub use autohide::{
    should_hold_autohide_for_overlay, sync_idle_autohide_from_customization,
    sync_overlay_autohide_override, DOCK_VISIBILITY_CHANGED_EVENT,
};
pub use restore::{
    ensure_watchdog_running, hide_windows_taskbar, install_panic_restore_hook,
    restore_windows_taskbar, shutdown_and_restore, trigger_emergency_restore,
    EMERGENCY_RESTORE_TRIGGERED_EVENT,
};
pub use settings::*;
pub use workarea::{
    compute_target_work_area, compute_target_work_area_with_idle_hide,
    compute_top_split_reserved_logical_px, refresh_work_area_on_display_change, WorkAreaRegistry,
    DOCK_RESERVED_BOTTOM_LOGICAL,
};

use autohide::start_taskbar_and_autohide_watcher;
use restore::{
    is_hide_taskbar_active, is_shell_tray_ready, read_window_class_name, set_win32_thread_id,
};
use settings::{apply_settings_to_os, load_settings_from_disk, resolve_settings_path};
use workarea::capture_original_work_area_once;

const COLD_BOOT_SHELL_POLL_MS: u64 = 250;
const COLD_BOOT_SHELL_TIMEOUT_MS: u64 = 12_000;
const EMERGENCY_HOTKEY_ID: i32 = 1;
const VK_R_CODE: u32 = 0x52;

unsafe extern "system" fn taskbar_win_event_proc(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    id_object: i32,
    id_child: i32,
    _event_thread: u32,
    _event_time: u32,
) {
    if event != EVENT_OBJECT_SHOW
        || id_object != OBJID_WINDOW.0
        || id_child != CHILDID_SELF as i32
        || hwnd.0.is_null()
        || !is_hide_taskbar_active()
    {
        return;
    }
    let class_name = read_window_class_name(hwnd);
    if class_name == "Shell_TrayWnd" || class_name == "Shell_SecondaryTrayWnd" {
        let _ = ShowWindow(hwnd, SW_HIDE);
    }
}

fn start_taskbar_win32_thread(app: &AppHandle) {
    let app_handle = app.clone();
    let _ = std::thread::Builder::new()
        .name(String::from("limzshell-taskbar-win32"))
        .spawn(move || unsafe {
            let tid = GetCurrentThreadId();
            set_win32_thread_id(tid);

            let hotkey_ok = RegisterHotKey(
                HWND::default(),
                EMERGENCY_HOTKEY_ID,
                MOD_CONTROL | MOD_ALT | MOD_SHIFT | MOD_NOREPEAT,
                VK_R_CODE,
            )
            .is_ok();
            if !hotkey_ok {
                tracing::warn!(target: "limzshell::taskbar", "Failed to register Ctrl+Alt+Shift+R hotkey");
            }

            let hook = SetWinEventHook(
                EVENT_OBJECT_SHOW,
                EVENT_OBJECT_SHOW,
                None,
                Some(taskbar_win_event_proc),
                0,
                0,
                WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
            );

            let mut msg = MSG::default();
            loop {
                let ret = GetMessageW(&mut msg, HWND::default(), 0, 0);
                if ret.0 <= 0 {
                    break;
                }
                if msg.message == WM_HOTKEY && msg.wParam.0 == EMERGENCY_HOTKEY_ID as usize {
                    let _ = trigger_emergency_restore(&app_handle);
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            if !hook.is_invalid() {
                let _ = UnhookWinEvent(hook);
            }
            if hotkey_ok {
                let _ = UnregisterHotKey(HWND::default(), EMERGENCY_HOTKEY_ID);
            }
            set_win32_thread_id(0);
        });
}

/// Initializes native taskbar replacement, failsafe watchdog, global hotkey, and watchers.
pub fn init_taskbar_subsystem(app: &AppHandle, launched_via_autostart: bool) {
    let path = resolve_settings_path(app);
    let loaded = load_settings_from_disk(path.as_ref());

    if let Some(state) = app.try_state::<TaskbarSharedState>() {
        state.init_loaded(path, loaded.clone());
    }

    start_taskbar_win32_thread(app);
    start_taskbar_and_autohide_watcher(app);

    if launched_via_autostart && !is_shell_tray_ready() {
        let app_handle = app.clone();
        let initial_settings = loaded;
        tauri::async_runtime::spawn(async move {
            let started = Instant::now();
            while !is_shell_tray_ready() {
                if started.elapsed().as_millis() >= COLD_BOOT_SHELL_TIMEOUT_MS as u128 {
                    crate::commands::system::log_autostart_error(
                        "cold_boot_shell_wait",
                        "Timed out waiting for Shell_TrayWnd readiness after 12s; applying shell layout anyway",
                    );
                    break;
                }
                tokio::time::sleep(Duration::from_millis(COLD_BOOT_SHELL_POLL_MS)).await;
            }
            tokio::time::sleep(Duration::from_millis(350)).await;

            capture_original_work_area_once();
            apply_settings_to_os(&app_handle, &initial_settings);
            let _ = window_pos::position_top_pill(&app_handle);
            let _ = window_pos::position_bottom_dock(&app_handle);
            window_pos::enforce_window_frameless(&app_handle, "top-pill");
            window_pos::enforce_window_frameless(&app_handle, "bottom-dock");
        });
    } else {
        capture_original_work_area_once();
        apply_settings_to_os(app, &loaded);
    }
}

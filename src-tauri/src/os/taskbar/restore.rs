use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Mutex, Once, OnceLock};

use tauri::{AppHandle, Emitter, Manager};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Threading::{
    CREATE_BREAKAWAY_FROM_JOB, CREATE_NO_WINDOW, DETACHED_PROCESS,
};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, GetClassNameW, IsWindowVisible, PostThreadMessageW, ShowWindow, SW_HIDE,
    SW_SHOW, WM_QUIT,
};

use crate::models::{EmergencyRestoreEvent, TaskbarSettings};
use crate::os::{flyout_cloak, hooks, window_pos};

use super::autohide::set_dock_auto_hidden;
use super::settings::{TaskbarSharedState, TASKBAR_SETTINGS_CHANGED_EVENT};
use super::workarea::{
    capture_original_work_area_once, get_current_work_area, read_primary_original_work_area,
    restore_all_registered_work_areas, work_area_state_path,
};

pub const EMERGENCY_RESTORE_TRIGGERED_EVENT: &str = "emergency-restore-triggered";

static HIDE_TASKBAR_ACTIVE: AtomicBool = AtomicBool::new(false);
static WIN32_THREAD_ID: AtomicU32 = AtomicU32::new(0);
static SHUTDOWN_STARTED: AtomicBool = AtomicBool::new(false);
static PANIC_HOOK_ONCE: Once = Once::new();
static WATCHDOG_CHILD: OnceLock<Mutex<Option<Child>>> = OnceLock::new();

pub(super) fn is_hide_taskbar_active() -> bool {
    HIDE_TASKBAR_ACTIVE.load(Ordering::Acquire)
}

pub(super) fn set_win32_thread_id(tid: u32) {
    WIN32_THREAD_ID.store(tid, Ordering::Release);
}

fn watchdog_cell() -> &'static Mutex<Option<Child>> {
    WATCHDOG_CHILD.get_or_init(|| Mutex::new(None))
}

fn collect_taskbar_hwnds() -> Vec<HWND> {
    let mut hwnds = Vec::new();
    for class_name in [w!("Shell_TrayWnd"), w!("Shell_SecondaryTrayWnd")] {
        let mut after = HWND::default();
        for _ in 0..32 {
            let found =
                unsafe { FindWindowExW(HWND::default(), after, class_name, PCWSTR::null()) };
            match found {
                Ok(hwnd) if !hwnd.0.is_null() => {
                    if !hwnds.contains(&hwnd) {
                        hwnds.push(hwnd);
                    }
                    after = hwnd;
                }
                _ => break,
            }
        }
    }
    hwnds
}

pub(super) fn hide_visible_taskbar_windows() {
    for hwnd in collect_taskbar_hwnds() {
        unsafe {
            if IsWindowVisible(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
        }
    }
}

fn show_all_taskbar_windows() {
    for hwnd in collect_taskbar_hwnds() {
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOW);
        }
    }
}

pub(super) fn read_window_class_name(hwnd: HWND) -> String {
    let mut buf = [0u16; 128];
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    if len <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..len as usize])
}

pub(super) fn is_shell_tray_ready() -> bool {
    let tray_found = unsafe {
        FindWindowExW(
            HWND::default(),
            HWND::default(),
            w!("Shell_TrayWnd"),
            PCWSTR::null(),
        )
    }
    .is_ok_and(|h| !h.0.is_null());
    tray_found && get_current_work_area().is_some()
}

/// Resolves `limzshell-watchdog.exe` adjacent to the main binary (`tauri dev` and NSIS install dir).
pub(crate) fn resolve_watchdog_path_from_exe(current_exe: &Path) -> Result<PathBuf, String> {
    let exe_dir = current_exe
        .parent()
        .ok_or_else(|| String::from("current_exe has no parent directory"))?;
    let direct = exe_dir.join("limzshell-watchdog.exe");
    if direct.is_file() {
        return Ok(direct);
    }
    let fallback = exe_dir.join("resources").join("limzshell-watchdog.exe");
    if fallback.is_file() {
        return Ok(fallback);
    }
    Err(format!("watchdog binary not found at {}", direct.display()))
}

/// Ensures the standalone `limzshell-watchdog.exe` is running against the current PID.
pub fn ensure_watchdog_running() -> Result<(), String> {
    let mut guard = watchdog_cell()
        .lock()
        .map_err(|_| String::from("watchdog mutex poisoned"))?;

    if let Some(child) = guard.as_mut() {
        match child.try_wait() {
            Ok(None) => return Ok(()),
            Ok(Some(_)) | Err(_) => {
                *guard = None;
            }
        }
    }

    let current_exe =
        std::env::current_exe().map_err(|e| format!("failed to resolve current_exe: {e}"))?;
    let watchdog_path = resolve_watchdog_path_from_exe(&current_exe)?;

    let pid_arg = std::process::id().to_string();
    let work_arg = read_primary_original_work_area()
        .map(|r| format!("{},{},{},{}", r.left, r.top, r.right, r.bottom));
    let work_area_state_arg = work_area_state_path();
    let flyout_state_arg = flyout_cloak::cloaked_flyout_state_path();

    let spawn_with_flags = |flags: u32| -> std::io::Result<Child> {
        let mut cmd = Command::new(&watchdog_path);
        cmd.arg("--pid").arg(&pid_arg);
        if let Some(ref wa) = work_arg {
            cmd.arg("--work-area").arg(wa);
        }
        if let Some(ref wa_state_path) = work_area_state_arg {
            cmd.arg("--work-area-state").arg(wa_state_path);
        }
        if let Some(ref state_path) = flyout_state_arg {
            cmd.arg("--flyout-state").arg(state_path);
        }
        cmd.creation_flags(flags);
        cmd.spawn()
    };

    let base_flags = CREATE_NO_WINDOW.0 | DETACHED_PROCESS.0;
    let child = spawn_with_flags(base_flags | CREATE_BREAKAWAY_FROM_JOB.0)
        .or_else(|_| spawn_with_flags(base_flags))
        .map_err(|e| format!("failed to spawn limzshell-watchdog.exe: {e}"))?;

    *guard = Some(child);
    Ok(())
}

/// Hides `Shell_TrayWnd` / `Shell_SecondaryTrayWnd` after ensuring watchdog protection is active.
pub fn hide_windows_taskbar() -> Result<(), String> {
    capture_original_work_area_once();
    if let Err(err) = ensure_watchdog_running() {
        tracing::warn!(target: "limzshell::taskbar", "Watchdog warning: {err}");
        crate::commands::system::log_autostart_error("ensure_watchdog_running", &err);
    }
    HIDE_TASKBAR_ACTIVE.store(true, Ordering::Release);
    hide_visible_taskbar_windows();
    Ok(())
}

/// Restores all native Windows taskbar windows and every modified monitor's original work area.
pub fn restore_windows_taskbar() -> Result<(), String> {
    HIDE_TASKBAR_ACTIVE.store(false, Ordering::Release);
    show_all_taskbar_windows();
    restore_all_registered_work_areas();
    Ok(())
}

/// Installs a panic hook that preserves the existing hook and restores the Windows taskbar and cloaked flyouts first.
pub fn install_panic_restore_hook() {
    PANIC_HOOK_ONCE.call_once(|| {
        let prev_hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            flyout_cloak::restore_all_cloaked_windows();
            let _ = restore_windows_taskbar();
            prev_hook(info);
        }));
    });
}

pub fn trigger_emergency_restore(app: &AppHandle) -> TaskbarSettings {
    let updated = if let Some(state) = app.try_state::<TaskbarSharedState>() {
        // Keep disk preference intact; only mark the in-memory session override as restored.
        state.set_emergency_restored(true);
        state.effective_settings()
    } else {
        TaskbarSettings {
            hide_taskbar: false,
            suppress_native_toasts: false,
            ..Default::default()
        }
    };

    flyout_cloak::set_emergency_restored(true);
    flyout_cloak::set_toast_suppression_enabled(false);
    flyout_cloak::set_hardware_osd_suppression_enabled(false);
    flyout_cloak::restore_all_cloaked_windows();
    let _ = restore_windows_taskbar();
    window_pos::set_bottom_dock_taskbar_hidden_flag(app, false);
    set_dock_auto_hidden(app, false, None);
    hooks::close_all_overlays(app);

    if let Some(state) = app.try_state::<TaskbarSharedState>() {
        state.notify_watcher();
    }

    let _ = app.emit(TASKBAR_SETTINGS_CHANGED_EVENT, &updated);
    let _ = app.emit(
        EMERGENCY_RESTORE_TRIGGERED_EVENT,
        &EmergencyRestoreEvent {
            message: String::from("Windows Taskbar Restored"),
        },
    );

    updated
}

/// Gracefully restores the Windows taskbar, cloaked flyouts, Win32 hooks/hotkey, Caffeine state, privacy monitor, and watchdog.
pub fn shutdown_and_restore(_app: Option<&AppHandle>) {
    crate::os::caffeine::shutdown_caffeine();
    crate::os::privacy::shutdown_privacy_monitor();
    flyout_cloak::stop_flyout_cloak_watcher();
    crate::commands::controls::stop_controls_watchers();
    crate::commands::notifications::stop_notification_watcher();
    crate::commands::stash::stop_clipboard_watcher();
    let _ = restore_windows_taskbar();
    let _ = hooks::uninstall_keyboard_hook();

    if !SHUTDOWN_STARTED.swap(true, Ordering::AcqRel) {
        let tid = WIN32_THREAD_ID.swap(0, Ordering::AcqRel);
        if tid != 0 {
            unsafe {
                let _ = PostThreadMessageW(tid, WM_QUIT, WPARAM(0), LPARAM(0));
            }
        }
        if let Ok(mut guard) = watchdog_cell().lock() {
            if let Some(mut child) = guard.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn resolve_watchdog_path_handles_dev_and_installed_layouts() {
        let base = std::env::temp_dir().join(format!("limzshell_wd_test_{}", std::process::id()));
        let dev_dir = base.join("target").join("debug");
        let prod_dir = base.join("install");
        let res_dir = base.join("install_res").join("resources");
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&dev_dir).unwrap();
        fs::create_dir_all(&prod_dir).unwrap();
        fs::create_dir_all(&res_dir).unwrap();

        let dev_watchdog = dev_dir.join("limzshell-watchdog.exe");
        let prod_watchdog = prod_dir.join("limzshell-watchdog.exe");
        let res_watchdog = res_dir.join("limzshell-watchdog.exe");
        fs::write(&dev_watchdog, b"").unwrap();
        fs::write(&prod_watchdog, b"").unwrap();
        fs::write(&res_watchdog, b"").unwrap();

        assert_eq!(
            resolve_watchdog_path_from_exe(&dev_dir.join("limzshell.exe")).unwrap(),
            dev_watchdog
        );
        assert_eq!(
            resolve_watchdog_path_from_exe(&prod_dir.join("limzshell.exe")).unwrap(),
            prod_watchdog
        );
        assert_eq!(
            resolve_watchdog_path_from_exe(&base.join("install_res").join("limzshell.exe"))
                .unwrap(),
            res_watchdog
        );
        assert!(
            resolve_watchdog_path_from_exe(&base.join("missing").join("limzshell.exe")).is_err()
        );

        let _ = fs::remove_dir_all(&base);
    }
}

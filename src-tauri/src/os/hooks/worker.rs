use std::mem::size_of;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, RecvTimeoutError};
use std::time::Duration;

use tauri::{AppHandle, Emitter};
use windows::Win32::Foundation::{BOOL, HWND, LPARAM, WPARAM};
use windows::Win32::System::Threading::{
    GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_HIGHEST,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS, KEYEVENTF_EXTENDEDKEY,
    KEYEVENTF_KEYUP, VIRTUAL_KEY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetForegroundWindow, IsWindowVisible, PostMessageW,
    ShowWindowAsync, SW_HIDE, WM_CLOSE,
};

#[link(name = "user32")]
extern "system" {
    fn LockWorkStation() -> BOOL;
}

use crate::commands::preview::purge_window_preview_cache;
use crate::commands::system::{activate_window_hwnd, collect_running_apps_ordered};
use crate::models::{SwitcherOpenEvent, SwitcherStepEvent};
use crate::os::{taskbar, window_pos};

use super::keyboard::is_any_alt_physically_down;
use super::set_switcher_overlay_state;
use super::state::{
    clear_switcher_backend_state, current_epoch_ms, is_native_task_switching_window,
    reset_switcher_atomics_for_commit, set_switcher_backend_open, step_switcher_backend,
    take_switcher_selected_hwnd, HookAction, ALT_RELEASE_CONFIRM_DELAY_MS,
    ALT_RELEASE_POLL_INTERVAL_MS, HOOK_STARTED, HOOK_STATE, LIMZSHELL_INJECTED_EXTRA_INFO,
    MASK_VK_BENIGN, MASK_VK_WIN_DUMMY, SEARCH_CLOSE_EVENT, SEARCH_OPEN_EVENT,
    SWITCHER_CANCEL_EVENT, SWITCHER_OPEN_EVENT, SWITCHER_STEP_EVENT,
};

#[inline]
fn build_key_input_with_scan(vk: u16, scan_code: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    // Zero entire INPUT (including alignment padding and MOUSEINPUT union tail) before writing ki.
    let mut input: INPUT = unsafe { std::mem::zeroed() };
    input.r#type = INPUT_KEYBOARD;
    input.Anonymous.ki = KEYBDINPUT {
        wVk: VIRTUAL_KEY(vk),
        wScan: scan_code,
        dwFlags: flags,
        time: 0,
        dwExtraInfo: LIMZSHELL_INJECTED_EXTRA_INFO,
    };
    input
}

#[inline]
fn build_key_input(vk: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    build_key_input_with_scan(vk, 0, flags)
}

fn replay_win_combo(win_vk: u16, key_vk: u16, scan_code: u16, extended: bool) {
    let key_flags = if extended {
        KEYEVENTF_EXTENDEDKEY
    } else {
        KEYBD_EVENT_FLAGS(0)
    };
    let inputs = [
        build_key_input(win_vk, KEYEVENTF_EXTENDEDKEY),
        build_key_input_with_scan(key_vk, scan_code, key_flags),
    ];
    #[allow(unused_variables)]
    let sent = unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
    if sent != inputs.len() as u32 {
        let err = unsafe { windows::Win32::Foundation::GetLastError() };
        tracing::warn!(
            target: "limzshell::hooks",
            "SendInput(win combo) incomplete: sent={sent}/{} (win_vk=0x{win_vk:X}, key_vk=0x{key_vk:X}, err={err:?})",
            inputs.len()
        );
    }

    // If physical Win Up already passed through before this worker executed SendInput, release both keys immediately.
    if !(HOOK_STATE.win_held.load(Ordering::SeqCst)
        && HOOK_STATE.win_replayed.load(Ordering::SeqCst))
    {
        let release_inputs = [
            build_key_input_with_scan(key_vk, scan_code, key_flags | KEYEVENTF_KEYUP),
            build_key_input(win_vk, KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP),
        ];
        let _ = unsafe { SendInput(&release_inputs, size_of::<INPUT>() as i32) };
    }
}

fn inject_benign_alt_mask_key() {
    let inputs = [
        build_key_input(MASK_VK_BENIGN, KEYBD_EVENT_FLAGS(0)),
        build_key_input(MASK_VK_BENIGN, KEYEVENTF_KEYUP),
    ];
    #[allow(unused_variables)]
    let sent = unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
    if sent != inputs.len() as u32 {
        let err = unsafe { windows::Win32::Foundation::GetLastError() };
        tracing::warn!(
            target: "limzshell::hooks",
            "SendInput(alt mask) incomplete: sent={sent}/{} (err={err:?})",
            inputs.len()
        );
    }
}

fn inject_dummy_win_mask_key() {
    let inputs = [
        build_key_input(MASK_VK_WIN_DUMMY, KEYBD_EVENT_FLAGS(0)),
        build_key_input(MASK_VK_WIN_DUMMY, KEYEVENTF_KEYUP),
    ];
    let sent = unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
    if sent != inputs.len() as u32 {
        let err = unsafe { windows::Win32::Foundation::GetLastError() };
        tracing::warn!(
            target: "limzshell::hooks",
            "SendInput(win dummy mask) incomplete: sent={sent}/{} (err={err:?})",
            inputs.len()
        );
    }
}

fn commit_and_close_switcher(app: &AppHandle, source: &str) {
    let was_open = reset_switcher_atomics_for_commit(&HOOK_STATE, is_any_alt_physically_down());

    let target_hwnd = take_switcher_selected_hwnd();
    if !was_open && target_hwnd.is_none() {
        return;
    }

    inject_benign_alt_mask_key();
    purge_window_preview_cache(app);
    let _ = app.emit_to("bottom-dock", SWITCHER_CANCEL_EVENT, ());

    tracing::debug!(target: "limzshell::hooks", "AltTabCommit ({source}) -> target_hwnd={target_hwnd:?}");

    if let Some(hwnd) = target_hwnd {
        let _ = activate_window_hwnd(app, hwnd);
    }
    taskbar::sync_overlay_autohide_override(app);
}

#[cfg(debug_assertions)]
fn is_pid_restricted_or_elevated(pid: u32) -> bool {
    if pid == 0 {
        return false;
    }
    unsafe {
        match windows::Win32::System::Threading::OpenProcess(
            windows::Win32::System::Threading::PROCESS_QUERY_INFORMATION,
            false,
            pid,
        ) {
            Ok(handle) => {
                let _ = windows::Win32::Foundation::CloseHandle(handle);
                false
            }
            Err(_) => true,
        }
    }
}

/// Dismisses any leaked native Windows Task Switching overlay without touching Start, Search, or Task View.
fn dismiss_native_task_switching_if_visible() -> Option<&'static str> {
    use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};

    struct Found {
        hwnd: HWND,
        class_name: &'static str,
    }

    unsafe extern "system" fn enum_proc(hwnd: HWND, lparam: LPARAM) -> BOOL {
        if !IsWindowVisible(hwnd).as_bool() {
            return BOOL(1);
        }
        let mut buf = [0u16; 64];
        let len = GetClassNameW(hwnd, &mut buf);
        if len <= 0 {
            return BOOL(1);
        }
        let class_name = String::from_utf16_lossy(&buf[..len as usize]);
        let static_cls = match class_name.as_str() {
            "MultitaskingViewFrame" => "MultitaskingViewFrame",
            "XamlExplorerHostIslandWindow" => "XamlExplorerHostIslandWindow",
            _ => return BOOL(1),
        };
        let title = crate::commands::system::read_window_title(hwnd);
        if !is_native_task_switching_window(static_cls, &title) {
            return BOOL(1);
        }
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            &mut cloaked as *mut u32 as *mut _,
            size_of::<u32>() as u32,
        );
        if cloaked == 0 {
            let out = &mut *(lparam.0 as *mut Option<Found>);
            *out = Some(Found {
                hwnd,
                class_name: static_cls,
            });
            return BOOL(0);
        }
        BOOL(1)
    }

    let mut found: Option<Found> = None;
    unsafe {
        let _ = EnumWindows(Some(enum_proc), LPARAM(&mut found as *mut _ as isize));
    }
    if let Some(hit) = found {
        unsafe {
            let _ = PostMessageW(hit.hwnd, WM_CLOSE, WPARAM(0), LPARAM(0));
            let _ = ShowWindowAsync(hit.hwnd, SW_HIDE);
        }
        tracing::info!(
            target: "limzshell::hooks",
            "Self-healed leaked native Task Switching window (class={})",
            hit.class_name
        );
        return Some(hit.class_name);
    }
    None
}

fn handle_hook_action(app: &AppHandle, action: HookAction) -> bool {
    match action {
        HookAction::OpenSearch => {
            tracing::debug!(target: "limzshell::hooks", "Win solo tap -> open search in bottom-dock");
            inject_dummy_win_mask_key();

            HOOK_STATE.switcher_active.store(false, Ordering::SeqCst);
            HOOK_STATE.switcher_ui_open.store(false, Ordering::SeqCst);
            HOOK_STATE.switcher_sticky.store(false, Ordering::SeqCst);
            HOOK_STATE.switcher_opened_at_ms.store(0, Ordering::SeqCst);
            clear_switcher_backend_state();

            if HOOK_STATE.search_open.load(Ordering::SeqCst) {
                HOOK_STATE
                    .search_opened_at_ms
                    .store(current_epoch_ms(), Ordering::SeqCst);
                taskbar::sync_overlay_autohide_override(app);
                let _ = app.emit_to("bottom-dock", SEARCH_OPEN_EVENT, ());
                if window_pos::focus_bottom_dock(app).is_err() {
                    HOOK_STATE.search_open.store(false, Ordering::SeqCst);
                    HOOK_STATE.search_opened_at_ms.store(0, Ordering::SeqCst);
                    let _ = app.emit_to("bottom-dock", SEARCH_CLOSE_EVENT, ());
                    taskbar::sync_overlay_autohide_override(app);
                }
            }
            true
        }
        HookAction::CloseSearch => {
            tracing::debug!(target: "limzshell::hooks", "Win solo tap -> close search in bottom-dock");
            inject_dummy_win_mask_key();

            if !HOOK_STATE.search_open.load(Ordering::SeqCst) {
                HOOK_STATE.search_opened_at_ms.store(0, Ordering::SeqCst);
                let _ = app.emit_to("bottom-dock", SEARCH_CLOSE_EVENT, ());
                taskbar::sync_overlay_autohide_override(app);
            }
            true
        }
        HookAction::ReplayWinCombo {
            win_vk,
            key_vk,
            scan_code,
            extended,
        } => {
            if HOOK_STATE.search_opened_at_ms.swap(0, Ordering::SeqCst) != 0 {
                let _ = app.emit_to("bottom-dock", SEARCH_CLOSE_EVENT, ());
                taskbar::sync_overlay_autohide_override(app);
            }
            replay_win_combo(win_vk, key_vk, scan_code, extended);
            tracing::debug!(
                target: "limzshell::hooks",
                "Win combo replayed (win_vk=0x{win_vk:X}, key_vk=0x{key_vk:X}, scan=0x{scan_code:X}, ext={extended})"
            );
            true
        }
        HookAction::LockWorkstation => {
            HOOK_STATE.reset_transient_keys();
            if HOOK_STATE.search_opened_at_ms.swap(0, Ordering::SeqCst) != 0 {
                let _ = app.emit_to("bottom-dock", SEARCH_CLOSE_EVENT, ());
                taskbar::sync_overlay_autohide_override(app);
            }
            let ok = unsafe { LockWorkStation().as_bool() };
            tracing::info!(target: "limzshell::hooks", "Win+L -> LockWorkStation() ok={ok}");
            true
        }
        HookAction::AltTabCycle {
            reverse,
            alt_held,
            switcher_open,
        } => {
            tracing::debug!(
                target: "limzshell::hooks",
                "Alt+Tab intercepted (alt_held={alt_held}, switcher_open={switcher_open}, reverse={reverse})"
            );

            let was_open = HOOK_STATE.switcher_ui_open.swap(true, Ordering::SeqCst);
            if !was_open {
                HOOK_STATE
                    .switcher_opened_at_ms
                    .store(current_epoch_ms(), Ordering::SeqCst);
                HOOK_STATE.search_open.store(false, Ordering::SeqCst);
                HOOK_STATE.search_opened_at_ms.store(0, Ordering::SeqCst);

                let fg_hwnd = unsafe { GetForegroundWindow() };
                #[cfg(debug_assertions)]
                {
                    let fg_title = if fg_hwnd.0.is_null() {
                        String::new()
                    } else {
                        crate::commands::system::read_window_title(fg_hwnd)
                    };
                    let mut fg_pid = 0u32;
                    if !fg_hwnd.0.is_null() {
                        unsafe {
                            windows::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId(
                                fg_hwnd,
                                Some(&mut fg_pid),
                            );
                        }
                    }
                    let fg_elevated = is_pid_restricted_or_elevated(fg_pid);
                    tracing::debug!(
                        target: "limzshell::hooks",
                        "Alt+Tab start: fg_title=\"{fg_title}\", fg_pid={fg_pid}, elevated={fg_elevated}"
                    );
                }
                let _ = dismiss_native_task_switching_if_visible();
                let _ = std::thread::Builder::new()
                    .name(String::from("limzshell-alttab-heal"))
                    .spawn(|| {
                        std::thread::sleep(Duration::from_millis(80));
                        if HOOK_STATE.switcher_ui_open.load(Ordering::SeqCst) {
                            let _ = dismiss_native_task_switching_if_visible();
                        }
                    });

                let fg_raw = fg_hwnd.0 as isize;
                let preferred_fg = if fg_raw != 0 { Some(fg_raw) } else { None };
                let windows = collect_running_apps_ordered(Some(app), preferred_fg);
                if windows.is_empty() {
                    HOOK_STATE.switcher_active.store(false, Ordering::SeqCst);
                    HOOK_STATE.switcher_ui_open.store(false, Ordering::SeqCst);
                    HOOK_STATE.switcher_sticky.store(false, Ordering::SeqCst);
                    HOOK_STATE.switcher_opened_at_ms.store(0, Ordering::SeqCst);
                    clear_switcher_backend_state();
                    taskbar::sync_overlay_autohide_override(app);
                    return true;
                }

                let initial_index = if windows.len() > 1 {
                    if reverse {
                        windows.len() - 1
                    } else {
                        1
                    }
                } else {
                    0
                };

                set_switcher_backend_open(&windows, initial_index);
                taskbar::sync_overlay_autohide_override(app);

                let payload = SwitcherOpenEvent {
                    windows,
                    initial_index,
                    reverse,
                };
                let _ = app.emit_to("bottom-dock", SWITCHER_OPEN_EVENT, &payload);
                if window_pos::focus_bottom_dock(app).is_err() {
                    HOOK_STATE.switcher_active.store(false, Ordering::SeqCst);
                    HOOK_STATE.switcher_ui_open.store(false, Ordering::SeqCst);
                    HOOK_STATE.switcher_sticky.store(false, Ordering::SeqCst);
                    HOOK_STATE.switcher_opened_at_ms.store(0, Ordering::SeqCst);
                    clear_switcher_backend_state();
                    let _ = app.emit_to("bottom-dock", SWITCHER_CANCEL_EVENT, ());
                    taskbar::sync_overlay_autohide_override(app);
                }
            } else {
                step_switcher_backend(reverse);
                let _ = app.emit_to(
                    "bottom-dock",
                    SWITCHER_STEP_EVENT,
                    &SwitcherStepEvent { reverse },
                );
            }
            true
        }
        HookAction::AltTabCommit => {
            commit_and_close_switcher(app, "HookKeyUp");
            true
        }
        HookAction::AltTabCancel => {
            set_switcher_overlay_state(false, false);
            purge_window_preview_cache(app);
            let _ = app.emit_to("bottom-dock", SWITCHER_CANCEL_EVENT, ());
            taskbar::sync_overlay_autohide_override(app);
            true
        }
        HookAction::InjectAltMask => {
            inject_benign_alt_mask_key();
            true
        }
        HookAction::HardwareOsdSweep => {
            crate::os::flyout_cloak::record_hardware_osd_trigger();
            true
        }
        #[cfg(debug_assertions)]
        HookAction::BypassTelemetry {
            key,
            fullscreen,
            enabled,
        } => {
            tracing::debug!(target: "limzshell::hooks", "Bypassed {key} (fullscreen={fullscreen}, enabled={enabled})");
            true
        }
        #[cfg(debug_assertions)]
        HookAction::SlowCallbackWarning { elapsed_ms, vk } => {
            tracing::warn!(
                target: "limzshell::hooks",
                "WH_KEYBOARD_LL callback took {elapsed_ms}ms (> 50ms) for vk=0x{vk:X}"
            );
            true
        }
        HookAction::Shutdown => false,
    }
}

pub(super) fn spawn_hook_worker_thread(
    worker_app: AppHandle,
    rx: Receiver<HookAction>,
) -> Result<(), String> {
    std::thread::Builder::new()
        .name(String::from("limzshell-hook-worker"))
        .spawn(move || {
            unsafe {
                let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
            }
            loop {
                let poll_alt_release = HOOK_STATE.switcher_active.load(Ordering::SeqCst)
                    && HOOK_STATE.switcher_ui_open.load(Ordering::SeqCst)
                    && !HOOK_STATE.switcher_sticky.load(Ordering::SeqCst);

                let recv_res = if poll_alt_release {
                    rx.recv_timeout(Duration::from_millis(ALT_RELEASE_POLL_INTERVAL_MS))
                } else {
                    rx.recv().map_err(|_| RecvTimeoutError::Disconnected)
                };

                match recv_res {
                    Ok(action) => {
                        if !handle_hook_action(&worker_app, action) {
                            break;
                        }
                    }
                    Err(RecvTimeoutError::Timeout) => {
                        if HOOK_STATE.switcher_active.load(Ordering::SeqCst)
                            && HOOK_STATE.switcher_ui_open.load(Ordering::SeqCst)
                            && !HOOK_STATE.switcher_sticky.load(Ordering::SeqCst)
                            && !is_any_alt_physically_down()
                        {
                            // Yield briefly so normal HookKeyUp always wins before UIPI failsafe commit runs.
                            match rx
                                .recv_timeout(Duration::from_millis(ALT_RELEASE_CONFIRM_DELAY_MS))
                            {
                                Ok(action) => {
                                    if !handle_hook_action(&worker_app, action) {
                                        break;
                                    }
                                }
                                Err(RecvTimeoutError::Timeout) => {
                                    if HOOK_STATE.switcher_active.load(Ordering::SeqCst)
                                        && HOOK_STATE.switcher_ui_open.load(Ordering::SeqCst)
                                        && !HOOK_STATE.switcher_sticky.load(Ordering::SeqCst)
                                        && !is_any_alt_physically_down()
                                    {
                                        commit_and_close_switcher(&worker_app, "FailsafePoller");
                                    }
                                }
                                Err(RecvTimeoutError::Disconnected) => break,
                            }
                        }
                    }
                    Err(RecvTimeoutError::Disconnected) => break,
                }
            }
        })
        .map(|_| ())
        .map_err(|e| {
            HOOK_STARTED.store(false, Ordering::SeqCst);
            format!("failed to spawn keyboard hook worker: {e}")
        })
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::UI::Input::KeyboardAndMouse::{VK_LEFT, VK_LWIN};

    #[test]
    fn build_key_input_zeroes_padding_and_preserves_scan_and_extended_flags() {
        let input = build_key_input(VK_LWIN.0, KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP);
        assert_eq!(input.r#type, INPUT_KEYBOARD);
        unsafe {
            assert_eq!(input.Anonymous.ki.wVk, VK_LWIN);
            assert_eq!(input.Anonymous.ki.wScan, 0);
            assert_eq!(
                input.Anonymous.ki.dwFlags,
                KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP
            );
            assert_eq!(input.Anonymous.ki.time, 0);
            assert_eq!(
                input.Anonymous.ki.dwExtraInfo,
                LIMZSHELL_INJECTED_EXTRA_INFO
            );

            // Alignment padding [4..8] and union tail past KEYBDINPUT [32..40] must be zeroed.
            let bytes = std::slice::from_raw_parts(
                (&input as *const INPUT).cast::<u8>(),
                size_of::<INPUT>(),
            );
            assert!(bytes[4..8].iter().all(|&b| b == 0));
            assert!(bytes[32..].iter().all(|&b| b == 0));
        }

        let scan_input = build_key_input_with_scan(VK_LEFT.0, 0x4B, KEYEVENTF_EXTENDEDKEY);
        unsafe {
            assert_eq!(scan_input.Anonymous.ki.wVk, VK_LEFT);
            assert_eq!(scan_input.Anonymous.ki.wScan, 0x4B);
            assert_eq!(scan_input.Anonymous.ki.dwFlags, KEYEVENTF_EXTENDEDKEY);
        }
    }
}

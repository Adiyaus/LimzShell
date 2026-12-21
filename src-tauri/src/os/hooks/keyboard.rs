use std::sync::atomic::Ordering;

use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{
    GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_HIGHEST,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, VIRTUAL_KEY, VK_LMENU, VK_LWIN, VK_MENU, VK_RMENU, VK_RWIN, VK_TAB,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetMessageW, PostThreadMessageW, SetWindowsHookExW,
    TranslateMessage, UnhookWindowsHookEx, HHOOK, KBDLLHOOKSTRUCT, LLKHF_ALTDOWN, LLKHF_EXTENDED,
    MSG, WH_KEYBOARD_LL, WM_KEYDOWN, WM_KEYUP, WM_QUIT, WM_SYSKEYDOWN, WM_SYSKEYUP,
};

use super::state::{
    clear_switcher_backend_state, emit_hook_action, process_key_event,
    should_ignore_injected_event, HookAction, HookKeyDecision, FULLSCREEN_ACTIVE, HOOKS_ENABLED,
    HOOK_STARTED, HOOK_STATE, HOOK_THREAD_ID, REHOOK_REASON_RESUME, REHOOK_REASON_UNLOCK,
    WM_APP_REHOOK,
};

#[inline]
fn is_vk_pressed(vk: VIRTUAL_KEY) -> bool {
    unsafe { (GetAsyncKeyState(vk.0 as i32) as u16 & 0x8000) != 0 }
}

#[inline]
pub(super) fn is_any_alt_physically_down() -> bool {
    is_vk_pressed(VK_MENU) || is_vk_pressed(VK_LMENU) || is_vk_pressed(VK_RMENU)
}

unsafe extern "system" fn low_level_keyboard_proc(
    n_code: i32,
    w_param: WPARAM,
    l_param: LPARAM,
) -> LRESULT {
    if n_code < 0 || l_param.0 == 0 {
        return CallNextHookEx(HHOOK::default(), n_code, w_param, l_param);
    }

    let kbd = &*(l_param.0 as *const KBDLLHOOKSTRUCT);
    // Ignore only LimzShell-tagged SendInput events so third-party remappers and on-screen keyboards still work.
    if should_ignore_injected_event(kbd.dwExtraInfo) {
        return CallNextHookEx(HHOOK::default(), n_code, w_param, l_param);
    }

    #[cfg(debug_assertions)]
    let started = std::time::Instant::now();

    let msg = w_param.0 as u32;
    let is_down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
    let is_up = msg == WM_KEYUP || msg == WM_SYSKEYUP;

    let hooks_enabled = HOOKS_ENABLED.load(Ordering::SeqCst);
    let is_fullscreen = FULLSCREEN_ACTIVE.load(Ordering::SeqCst);
    if !is_fullscreen && is_down && matches!(kbd.vkCode, 0xAD..=0xAF) {
        crate::os::flyout_cloak::record_hardware_osd_trigger_lock_free();
        emit_hook_action(HookAction::HardwareOsdSweep);
    }
    if !hooks_enabled || is_fullscreen {
        #[cfg(debug_assertions)]
        if is_down {
            let vk = kbd.vkCode;
            if vk == VK_LWIN.0 as u32 || vk == VK_RWIN.0 as u32 {
                emit_hook_action(HookAction::BypassTelemetry {
                    key: "Win",
                    fullscreen: is_fullscreen,
                    enabled: hooks_enabled,
                });
            } else if vk == VK_TAB.0 as u32
                && ((kbd.flags.0 & LLKHF_ALTDOWN.0) != 0
                    || HOOK_STATE.alt_down.load(Ordering::SeqCst))
            {
                emit_hook_action(HookAction::BypassTelemetry {
                    key: "Alt+Tab",
                    fullscreen: is_fullscreen,
                    enabled: hooks_enabled,
                });
            }
        }
        HOOK_STATE.reset_transient_keys();
        return CallNextHookEx(HHOOK::default(), n_code, w_param, l_param);
    }

    if !is_down && !is_up {
        return CallNextHookEx(HHOOK::default(), n_code, w_param, l_param);
    }

    let llkhf_altdown = (kbd.flags.0 & LLKHF_ALTDOWN.0) != 0;
    let extended = (kbd.flags.0 & LLKHF_EXTENDED.0) != 0;
    let scan_code = kbd.scanCode as u16;

    let (decision, action) = process_key_event(
        &HOOK_STATE,
        false,
        is_down,
        is_up,
        kbd.vkCode,
        scan_code,
        extended,
        llkhf_altdown,
    );

    if let Some(act) = action {
        emit_hook_action(act);
    }

    #[cfg(debug_assertions)]
    {
        let elapsed_ms = started.elapsed().as_millis() as u64;
        if elapsed_ms > 50 {
            emit_hook_action(HookAction::SlowCallbackWarning {
                elapsed_ms,
                vk: kbd.vkCode,
            });
        }
    }

    match decision {
        HookKeyDecision::PassThrough => CallNextHookEx(HHOOK::default(), n_code, w_param, l_param),
        HookKeyDecision::Swallow => LRESULT(1),
    }
}

pub(super) fn spawn_keyboard_hook_thread() -> Result<(), String> {
    std::thread::Builder::new()
        .name(String::from("limzshell-kbd-hook"))
        .spawn(move || unsafe {
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
            let tid = GetCurrentThreadId();
            HOOK_THREAD_ID.store(tid, Ordering::SeqCst);

            let h_mod = GetModuleHandleW(None)
                .map(|m| HINSTANCE(m.0))
                .unwrap_or_default();
            let mut hook = match SetWindowsHookExW(
                WH_KEYBOARD_LL,
                Some(low_level_keyboard_proc),
                h_mod,
                0,
            ) {
                Ok(h) if !h.is_invalid() => {
                    tracing::info!(target: "limzshell::hooks", "WH_KEYBOARD_LL hook installed");
                    h
                }
                Ok(_) => {
                    tracing::error!(target: "limzshell::hooks", "Failed to install WH_KEYBOARD_LL: null HHOOK");
                    HOOK_THREAD_ID.store(0, Ordering::SeqCst);
                    HOOK_STARTED.store(false, Ordering::SeqCst);
                    return;
                }
                Err(err) => {
                    tracing::error!(target: "limzshell::hooks", "Failed to install WH_KEYBOARD_LL: {err}");
                    HOOK_THREAD_ID.store(0, Ordering::SeqCst);
                    HOOK_STARTED.store(false, Ordering::SeqCst);
                    return;
                }
            };

            let mut msg = MSG::default();
            loop {
                let ret = GetMessageW(&mut msg, HWND::default(), 0, 0);
                if ret.0 <= 0 {
                    break;
                }
                if msg.message == WM_APP_REHOOK {
                    HOOK_STATE.reset_all();
                    clear_switcher_backend_state();
                    if !hook.is_invalid() {
                        let _ = UnhookWindowsHookEx(hook);
                    }
                    let reason = match msg.wParam.0 {
                        REHOOK_REASON_RESUME => "power_resume",
                        REHOOK_REASON_UNLOCK => "session_unlock",
                        _ => "manual",
                    };
                    match SetWindowsHookExW(
                        WH_KEYBOARD_LL,
                        Some(low_level_keyboard_proc),
                        h_mod,
                        0,
                    ) {
                        Ok(next) if !next.is_invalid() => {
                            hook = next;
                            tracing::info!(
                                target: "limzshell::hooks",
                                "WH_KEYBOARD_LL rehooked (reason={reason}, ok=true)"
                            );
                        }
                        Ok(_) => {
                            hook = HHOOK::default();
                            tracing::error!(
                                target: "limzshell::hooks",
                                "WH_KEYBOARD_LL rehook failed (reason={reason}, null HHOOK)"
                            );
                        }
                        Err(err) => {
                            hook = HHOOK::default();
                            tracing::error!(
                                target: "limzshell::hooks",
                                "WH_KEYBOARD_LL rehook failed (reason={reason}): {err}"
                            );
                        }
                    }
                    continue;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            if !hook.is_invalid() {
                let _ = UnhookWindowsHookEx(hook);
            }
            HOOK_THREAD_ID.store(0, Ordering::SeqCst);
            HOOK_STARTED.store(false, Ordering::SeqCst);
        })
        .map(|_| ())
        .map_err(|e| {
            HOOK_STARTED.store(false, Ordering::SeqCst);
            format!("failed to spawn WH_KEYBOARD_LL thread: {e}")
        })
}

/// Requests a clean modifier reset and `WH_KEYBOARD_LL` reinstall on the hook thread (resume/unlock recovery).
pub fn request_keyboard_rehook(reason: usize) {
    let tid = HOOK_THREAD_ID.load(Ordering::Acquire);
    if tid != 0 {
        unsafe {
            let _ = PostThreadMessageW(tid, WM_APP_REHOOK, WPARAM(reason), LPARAM(0));
        }
    }
}

/// Removes the `WH_KEYBOARD_LL` hook cleanly by posting `WM_QUIT` to the dedicated hook thread.
pub fn uninstall_keyboard_hook() -> Result<(), String> {
    emit_hook_action(HookAction::Shutdown);
    let tid = HOOK_THREAD_ID.swap(0, Ordering::AcqRel);
    if tid != 0 {
        unsafe {
            let _ = PostThreadMessageW(tid, WM_QUIT, WPARAM(0), LPARAM(0));
        }
    }
    Ok(())
}

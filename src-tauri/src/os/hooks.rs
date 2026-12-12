use std::mem::size_of;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU8, Ordering};
use std::sync::mpsc::{self, SyncSender};
use std::sync::{Mutex, OnceLock};

use tauri::{AppHandle, Emitter, Manager};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Threading::GetCurrentThreadId;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT,
    KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_CONTROL, VK_ESCAPE, VK_LMENU,
    VK_LWIN, VK_MENU, VK_RMENU, VK_RWIN, VK_SHIFT, VK_TAB,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetForegroundWindow, GetMessageW, PostThreadMessageW,
    SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx, HHOOK, KBDLLHOOKSTRUCT,
    LLKHF_ALTDOWN, LLKHF_EXTENDED, LLKHF_INJECTED, MSG, WH_KEYBOARD_LL, WM_KEYDOWN, WM_KEYUP,
    WM_QUIT, WM_SYSKEYDOWN, WM_SYSKEYUP,
};

use crate::commands::system::collect_running_apps_ordered;
use crate::models::{SwitcherOpenEvent, SwitcherStepEvent};
use crate::os::window_pos;

pub const SEARCH_OPEN_EVENT: &str = "search-open";
pub const SWITCHER_OPEN_EVENT: &str = "switcher-open";
pub const SWITCHER_STEP_EVENT: &str = "switcher-step";
pub const SWITCHER_COMMIT_EVENT: &str = "switcher-commit";
pub const SWITCHER_CANCEL_EVENT: &str = "switcher-cancel";

const DUMMY_VK_NONAME: u16 = 0xFF;
const HOOK_CHANNEL_CAPACITY: usize = 64;

static HOOK_STARTED: AtomicBool = AtomicBool::new(false);
static HOOK_THREAD_ID: AtomicU32 = AtomicU32::new(0);
static HOOKS_ENABLED: AtomicBool = AtomicBool::new(true);
static FULLSCREEN_ACTIVE: AtomicBool = AtomicBool::new(false);
static SEARCH_OVERLAY_OPEN: AtomicBool = AtomicBool::new(false);
static SWITCHER_OVERLAY_OPEN: AtomicBool = AtomicBool::new(false);
static SWITCHER_STICKY_MODE: AtomicBool = AtomicBool::new(false);
static WIN_KEY_STATE: AtomicU8 = AtomicU8::new(0);
static SWALLOW_NEXT_TAB_UP: AtomicBool = AtomicBool::new(false);

static HOOK_ACTION_TX: OnceLock<Mutex<Option<SyncSender<HookAction>>>> = OnceLock::new();

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WinKeyState {
    Idle = 0,
    LeftDownSolo = 1,
    RightDownSolo = 2,
    ComboActive = 3,
}

impl WinKeyState {
    fn from_u8(val: u8) -> Self {
        match val {
            1 => Self::LeftDownSolo,
            2 => Self::RightDownSolo,
            3 => Self::ComboActive,
            _ => Self::Idle,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HookAction {
    ToggleSearchOverlay,
    SwitcherOpen { reverse: bool },
    SwitcherStep { reverse: bool },
    SwitcherCommit,
    SwitcherCancel,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HookKeyDecision {
    PassThrough,
    Swallow,
    InjectDummyWinReleaseAndToggleSearch { win_vk: u16, extended: bool },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HookStateSnapshot {
    pub win_state: WinKeyState,
    pub search_open: bool,
    pub switcher_open: bool,
    pub switcher_sticky: bool,
    pub swallow_next_tab_up: bool,
}

impl Default for HookStateSnapshot {
    fn default() -> Self {
        Self {
            win_state: WinKeyState::Idle,
            search_open: false,
            switcher_open: false,
            switcher_sticky: false,
            swallow_next_tab_up: false,
        }
    }
}

/// Pure lock-free state transition function for `WH_KEYBOARD_LL` evaluation (<1ms, zero allocations).
#[allow(clippy::too_many_arguments)]
pub fn evaluate_ll_key_event(
    bypass: bool,
    is_injected: bool,
    is_down: bool,
    is_up: bool,
    vk: u32,
    alt_down: bool,
    ctrl_down: bool,
    shift_down: bool,
    extended: bool,
    state: &mut HookStateSnapshot,
) -> (HookKeyDecision, Option<HookAction>) {
    if is_injected {
        return (HookKeyDecision::PassThrough, None);
    }

    if bypass {
        state.win_state = WinKeyState::Idle;
        state.swallow_next_tab_up = false;
        return (HookKeyDecision::PassThrough, None);
    }

    let is_lwin = vk == VK_LWIN.0 as u32;
    let is_rwin = vk == VK_RWIN.0 as u32;
    let is_win = is_lwin || is_rwin;
    let is_alt = vk == VK_LMENU.0 as u32 || vk == VK_RMENU.0 as u32;

    if is_win {
        if is_down {
            if state.win_state == WinKeyState::Idle {
                if ctrl_down || alt_down || shift_down {
                    state.win_state = WinKeyState::ComboActive;
                } else {
                    state.win_state = if is_lwin {
                        WinKeyState::LeftDownSolo
                    } else {
                        WinKeyState::RightDownSolo
                    };
                }
            }
            return (HookKeyDecision::PassThrough, None);
        }

        if is_up {
            let prev = state.win_state;
            state.win_state = WinKeyState::Idle;
            let expected_solo = (is_lwin && prev == WinKeyState::LeftDownSolo)
                || (is_rwin && prev == WinKeyState::RightDownSolo);

            if expected_solo {
                if state.switcher_open {
                    state.switcher_open = false;
                    state.switcher_sticky = false;
                }
                return (
                    HookKeyDecision::InjectDummyWinReleaseAndToggleSearch {
                        win_vk: vk as u16,
                        extended,
                    },
                    Some(HookAction::ToggleSearchOverlay),
                );
            }
            return (HookKeyDecision::PassThrough, None);
        }
    }

    // Any non-Win key press while Win is held marks this press as a Windows combo (Win+E, Win+D, etc.).
    if is_down
        && matches!(
            state.win_state,
            WinKeyState::LeftDownSolo | WinKeyState::RightDownSolo
        )
    {
        state.win_state = WinKeyState::ComboActive;
        return (HookKeyDecision::PassThrough, None);
    }

    // Smart Alt+Tab / Alt+Shift+Tab interception (passes Ctrl+Alt+Tab and Win+Tab through to OS).
    if vk == VK_TAB.0 as u32 {
        if is_down && alt_down && !ctrl_down && state.win_state == WinKeyState::Idle {
            state.swallow_next_tab_up = true;
            if !state.switcher_open {
                state.switcher_open = true;
                state.switcher_sticky = false;
                state.search_open = false;
                return (
                    HookKeyDecision::Swallow,
                    Some(HookAction::SwitcherOpen {
                        reverse: shift_down,
                    }),
                );
            }
            return (
                HookKeyDecision::Swallow,
                Some(HookAction::SwitcherStep {
                    reverse: shift_down,
                }),
            );
        }
        if is_up && state.swallow_next_tab_up {
            state.swallow_next_tab_up = false;
            return (HookKeyDecision::Swallow, None);
        }
    }

    // Commit active non-sticky Alt+Tab selection when Alt is released (never swallow Alt key-up).
    if is_alt && is_up && state.switcher_open && !state.switcher_sticky {
        state.switcher_open = false;
        state.swallow_next_tab_up = false;
        return (
            HookKeyDecision::PassThrough,
            Some(HookAction::SwitcherCommit),
        );
    }

    // Swallow Esc while switcher is open so Alt+Esc never activates Windows' background window cycle.
    if vk == VK_ESCAPE.0 as u32 && is_down && state.switcher_open {
        state.switcher_open = false;
        state.switcher_sticky = false;
        state.swallow_next_tab_up = false;
        return (
            HookKeyDecision::Swallow,
            Some(HookAction::SwitcherCancel),
        );
    }

    (HookKeyDecision::PassThrough, None)
}

fn action_tx_cell() -> &'static Mutex<Option<SyncSender<HookAction>>> {
    HOOK_ACTION_TX.get_or_init(|| Mutex::new(None))
}

fn try_emit_hook_action(action: HookAction) {
    if let Ok(guard) = action_tx_cell().try_lock() {
        if let Some(tx) = guard.as_ref() {
            let _ = tx.try_send(action);
        }
    }
}

fn inject_dummy_chord_and_win_release(win_vk: u16, extended: bool) {
    let ext_flag = if extended {
        KEYEVENTF_EXTENDEDKEY
    } else {
        Default::default()
    };
    let inputs = [
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(DUMMY_VK_NONAME),
                    ..Default::default()
                },
            },
        },
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(DUMMY_VK_NONAME),
                    dwFlags: KEYEVENTF_KEYUP,
                    ..Default::default()
                },
            },
        },
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(win_vk),
                    dwFlags: KEYEVENTF_KEYUP | ext_flag,
                    ..Default::default()
                },
            },
        },
    ];
    unsafe {
        let _ = SendInput(&inputs, size_of::<INPUT>() as i32);
    }
}

#[inline]
fn is_vk_pressed(vk: VIRTUAL_KEY) -> bool {
    unsafe { (GetAsyncKeyState(vk.0 as i32) as u16 & 0x8000) != 0 }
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
    let msg = w_param.0 as u32;
    let is_down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
    let is_up = msg == WM_KEYUP || msg == WM_SYSKEYUP;
    let is_injected = (kbd.flags.0 & LLKHF_INJECTED.0) != 0;
    let bypass = FULLSCREEN_ACTIVE.load(Ordering::Acquire) || !HOOKS_ENABLED.load(Ordering::Acquire);

    let alt_down = (kbd.flags.0 & LLKHF_ALTDOWN.0) != 0 || is_vk_pressed(VK_MENU);
    let ctrl_down = is_vk_pressed(VK_CONTROL);
    let shift_down = is_vk_pressed(VK_SHIFT);
    let extended = (kbd.flags.0 & LLKHF_EXTENDED.0) != 0;

    let mut state = HookStateSnapshot {
        win_state: WinKeyState::from_u8(WIN_KEY_STATE.load(Ordering::Acquire)),
        search_open: SEARCH_OVERLAY_OPEN.load(Ordering::Acquire),
        switcher_open: SWITCHER_OVERLAY_OPEN.load(Ordering::Acquire),
        switcher_sticky: SWITCHER_STICKY_MODE.load(Ordering::Acquire),
        swallow_next_tab_up: SWALLOW_NEXT_TAB_UP.load(Ordering::Acquire),
    };

    let (decision, action) = evaluate_ll_key_event(
        bypass,
        is_injected,
        is_down,
        is_up,
        kbd.vkCode,
        alt_down,
        ctrl_down,
        shift_down,
        extended,
        &mut state,
    );

    WIN_KEY_STATE.store(state.win_state as u8, Ordering::Release);
    SEARCH_OVERLAY_OPEN.store(state.search_open, Ordering::Release);
    SWITCHER_OVERLAY_OPEN.store(state.switcher_open, Ordering::Release);
    SWITCHER_STICKY_MODE.store(state.switcher_sticky, Ordering::Release);
    SWALLOW_NEXT_TAB_UP.store(state.swallow_next_tab_up, Ordering::Release);

    if let Some(act) = action {
        try_emit_hook_action(act);
    }

    match decision {
        HookKeyDecision::PassThrough => CallNextHookEx(HHOOK::default(), n_code, w_param, l_param),
        HookKeyDecision::Swallow => LRESULT(1),
        HookKeyDecision::InjectDummyWinReleaseAndToggleSearch { win_vk, extended } => {
            inject_dummy_chord_and_win_release(win_vk, extended);
            LRESULT(1)
        }
    }
}

fn handle_hook_action(app: &AppHandle, action: HookAction) {
    match action {
        HookAction::ToggleSearchOverlay => {
            SWITCHER_OVERLAY_OPEN.store(false, Ordering::Release);
            SWITCHER_STICKY_MODE.store(false, Ordering::Release);
            let _ = window_pos::hide_overlay_window(app, "switcher-overlay");

            let is_visible = app
                .get_webview_window("search-overlay")
                .and_then(|w| w.is_visible().ok())
                .unwrap_or(false);

            if is_visible {
                SEARCH_OVERLAY_OPEN.store(false, Ordering::Release);
                let _ = window_pos::hide_overlay_window(app, "search-overlay");
            } else {
                SEARCH_OVERLAY_OPEN.store(true, Ordering::Release);
                let _ = app.emit_to("search-overlay", SEARCH_OPEN_EVENT, ());
                let _ = window_pos::show_and_focus_overlay(app, "search-overlay");
            }
        }
        HookAction::SwitcherOpen { reverse } => {
            SEARCH_OVERLAY_OPEN.store(false, Ordering::Release);
            let _ = window_pos::hide_overlay_window(app, "search-overlay");

            let fg_raw = unsafe { GetForegroundWindow().0 as isize };
            let preferred_fg = if fg_raw != 0 { Some(fg_raw) } else { None };
            let windows = collect_running_apps_ordered(Some(app), preferred_fg);
            if windows.is_empty() {
                SWITCHER_OVERLAY_OPEN.store(false, Ordering::Release);
                SWITCHER_STICKY_MODE.store(false, Ordering::Release);
                return;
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

            let payload = SwitcherOpenEvent {
                windows,
                initial_index,
                reverse,
            };
            let _ = app.emit_to("switcher-overlay", SWITCHER_OPEN_EVENT, &payload);
            let _ = window_pos::show_and_focus_overlay(app, "switcher-overlay");
        }
        HookAction::SwitcherStep { reverse } => {
            let _ = app.emit_to(
                "switcher-overlay",
                SWITCHER_STEP_EVENT,
                &SwitcherStepEvent { reverse },
            );
        }
        HookAction::SwitcherCommit => {
            SWITCHER_STICKY_MODE.store(false, Ordering::Release);
            let _ = app.emit_to("switcher-overlay", SWITCHER_COMMIT_EVENT, ());
        }
        HookAction::SwitcherCancel => {
            SWITCHER_OVERLAY_OPEN.store(false, Ordering::Release);
            SWITCHER_STICKY_MODE.store(false, Ordering::Release);
            let _ = app.emit_to("switcher-overlay", SWITCHER_CANCEL_EVENT, ());
            let _ = window_pos::hide_overlay_window(app, "switcher-overlay");
        }
    }
}

/// Closes both Search and Switcher overlays and resets hook overlay state flags.
pub fn close_all_overlays(app: &AppHandle) {
    SEARCH_OVERLAY_OPEN.store(false, Ordering::Release);
    SWITCHER_OVERLAY_OPEN.store(false, Ordering::Release);
    SWITCHER_STICKY_MODE.store(false, Ordering::Release);
    SWALLOW_NEXT_TAB_UP.store(false, Ordering::Release);
    WIN_KEY_STATE.store(WinKeyState::Idle as u8, Ordering::Release);

    let _ = app.emit_to("switcher-overlay", SWITCHER_CANCEL_EVENT, ());
    let _ = window_pos::hide_overlay_window(app, "search-overlay");
    let _ = window_pos::hide_overlay_window(app, "switcher-overlay");
}

pub fn set_search_overlay_open(open: bool) {
    SEARCH_OVERLAY_OPEN.store(open, Ordering::Release);
}

pub fn set_switcher_overlay_state(open: bool, sticky: bool) {
    SWITCHER_OVERLAY_OPEN.store(open, Ordering::Release);
    SWITCHER_STICKY_MODE.store(sticky, Ordering::Release);
    if !open {
        SWALLOW_NEXT_TAB_UP.store(false, Ordering::Release);
    }
}

pub fn set_switcher_sticky_flag(sticky: bool) {
    SWITCHER_STICKY_MODE.store(sticky, Ordering::Release);
}

/// Updates whether custom `Win` / `Alt+Tab` interception is active.
pub fn set_hooks_enabled(app: Option<&AppHandle>, enabled: bool) {
    HOOKS_ENABLED.store(enabled, Ordering::Release);
    if !enabled {
        if let Some(app_handle) = app {
            close_all_overlays(app_handle);
        } else {
            WIN_KEY_STATE.store(WinKeyState::Idle as u8, Ordering::Release);
            SEARCH_OVERLAY_OPEN.store(false, Ordering::Release);
            SWITCHER_OVERLAY_OPEN.store(false, Ordering::Release);
            SWITCHER_STICKY_MODE.store(false, Ordering::Release);
        }
    }
}

/// Updates fullscreen bypass state so fullscreen apps/games never suffer hook overhead.
pub fn set_fullscreen_bypass(app: Option<&AppHandle>, active: bool) {
    FULLSCREEN_ACTIVE.store(active, Ordering::Release);
    if active {
        if let Some(app_handle) = app {
            close_all_overlays(app_handle);
        } else {
            WIN_KEY_STATE.store(WinKeyState::Idle as u8, Ordering::Release);
            SEARCH_OVERLAY_OPEN.store(false, Ordering::Release);
            SWITCHER_OVERLAY_OPEN.store(false, Ordering::Release);
            SWITCHER_STICKY_MODE.store(false, Ordering::Release);
        }
    }
}

/// Installs the `WH_KEYBOARD_LL` hook on a dedicated Win32 message-loop thread + sequential worker.
pub fn install_keyboard_hook(app: &AppHandle) -> Result<(), String> {
    if HOOK_STARTED.swap(true, Ordering::AcqRel) {
        return Ok(());
    }

    let (tx, rx) = mpsc::sync_channel::<HookAction>(HOOK_CHANNEL_CAPACITY);
    if let Ok(mut guard) = action_tx_cell().lock() {
        *guard = Some(tx);
    }

    let worker_app = app.clone();
    std::thread::Builder::new()
        .name(String::from("limzshell-hook-worker"))
        .spawn(move || {
            while let Ok(action) = rx.recv() {
                handle_hook_action(&worker_app, action);
            }
        })
        .map_err(|e| {
            HOOK_STARTED.store(false, Ordering::Release);
            format!("failed to spawn keyboard hook worker: {e}")
        })?;

    std::thread::Builder::new()
        .name(String::from("limzshell-kbd-hook"))
        .spawn(move || unsafe {
            let tid = GetCurrentThreadId();
            HOOK_THREAD_ID.store(tid, Ordering::Release);

            let hook = match SetWindowsHookExW(
                WH_KEYBOARD_LL,
                Some(low_level_keyboard_proc),
                HINSTANCE::default(),
                0,
            ) {
                Ok(h) => h,
                Err(err) => {
                    eprintln!("[LimzShell] Warning: failed to install WH_KEYBOARD_LL: {err}");
                    HOOK_THREAD_ID.store(0, Ordering::Release);
                    HOOK_STARTED.store(false, Ordering::Release);
                    return;
                }
            };

            let mut msg = MSG::default();
            loop {
                let ret = GetMessageW(&mut msg, HWND::default(), 0, 0);
                if ret.0 <= 0 {
                    break;
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            if !hook.is_invalid() {
                let _ = UnhookWindowsHookEx(hook);
            }
            HOOK_THREAD_ID.store(0, Ordering::Release);
            HOOK_STARTED.store(false, Ordering::Release);
        })
        .map_err(|e| {
            HOOK_STARTED.store(false, Ordering::Release);
            format!("failed to spawn WH_KEYBOARD_LL thread: {e}")
        })?;

    Ok(())
}

/// Removes the `WH_KEYBOARD_LL` hook cleanly by posting `WM_QUIT` to the dedicated hook thread.
pub fn uninstall_keyboard_hook() -> Result<(), String> {
    if let Ok(mut guard) = action_tx_cell().lock() {
        *guard = None;
    }
    let tid = HOOK_THREAD_ID.swap(0, Ordering::AcqRel);
    if tid != 0 {
        unsafe {
            let _ = PostThreadMessageW(tid, WM_QUIT, WPARAM(0), LPARAM(0));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const VK_LWIN_U32: u32 = VK_LWIN.0 as u32;
    const VK_RWIN_U32: u32 = VK_RWIN.0 as u32;
    const VK_TAB_U32: u32 = VK_TAB.0 as u32;
    const VK_ESC_U32: u32 = VK_ESCAPE.0 as u32;
    const VK_LMENU_U32: u32 = VK_LMENU.0 as u32;
    const VK_E_U32: u32 = 0x45;
    const VK_R_U32: u32 = 0x52;

    #[test]
    fn standalone_win_tap_injects_dummy_chord_and_toggles_search() {
        let mut st = HookStateSnapshot::default();
        let (d1, a1) = evaluate_ll_key_event(
            false, false, true, false, VK_LWIN_U32, false, false, false, true, &mut st,
        );
        assert_eq!(d1, HookKeyDecision::PassThrough);
        assert_eq!(a1, None);
        assert_eq!(st.win_state, WinKeyState::LeftDownSolo);

        // Key-repeat while holding Win must not cancel solo tap.
        let (d_rep, a_rep) = evaluate_ll_key_event(
            false, false, true, false, VK_LWIN_U32, false, false, false, true, &mut st,
        );
        assert_eq!(d_rep, HookKeyDecision::PassThrough);
        assert_eq!(a_rep, None);

        let (d2, a2) = evaluate_ll_key_event(
            false, false, false, true, VK_LWIN_U32, false, false, false, true, &mut st,
        );
        assert_eq!(
            d2,
            HookKeyDecision::InjectDummyWinReleaseAndToggleSearch {
                win_vk: VK_LWIN.0,
                extended: true,
            }
        );
        assert_eq!(a2, Some(HookAction::ToggleSearchOverlay));
        assert_eq!(st.win_state, WinKeyState::Idle);
    }

    #[test]
    fn win_plus_key_combos_pass_through_to_windows() {
        let mut st = HookStateSnapshot::default();
        let _ = evaluate_ll_key_event(
            false, false, true, false, VK_LWIN_U32, false, false, false, true, &mut st,
        );
        let (d_e, a_e) = evaluate_ll_key_event(
            false, false, true, false, VK_E_U32, false, false, false, false, &mut st,
        );
        assert_eq!(d_e, HookKeyDecision::PassThrough);
        assert_eq!(a_e, None);
        assert_eq!(st.win_state, WinKeyState::ComboActive);

        let (d_up, a_up) = evaluate_ll_key_event(
            false, false, false, true, VK_LWIN_U32, false, false, false, true, &mut st,
        );
        assert_eq!(d_up, HookKeyDecision::PassThrough);
        assert_eq!(a_up, None);
        assert_eq!(st.win_state, WinKeyState::Idle);

        // Ctrl+Win pre-held modifier also passes straight through.
        let (d_cw, a_cw) = evaluate_ll_key_event(
            false, false, true, false, VK_RWIN_U32, false, true, false, true, &mut st,
        );
        assert_eq!(d_cw, HookKeyDecision::PassThrough);
        assert_eq!(a_cw, None);
        let (d_cw_up, a_cw_up) = evaluate_ll_key_event(
            false, false, false, true, VK_RWIN_U32, false, true, false, true, &mut st,
        );
        assert_eq!(d_cw_up, HookKeyDecision::PassThrough);
        assert_eq!(a_cw_up, None);
    }

    #[test]
    fn alt_tab_opens_steps_commits_on_alt_up_and_respects_sticky_mode() {
        let mut st = HookStateSnapshot::default();
        let (d1, a1) = evaluate_ll_key_event(
            false, false, true, false, VK_TAB_U32, true, false, false, false, &mut st,
        );
        assert_eq!(d1, HookKeyDecision::Swallow);
        assert_eq!(a1, Some(HookAction::SwitcherOpen { reverse: false }));
        assert!(st.switcher_open);

        let (d1_up, a1_up) = evaluate_ll_key_event(
            false, false, false, true, VK_TAB_U32, true, false, false, false, &mut st,
        );
        assert_eq!(d1_up, HookKeyDecision::Swallow);
        assert_eq!(a1_up, None);

        let (d2, a2) = evaluate_ll_key_event(
            false, false, true, false, VK_TAB_U32, true, false, true, false, &mut st,
        );
        assert_eq!(d2, HookKeyDecision::Swallow);
        assert_eq!(a2, Some(HookAction::SwitcherStep { reverse: true }));

        let (d_alt_up, a_alt_up) = evaluate_ll_key_event(
            false, false, false, true, VK_LMENU_U32, false, false, false, false, &mut st,
        );
        assert_eq!(d_alt_up, HookKeyDecision::PassThrough);
        assert_eq!(a_alt_up, Some(HookAction::SwitcherCommit));
        assert!(!st.switcher_open);

        // Sticky mode keeps switcher open on Alt release.
        st.switcher_open = true;
        st.switcher_sticky = true;
        let (d_sticky, a_sticky) = evaluate_ll_key_event(
            false, false, false, true, VK_LMENU_U32, false, false, false, false, &mut st,
        );
        assert_eq!(d_sticky, HookKeyDecision::PassThrough);
        assert_eq!(a_sticky, None);
        assert!(st.switcher_open);
    }

    #[test]
    fn escape_cancels_switcher_and_bypass_or_emergency_shortcut_pass_through() {
        let mut st = HookStateSnapshot {
            switcher_open: true,
            ..Default::default()
        };
        let (d_esc, a_esc) = evaluate_ll_key_event(
            false, false, true, false, VK_ESC_U32, true, false, false, false, &mut st,
        );
        assert_eq!(d_esc, HookKeyDecision::Swallow);
        assert_eq!(a_esc, Some(HookAction::SwitcherCancel));
        assert!(!st.switcher_open);

        // Fullscreen / disabled hook bypasses everything immediately.
        let (d_fs, a_fs) = evaluate_ll_key_event(
            true, false, true, false, VK_LWIN_U32, false, false, false, true, &mut st,
        );
        assert_eq!(d_fs, HookKeyDecision::PassThrough);
        assert_eq!(a_fs, None);

        // Ctrl+Alt+Shift+R never gets intercepted.
        let (d_emg, a_emg) = evaluate_ll_key_event(
            false, false, true, false, VK_R_U32, true, true, true, false, &mut st,
        );
        assert_eq!(d_emg, HookKeyDecision::PassThrough);
        assert_eq!(a_emg, None);

        // Injected events (like our 0xFF dummy chord) always pass through.
        let (d_inj, a_inj) = evaluate_ll_key_event(
            false, true, false, true, VK_LWIN_U32, false, false, false, true, &mut st,
        );
        assert_eq!(d_inj, HookKeyDecision::PassThrough);
        assert_eq!(a_inj, None);
    }
}
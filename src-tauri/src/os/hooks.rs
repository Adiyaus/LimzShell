use std::mem::size_of;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, SyncSender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tauri::{AppHandle, Emitter};
use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Threading::{
    GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_HIGHEST,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS,
    KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_CONTROL, VK_DOWN, VK_ESCAPE,
    VK_LCONTROL, VK_LEFT, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_MENU, VK_RCONTROL, VK_RIGHT, VK_RMENU,
    VK_RSHIFT, VK_RWIN, VK_SHIFT, VK_TAB, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetForegroundWindow, GetMessageW, PostThreadMessageW,
    SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx, HHOOK, KBDLLHOOKSTRUCT,
    LLKHF_ALTDOWN, LLKHF_INJECTED, MSG, WH_KEYBOARD_LL, WM_KEYDOWN, WM_KEYUP, WM_QUIT,
    WM_SYSKEYDOWN, WM_SYSKEYUP,
};

use crate::commands::system::{activate_window_hwnd, collect_running_apps_ordered};
use crate::models::{SwitcherOpenEvent, SwitcherStepEvent};
use crate::os::window_pos;

pub const SEARCH_OPEN_EVENT: &str = "search-open";
pub const SWITCHER_OPEN_EVENT: &str = "switcher-open";
pub const SWITCHER_STEP_EVENT: &str = "switcher-step";
pub const SWITCHER_COMMIT_EVENT: &str = "switcher-commit";
pub const SWITCHER_CANCEL_EVENT: &str = "switcher-cancel";

/// Standard AutoHotkey v2 menu-mask key (`VK_LCONTROL`) respected by Win11 StartMenuExperienceHost.
const MASK_VK_LCONTROL: u16 = VK_LCONTROL.0;
const HOOK_CHANNEL_CAPACITY: usize = 128;
const ALT_RELEASE_POLL_INTERVAL_MS: u64 = 40;
const ALT_RELEASE_CONFIRM_DELAY_MS: u64 = 15;
const SWITCHER_BLUR_GRACE_MS: u64 = 250;

fn current_epoch_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

static HOOK_STARTED: AtomicBool = AtomicBool::new(false);
static HOOK_THREAD_ID: AtomicU32 = AtomicU32::new(0);
static HOOKS_ENABLED: AtomicBool = AtomicBool::new(true);
static FULLSCREEN_ACTIVE: AtomicBool = AtomicBool::new(false);
static HOOK_STATE: HookAtomics = HookAtomics::new();

static HOOK_ACTION_TX: OnceLock<SyncSender<HookAction>> = OnceLock::new();
static SWITCHER_BACKEND: OnceLock<Mutex<SwitcherBackendState>> = OnceLock::new();

#[derive(Default)]
struct SwitcherBackendState {
    window_hwnds: Vec<isize>,
    selected_index: usize,
    selected_hwnd: Option<isize>,
    custom_filtered: bool,
}

fn switcher_backend() -> &'static Mutex<SwitcherBackendState> {
    SWITCHER_BACKEND.get_or_init(|| Mutex::new(SwitcherBackendState::default()))
}

pub struct HookAtomics {
    pub win_down: AtomicBool,
    pub win_combo_used: AtomicBool,
    pub swallow_win_up: AtomicBool,
    pub alt_down: AtomicBool,
    pub shift_down: AtomicBool,
    pub ctrl_down: AtomicBool,
    pub switcher_active: AtomicBool,
    pub switcher_ui_open: AtomicBool,
    pub switcher_sticky: AtomicBool,
    pub switcher_opened_at_ms: AtomicU64,
    pub search_open: AtomicBool,
    pub swallow_next_tab_up: AtomicBool,
    pub swallow_next_esc_up: AtomicBool,
}

impl HookAtomics {
    pub const fn new() -> Self {
        Self {
            win_down: AtomicBool::new(false),
            win_combo_used: AtomicBool::new(false),
            swallow_win_up: AtomicBool::new(false),
            alt_down: AtomicBool::new(false),
            shift_down: AtomicBool::new(false),
            ctrl_down: AtomicBool::new(false),
            switcher_active: AtomicBool::new(false),
            switcher_ui_open: AtomicBool::new(false),
            switcher_sticky: AtomicBool::new(false),
            switcher_opened_at_ms: AtomicU64::new(0),
            search_open: AtomicBool::new(false),
            swallow_next_tab_up: AtomicBool::new(false),
            swallow_next_esc_up: AtomicBool::new(false),
        }
    }

    pub fn reset_transient_keys(&self) {
        self.win_down.store(false, Ordering::SeqCst);
        self.win_combo_used.store(false, Ordering::SeqCst);
        self.swallow_win_up.store(false, Ordering::SeqCst);
        self.alt_down.store(false, Ordering::SeqCst);
        self.shift_down.store(false, Ordering::SeqCst);
        self.ctrl_down.store(false, Ordering::SeqCst);
        self.swallow_next_tab_up.store(false, Ordering::SeqCst);
        self.swallow_next_esc_up.store(false, Ordering::SeqCst);
    }

    pub fn reset_all(&self) {
        self.reset_transient_keys();
        self.switcher_active.store(false, Ordering::SeqCst);
        self.switcher_ui_open.store(false, Ordering::SeqCst);
        self.switcher_sticky.store(false, Ordering::SeqCst);
        self.switcher_opened_at_ms.store(0, Ordering::SeqCst);
        self.search_open.store(false, Ordering::SeqCst);
    }
}

impl Default for HookAtomics {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HookAction {
    SuppressWinAndOpenSearch {
        win_vk: u16,
    },
    CloseSearch,
    AltTabCycle {
        reverse: bool,
        alt_held: bool,
        switcher_open: bool,
    },
    AltTabCommit,
    AltTabCancel,
    InjectAltMask,
    Shutdown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HookKeyDecision {
    PassThrough,
    Swallow,
}

/// Lock-free `WH_KEYBOARD_LL` state machine operating purely on `AtomicBool` flags (<0.1ms).
#[allow(clippy::too_many_arguments)]
pub fn process_key_event(
    state: &HookAtomics,
    bypass: bool,
    is_down: bool,
    is_up: bool,
    vk: u32,
    llkhf_altdown: bool,
    async_alt_down: bool,
    async_win_down: bool,
    async_ctrl_down: bool,
    async_shift_down: bool,
) -> (HookKeyDecision, Option<HookAction>) {
    if bypass {
        state.reset_transient_keys();
        return (HookKeyDecision::PassThrough, None);
    }

    let is_win = vk == VK_LWIN.0 as u32 || vk == VK_RWIN.0 as u32;
    let is_alt = vk == VK_LMENU.0 as u32 || vk == VK_RMENU.0 as u32 || vk == VK_MENU.0 as u32;
    let is_shift = vk == VK_LSHIFT.0 as u32 || vk == VK_RSHIFT.0 as u32 || vk == VK_SHIFT.0 as u32;
    let is_ctrl =
        vk == VK_LCONTROL.0 as u32 || vk == VK_RCONTROL.0 as u32 || vk == VK_CONTROL.0 as u32;

    // Self-heal `alt_down` if Alt was released behind a UAC/elevated window (UIPI).
    if !is_alt && state.alt_down.load(Ordering::SeqCst) && !llkhf_altdown && !async_alt_down {
        state.alt_down.store(false, Ordering::SeqCst);
    }

    if is_win {
        if is_down {
            // Swallow typematic repeats of the Win press that closed Search.
            if state.swallow_win_up.load(Ordering::SeqCst) {
                return (HookKeyDecision::Swallow, None);
            }

            // Kasus A: Search is open -> swallow Win Down & Up completely so OS Start Menu never sees Win.
            if state.search_open.load(Ordering::SeqCst) {
                state.swallow_win_up.store(true, Ordering::SeqCst);
                state.search_open.store(false, Ordering::SeqCst);
                state.win_down.store(false, Ordering::SeqCst);
                state.win_combo_used.store(false, Ordering::SeqCst);
                return (HookKeyDecision::Swallow, Some(HookAction::CloseSearch));
            }

            // Kasus B: Search is closed -> pass Win Down through so Win+E/Win+D combos work naturally.
            let was_down = state.win_down.swap(true, Ordering::SeqCst);
            if !was_down || !async_win_down {
                let alt_now =
                    state.alt_down.load(Ordering::SeqCst) || llkhf_altdown || async_alt_down;
                let ctrl_now = state.ctrl_down.load(Ordering::SeqCst) || async_ctrl_down;
                let shift_now = state.shift_down.load(Ordering::SeqCst) || async_shift_down;
                state
                    .win_combo_used
                    .store(ctrl_now || alt_now || shift_now, Ordering::SeqCst);
            }
            return (HookKeyDecision::PassThrough, None);
        }

        if is_up {
            if state.swallow_win_up.swap(false, Ordering::SeqCst) {
                state.win_down.store(false, Ordering::SeqCst);
                state.win_combo_used.store(false, Ordering::SeqCst);
                return (HookKeyDecision::Swallow, None);
            }

            let was_down = state.win_down.swap(false, Ordering::SeqCst);
            let combo_used = state.win_combo_used.swap(false, Ordering::SeqCst);
            if was_down && !combo_used {
                if state.switcher_active.swap(false, Ordering::SeqCst) {
                    state.switcher_sticky.store(false, Ordering::SeqCst);
                }
                state.search_open.store(true, Ordering::SeqCst);
                // Swallow hardware Win Up so OS waits for the worker's atomic VK_LCONTROL mask + Win Up.
                return (
                    HookKeyDecision::Swallow,
                    Some(HookAction::SuppressWinAndOpenSearch {
                        win_vk: vk as u16,
                    }),
                );
            }
            return (HookKeyDecision::PassThrough, None);
        }

        return (HookKeyDecision::PassThrough, None);
    }

    // Clear stale `win_down` if Win was released on a secure/lock desktop (e.g. Win+L).
    if state.win_down.load(Ordering::SeqCst) && !async_win_down {
        state.win_down.store(false, Ordering::SeqCst);
        state.win_combo_used.store(false, Ordering::SeqCst);
    }

    // Any physical non-Win key press while Win is held marks a system combo (Win+E, Win+D, Win+L, etc.).
    if is_down && state.win_down.load(Ordering::SeqCst) {
        state.win_combo_used.store(true, Ordering::SeqCst);
    }

    if is_shift {
        if is_down {
            state.shift_down.store(true, Ordering::SeqCst);
        } else if is_up {
            state.shift_down.store(false, Ordering::SeqCst);
        }
        return (HookKeyDecision::PassThrough, None);
    }

    if is_ctrl {
        if is_down {
            state.ctrl_down.store(true, Ordering::SeqCst);
        } else if is_up {
            state.ctrl_down.store(false, Ordering::SeqCst);
        }
        return (HookKeyDecision::PassThrough, None);
    }

    if is_alt {
        if is_down {
            state.alt_down.store(true, Ordering::SeqCst);
            return (HookKeyDecision::PassThrough, None);
        }

        if is_up {
            state.alt_down.store(false, Ordering::SeqCst);
            if state.switcher_active.load(Ordering::SeqCst) {
                if !state.switcher_sticky.load(Ordering::SeqCst) {
                    state.switcher_active.store(false, Ordering::SeqCst);
                    return (HookKeyDecision::PassThrough, Some(HookAction::AltTabCommit));
                }
                return (HookKeyDecision::PassThrough, Some(HookAction::InjectAltMask));
            }
            return (HookKeyDecision::PassThrough, None);
        }

        return (HookKeyDecision::PassThrough, None);
    }

    let alt_held = state.alt_down.load(Ordering::SeqCst) || llkhf_altdown || async_alt_down;
    let switcher_open = state.switcher_active.load(Ordering::SeqCst);

    // Strictly swallow all Tab events (Down, repeat, and Up) while Alt is held or switcher is active.
    if vk == VK_TAB.0 as u32 {
        if alt_held || switcher_open {
            if is_down {
                let reverse = state.shift_down.load(Ordering::SeqCst) || async_shift_down;
                if alt_held {
                    state.alt_down.store(true, Ordering::SeqCst);
                }
                state.swallow_next_tab_up.store(true, Ordering::SeqCst);
                state.switcher_active.store(true, Ordering::SeqCst);
                state.search_open.store(false, Ordering::SeqCst);
                return (
                    HookKeyDecision::Swallow,
                    Some(HookAction::AltTabCycle {
                        reverse,
                        alt_held,
                        switcher_open,
                    }),
                );
            }
            if is_up {
                state.swallow_next_tab_up.store(false, Ordering::SeqCst);
                return (HookKeyDecision::Swallow, None);
            }
        } else if is_up && state.swallow_next_tab_up.swap(false, Ordering::SeqCst) {
            return (HookKeyDecision::Swallow, None);
        }
    }

    // Intercept Arrow keys while holding Alt in switcher so WebView2 never triggers Alt+Left/Right navigation.
    let is_arrow = vk == VK_LEFT.0 as u32
        || vk == VK_RIGHT.0 as u32
        || vk == VK_UP.0 as u32
        || vk == VK_DOWN.0 as u32;
    if is_arrow && switcher_open && alt_held {
        if is_down {
            let reverse = vk == VK_LEFT.0 as u32 || vk == VK_UP.0 as u32;
            return (
                HookKeyDecision::Swallow,
                Some(HookAction::AltTabCycle {
                    reverse,
                    alt_held,
                    switcher_open,
                }),
            );
        }
        if is_up {
            return (HookKeyDecision::Swallow, None);
        }
    }

    // Swallow Esc while switcher is open so Alt+Esc never activates Windows' background window cycle.
    if vk == VK_ESCAPE.0 as u32 {
        if is_down && switcher_open {
            state.switcher_active.store(false, Ordering::SeqCst);
            state.switcher_sticky.store(false, Ordering::SeqCst);
            state.swallow_next_esc_up.store(true, Ordering::SeqCst);
            return (HookKeyDecision::Swallow, Some(HookAction::AltTabCancel));
        }
        if is_up && state.swallow_next_esc_up.swap(false, Ordering::SeqCst) {
            return (HookKeyDecision::Swallow, None);
        }
    }

    (HookKeyDecision::PassThrough, None)
}

fn emit_hook_action(action: HookAction) {
    if let Some(tx) = HOOK_ACTION_TX.get() {
        let _ = tx.try_send(action);
    }
}

#[inline]
fn build_key_input(vk: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(vk),
                dwFlags: flags,
                ..Default::default()
            },
        },
    }
}

fn inject_lctrl_mask_and_win_release(win_vk: u16) {
    let inputs = [
        build_key_input(MASK_VK_LCONTROL, KEYBD_EVENT_FLAGS(0)),
        build_key_input(MASK_VK_LCONTROL, KEYEVENTF_KEYUP),
        build_key_input(win_vk, KEYEVENTF_EXTENDEDKEY | KEYEVENTF_KEYUP),
    ];
    unsafe {
        let _ = SendInput(&inputs, size_of::<INPUT>() as i32);
    }
}

fn inject_lctrl_mask_key() {
    let inputs = [
        build_key_input(MASK_VK_LCONTROL, KEYBD_EVENT_FLAGS(0)),
        build_key_input(MASK_VK_LCONTROL, KEYEVENTF_KEYUP),
    ];
    unsafe {
        let _ = SendInput(&inputs, size_of::<INPUT>() as i32);
    }
}

#[inline]
fn is_vk_pressed(vk: VIRTUAL_KEY) -> bool {
    unsafe { (GetAsyncKeyState(vk.0 as i32) as u16 & 0x8000) != 0 }
}

#[inline]
fn is_any_alt_physically_down() -> bool {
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
    if (kbd.flags.0 & LLKHF_INJECTED.0) != 0 {
        return CallNextHookEx(HHOOK::default(), n_code, w_param, l_param);
    }

    if !HOOKS_ENABLED.load(Ordering::SeqCst) || FULLSCREEN_ACTIVE.load(Ordering::SeqCst) {
        HOOK_STATE.reset_transient_keys();
        return CallNextHookEx(HHOOK::default(), n_code, w_param, l_param);
    }

    let msg = w_param.0 as u32;
    let is_down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
    let is_up = msg == WM_KEYUP || msg == WM_SYSKEYUP;
    if !is_down && !is_up {
        return CallNextHookEx(HHOOK::default(), n_code, w_param, l_param);
    }

    let llkhf_altdown = (kbd.flags.0 & LLKHF_ALTDOWN.0) != 0;
    let async_alt_down = is_any_alt_physically_down();
    let async_win_down = is_vk_pressed(VK_LWIN) || is_vk_pressed(VK_RWIN);
    let async_ctrl_down = is_vk_pressed(VK_CONTROL);
    let async_shift_down = is_vk_pressed(VK_SHIFT);

    let (decision, action) = process_key_event(
        &HOOK_STATE,
        false,
        is_down,
        is_up,
        kbd.vkCode,
        llkhf_altdown,
        async_alt_down,
        async_win_down,
        async_ctrl_down,
        async_shift_down,
    );

    if let Some(act) = action {
        emit_hook_action(act);
    }

    match decision {
        HookKeyDecision::PassThrough => CallNextHookEx(HHOOK::default(), n_code, w_param, l_param),
        HookKeyDecision::Swallow => LRESULT(1),
    }
}

fn clear_switcher_backend_state() {
    if let Ok(mut guard) = switcher_backend().lock() {
        *guard = SwitcherBackendState::default();
    }
}

fn set_switcher_backend_open(windows: &[crate::models::RunningApp], initial_index: usize) {
    if let Ok(mut guard) = switcher_backend().lock() {
        guard.window_hwnds = windows.iter().map(|w| w.hwnd).collect();
        guard.selected_index = initial_index.min(guard.window_hwnds.len().saturating_sub(1));
        guard.selected_hwnd = guard.window_hwnds.get(guard.selected_index).copied();
        guard.custom_filtered = false;
    }
}

fn step_switcher_backend(reverse: bool) {
    if let Ok(mut guard) = switcher_backend().lock() {
        if guard.custom_filtered || guard.window_hwnds.is_empty() {
            return;
        }
        let len = guard.window_hwnds.len();
        guard.selected_index = if reverse {
            (guard.selected_index + len - 1) % len
        } else {
            (guard.selected_index + 1) % len
        };
        guard.selected_hwnd = guard.window_hwnds.get(guard.selected_index).copied();
    }
}

fn take_switcher_selected_hwnd() -> Option<isize> {
    switcher_backend()
        .lock()
        .ok()
        .and_then(|mut guard| {
            let hwnd = guard.selected_hwnd;
            *guard = SwitcherBackendState::default();
            hwnd
        })
}

fn commit_and_close_switcher(app: &AppHandle, source: &str) {
    let was_open = HOOK_STATE.switcher_ui_open.swap(false, Ordering::SeqCst);
    HOOK_STATE.switcher_active.store(false, Ordering::SeqCst);
    HOOK_STATE.switcher_sticky.store(false, Ordering::SeqCst);
    HOOK_STATE.alt_down.store(false, Ordering::SeqCst);
    HOOK_STATE.swallow_next_tab_up.store(false, Ordering::SeqCst);
    HOOK_STATE.swallow_next_esc_up.store(false, Ordering::SeqCst);

    let target_hwnd = take_switcher_selected_hwnd();
    if !was_open && target_hwnd.is_none() {
        return;
    }

    inject_lctrl_mask_key();
    let _ = window_pos::hide_overlay_window(app, "switcher-overlay");
    let _ = app.emit_to("switcher-overlay", SWITCHER_CANCEL_EVENT, ());

    #[cfg(debug_assertions)]
    eprintln!("[HOOK] AltTabCommit ({source}) -> target_hwnd={target_hwnd:?}");

    if let Some(hwnd) = target_hwnd {
        let _ = activate_window_hwnd(app, hwnd);
    }
}

fn handle_hook_action(app: &AppHandle, action: HookAction) -> bool {
    match action {
        HookAction::SuppressWinAndOpenSearch { win_vk } => {
            // Atomic 3-event VK_LCONTROL mask MUST precede overlay focus so Win11 Start Menu stays closed.
            inject_lctrl_mask_and_win_release(win_vk);
            #[cfg(debug_assertions)]
            eprintln!("[HOOK] Win tap -> masked (VK_LCONTROL) & open search");

            HOOK_STATE.switcher_active.store(false, Ordering::SeqCst);
            HOOK_STATE.switcher_ui_open.store(false, Ordering::SeqCst);
            HOOK_STATE.switcher_sticky.store(false, Ordering::SeqCst);
            clear_switcher_backend_state();
            let _ = window_pos::hide_overlay_window(app, "switcher-overlay");

            if HOOK_STATE.search_open.load(Ordering::SeqCst) {
                let _ = app.emit_to("search-overlay", SEARCH_OPEN_EVENT, ());
                if window_pos::show_and_focus_overlay(app, "search-overlay").is_err() {
                    HOOK_STATE.search_open.store(false, Ordering::SeqCst);
                }
            }
            true
        }
        HookAction::CloseSearch => {
            #[cfg(debug_assertions)]
            eprintln!("[HOOK] Win tap -> close search (swallowed Down/Up)");

            HOOK_STATE.search_open.store(false, Ordering::SeqCst);
            let _ = window_pos::hide_overlay_window(app, "search-overlay");
            true
        }
        HookAction::AltTabCycle {
            reverse,
            alt_held,
            switcher_open,
        } => {
            #[cfg(debug_assertions)]
            eprintln!(
                "[HOOK] Alt+Tab intercepted (alt_held={alt_held}, switcher_open={switcher_open}, reverse={reverse}) -> cycle switcher"
            );

            let was_open = HOOK_STATE.switcher_ui_open.swap(true, Ordering::SeqCst);
            if !was_open {
                HOOK_STATE
                    .switcher_opened_at_ms
                    .store(current_epoch_ms(), Ordering::SeqCst);
                HOOK_STATE.search_open.store(false, Ordering::SeqCst);
                let _ = window_pos::hide_overlay_window(app, "search-overlay");

                let fg_raw = unsafe { GetForegroundWindow().0 as isize };
                let preferred_fg = if fg_raw != 0 { Some(fg_raw) } else { None };
                let windows = collect_running_apps_ordered(Some(app), preferred_fg);
                if windows.is_empty() {
                    HOOK_STATE.switcher_active.store(false, Ordering::SeqCst);
                    HOOK_STATE.switcher_ui_open.store(false, Ordering::SeqCst);
                    HOOK_STATE.switcher_sticky.store(false, Ordering::SeqCst);
                    clear_switcher_backend_state();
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

                let payload = SwitcherOpenEvent {
                    windows,
                    initial_index,
                    reverse,
                };
                let _ = app.emit_to("switcher-overlay", SWITCHER_OPEN_EVENT, &payload);
                if window_pos::show_and_focus_overlay(app, "switcher-overlay").is_err() {
                    HOOK_STATE.switcher_active.store(false, Ordering::SeqCst);
                    HOOK_STATE.switcher_ui_open.store(false, Ordering::SeqCst);
                    HOOK_STATE.switcher_sticky.store(false, Ordering::SeqCst);
                    clear_switcher_backend_state();
                }
            } else {
                step_switcher_backend(reverse);
                let _ = app.emit_to(
                    "switcher-overlay",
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
            HOOK_STATE.switcher_active.store(false, Ordering::SeqCst);
            HOOK_STATE.switcher_ui_open.store(false, Ordering::SeqCst);
            HOOK_STATE.switcher_sticky.store(false, Ordering::SeqCst);
            clear_switcher_backend_state();
            let _ = app.emit_to("switcher-overlay", SWITCHER_CANCEL_EVENT, ());
            let _ = window_pos::hide_overlay_window(app, "switcher-overlay");
            true
        }
        HookAction::InjectAltMask => {
            inject_lctrl_mask_key();
            true
        }
        HookAction::Shutdown => false,
    }
}

/// Closes both Search and Switcher overlays and resets hook overlay state flags.
pub fn close_all_overlays(app: &AppHandle) {
    HOOK_STATE.reset_all();
    clear_switcher_backend_state();

    let _ = app.emit_to("switcher-overlay", SWITCHER_CANCEL_EVENT, ());
    let _ = window_pos::hide_overlay_window(app, "search-overlay");
    let _ = window_pos::hide_overlay_window(app, "switcher-overlay");
}

pub fn is_search_overlay_open() -> bool {
    HOOK_STATE.search_open.load(Ordering::SeqCst)
}

pub fn is_switcher_ui_open() -> bool {
    HOOK_STATE.switcher_ui_open.load(Ordering::SeqCst)
}

pub fn set_search_overlay_open(open: bool) {
    HOOK_STATE.search_open.store(open, Ordering::SeqCst);
}

pub fn set_switcher_overlay_state(open: bool, sticky: bool) {
    HOOK_STATE.switcher_active.store(open, Ordering::SeqCst);
    HOOK_STATE.switcher_ui_open.store(open, Ordering::SeqCst);
    HOOK_STATE.switcher_sticky.store(sticky, Ordering::SeqCst);
    if open {
        HOOK_STATE
            .switcher_opened_at_ms
            .store(current_epoch_ms(), Ordering::SeqCst);
    } else {
        HOOK_STATE.switcher_opened_at_ms.store(0, Ordering::SeqCst);
        HOOK_STATE
            .swallow_next_tab_up
            .store(false, Ordering::SeqCst);
        HOOK_STATE
            .swallow_next_esc_up
            .store(false, Ordering::SeqCst);
        clear_switcher_backend_state();
    }
}

pub fn should_ignore_switcher_blur(ui_open: bool, alt_held: bool, within_open_grace: bool) -> bool {
    !ui_open || alt_held || within_open_grace
}

pub fn is_switcher_alt_held() -> bool {
    HOOK_STATE.alt_down.load(Ordering::SeqCst) || is_any_alt_physically_down()
}

pub fn is_within_switcher_open_grace() -> bool {
    let opened = HOOK_STATE.switcher_opened_at_ms.load(Ordering::SeqCst);
    opened != 0 && current_epoch_ms().saturating_sub(opened) < SWITCHER_BLUR_GRACE_MS
}

/// Closes switcher on blur/focus-loss ONLY after Alt is physically released and open grace has elapsed.
pub fn dismiss_switcher_on_blur(app: &AppHandle) {
    let ui_open = HOOK_STATE.switcher_ui_open.load(Ordering::SeqCst);
    if should_ignore_switcher_blur(
        ui_open,
        is_switcher_alt_held(),
        is_within_switcher_open_grace(),
    ) {
        return;
    }
    set_switcher_overlay_state(false, false);
    let _ = window_pos::hide_overlay_window(app, "switcher-overlay");
    let _ = app.emit_to("switcher-overlay", SWITCHER_CANCEL_EVENT, ());
}

pub fn set_switcher_sticky_flag(sticky: bool) {
    HOOK_STATE.switcher_sticky.store(sticky, Ordering::SeqCst);
}

pub fn set_switcher_selected_hwnd(hwnd: Option<isize>, custom_filtered: bool) {
    if !HOOK_STATE.switcher_ui_open.load(Ordering::SeqCst) {
        return;
    }
    if let Ok(mut guard) = switcher_backend().lock() {
        guard.selected_hwnd = hwnd;
        guard.custom_filtered = custom_filtered;
        if let Some(target) = hwnd {
            if let Some(pos) = guard.window_hwnds.iter().position(|&h| h == target) {
                guard.selected_index = pos;
            }
        }
    }
}

/// Updates whether custom `Win` / `Alt+Tab` interception is active.
pub fn set_hooks_enabled(app: Option<&AppHandle>, enabled: bool) {
    HOOKS_ENABLED.store(enabled, Ordering::SeqCst);
    if !enabled {
        if let Some(app_handle) = app {
            close_all_overlays(app_handle);
        } else {
            HOOK_STATE.reset_all();
        }
    }
}

/// Updates fullscreen bypass state so fullscreen apps/games never suffer hook overhead.
pub fn set_fullscreen_bypass(app: Option<&AppHandle>, active: bool) {
    FULLSCREEN_ACTIVE.store(active, Ordering::SeqCst);
    if active {
        if let Some(app_handle) = app {
            close_all_overlays(app_handle);
        } else {
            HOOK_STATE.reset_all();
        }
    }
}

/// Installs the `WH_KEYBOARD_LL` hook on a dedicated Win32 message-loop thread + high-priority worker.
pub fn install_keyboard_hook(app: &AppHandle) -> Result<(), String> {
    if HOOK_STARTED.swap(true, Ordering::AcqRel) {
        return Ok(());
    }

    let (tx, rx) = mpsc::sync_channel::<HookAction>(HOOK_CHANNEL_CAPACITY);
    let _ = HOOK_ACTION_TX.set(tx);

    let worker_app = app.clone();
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
                            match rx.recv_timeout(Duration::from_millis(ALT_RELEASE_CONFIRM_DELAY_MS))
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
        .map_err(|e| {
            HOOK_STARTED.store(false, Ordering::SeqCst);
            format!("failed to spawn keyboard hook worker: {e}")
        })?;

    std::thread::Builder::new()
        .name(String::from("limzshell-kbd-hook"))
        .spawn(move || unsafe {
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
            let tid = GetCurrentThreadId();
            HOOK_THREAD_ID.store(tid, Ordering::SeqCst);

            let hook = match SetWindowsHookExW(
                WH_KEYBOARD_LL,
                Some(low_level_keyboard_proc),
                HINSTANCE::default(),
                0,
            ) {
                Ok(h) if !h.is_invalid() => {
                    #[cfg(debug_assertions)]
                    eprintln!("[HOOK] Hook installed successfully");
                    h
                }
                Ok(_) => {
                    eprintln!("[HOOK] Failed to install WH_KEYBOARD_LL: null HHOOK");
                    HOOK_THREAD_ID.store(0, Ordering::SeqCst);
                    HOOK_STARTED.store(false, Ordering::SeqCst);
                    return;
                }
                Err(err) => {
                    eprintln!("[HOOK] Failed to install WH_KEYBOARD_LL: {err}");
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
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            if !hook.is_invalid() {
                let _ = UnhookWindowsHookEx(hook);
            }
            HOOK_THREAD_ID.store(0, Ordering::SeqCst);
            HOOK_STARTED.store(false, Ordering::SeqCst);
        })
        .map_err(|e| {
            HOOK_STARTED.store(false, Ordering::SeqCst);
            format!("failed to spawn WH_KEYBOARD_LL thread: {e}")
        })?;

    Ok(())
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

#[cfg(test)]
mod tests {
    use super::*;

    const VK_LWIN_U32: u32 = VK_LWIN.0 as u32;
    const VK_RWIN_U32: u32 = VK_RWIN.0 as u32;
    const VK_TAB_U32: u32 = VK_TAB.0 as u32;
    const VK_ESC_U32: u32 = VK_ESCAPE.0 as u32;
    const VK_LMENU_U32: u32 = VK_LMENU.0 as u32;
    const VK_RIGHT_U32: u32 = VK_RIGHT.0 as u32;
    const VK_LEFT_U32: u32 = VK_LEFT.0 as u32;
    const VK_E_U32: u32 = 0x45;
    const VK_L_U32: u32 = 0x4C;
    const VK_R_U32: u32 = 0x52;

    #[test]
    fn standalone_win_tap_and_rapid_double_tap_swallow_and_suppress_start() {
        assert_eq!(MASK_VK_LCONTROL, 0xA2);
        let st = HookAtomics::new();

        // Tap 1 (Search closed): Win Down passes through, Win Up swallows & opens Search.
        let (d1, a1) = process_key_event(
            &st, false, true, false, VK_LWIN_U32, false, false, false, false, false,
        );
        assert_eq!(d1, HookKeyDecision::PassThrough);
        assert_eq!(a1, None);
        assert!(st.win_down.load(Ordering::SeqCst));
        assert!(!st.win_combo_used.load(Ordering::SeqCst));

        // Key-repeat while physically holding Win preserves solo tap.
        let (d_rep, a_rep) = process_key_event(
            &st, false, true, false, VK_LWIN_U32, false, false, true, false, false,
        );
        assert_eq!(d_rep, HookKeyDecision::PassThrough);
        assert_eq!(a_rep, None);

        let (d2, a2) = process_key_event(
            &st, false, false, true, VK_LWIN_U32, false, false, true, false, false,
        );
        assert_eq!(d2, HookKeyDecision::Swallow);
        assert_eq!(
            a2,
            Some(HookAction::SuppressWinAndOpenSearch {
                win_vk: VK_LWIN_U32 as u16,
            })
        );
        assert!(st.search_open.load(Ordering::SeqCst));
        assert!(!st.win_down.load(Ordering::SeqCst));

        // Tap 2 (Search open): BOTH Win Down & Win Up (plus repeat) swallow completely -> zero OS leak.
        let (d_close_down, a_close_down) = process_key_event(
            &st, false, true, false, VK_LWIN_U32, false, false, false, false, false,
        );
        assert_eq!(d_close_down, HookKeyDecision::Swallow);
        assert_eq!(a_close_down, Some(HookAction::CloseSearch));
        assert!(!st.search_open.load(Ordering::SeqCst));
        assert!(st.swallow_win_up.load(Ordering::SeqCst));

        let (d_close_rep, a_close_rep) = process_key_event(
            &st, false, true, false, VK_LWIN_U32, false, false, true, false, false,
        );
        assert_eq!(d_close_rep, HookKeyDecision::Swallow);
        assert_eq!(a_close_rep, None);

        let (d_close_up, a_close_up) = process_key_event(
            &st, false, false, true, VK_LWIN_U32, false, false, true, false, false,
        );
        assert_eq!(d_close_up, HookKeyDecision::Swallow);
        assert_eq!(a_close_up, None);
        assert!(!st.swallow_win_up.load(Ordering::SeqCst));
    }

    #[test]
    fn win_plus_key_combos_pass_through_and_recover_from_lock_screen() {
        let st = HookAtomics::new();

        let _ = process_key_event(
            &st, false, true, false, VK_LWIN_U32, false, false, false, false, false,
        );
        let (d_e, a_e) = process_key_event(
            &st, false, true, false, VK_E_U32, false, false, true, false, false,
        );
        assert_eq!(d_e, HookKeyDecision::PassThrough);
        assert_eq!(a_e, None);
        assert!(st.win_combo_used.load(Ordering::SeqCst));

        // Even if Win repeats while held after Win+E, combo flag must remain true.
        let _ = process_key_event(
            &st, false, true, false, VK_LWIN_U32, false, false, true, false, false,
        );
        assert!(st.win_combo_used.load(Ordering::SeqCst));

        let (d_up, a_up) = process_key_event(
            &st, false, false, true, VK_LWIN_U32, false, false, true, false, false,
        );
        assert_eq!(d_up, HookKeyDecision::PassThrough);
        assert_eq!(a_up, None);
        assert!(!st.win_down.load(Ordering::SeqCst));

        // Simulate Win+L where Win Up occurs on Winlogon desktop and never reaches our hook.
        let _ = process_key_event(
            &st, false, true, false, VK_LWIN_U32, false, false, false, false, false,
        );
        let _ = process_key_event(
            &st, false, true, false, VK_L_U32, false, false, true, false, false,
        );
        // After unlock, async_win_down is false on the next Win tap -> self-heals cleanly.
        let (d_post_down, _) = process_key_event(
            &st, false, true, false, VK_LWIN_U32, false, false, false, false, false,
        );
        assert_eq!(d_post_down, HookKeyDecision::PassThrough);
        let (d_post_up, a_post_up) = process_key_event(
            &st, false, false, true, VK_LWIN_U32, false, false, true, false, false,
        );
        assert_eq!(d_post_up, HookKeyDecision::Swallow);
        assert_eq!(
            a_post_up,
            Some(HookAction::SuppressWinAndOpenSearch {
                win_vk: VK_LWIN_U32 as u16,
            })
        );
        st.search_open.store(false, Ordering::SeqCst);

        // Ctrl+Win pre-held modifier passes straight through.
        let (d_cw, a_cw) = process_key_event(
            &st, false, true, false, VK_RWIN_U32, false, false, false, true, false,
        );
        assert_eq!(d_cw, HookKeyDecision::PassThrough);
        assert_eq!(a_cw, None);
        let (d_cw_up, a_cw_up) = process_key_event(
            &st, false, false, true, VK_RWIN_U32, false, false, true, true, false,
        );
        assert_eq!(d_cw_up, HookKeyDecision::PassThrough);
        assert_eq!(a_cw_up, None);
    }

    #[test]
    fn alt_tab_strictly_swallows_all_tab_events_and_commits_on_alt_release() {
        let st = HookAtomics::new();

        // Alt Down tracked in ALT_DOWN
        let (d_alt, a_alt) = process_key_event(
            &st, false, true, false, VK_LMENU_U32, false, false, false, false, false,
        );
        assert_eq!(d_alt, HookKeyDecision::PassThrough);
        assert_eq!(a_alt, None);
        assert!(st.alt_down.load(Ordering::SeqCst));

        // First Tab Down opens/cycles switcher & swallows
        let (d1, a1) = process_key_event(
            &st, false, true, false, VK_TAB_U32, true, true, false, false, false,
        );
        assert_eq!(d1, HookKeyDecision::Swallow);
        assert_eq!(
            a1,
            Some(HookAction::AltTabCycle {
                reverse: false,
                alt_held: true,
                switcher_open: false,
            })
        );
        assert!(st.switcher_active.load(Ordering::SeqCst));

        // Tab Up swallows
        let (d1_up, a1_up) = process_key_event(
            &st, false, false, true, VK_TAB_U32, true, true, false, false, false,
        );
        assert_eq!(d1_up, HookKeyDecision::Swallow);
        assert_eq!(a1_up, None);

        // Shift tracked atomically in hook (zero GetAsyncKeyState snapshot lag)
        let _ = process_key_event(
            &st, false, true, false, VK_LSHIFT.0 as u32, true, true, false, false, false,
        );
        let (d2, a2) = process_key_event(
            &st, false, true, false, VK_TAB_U32, true, true, false, false, false,
        );
        assert_eq!(d2, HookKeyDecision::Swallow);
        assert_eq!(
            a2,
            Some(HookAction::AltTabCycle {
                reverse: true,
                alt_held: true,
                switcher_open: true,
            })
        );
        let _ = process_key_event(
            &st, false, false, true, VK_LSHIFT.0 as u32, true, true, false, false, false,
        );

        let (d_arr_r, a_arr_r) = process_key_event(
            &st, false, true, false, VK_RIGHT_U32, true, true, false, false, false,
        );
        assert_eq!(d_arr_r, HookKeyDecision::Swallow);
        assert_eq!(
            a_arr_r,
            Some(HookAction::AltTabCycle {
                reverse: false,
                alt_held: true,
                switcher_open: true,
            })
        );

        let (d_arr_l, a_arr_l) = process_key_event(
            &st, false, true, false, VK_LEFT_U32, true, true, false, false, false,
        );
        assert_eq!(d_arr_l, HookKeyDecision::Swallow);
        assert_eq!(
            a_arr_l,
            Some(HookAction::AltTabCycle {
                reverse: true,
                alt_held: true,
                switcher_open: true,
            })
        );

        // Alt Up passes through to keep OS Alt state clean and commits on worker thread
        let (d_alt_up, a_alt_up) = process_key_event(
            &st, false, false, true, VK_LMENU_U32, false, false, false, false, false,
        );
        assert_eq!(d_alt_up, HookKeyDecision::PassThrough);
        assert_eq!(a_alt_up, Some(HookAction::AltTabCommit));
        assert!(!st.alt_down.load(Ordering::SeqCst));
        assert!(!st.switcher_active.load(Ordering::SeqCst));

        // Trailing Tab Up released right after Alt Up is still swallowed
        let _ = process_key_event(
            &st, false, true, false, VK_LMENU_U32, false, false, false, false, false,
        );
        let _ = process_key_event(
            &st, false, true, false, VK_TAB_U32, true, true, false, false, false,
        );
        let _ = process_key_event(
            &st, false, false, true, VK_LMENU_U32, false, false, false, false, false,
        );
        let (d_trailing_tab_up, a_trailing_tab_up) = process_key_event(
            &st, false, false, true, VK_TAB_U32, false, false, false, false, false,
        );
        assert_eq!(d_trailing_tab_up, HookKeyDecision::Swallow);
        assert_eq!(a_trailing_tab_up, None);

        // Normal Tab outside switcher passes through cleanly
        let (d_norm_tab, a_norm_tab) = process_key_event(
            &st, false, true, false, VK_TAB_U32, false, false, false, false, false,
        );
        assert_eq!(d_norm_tab, HookKeyDecision::PassThrough);
        assert_eq!(a_norm_tab, None);
    }

    #[test]
    fn sticky_mode_escape_bypass_and_emergency_shortcut_behave_correctly() {
        let st = HookAtomics::new();
        st.alt_down.store(true, Ordering::SeqCst);
        st.switcher_active.store(true, Ordering::SeqCst);
        st.switcher_sticky.store(true, Ordering::SeqCst);

        // Sticky mode keeps switcher open on Alt release, while masking Alt Up on worker
        let (d_sticky, a_sticky) = process_key_event(
            &st, false, false, true, VK_LMENU_U32, false, false, false, false, false,
        );
        assert_eq!(d_sticky, HookKeyDecision::PassThrough);
        assert_eq!(a_sticky, Some(HookAction::InjectAltMask));
        assert!(st.switcher_active.load(Ordering::SeqCst));

        // Tab in sticky mode still swallows and steps switcher
        let (d_sticky_tab, a_sticky_tab) = process_key_event(
            &st, false, true, false, VK_TAB_U32, false, false, false, false, false,
        );
        assert_eq!(d_sticky_tab, HookKeyDecision::Swallow);
        assert_eq!(
            a_sticky_tab,
            Some(HookAction::AltTabCycle {
                reverse: false,
                alt_held: false,
                switcher_open: true,
            })
        );

        // Escape cancels switcher & swallows Esc Down + matching Esc Up
        let (d_esc, a_esc) = process_key_event(
            &st, false, true, false, VK_ESC_U32, false, false, false, false, false,
        );
        assert_eq!(d_esc, HookKeyDecision::Swallow);
        assert_eq!(a_esc, Some(HookAction::AltTabCancel));
        assert!(!st.switcher_active.load(Ordering::SeqCst));

        let (d_esc_up, a_esc_up) = process_key_event(
            &st, false, false, true, VK_ESC_U32, false, false, false, false, false,
        );
        assert_eq!(d_esc_up, HookKeyDecision::Swallow);
        assert_eq!(a_esc_up, None);

        // Fullscreen / disabled hook bypasses everything immediately.
        let (d_fs, a_fs) = process_key_event(
            &st, true, true, false, VK_LWIN_U32, false, false, false, false, false,
        );
        assert_eq!(d_fs, HookKeyDecision::PassThrough);
        assert_eq!(a_fs, None);

        // Ctrl+Alt+Shift+R never gets intercepted.
        let (d_emg, a_emg) = process_key_event(
            &st, false, true, false, VK_R_U32, true, true, false, true, true,
        );
        assert_eq!(d_emg, HookKeyDecision::PassThrough);
        assert_eq!(a_emg, None);
    }

    #[test]
    fn switcher_blur_guard_blocks_reset_while_alt_held_or_in_grace() {
        assert!(should_ignore_switcher_blur(false, false, false));
        assert!(should_ignore_switcher_blur(true, true, false));
        assert!(should_ignore_switcher_blur(true, true, true));
        assert!(should_ignore_switcher_blur(true, false, true));
        // Only dismisses on blur when UI is open, Alt is released, and grace window has elapsed.
        assert!(!should_ignore_switcher_blur(true, false, false));
    }
}
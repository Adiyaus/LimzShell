use std::mem::size_of;
use std::sync::atomic::{AtomicBool, AtomicU16, AtomicU32, AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, SyncSender};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tauri::{AppHandle, Emitter};
use windows::Win32::Foundation::{BOOL, HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{
    GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_HIGHEST,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, SendInput, INPUT, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS,
    KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_CONTROL, VK_DOWN, VK_ESCAPE,
    VK_LCONTROL, VK_LEFT, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_MENU, VK_RCONTROL, VK_RIGHT, VK_RMENU,
    VK_RSHIFT, VK_RWIN, VK_SHIFT, VK_TAB, VK_UP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, EnumWindows, GetClassNameW, GetForegroundWindow, GetMessageW,
    IsWindowVisible, PostMessageW, PostThreadMessageW, SetWindowsHookExW, ShowWindowAsync,
    TranslateMessage, UnhookWindowsHookEx, HHOOK, KBDLLHOOKSTRUCT, LLKHF_ALTDOWN, LLKHF_EXTENDED,
    MSG, SW_HIDE, WH_KEYBOARD_LL, WM_APP, WM_CLOSE, WM_KEYDOWN, WM_KEYUP, WM_QUIT, WM_SYSKEYDOWN,
    WM_SYSKEYUP,
};

#[link(name = "user32")]
extern "system" {
    fn LockWorkStation() -> BOOL;
}

use crate::commands::system::{activate_window_hwnd, collect_running_apps_ordered};
use crate::models::{SwitcherOpenEvent, SwitcherStepEvent};
use crate::os::{taskbar, window_pos};

pub const SEARCH_OPEN_EVENT: &str = "search-open";
pub const SEARCH_CLOSE_EVENT: &str = "search-close";
pub const SWITCHER_OPEN_EVENT: &str = "switcher-open";
pub const SWITCHER_STEP_EVENT: &str = "switcher-step";
pub const SWITCHER_COMMIT_EVENT: &str = "switcher-commit";
pub const SWITCHER_CANCEL_EVENT: &str = "switcher-cancel";

/// Benign unassigned virtual key (`0xE8`) used only to suppress Alt menu-bar focus without touching modifiers.
const MASK_VK_BENIGN: u16 = 0xE8;
/// Reserved unassigned virtual key (`0xFF`) sent on solo Win tap so Windows clears its Start Menu gesture latch.
const MASK_VK_WIN_DUMMY: u16 = 0xFF;
/// Magic `dwExtraInfo` tag identifying synthetic inputs emitted by LimzShell itself (prevents hook recursion without blocking third-party remappers).
pub const LIMZSHELL_INJECTED_EXTRA_INFO: usize = 0x4C5A_4B42;
const WM_APP_REHOOK: u32 = WM_APP + 10;
pub const REHOOK_REASON_RESUME: usize = 1;
pub const REHOOK_REASON_UNLOCK: usize = 2;
const VK_L_KEY: u32 = 0x4C;
const HOOK_CHANNEL_CAPACITY: usize = 128;
const ALT_RELEASE_POLL_INTERVAL_MS: u64 = 40;
const ALT_RELEASE_CONFIRM_DELAY_MS: u64 = 15;
const SWITCHER_BLUR_GRACE_MS: u64 = 250;
const SEARCH_BLUR_GRACE_MS: u64 = 200;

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
    pub win_held: AtomicBool,
    pub win_replayed: AtomicBool,
    pub win_vk_code: AtomicU16,
    pub alt_down: AtomicBool,
    pub shift_down: AtomicBool,
    pub ctrl_down: AtomicBool,
    pub switcher_active: AtomicBool,
    pub switcher_ui_open: AtomicBool,
    pub switcher_sticky: AtomicBool,
    pub switcher_opened_at_ms: AtomicU64,
    pub search_open: AtomicBool,
    pub search_opened_at_ms: AtomicU64,
    pub swallow_next_tab_up: AtomicBool,
    pub swallow_next_esc_up: AtomicBool,
}

impl HookAtomics {
    pub const fn new() -> Self {
        Self {
            win_held: AtomicBool::new(false),
            win_replayed: AtomicBool::new(false),
            win_vk_code: AtomicU16::new(0),
            alt_down: AtomicBool::new(false),
            shift_down: AtomicBool::new(false),
            ctrl_down: AtomicBool::new(false),
            switcher_active: AtomicBool::new(false),
            switcher_ui_open: AtomicBool::new(false),
            switcher_sticky: AtomicBool::new(false),
            switcher_opened_at_ms: AtomicU64::new(0),
            search_open: AtomicBool::new(false),
            search_opened_at_ms: AtomicU64::new(0),
            swallow_next_tab_up: AtomicBool::new(false),
            swallow_next_esc_up: AtomicBool::new(false),
        }
    }

    pub fn reset_transient_keys(&self) {
        self.win_held.store(false, Ordering::SeqCst);
        self.win_replayed.store(false, Ordering::SeqCst);
        self.win_vk_code.store(0, Ordering::SeqCst);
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
        self.search_opened_at_ms.store(0, Ordering::SeqCst);
    }
}

impl Default for HookAtomics {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HookAction {
    OpenSearch,
    CloseSearch,
    ReplayWinCombo {
        win_vk: u16,
        key_vk: u16,
        scan_code: u16,
        extended: bool,
    },
    LockWorkstation,
    AltTabCycle {
        reverse: bool,
        alt_held: bool,
        switcher_open: bool,
    },
    AltTabCommit,
    AltTabCancel,
    InjectAltMask,
    HardwareOsdSweep,
    #[cfg(debug_assertions)]
    BypassTelemetry {
        key: &'static str,
        fullscreen: bool,
        enabled: bool,
    },
    #[cfg(debug_assertions)]
    SlowCallbackWarning {
        elapsed_ms: u64,
        vk: u32,
    },
    Shutdown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HookKeyDecision {
    PassThrough,
    Swallow,
}

/// Lock-free `WH_KEYBOARD_LL` state machine operating purely on `AtomicBool`/`AtomicU16` flags.
#[allow(clippy::too_many_arguments)]
pub fn process_key_event(
    state: &HookAtomics,
    bypass: bool,
    is_down: bool,
    is_up: bool,
    vk: u32,
    scan_code: u16,
    extended: bool,
    llkhf_altdown: bool,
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
    if !is_alt && state.alt_down.load(Ordering::SeqCst) && !llkhf_altdown {
        state.alt_down.store(false, Ordering::SeqCst);
    }

    if is_win {
        if is_down {
            let ctrl_now = state.ctrl_down.load(Ordering::SeqCst);
            let alt_now = state.alt_down.load(Ordering::SeqCst) || llkhf_altdown;
            if ctrl_now || alt_now {
                return (HookKeyDecision::PassThrough, None);
            }
            if state.win_replayed.load(Ordering::SeqCst) {
                return (HookKeyDecision::PassThrough, None);
            }
            state.win_held.store(true, Ordering::SeqCst);
            state.win_vk_code.store(vk as u16, Ordering::SeqCst);
            state.win_replayed.store(false, Ordering::SeqCst);
            return (HookKeyDecision::Swallow, None);
        }

        if is_up {
            if state.win_held.swap(false, Ordering::SeqCst) {
                state.win_vk_code.store(0, Ordering::SeqCst);
                if !state.win_replayed.swap(false, Ordering::SeqCst) {
                    if state.switcher_active.swap(false, Ordering::SeqCst) {
                        state.switcher_sticky.store(false, Ordering::SeqCst);
                    }
                    let was_open = state.search_open.fetch_xor(true, Ordering::SeqCst);
                    let action = if was_open {
                        HookAction::CloseSearch
                    } else {
                        HookAction::OpenSearch
                    };
                    return (HookKeyDecision::Swallow, Some(action));
                }
            }
            return (HookKeyDecision::PassThrough, None);
        }

        return (HookKeyDecision::PassThrough, None);
    }

    // Update modifier atomics before deferred Win-combo checks so combos like Win+Shift+S keep shift_down accurate.
    if is_shift {
        if is_down {
            state.shift_down.store(true, Ordering::SeqCst);
        } else if is_up {
            state.shift_down.store(false, Ordering::SeqCst);
        }
    } else if is_ctrl {
        if is_down {
            state.ctrl_down.store(true, Ordering::SeqCst);
        } else if is_up {
            state.ctrl_down.store(false, Ordering::SeqCst);
        }
    } else if is_alt {
        if is_down {
            state.alt_down.store(true, Ordering::SeqCst);
        } else if is_up {
            // Keep Alt tracked if the opposite physical Alt key is still held down.
            if llkhf_altdown {
                return (HookKeyDecision::PassThrough, None);
            }
            state.alt_down.store(false, Ordering::SeqCst);
            if state.switcher_active.load(Ordering::SeqCst) {
                if !state.switcher_sticky.load(Ordering::SeqCst) {
                    state.switcher_active.store(false, Ordering::SeqCst);
                    return (HookKeyDecision::PassThrough, Some(HookAction::AltTabCommit));
                }
                return (
                    HookKeyDecision::PassThrough,
                    Some(HookAction::InjectAltMask),
                );
            }
            return (HookKeyDecision::PassThrough, None);
        }
    }

    // First non-Win KeyDown while Win is held triggers Win+L direct lock or deferred atomic combo replay.
    if is_down
        && state.win_held.load(Ordering::SeqCst)
        && !state.win_replayed.load(Ordering::SeqCst)
    {
        state.search_open.store(false, Ordering::SeqCst);
        if vk == VK_L_KEY {
            state.win_held.store(false, Ordering::SeqCst);
            state.win_replayed.store(false, Ordering::SeqCst);
            state.win_vk_code.store(0, Ordering::SeqCst);
            return (HookKeyDecision::Swallow, Some(HookAction::LockWorkstation));
        }
        state.win_replayed.store(true, Ordering::SeqCst);
        let stored_win = state.win_vk_code.load(Ordering::SeqCst);
        let win_vk = if stored_win != 0 {
            stored_win
        } else {
            VK_LWIN.0
        };
        return (
            HookKeyDecision::Swallow,
            Some(HookAction::ReplayWinCombo {
                win_vk,
                key_vk: vk as u16,
                scan_code,
                extended,
            }),
        );
    }

    if is_shift || is_ctrl || is_alt {
        return (HookKeyDecision::PassThrough, None);
    }

    let alt_held = state.alt_down.load(Ordering::SeqCst) || llkhf_altdown;
    let switcher_open = state.switcher_active.load(Ordering::SeqCst);

    // Strictly swallow all Tab events (Down, repeat, and Up) while Alt is held or switcher is active.
    if vk == VK_TAB.0 as u32 {
        if (!state.win_held.load(Ordering::SeqCst) && alt_held) || switcher_open {
            if is_down {
                let reverse = state.shift_down.load(Ordering::SeqCst);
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

pub fn should_ignore_injected_event(dw_extra_info: usize) -> bool {
    dw_extra_info == LIMZSHELL_INJECTED_EXTRA_INFO
}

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
    switcher_backend().lock().ok().and_then(|mut guard| {
        let hwnd = guard.selected_hwnd;
        *guard = SwitcherBackendState::default();
        hwnd
    })
}

fn reset_switcher_atomics_for_commit(state: &HookAtomics, alt_physically_down: bool) -> bool {
    let was_open = state.switcher_ui_open.swap(false, Ordering::SeqCst);
    state.switcher_active.store(false, Ordering::SeqCst);
    state.switcher_sticky.store(false, Ordering::SeqCst);
    state.switcher_opened_at_ms.store(0, Ordering::SeqCst);
    if !alt_physically_down {
        state.alt_down.store(false, Ordering::SeqCst);
    }
    state.swallow_next_tab_up.store(false, Ordering::SeqCst);
    state.swallow_next_esc_up.store(false, Ordering::SeqCst);
    was_open
}

fn commit_and_close_switcher(app: &AppHandle, source: &str) {
    let was_open = reset_switcher_atomics_for_commit(&HOOK_STATE, is_any_alt_physically_down());

    let target_hwnd = take_switcher_selected_hwnd();
    if !was_open && target_hwnd.is_none() {
        return;
    }

    inject_benign_alt_mask_key();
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

pub fn is_native_task_switching_window(class_name: &str, title: &str) -> bool {
    if class_name == "MultitaskingViewFrame" {
        return true;
    }
    class_name == "XamlExplorerHostIslandWindow"
        && title.to_ascii_lowercase().contains("task switching")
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

/// Closes both Search and Switcher states inside `bottom-dock` (never hides `bottom-dock`).
pub fn close_all_overlays(app: &AppHandle) {
    HOOK_STATE.reset_all();
    clear_switcher_backend_state();

    let _ = app.emit_to("bottom-dock", SEARCH_CLOSE_EVENT, ());
    let _ = app.emit_to("bottom-dock", SWITCHER_CANCEL_EVENT, ());
    taskbar::sync_overlay_autohide_override(app);
}

pub fn is_search_overlay_open() -> bool {
    HOOK_STATE.search_open.load(Ordering::SeqCst)
}

pub fn is_switcher_ui_open() -> bool {
    HOOK_STATE.switcher_ui_open.load(Ordering::SeqCst)
}

pub fn is_center_overlay_active() -> bool {
    is_search_overlay_open() || is_switcher_ui_open()
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BottomDockBlurAction {
    CloseSearch,
    CancelSwitcher,
}

pub fn resolve_bottom_dock_blur_action(
    search_open: bool,
    search_in_grace: bool,
    switcher_open: bool,
    switcher_alt_held: bool,
    switcher_in_grace: bool,
) -> Option<BottomDockBlurAction> {
    if search_open {
        return if should_ignore_search_blur(true, search_in_grace) {
            None
        } else {
            Some(BottomDockBlurAction::CloseSearch)
        };
    }
    if switcher_open {
        return if should_ignore_switcher_blur(true, switcher_alt_held, switcher_in_grace) {
            None
        } else {
            Some(BottomDockBlurAction::CancelSwitcher)
        };
    }
    None
}

/// Guards `WindowEvent::Focused(false)` on `bottom-dock` so idle/side-island blurs never touch hook state.
pub fn handle_bottom_dock_blur(app: &AppHandle) {
    match resolve_bottom_dock_blur_action(
        is_search_overlay_open(),
        is_within_search_open_grace(),
        is_switcher_ui_open(),
        is_switcher_alt_held(),
        is_within_switcher_open_grace(),
    ) {
        Some(BottomDockBlurAction::CloseSearch) => dismiss_search_on_blur(app),
        Some(BottomDockBlurAction::CancelSwitcher) => dismiss_switcher_on_blur(app),
        None => {}
    }
}

pub fn set_search_overlay_open(open: bool) {
    HOOK_STATE.search_open.store(open, Ordering::SeqCst);
    if open {
        HOOK_STATE
            .search_opened_at_ms
            .store(current_epoch_ms(), Ordering::SeqCst);
    } else {
        HOOK_STATE.search_opened_at_ms.store(0, Ordering::SeqCst);
    }
}

pub fn should_ignore_search_blur(search_open: bool, within_open_grace: bool) -> bool {
    !search_open || within_open_grace
}

pub fn is_within_search_open_grace() -> bool {
    let opened = HOOK_STATE.search_opened_at_ms.load(Ordering::SeqCst);
    opened != 0 && current_epoch_ms().saturating_sub(opened) < SEARCH_BLUR_GRACE_MS
}

/// Collapses Search inside `bottom-dock` on blur ONLY after the ~200ms post-open grace window elapses.
pub fn dismiss_search_on_blur(app: &AppHandle) {
    let search_open = HOOK_STATE.search_open.load(Ordering::SeqCst);
    if should_ignore_search_blur(search_open, is_within_search_open_grace()) {
        return;
    }
    set_search_overlay_open(false);
    let _ = app.emit_to("bottom-dock", SEARCH_CLOSE_EVENT, ());
    taskbar::sync_overlay_autohide_override(app);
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

/// Collapses Switcher inside `bottom-dock` on blur ONLY after Alt is released and open grace has elapsed.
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
    let _ = app.emit_to("bottom-dock", SWITCHER_CANCEL_EVENT, ());
    taskbar::sync_overlay_autohide_override(app);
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
        .map_err(|e| {
            HOOK_STARTED.store(false, Ordering::SeqCst);
            format!("failed to spawn WH_KEYBOARD_LL thread: {e}")
        })?;

    Ok(())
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
    const VK_S_U32: u32 = 0x53;

    #[test]
    fn standalone_win_tap_and_rapid_double_tap_swallow_100_percent() {
        assert_eq!(MASK_VK_BENIGN, 0xE8);
        let st = HookAtomics::new();

        // Tap 1 (Search closed -> open): BOTH Win Down (plus repeat) & Win Up strictly swallow.
        let (d1, a1) = process_key_event(&st, false, true, false, VK_LWIN_U32, 0x5B, true, false);
        assert_eq!(d1, HookKeyDecision::Swallow);
        assert_eq!(a1, None);
        assert!(st.win_held.load(Ordering::SeqCst));
        assert!(!st.win_replayed.load(Ordering::SeqCst));
        assert_eq!(st.win_vk_code.load(Ordering::SeqCst), VK_LWIN.0);

        let (d_rep, a_rep) =
            process_key_event(&st, false, true, false, VK_LWIN_U32, 0x5B, true, false);
        assert_eq!(d_rep, HookKeyDecision::Swallow);
        assert_eq!(a_rep, None);

        let (d2, a2) = process_key_event(&st, false, false, true, VK_LWIN_U32, 0x5B, true, false);
        assert_eq!(d2, HookKeyDecision::Swallow);
        assert_eq!(a2, Some(HookAction::OpenSearch));
        assert!(st.search_open.load(Ordering::SeqCst));
        assert!(!st.win_held.load(Ordering::SeqCst));
        assert!(!st.win_replayed.load(Ordering::SeqCst));

        // Tap 2 (Search open -> close): BOTH Win Down (plus repeat) & Win Up strictly swallow.
        assert_eq!(SEARCH_CLOSE_EVENT, "search-close");
        let (d_close_down, a_close_down) =
            process_key_event(&st, false, true, false, VK_LWIN_U32, 0x5B, true, false);
        assert_eq!(d_close_down, HookKeyDecision::Swallow);
        assert_eq!(a_close_down, None);

        let (d_close_rep, a_close_rep) =
            process_key_event(&st, false, true, false, VK_LWIN_U32, 0x5B, true, false);
        assert_eq!(d_close_rep, HookKeyDecision::Swallow);
        assert_eq!(a_close_rep, None);

        let (d_close_up, a_close_up) =
            process_key_event(&st, false, false, true, VK_LWIN_U32, 0x5B, true, false);
        assert_eq!(d_close_up, HookKeyDecision::Swallow);
        assert_eq!(a_close_up, Some(HookAction::CloseSearch));
        assert!(!st.search_open.load(Ordering::SeqCst));
        assert!(!st.win_held.load(Ordering::SeqCst));

        // Rapid double-tap spam: open -> close -> open -> close with zero OS leaks.
        for expected in [true, false, true, false] {
            let (dd, ad) =
                process_key_event(&st, false, true, false, VK_LWIN_U32, 0x5B, true, false);
            assert_eq!(dd, HookKeyDecision::Swallow);
            assert_eq!(ad, None);

            let (du, au) =
                process_key_event(&st, false, false, true, VK_LWIN_U32, 0x5B, true, false);
            assert_eq!(du, HookKeyDecision::Swallow);
            assert_eq!(
                au,
                Some(if expected {
                    HookAction::OpenSearch
                } else {
                    HookAction::CloseSearch
                })
            );
            assert_eq!(st.search_open.load(Ordering::SeqCst), expected);
        }
    }

    #[test]
    fn win_combos_replay_atomically_handle_win_l_and_ctrl_win_left() {
        let st = HookAtomics::new();

        // 1) Win+E: Win Down swallowed -> E Down swallowed + ReplayWinCombo -> E Up & Win Up pass through.
        assert_eq!(
            process_key_event(&st, false, true, false, VK_LWIN_U32, 0x5B, true, false),
            (HookKeyDecision::Swallow, None)
        );
        assert_eq!(
            process_key_event(&st, false, true, false, VK_E_U32, 0x12, false, false),
            (
                HookKeyDecision::Swallow,
                Some(HookAction::ReplayWinCombo {
                    win_vk: VK_LWIN.0,
                    key_vk: VK_E_U32 as u16,
                    scan_code: 0x12,
                    extended: false,
                })
            )
        );
        assert!(st.win_replayed.load(Ordering::SeqCst));
        // Win repeat during combo passes through.
        assert_eq!(
            process_key_event(&st, false, true, false, VK_LWIN_U32, 0x5B, true, false),
            (HookKeyDecision::PassThrough, None)
        );
        assert_eq!(
            process_key_event(&st, false, false, true, VK_E_U32, 0x12, false, false),
            (HookKeyDecision::PassThrough, None)
        );
        assert_eq!(
            process_key_event(&st, false, false, true, VK_LWIN_U32, 0x5B, true, false),
            (HookKeyDecision::PassThrough, None)
        );
        assert!(!st.win_held.load(Ordering::SeqCst));
        assert!(!st.win_replayed.load(Ordering::SeqCst));

        // 2) Win+Shift+S: Shift Down replays Win+Shift atomically, then S passes through cleanly.
        assert_eq!(
            process_key_event(&st, false, true, false, VK_LWIN_U32, 0x5B, true, false),
            (HookKeyDecision::Swallow, None)
        );
        assert_eq!(
            process_key_event(
                &st,
                false,
                true,
                false,
                VK_LSHIFT.0 as u32,
                0x2A,
                false,
                false
            ),
            (
                HookKeyDecision::Swallow,
                Some(HookAction::ReplayWinCombo {
                    win_vk: VK_LWIN.0,
                    key_vk: VK_LSHIFT.0,
                    scan_code: 0x2A,
                    extended: false,
                })
            )
        );
        assert!(st.shift_down.load(Ordering::SeqCst));
        assert!(st.win_replayed.load(Ordering::SeqCst));
        assert_eq!(
            process_key_event(&st, false, true, false, VK_S_U32, 0x1F, false, false),
            (HookKeyDecision::PassThrough, None)
        );
        assert_eq!(
            process_key_event(&st, false, false, true, VK_S_U32, 0x1F, false, false),
            (HookKeyDecision::PassThrough, None)
        );
        assert_eq!(
            process_key_event(
                &st,
                false,
                false,
                true,
                VK_LSHIFT.0 as u32,
                0x2A,
                false,
                false
            ),
            (HookKeyDecision::PassThrough, None)
        );
        assert!(!st.shift_down.load(Ordering::SeqCst));
        assert_eq!(
            process_key_event(&st, false, false, true, VK_LWIN_U32, 0x5B, true, false),
            (HookKeyDecision::PassThrough, None)
        );

        // 3) Win+Left (extended arrow) preserves extended=true and repeats pass through.
        assert_eq!(
            process_key_event(&st, false, true, false, VK_LWIN_U32, 0x5B, true, false),
            (HookKeyDecision::Swallow, None)
        );
        assert_eq!(
            process_key_event(&st, false, true, false, VK_LEFT_U32, 0x4B, true, false),
            (
                HookKeyDecision::Swallow,
                Some(HookAction::ReplayWinCombo {
                    win_vk: VK_LWIN.0,
                    key_vk: VK_LEFT.0,
                    scan_code: 0x4B,
                    extended: true,
                })
            )
        );
        assert_eq!(
            process_key_event(&st, false, true, false, VK_LEFT_U32, 0x4B, true, false),
            (HookKeyDecision::PassThrough, None)
        );
        assert_eq!(
            process_key_event(&st, false, false, true, VK_LWIN_U32, 0x5B, true, false),
            (HookKeyDecision::PassThrough, None)
        );

        // 4) Win+L: swallows Win Down & L Down, emits LockWorkstation, and resets state for post-unlock tap.
        assert_eq!(
            process_key_event(&st, false, true, false, VK_LWIN_U32, 0x5B, true, false),
            (HookKeyDecision::Swallow, None)
        );
        assert_eq!(
            process_key_event(&st, false, true, false, VK_L_U32, 0x26, false, false),
            (HookKeyDecision::Swallow, Some(HookAction::LockWorkstation))
        );
        assert!(!st.win_held.load(Ordering::SeqCst));
        assert!(!st.win_replayed.load(Ordering::SeqCst));

        // Next Win solo tap after unlock works cleanly without needing lost Win Up.
        assert_eq!(
            process_key_event(&st, false, true, false, VK_LWIN_U32, 0x5B, true, false),
            (HookKeyDecision::Swallow, None)
        );
        assert_eq!(
            process_key_event(&st, false, false, true, VK_LWIN_U32, 0x5B, true, false),
            (HookKeyDecision::Swallow, Some(HookAction::OpenSearch))
        );
        st.search_open.store(false, Ordering::SeqCst);

        // 5) Ctrl+Win+Left: pre-held Ctrl passes Win Down, Left, and Win Up straight through.
        assert_eq!(
            process_key_event(
                &st,
                false,
                true,
                false,
                VK_LCONTROL.0 as u32,
                0x1D,
                false,
                false
            ),
            (HookKeyDecision::PassThrough, None)
        );
        assert!(st.ctrl_down.load(Ordering::SeqCst));
        assert_eq!(
            process_key_event(&st, false, true, false, VK_RWIN_U32, 0x5C, true, false),
            (HookKeyDecision::PassThrough, None)
        );
        assert!(!st.win_held.load(Ordering::SeqCst));
        assert_eq!(
            process_key_event(&st, false, true, false, VK_LEFT_U32, 0x4B, true, false),
            (HookKeyDecision::PassThrough, None)
        );
        assert_eq!(
            process_key_event(&st, false, false, true, VK_LEFT_U32, 0x4B, true, false),
            (HookKeyDecision::PassThrough, None)
        );
        assert_eq!(
            process_key_event(&st, false, false, true, VK_RWIN_U32, 0x5C, true, false),
            (HookKeyDecision::PassThrough, None)
        );
        assert_eq!(
            process_key_event(
                &st,
                false,
                false,
                true,
                VK_LCONTROL.0 as u32,
                0x1D,
                false,
                false
            ),
            (HookKeyDecision::PassThrough, None)
        );
        assert!(!st.ctrl_down.load(Ordering::SeqCst));
        assert!(!st.search_open.load(Ordering::SeqCst));
    }

    #[test]
    fn alt_tab_strictly_swallows_all_tab_events_and_commits_on_alt_release() {
        let st = HookAtomics::new();

        // Alt Down tracked in alt_down
        let (d_alt, a_alt) =
            process_key_event(&st, false, true, false, VK_LMENU_U32, 0x38, false, true);
        assert_eq!(d_alt, HookKeyDecision::PassThrough);
        assert_eq!(a_alt, None);
        assert!(st.alt_down.load(Ordering::SeqCst));

        // First Tab Down opens/cycles switcher & swallows
        let (d1, a1) = process_key_event(&st, false, true, false, VK_TAB_U32, 0x0F, false, true);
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
        let (d1_up, a1_up) =
            process_key_event(&st, false, false, true, VK_TAB_U32, 0x0F, false, true);
        assert_eq!(d1_up, HookKeyDecision::Swallow);
        assert_eq!(a1_up, None);

        // Shift tracked atomically in hook (zero GetAsyncKeyState snapshot lag)
        let _ = process_key_event(
            &st,
            false,
            true,
            false,
            VK_LSHIFT.0 as u32,
            0x2A,
            false,
            true,
        );
        let (d2, a2) = process_key_event(&st, false, true, false, VK_TAB_U32, 0x0F, false, true);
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
            &st,
            false,
            false,
            true,
            VK_LSHIFT.0 as u32,
            0x2A,
            false,
            true,
        );

        let (d_arr_r, a_arr_r) =
            process_key_event(&st, false, true, false, VK_RIGHT_U32, 0x4D, true, true);
        assert_eq!(d_arr_r, HookKeyDecision::Swallow);
        assert_eq!(
            a_arr_r,
            Some(HookAction::AltTabCycle {
                reverse: false,
                alt_held: true,
                switcher_open: true,
            })
        );

        let (d_arr_l, a_arr_l) =
            process_key_event(&st, false, true, false, VK_LEFT_U32, 0x4B, true, true);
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
        let (d_alt_up, a_alt_up) =
            process_key_event(&st, false, false, true, VK_LMENU_U32, 0x38, false, false);
        assert_eq!(d_alt_up, HookKeyDecision::PassThrough);
        assert_eq!(a_alt_up, Some(HookAction::AltTabCommit));
        assert!(!st.alt_down.load(Ordering::SeqCst));
        assert!(!st.switcher_active.load(Ordering::SeqCst));

        // Trailing Tab Up released right after Alt Up is still swallowed
        let _ = process_key_event(&st, false, true, false, VK_LMENU_U32, 0x38, false, true);
        let _ = process_key_event(&st, false, true, false, VK_TAB_U32, 0x0F, false, true);
        let _ = process_key_event(&st, false, false, true, VK_LMENU_U32, 0x38, false, false);
        let (d_trailing_tab_up, a_trailing_tab_up) =
            process_key_event(&st, false, false, true, VK_TAB_U32, 0x0F, false, false);
        assert_eq!(d_trailing_tab_up, HookKeyDecision::Swallow);
        assert_eq!(a_trailing_tab_up, None);

        // Normal Tab outside switcher passes through cleanly
        let (d_norm_tab, a_norm_tab) =
            process_key_event(&st, false, true, false, VK_TAB_U32, 0x0F, false, false);
        assert_eq!(d_norm_tab, HookKeyDecision::PassThrough);
        assert_eq!(a_norm_tab, None);

        // UIPI self-heal: stale alt_down heals immediately when !llkhf_altdown on non-Alt key.
        st.alt_down.store(true, Ordering::SeqCst);
        let _ = process_key_event(&st, false, true, false, VK_E_U32, 0x12, false, false);
        assert!(!st.alt_down.load(Ordering::SeqCst));
    }

    #[test]
    fn sticky_mode_escape_bypass_and_emergency_shortcut_behave_correctly() {
        let st = HookAtomics::new();
        st.alt_down.store(true, Ordering::SeqCst);
        st.switcher_active.store(true, Ordering::SeqCst);
        st.switcher_sticky.store(true, Ordering::SeqCst);

        // Sticky mode keeps switcher open on Alt release, while masking Alt Up on worker
        let (d_sticky, a_sticky) =
            process_key_event(&st, false, false, true, VK_LMENU_U32, 0x38, false, false);
        assert_eq!(d_sticky, HookKeyDecision::PassThrough);
        assert_eq!(a_sticky, Some(HookAction::InjectAltMask));
        assert!(st.switcher_active.load(Ordering::SeqCst));

        // Tab in sticky mode still swallows and steps switcher
        let (d_sticky_tab, a_sticky_tab) =
            process_key_event(&st, false, true, false, VK_TAB_U32, 0x0F, false, false);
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
        let (d_esc, a_esc) =
            process_key_event(&st, false, true, false, VK_ESC_U32, 0x01, false, false);
        assert_eq!(d_esc, HookKeyDecision::Swallow);
        assert_eq!(a_esc, Some(HookAction::AltTabCancel));
        assert!(!st.switcher_active.load(Ordering::SeqCst));

        let (d_esc_up, a_esc_up) =
            process_key_event(&st, false, false, true, VK_ESC_U32, 0x01, false, false);
        assert_eq!(d_esc_up, HookKeyDecision::Swallow);
        assert_eq!(a_esc_up, None);

        // Fullscreen / disabled hook bypasses everything immediately.
        let (d_fs, a_fs) =
            process_key_event(&st, true, true, false, VK_LWIN_U32, 0x5B, true, false);
        assert_eq!(d_fs, HookKeyDecision::PassThrough);
        assert_eq!(a_fs, None);

        // Ctrl+Alt+Shift+R never gets intercepted.
        st.ctrl_down.store(true, Ordering::SeqCst);
        st.shift_down.store(true, Ordering::SeqCst);
        st.alt_down.store(true, Ordering::SeqCst);
        let (d_emg, a_emg) =
            process_key_event(&st, false, true, false, VK_R_U32, 0x13, false, true);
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

    #[test]
    fn search_blur_guard_blocks_instant_blur_within_open_grace() {
        assert!(should_ignore_search_blur(false, false));
        assert!(should_ignore_search_blur(true, true));
        assert!(!should_ignore_search_blur(true, false));
    }

    #[test]
    fn bottom_dock_blur_guard_protects_grace_alt_held_and_idle_islands() {
        // Idle dock / Left & Right islands never touch hook state on blur.
        assert_eq!(
            resolve_bottom_dock_blur_action(false, false, false, false, false),
            None
        );
        // Search within 200ms open grace stays open; after grace -> CloseSearch.
        assert_eq!(
            resolve_bottom_dock_blur_action(true, true, false, false, false),
            None
        );
        assert_eq!(
            resolve_bottom_dock_blur_action(true, false, false, false, false),
            Some(BottomDockBlurAction::CloseSearch)
        );
        // Switcher while Alt is held or within 250ms grace stays open; after both -> CancelSwitcher.
        assert_eq!(
            resolve_bottom_dock_blur_action(false, false, true, true, false),
            None
        );
        assert_eq!(
            resolve_bottom_dock_blur_action(false, false, true, false, true),
            None
        );
        assert_eq!(
            resolve_bottom_dock_blur_action(false, false, true, false, false),
            Some(BottomDockBlurAction::CancelSwitcher)
        );
    }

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

    #[test]
    fn reset_switcher_atomics_for_commit_preserves_re_pressed_alt_down() {
        let st = HookAtomics::new();
        st.switcher_ui_open.store(true, Ordering::SeqCst);
        st.switcher_active.store(true, Ordering::SeqCst);
        st.switcher_sticky.store(true, Ordering::SeqCst);
        st.switcher_opened_at_ms.store(1234, Ordering::SeqCst);
        st.alt_down.store(true, Ordering::SeqCst);
        st.swallow_next_tab_up.store(true, Ordering::SeqCst);
        st.swallow_next_esc_up.store(true, Ordering::SeqCst);

        // User already pressed Alt again for the next Alt+Tab before worker finished committing.
        assert!(reset_switcher_atomics_for_commit(&st, true));
        assert!(st.alt_down.load(Ordering::SeqCst));
        assert!(!st.switcher_ui_open.load(Ordering::SeqCst));
        assert!(!st.switcher_active.load(Ordering::SeqCst));
        assert!(!st.switcher_sticky.load(Ordering::SeqCst));
        assert_eq!(st.switcher_opened_at_ms.load(Ordering::SeqCst), 0);
        assert!(!st.swallow_next_tab_up.load(Ordering::SeqCst));
        assert!(!st.swallow_next_esc_up.load(Ordering::SeqCst));

        // Normal release (Alt not physically held) clears alt_down cleanly.
        st.switcher_ui_open.store(true, Ordering::SeqCst);
        st.alt_down.store(true, Ordering::SeqCst);
        assert!(reset_switcher_atomics_for_commit(&st, false));
        assert!(!st.alt_down.load(Ordering::SeqCst));
    }

    #[test]
    fn dw_extra_info_filters_only_limzshell_inputs_and_preserves_alt_up_with_opposite_alt() {
        assert!(should_ignore_injected_event(LIMZSHELL_INJECTED_EXTRA_INFO));
        assert!(!should_ignore_injected_event(0));
        assert!(!should_ignore_injected_event(0xDEAD_BEEF));
        assert_eq!(MASK_VK_WIN_DUMMY, 0xFF);

        // Post-UAC recovery: Tab with LLKHF_ALTDOWN activates switcher even if Alt Down was dropped.
        let st = HookAtomics::new();
        assert_eq!(
            process_key_event(&st, false, true, false, VK_TAB_U32, 0x0F, false, true),
            (
                HookKeyDecision::Swallow,
                Some(HookAction::AltTabCycle {
                    reverse: false,
                    alt_held: true,
                    switcher_open: false,
                })
            )
        );
        // Releasing Left Alt while Right Alt stays held (llkhf_altdown=true) must not commit early.
        assert_eq!(
            process_key_event(&st, false, false, true, VK_LMENU_U32, 0x38, false, true),
            (HookKeyDecision::PassThrough, None)
        );
        assert!(st.alt_down.load(Ordering::SeqCst));
        assert!(st.switcher_active.load(Ordering::SeqCst));
        // Releasing the last Alt (llkhf_altdown=false) commits cleanly.
        assert_eq!(
            process_key_event(&st, false, false, true, VK_LMENU_U32, 0x38, false, false),
            (HookKeyDecision::PassThrough, Some(HookAction::AltTabCommit))
        );
    }

    #[test]
    fn native_task_switching_matcher_targets_only_switcher_overlays() {
        assert!(is_native_task_switching_window("MultitaskingViewFrame", ""));
        assert!(is_native_task_switching_window(
            "XamlExplorerHostIslandWindow",
            "Task Switching"
        ));
        assert!(!is_native_task_switching_window(
            "XamlExplorerHostIslandWindow",
            "Start"
        ));
        assert!(!is_native_task_switching_window(
            "XamlExplorerHostIslandWindow",
            "Search"
        ));
        assert!(!is_native_task_switching_window(
            "Chrome_WidgetWin_1",
            "Task Switching"
        ));
    }
}

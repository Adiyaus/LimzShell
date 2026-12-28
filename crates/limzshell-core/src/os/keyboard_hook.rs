use std::mem::size_of;
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::sync::atomic::{AtomicBool, AtomicU16, AtomicU32, Ordering};
use std::sync::{mpsc, Arc, OnceLock};

use windows::Win32::Foundation::{HINSTANCE, HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Threading::{
    GetCurrentThread, GetCurrentThreadId, SetThreadPriority, CREATE_NO_WINDOW,
    THREAD_PRIORITY_HIGHEST,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYBD_EVENT_FLAGS,
    KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_CONTROL, VK_DELETE, VK_ESCAPE,
    VK_LCONTROL, VK_LMENU, VK_LSHIFT, VK_LWIN, VK_MENU, VK_RCONTROL, VK_RMENU, VK_RSHIFT, VK_RWIN,
    VK_SHIFT, VK_TAB,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CallNextHookEx, DispatchMessageW, GetMessageW, PostThreadMessageW, SetWindowsHookExW,
    TranslateMessage, UnhookWindowsHookEx, HHOOK, KBDLLHOOKSTRUCT, LLKHF_ALTDOWN, LLKHF_EXTENDED,
    MSG, WH_KEYBOARD_LL, WM_KEYDOWN, WM_KEYUP, WM_QUIT, WM_SYSKEYDOWN, WM_SYSKEYUP,
};

use crate::events::{ShellEvent, ShellEventSink};

pub const LIMZSHELL_INJECTED_EXTRA_INFO: usize = 0x4C5A_4B42;
const MASK_VK_BENIGN: u16 = 0xE8;
const MASK_VK_WIN_DUMMY: u16 = 0xFF;
const VK_L_KEY: u32 = 0x4C;
const HOOK_CHANNEL_CAPACITY: usize = 64;

static HOOK_STARTED: AtomicBool = AtomicBool::new(false);
static HOOK_THREAD_ID: AtomicU32 = AtomicU32::new(0);
static INTERCEPT_WIN_KEY: AtomicBool = AtomicBool::new(true);
static INTERCEPT_ALT_TAB: AtomicBool = AtomicBool::new(true);
static FULLSCREEN_BYPASS: AtomicBool = AtomicBool::new(false);
static HOOK_STATE: CoreHookAtomics = CoreHookAtomics::new();
static HOOK_ACTION_TX: OnceLock<mpsc::SyncSender<CoreHookAction>> = OnceLock::new();

pub struct CoreHookAtomics {
    pub win_held: AtomicBool,
    pub win_replayed: AtomicBool,
    pub win_vk_code: AtomicU16,
    pub alt_down: AtomicBool,
    pub shift_down: AtomicBool,
    pub ctrl_down: AtomicBool,
    pub switcher_active: AtomicBool,
    pub swallow_next_tab_up: AtomicBool,
    pub swallow_next_esc_up: AtomicBool,
}

impl CoreHookAtomics {
    pub const fn new() -> Self {
        Self {
            win_held: AtomicBool::new(false),
            win_replayed: AtomicBool::new(false),
            win_vk_code: AtomicU16::new(0),
            alt_down: AtomicBool::new(false),
            shift_down: AtomicBool::new(false),
            ctrl_down: AtomicBool::new(false),
            switcher_active: AtomicBool::new(false),
            swallow_next_tab_up: AtomicBool::new(false),
            swallow_next_esc_up: AtomicBool::new(false),
        }
    }

    pub fn reset_all(&self) {
        self.win_held.store(false, Ordering::SeqCst);
        self.win_replayed.store(false, Ordering::SeqCst);
        self.win_vk_code.store(0, Ordering::SeqCst);
        self.alt_down.store(false, Ordering::SeqCst);
        self.shift_down.store(false, Ordering::SeqCst);
        self.ctrl_down.store(false, Ordering::SeqCst);
        self.switcher_active.store(false, Ordering::SeqCst);
        self.swallow_next_tab_up.store(false, Ordering::SeqCst);
        self.swallow_next_esc_up.store(false, Ordering::SeqCst);
    }
}

impl Default for CoreHookAtomics {
    fn default() -> Self {
        Self::new()
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoreHookDecision {
    PassThrough,
    Swallow,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CoreHookAction {
    WinSearchToggle,
    ReplayWinCombo {
        win_vk: u16,
        key_vk: u16,
        scan_code: u16,
        extended: bool,
    },
    LockWorkstation,
    AltTabStep {
        reverse: bool,
    },
    AltTabCommit,
    AltTabCancel,
    AltTabCloseSelected,
    HardwareOsdSweep,
    Shutdown,
}

/// Lock-free keyboard hook state machine respecting independent Win and Alt+Tab toggles.
#[allow(clippy::too_many_arguments)]
pub fn evaluate_core_key_event(
    state: &CoreHookAtomics,
    intercept_win: bool,
    intercept_alt_tab: bool,
    fullscreen_bypass: bool,
    is_down: bool,
    is_up: bool,
    vk: u32,
    scan_code: u16,
    extended: bool,
    llkhf_altdown: bool,
) -> (CoreHookDecision, Option<CoreHookAction>) {
    if fullscreen_bypass || (!intercept_win && !intercept_alt_tab) {
        state.reset_all();
        return (CoreHookDecision::PassThrough, None);
    }

    let is_win = vk == VK_LWIN.0 as u32 || vk == VK_RWIN.0 as u32;
    let is_alt = vk == VK_LMENU.0 as u32 || vk == VK_RMENU.0 as u32 || vk == VK_MENU.0 as u32;
    let is_shift = vk == VK_LSHIFT.0 as u32 || vk == VK_RSHIFT.0 as u32 || vk == VK_SHIFT.0 as u32;
    let is_ctrl =
        vk == VK_LCONTROL.0 as u32 || vk == VK_RCONTROL.0 as u32 || vk == VK_CONTROL.0 as u32;

    if !is_alt && state.alt_down.load(Ordering::SeqCst) && !llkhf_altdown {
        state.alt_down.store(false, Ordering::SeqCst);
    }

    if is_win && intercept_win {
        if is_down {
            let ctrl_now = state.ctrl_down.load(Ordering::SeqCst);
            let alt_now = state.alt_down.load(Ordering::SeqCst) || llkhf_altdown;
            if ctrl_now || alt_now || state.win_replayed.load(Ordering::SeqCst) {
                return (CoreHookDecision::PassThrough, None);
            }
            state.win_held.store(true, Ordering::SeqCst);
            state.win_vk_code.store(vk as u16, Ordering::SeqCst);
            state.win_replayed.store(false, Ordering::SeqCst);
            return (CoreHookDecision::Swallow, None);
        }
        if is_up && state.win_held.swap(false, Ordering::SeqCst) {
            state.win_vk_code.store(0, Ordering::SeqCst);
            if !state.win_replayed.swap(false, Ordering::SeqCst) {
                state.switcher_active.store(false, Ordering::SeqCst);
                return (
                    CoreHookDecision::Swallow,
                    Some(CoreHookAction::WinSearchToggle),
                );
            }
        }
        return (CoreHookDecision::PassThrough, None);
    }

    if is_shift {
        state.shift_down.store(is_down, Ordering::SeqCst);
    } else if is_ctrl {
        state.ctrl_down.store(is_down, Ordering::SeqCst);
    } else if is_alt {
        if is_down {
            state.alt_down.store(true, Ordering::SeqCst);
        } else if is_up {
            if llkhf_altdown {
                return (CoreHookDecision::PassThrough, None);
            }
            state.alt_down.store(false, Ordering::SeqCst);
            if state.switcher_active.swap(false, Ordering::SeqCst) {
                return (
                    CoreHookDecision::PassThrough,
                    Some(CoreHookAction::AltTabCommit),
                );
            }
            return (CoreHookDecision::PassThrough, None);
        }
    }

    // Deferred Win+<key> combo replay (preserves Win+D, Win+L, Win+Shift+S, Win+E, Win+Tab).
    if intercept_win
        && is_down
        && state.win_held.load(Ordering::SeqCst)
        && !state.win_replayed.load(Ordering::SeqCst)
    {
        if vk == VK_L_KEY {
            state.win_held.store(false, Ordering::SeqCst);
            state.win_replayed.store(false, Ordering::SeqCst);
            state.win_vk_code.store(0, Ordering::SeqCst);
            return (
                CoreHookDecision::Swallow,
                Some(CoreHookAction::LockWorkstation),
            );
        }
        state.win_replayed.store(true, Ordering::SeqCst);
        let stored_win = state.win_vk_code.load(Ordering::SeqCst);
        let win_vk = if stored_win != 0 {
            stored_win
        } else {
            VK_LWIN.0
        };
        return (
            CoreHookDecision::Swallow,
            Some(CoreHookAction::ReplayWinCombo {
                win_vk,
                key_vk: vk as u16,
                scan_code,
                extended,
            }),
        );
    }

    // Alt+Tab / Alt+Shift+Tab interception.
    if intercept_alt_tab {
        if vk == VK_TAB.0 as u32 {
            let alt_now = state.alt_down.load(Ordering::SeqCst) || llkhf_altdown;
            let ctrl_now = state.ctrl_down.load(Ordering::SeqCst);
            if is_down && alt_now && !ctrl_now {
                state.switcher_active.store(true, Ordering::SeqCst);
                state.swallow_next_tab_up.store(true, Ordering::SeqCst);
                let reverse = state.shift_down.load(Ordering::SeqCst);
                return (
                    CoreHookDecision::Swallow,
                    Some(CoreHookAction::AltTabStep { reverse }),
                );
            }
            if is_up && state.swallow_next_tab_up.swap(false, Ordering::SeqCst) {
                return (CoreHookDecision::Swallow, None);
            }
        }

        if vk == VK_DELETE.0 as u32 && state.switcher_active.load(Ordering::SeqCst) {
            if is_down {
                return (
                    CoreHookDecision::Swallow,
                    Some(CoreHookAction::AltTabCloseSelected),
                );
            }
            if is_up {
                return (CoreHookDecision::Swallow, None);
            }
        }

        if vk == VK_ESCAPE.0 as u32 {
            if is_down && state.switcher_active.swap(false, Ordering::SeqCst) {
                state.swallow_next_esc_up.store(true, Ordering::SeqCst);
                return (
                    CoreHookDecision::Swallow,
                    Some(CoreHookAction::AltTabCancel),
                );
            }
            if is_up && state.swallow_next_esc_up.swap(false, Ordering::SeqCst) {
                return (CoreHookDecision::Swallow, None);
            }
        }
    }

    (CoreHookDecision::PassThrough, None)
}

unsafe extern "system" fn core_keyboard_proc(
    n_code: i32,
    w_param: WPARAM,
    l_param: LPARAM,
) -> LRESULT {
    if n_code < 0 || l_param.0 == 0 {
        return CallNextHookEx(HHOOK::default(), n_code, w_param, l_param);
    }
    let kbd = &*(l_param.0 as *const KBDLLHOOKSTRUCT);
    if kbd.dwExtraInfo == LIMZSHELL_INJECTED_EXTRA_INFO {
        return CallNextHookEx(HHOOK::default(), n_code, w_param, l_param);
    }

    let msg = w_param.0 as u32;
    let is_down = msg == WM_KEYDOWN || msg == WM_SYSKEYDOWN;
    let is_up = msg == WM_KEYUP || msg == WM_SYSKEYUP;
    if !is_down && !is_up {
        return CallNextHookEx(HHOOK::default(), n_code, w_param, l_param);
    }

    let fs_bypass = FULLSCREEN_BYPASS.load(Ordering::SeqCst);
    if !fs_bypass && is_down && matches!(kbd.vkCode, 0xAD..=0xAF) {
        crate::os::flyout_cloak::record_hardware_osd_trigger_lock_free();
        if let Some(tx) = HOOK_ACTION_TX.get() {
            let _ = tx.try_send(CoreHookAction::HardwareOsdSweep);
        }
    }

    let (decision, action) = evaluate_core_key_event(
        &HOOK_STATE,
        INTERCEPT_WIN_KEY.load(Ordering::SeqCst),
        INTERCEPT_ALT_TAB.load(Ordering::SeqCst),
        fs_bypass,
        is_down,
        is_up,
        kbd.vkCode,
        kbd.scanCode as u16,
        (kbd.flags.0 & LLKHF_EXTENDED.0) != 0,
        (kbd.flags.0 & LLKHF_ALTDOWN.0) != 0,
    );

    if let Some(act) = action {
        if let Some(tx) = HOOK_ACTION_TX.get() {
            let _ = tx.try_send(act);
        }
    }

    match decision {
        CoreHookDecision::PassThrough => CallNextHookEx(HHOOK::default(), n_code, w_param, l_param),
        CoreHookDecision::Swallow => LRESULT(1),
    }
}

fn send_tagged_key(vk: u16, scan: u16, flags: KEYBD_EVENT_FLAGS) {
    let input = INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(vk),
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: LIMZSHELL_INJECTED_EXTRA_INFO,
            },
        },
    };
    unsafe {
        let _ = SendInput(&[input], size_of::<INPUT>() as i32);
    }
}

fn send_mask_tap(vk: u16) {
    let inputs = [
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(vk),
                    wScan: 0,
                    dwFlags: KEYBD_EVENT_FLAGS(0),
                    time: 0,
                    dwExtraInfo: LIMZSHELL_INJECTED_EXTRA_INFO,
                },
            },
        },
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: VIRTUAL_KEY(vk),
                    wScan: 0,
                    dwFlags: KEYEVENTF_KEYUP,
                    time: 0,
                    dwExtraInfo: LIMZSHELL_INJECTED_EXTRA_INFO,
                },
            },
        },
    ];
    unsafe {
        let _ = SendInput(&inputs, size_of::<INPUT>() as i32);
    }
}

pub fn set_hook_interception_flags(intercept_win: bool, intercept_alt_tab: bool) {
    INTERCEPT_WIN_KEY.store(intercept_win, Ordering::SeqCst);
    INTERCEPT_ALT_TAB.store(intercept_alt_tab, Ordering::SeqCst);
    if !intercept_win && !intercept_alt_tab {
        HOOK_STATE.reset_all();
    }
}

pub fn set_fullscreen_bypass_core(bypass: bool) {
    FULLSCREEN_BYPASS.store(bypass, Ordering::SeqCst);
    if bypass {
        HOOK_STATE.reset_all();
    }
}

pub fn set_switcher_active_core(active: bool) {
    HOOK_STATE.switcher_active.store(active, Ordering::SeqCst);
    if !active {
        HOOK_STATE
            .swallow_next_tab_up
            .store(false, Ordering::SeqCst);
        HOOK_STATE
            .swallow_next_esc_up
            .store(false, Ordering::SeqCst);
    }
}

pub fn install_keyboard_hook_core(
    sink: Arc<dyn ShellEventSink>,
    intercept_win: bool,
    intercept_alt_tab: bool,
) -> Result<(), String> {
    INTERCEPT_WIN_KEY.store(intercept_win, Ordering::SeqCst);
    INTERCEPT_ALT_TAB.store(intercept_alt_tab, Ordering::SeqCst);
    if HOOK_STARTED.swap(true, Ordering::AcqRel) {
        return Ok(());
    }

    let (tx, rx) = mpsc::sync_channel::<CoreHookAction>(HOOK_CHANNEL_CAPACITY);
    let _ = HOOK_ACTION_TX.set(tx);

    // Worker thread handles SendInput and emits ShellEvents without blocking the hook callback.
    std::thread::Builder::new()
        .name(String::from("limzshell-core-hook-worker"))
        .spawn(move || {
            for action in rx {
                match action {
                    CoreHookAction::WinSearchToggle => {
                        send_mask_tap(MASK_VK_WIN_DUMMY);
                        sink.emit(ShellEvent::WinSearchToggle);
                    }
                    CoreHookAction::ReplayWinCombo {
                        win_vk,
                        key_vk,
                        scan_code,
                        extended,
                    } => {
                        send_tagged_key(win_vk, 0, KEYEVENTF_EXTENDEDKEY);
                        let key_flags = if extended {
                            KEYEVENTF_EXTENDEDKEY
                        } else {
                            KEYBD_EVENT_FLAGS(0)
                        };
                        send_tagged_key(key_vk, scan_code, key_flags);
                    }
                    CoreHookAction::LockWorkstation => {
                        let _ = Command::new("rundll32.exe")
                            .arg("user32.dll,LockWorkStation")
                            .creation_flags(CREATE_NO_WINDOW.0)
                            .spawn();
                    }
                    CoreHookAction::AltTabStep { reverse } => {
                        sink.emit(ShellEvent::AltTabStep { reverse });
                    }
                    CoreHookAction::AltTabCommit => {
                        send_mask_tap(MASK_VK_BENIGN);
                        sink.emit(ShellEvent::AltTabCommit);
                    }
                    CoreHookAction::AltTabCancel => {
                        send_mask_tap(MASK_VK_BENIGN);
                        sink.emit(ShellEvent::AltTabCancel);
                    }
                    CoreHookAction::AltTabCloseSelected => {
                        sink.emit(ShellEvent::AltTabCloseSelected);
                    }
                    CoreHookAction::HardwareOsdSweep => {
                        crate::os::flyout_cloak::record_hardware_osd_trigger();
                    }
                    CoreHookAction::Shutdown => break,
                }
            }
        })
        .map_err(|e| format!("Failed to spawn hook worker: {e}"))?;

    std::thread::Builder::new()
        .name(String::from("limzshell-core-kbd-hook"))
        .spawn(move || unsafe {
            let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_HIGHEST);
            HOOK_THREAD_ID.store(GetCurrentThreadId(), Ordering::SeqCst);
            let h_mod = GetModuleHandleW(None)
                .map(|m| HINSTANCE(m.0))
                .unwrap_or_default();
            let hook = match SetWindowsHookExW(WH_KEYBOARD_LL, Some(core_keyboard_proc), h_mod, 0) {
                Ok(h) if !h.is_invalid() => h,
                _ => {
                    HOOK_THREAD_ID.store(0, Ordering::SeqCst);
                    HOOK_STARTED.store(false, Ordering::SeqCst);
                    return;
                }
            };

            let mut msg = MSG::default();
            while GetMessageW(&mut msg, HWND::default(), 0, 0).0 > 0 {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            let _ = UnhookWindowsHookEx(hook);
            HOOK_THREAD_ID.store(0, Ordering::SeqCst);
            HOOK_STARTED.store(false, Ordering::SeqCst);
        })
        .map_err(|e| format!("Failed to spawn keyboard hook thread: {e}"))?;

    Ok(())
}

pub fn uninstall_keyboard_hook_core() {
    HOOK_STATE.reset_all();
    if let Some(tx) = HOOK_ACTION_TX.get() {
        let _ = tx.try_send(CoreHookAction::Shutdown);
    }
    let tid = HOOK_THREAD_ID.swap(0, Ordering::SeqCst);
    if tid != 0 {
        unsafe {
            let _ = PostThreadMessageW(tid, WM_QUIT, WPARAM(0), LPARAM(0));
        }
    }
    HOOK_STARTED.store(false, Ordering::SeqCst);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn solo_win_tap_toggles_win_search_while_win_d_and_win_l_preserve_os_combos() {
        let state = CoreHookAtomics::new();

        // Solo Win tap -> swallow both, emit WinSearchToggle.
        let (d1, a1) = evaluate_core_key_event(
            &state,
            true,
            true,
            false,
            true,
            false,
            VK_LWIN.0 as u32,
            0,
            true,
            false,
        );
        assert_eq!(d1, CoreHookDecision::Swallow);
        assert_eq!(a1, None);
        let (d2, a2) = evaluate_core_key_event(
            &state,
            true,
            true,
            false,
            false,
            true,
            VK_LWIN.0 as u32,
            0,
            true,
            false,
        );
        assert_eq!(d2, CoreHookDecision::Swallow);
        assert_eq!(a2, Some(CoreHookAction::WinSearchToggle));

        // Win+D -> replays combo atomically.
        let _ = evaluate_core_key_event(
            &state,
            true,
            true,
            false,
            true,
            false,
            VK_LWIN.0 as u32,
            0,
            true,
            false,
        );
        let (dd, ad) = evaluate_core_key_event(
            &state, true, true, false, true, false, 0x44, 0x20, false, false,
        );
        assert_eq!(dd, CoreHookDecision::Swallow);
        assert!(matches!(
            ad,
            Some(CoreHookAction::ReplayWinCombo { key_vk: 0x44, .. })
        ));

        // Reset and test Win+L -> LockWorkstation.
        state.reset_all();
        let _ = evaluate_core_key_event(
            &state,
            true,
            true,
            false,
            true,
            false,
            VK_LWIN.0 as u32,
            0,
            true,
            false,
        );
        let (dl, al) = evaluate_core_key_event(
            &state, true, true, false, true, false, VK_L_KEY, 0, false, false,
        );
        assert_eq!(dl, CoreHookDecision::Swallow);
        assert_eq!(al, Some(CoreHookAction::LockWorkstation));
    }

    #[test]
    fn alt_tab_steps_and_commits_on_alt_release_and_bypasses_in_fullscreen() {
        let state = CoreHookAtomics::new();

        // Alt down + Tab down -> step forward.
        let _ = evaluate_core_key_event(
            &state,
            true,
            true,
            false,
            true,
            false,
            VK_LMENU.0 as u32,
            0,
            false,
            true,
        );
        let (dt, at) = evaluate_core_key_event(
            &state,
            true,
            true,
            false,
            true,
            false,
            VK_TAB.0 as u32,
            0,
            false,
            true,
        );
        assert_eq!(dt, CoreHookDecision::Swallow);
        assert_eq!(at, Some(CoreHookAction::AltTabStep { reverse: false }));

        // Alt up -> commit.
        let (da, aa) = evaluate_core_key_event(
            &state,
            true,
            true,
            false,
            false,
            true,
            VK_LMENU.0 as u32,
            0,
            false,
            false,
        );
        assert_eq!(da, CoreHookDecision::PassThrough);
        assert_eq!(aa, Some(CoreHookAction::AltTabCommit));

        // ExclusiveGame fullscreen bypass -> pass through.
        let (df, af) = evaluate_core_key_event(
            &state,
            true,
            true,
            true,
            true,
            false,
            VK_LWIN.0 as u32,
            0,
            true,
            false,
        );
        assert_eq!(df, CoreHookDecision::PassThrough);
        assert_eq!(af, None);
    }
}

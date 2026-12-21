use std::sync::atomic::Ordering;
use std::sync::mpsc;

use tauri::{AppHandle, Emitter};

use crate::commands::preview::purge_window_preview_cache;
use crate::os::taskbar;

mod keyboard;
mod state;
mod worker;

pub use keyboard::{request_keyboard_rehook, uninstall_keyboard_hook};
pub use state::{
    is_native_task_switching_window, process_key_event, resolve_bottom_dock_blur_action,
    should_ignore_injected_event, should_ignore_search_blur, should_ignore_switcher_blur,
    BottomDockBlurAction, HookAction, HookAtomics, HookKeyDecision, LIMZSHELL_INJECTED_EXTRA_INFO,
    REHOOK_REASON_RESUME, REHOOK_REASON_UNLOCK, SEARCH_CLOSE_EVENT, SEARCH_OPEN_EVENT,
    SWITCHER_CANCEL_EVENT, SWITCHER_COMMIT_EVENT, SWITCHER_OPEN_EVENT, SWITCHER_STEP_EVENT,
};

use keyboard::{is_any_alt_physically_down, spawn_keyboard_hook_thread};
use state::{
    clear_switcher_backend_state, current_epoch_ms, switcher_backend, FULLSCREEN_ACTIVE,
    HOOKS_ENABLED, HOOK_ACTION_TX, HOOK_CHANNEL_CAPACITY, HOOK_STARTED, HOOK_STATE,
    SEARCH_BLUR_GRACE_MS, SWITCHER_BLUR_GRACE_MS,
};
use worker::spawn_hook_worker_thread;

/// Closes both Search and Switcher states inside `bottom-dock` (never hides `bottom-dock`).
pub fn close_all_overlays(app: &AppHandle) {
    HOOK_STATE.reset_all();
    clear_switcher_backend_state();
    purge_window_preview_cache(app);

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
    purge_window_preview_cache(app);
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

    spawn_hook_worker_thread(app.clone(), rx)?;
    spawn_keyboard_hook_thread()?;

    Ok(())
}

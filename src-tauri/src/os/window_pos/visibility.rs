use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter, Manager};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::{
    GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos, ShowWindow, GWL_EXSTYLE, HWND_TOPMOST,
    SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SW_HIDE,
    SW_SHOWNOACTIVATE, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TRANSPARENT,
};

use crate::models::{EdgePeekEvent, FullscreenMode};

use super::monitor::{current_bottom_dock_bounds, resolve_top_pill_bounds};
use super::positioning::active_pill_window_label;
use super::subclass::{apply_frameless_win32_style, enforce_frameless_ex_style_bits};
use super::{
    fullscreen_mode_to_u8, with_overlay_core, BottomDockLayoutState, OverlayHwndMode,
    TopPillLayoutState, TopPillPhysicalBounds, BOTTOM_DOCK_PEEK_CHANGED_EVENT,
    NOTIFICATION_BANNER_DURATION_MS, NOTIFICATION_EXPAND_ENABLED, TOP_PILL_CANVAS_HEIGHT,
    TOP_PILL_CANVAS_WIDTH, TOP_PILL_PEEK_CHANGED_EVENT,
};

const FULLSCREEN_HIDE_DELAY_MS: u64 = 260;
const FULLSCREEN_TOPMOST_SETTLE_MS: u64 = 350;

pub(super) fn is_overlay_window_active(app: &AppHandle, label: &str) -> bool {
    match label {
        "top-pill" => app
            .try_state::<TopPillLayoutState>()
            .map(|s| s.is_expanded.load(Ordering::Acquire))
            .unwrap_or(false),
        "bottom-dock" => app
            .try_state::<BottomDockLayoutState>()
            .map(|s| {
                s.has_active_overlay.load(Ordering::Acquire)
                    || s.core.overlay_active.load(Ordering::Acquire)
            })
            .unwrap_or(false),
        _ => false,
    }
}

pub(super) fn sync_overlay_visibility(
    app: &AppHandle,
    label: &str,
    bounds_if_showing: impl FnOnce() -> Option<TopPillPhysicalBounds>,
) -> Result<(), String> {
    let window = app
        .get_webview_window(label)
        .ok_or_else(|| format!("{label} window is not registered"))?;

    let (next_mode, changed, generation) = with_overlay_core(app, label, |core| {
        let next = core.desired_hwnd_mode();
        let prev = OverlayHwndMode::from_u8(core.effective_mode.swap(next as u8, Ordering::AcqRel));
        let gen = core.hide_generation.fetch_add(1, Ordering::SeqCst) + 1;
        (next, prev != next, gen)
    })
    .unwrap_or((OverlayHwndMode::InteractiveVisible, false, 0));

    if !changed {
        return Ok(());
    }

    let bounds = if next_mode == OverlayHwndMode::ExclusiveHidden {
        None
    } else {
        bounds_if_showing()
    };
    let app_handle = app.clone();
    let win = window.clone();
    let win_label = label.to_string();

    match next_mode {
        OverlayHwndMode::ExclusiveHidden => {
            app.run_on_main_thread(move || {
                apply_frameless_win32_style(&win, false, false);
                if let Ok(raw_hwnd) = win.hwnd() {
                    let hwnd = HWND(raw_hwnd.0);
                    unsafe {
                        let current_ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
                        let clean_base = enforce_frameless_ex_style_bits(
                            (current_ex as u32 & !(WS_EX_TRANSPARENT.0 | WS_EX_LAYERED.0)) as isize,
                        );
                        let _ = with_overlay_core(&app_handle, &win_label, |core| {
                            if let Ok(mut base) = core.base_ex_style.lock() {
                                if base.is_none() {
                                    *base = Some(clean_base as i32);
                                }
                            }
                        });
                        let passthrough_ex = clean_base
                            | (WS_EX_TRANSPARENT.0 | WS_EX_LAYERED.0 | WS_EX_NOACTIVATE.0) as isize;
                        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, passthrough_ex);
                        let _ = SetWindowPos(
                            hwnd,
                            None,
                            0,
                            0,
                            0,
                            0,
                            SWP_NOMOVE
                                | SWP_NOSIZE
                                | SWP_NOZORDER
                                | SWP_NOACTIVATE
                                | SWP_FRAMECHANGED,
                        );
                    }
                }
            })
            .map_err(|e| format!("failed to apply click-through hide for {label}: {e}"))?;

            let delayed_app = app.clone();
            let delayed_label = label.to_string();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(Duration::from_millis(FULLSCREEN_HIDE_DELAY_MS)).await;
                let (should_hide, should_suspend) =
                    with_overlay_core(&delayed_app, &delayed_label, |core| {
                        let same_gen = core.hide_generation.load(Ordering::SeqCst) == generation;
                        let mode = core.desired_hwnd_mode();
                        let hide = same_gen && mode == OverlayHwndMode::ExclusiveHidden;
                        let suspend = hide
                            && crate::os::webview_memory::should_suspend_webview(
                                mode,
                                core.suppressed.load(Ordering::Acquire),
                            );
                        (hide, suspend)
                    })
                    .unwrap_or((false, false));
                if !should_hide {
                    return;
                }
                if let Some(win) = delayed_app.get_webview_window(&delayed_label) {
                    let suspend_app = delayed_app.clone();
                    let suspend_label = delayed_label.clone();
                    let _ = delayed_app.run_on_main_thread(move || {
                        if let Ok(raw_hwnd) = win.hwnd() {
                            unsafe {
                                let _ = ShowWindow(HWND(raw_hwnd.0), SW_HIDE);
                            }
                        }
                        if should_suspend {
                            crate::os::webview_memory::try_suspend_webview(
                                &suspend_app,
                                &suspend_label,
                            );
                        }
                    });
                }
            });
        }
        OverlayHwndMode::EdgeIndicatorClickThrough => {
            crate::os::webview_memory::resume_webview(app, label);
            crate::os::webview_memory::set_memory_usage_target(
                app,
                label,
                crate::os::webview_memory::WebViewMemoryTarget::Low,
            );
            app.run_on_main_thread(move || {
                apply_frameless_win32_style(&win, false, true);
                if let Ok(raw_hwnd) = win.hwnd() {
                    let hwnd = HWND(raw_hwnd.0);
                    unsafe {
                        let current_ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
                        let clean_base = enforce_frameless_ex_style_bits(
                            (current_ex as u32 & !(WS_EX_TRANSPARENT.0 | WS_EX_LAYERED.0)) as isize,
                        );
                        let _ = with_overlay_core(&app_handle, &win_label, |core| {
                            if let Ok(mut base) = core.base_ex_style.lock() {
                                if base.is_none() {
                                    *base = Some(clean_base as i32);
                                }
                            }
                        });
                        let passthrough_ex = clean_base
                            | (WS_EX_TRANSPARENT.0 | WS_EX_LAYERED.0 | WS_EX_NOACTIVATE.0) as isize;
                        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, passthrough_ex);
                        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                        if let Some(b) = bounds {
                            let _ = SetWindowPos(
                                hwnd,
                                HWND_TOPMOST,
                                b.x,
                                b.y,
                                b.width as i32,
                                b.height as i32,
                                SWP_NOACTIVATE | SWP_FRAMECHANGED,
                            );
                        } else {
                            let _ = SetWindowPos(
                                hwnd,
                                HWND_TOPMOST,
                                0,
                                0,
                                0,
                                0,
                                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                            );
                        }
                    }
                }
            })
            .map_err(|e| {
                format!("failed to apply edge indicator click-through for {label}: {e}")
            })?;

            // Re-assert TOPMOST once after fullscreen transition settles.
            let settle_app = app.clone();
            let settle_label = label.to_string();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(Duration::from_millis(FULLSCREEN_TOPMOST_SETTLE_MS)).await;
                let still_edge = with_overlay_core(&settle_app, &settle_label, |core| {
                    core.hide_generation.load(Ordering::SeqCst) == generation
                        && core.desired_hwnd_mode() == OverlayHwndMode::EdgeIndicatorClickThrough
                })
                .unwrap_or(false);
                if !still_edge {
                    return;
                }
                if let Some(win) = settle_app.get_webview_window(&settle_label) {
                    let _ = settle_app.run_on_main_thread(move || {
                        if let Ok(raw_hwnd) = win.hwnd() {
                            unsafe {
                                let _ = SetWindowPos(
                                    HWND(raw_hwnd.0),
                                    HWND_TOPMOST,
                                    0,
                                    0,
                                    0,
                                    0,
                                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE,
                                );
                            }
                        }
                    });
                }
            });
        }
        OverlayHwndMode::InteractiveVisible => {
            crate::os::webview_memory::resume_webview(app, label);
            let mem_target = crate::os::webview_memory::resolve_webview_memory_target(
                true,
                is_overlay_window_active(app, label),
            );
            crate::os::webview_memory::set_memory_usage_target(app, label, mem_target);
            app.run_on_main_thread(move || {
                apply_frameless_win32_style(&win, false, true);
                if let Ok(raw_hwnd) = win.hwnd() {
                    let hwnd = HWND(raw_hwnd.0);
                    unsafe {
                        let saved_base = with_overlay_core(&app_handle, &win_label, |core| {
                            core.base_ex_style.lock().ok().and_then(|g| *g)
                        })
                        .flatten();

                        let restored_raw = saved_base.map(|v| v as isize).unwrap_or_else(|| {
                            (GetWindowLongPtrW(hwnd, GWL_EXSTYLE) as u32
                                & !(WS_EX_TRANSPARENT.0 | WS_EX_LAYERED.0 | WS_EX_NOACTIVATE.0))
                                as isize
                        });
                        let restored_ex = enforce_frameless_ex_style_bits(restored_raw);
                        SetWindowLongPtrW(hwnd, GWL_EXSTYLE, restored_ex);
                        let _ = ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                        if let Some(b) = bounds {
                            let _ = SetWindowPos(
                                hwnd,
                                HWND_TOPMOST,
                                b.x,
                                b.y,
                                b.width as i32,
                                b.height as i32,
                                SWP_NOACTIVATE | SWP_FRAMECHANGED,
                            );
                        } else {
                            let _ = SetWindowPos(
                                hwnd,
                                HWND_TOPMOST,
                                0,
                                0,
                                0,
                                0,
                                SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                            );
                        }
                    }
                }
            })
            .map_err(|e| format!("failed to restore {label}: {e}"))?;
        }
    }

    Ok(())
}

/// Briefly peeks the active pill surface for incoming notifications during idle auto-hide (never during fullscreen).
pub fn trigger_top_pill_alert_peek(app: &AppHandle, fallback_duration_ms: u64) {
    if !NOTIFICATION_EXPAND_ENABLED.load(Ordering::Acquire) {
        return;
    }
    let banner_ms = NOTIFICATION_BANNER_DURATION_MS.load(Ordering::Acquire);
    let duration_ms = if banner_ms > 0 {
        banner_ms.saturating_add(300)
    } else {
        fallback_duration_ms
    };
    let deadline = Instant::now() + Duration::from_millis(duration_ms.max(500));

    if active_pill_window_label(app) == "bottom-dock" {
        let Some(state) = app.try_state::<BottomDockLayoutState>() else {
            return;
        };
        if state.core.fullscreen_mode() != FullscreenMode::None
            || !state.core.auto_hidden.load(Ordering::Acquire)
        {
            return;
        }
        if let Ok(mut guard) = state.alert_peek_until.lock() {
            *guard = Some(deadline);
        }
        sync_bottom_dock_peek_state(app, true, true);
        return;
    }

    let Some(state) = app.try_state::<TopPillLayoutState>() else {
        return;
    };
    if state.core.fullscreen_mode() != FullscreenMode::None
        || !state.core.auto_hidden.load(Ordering::Acquire)
    {
        return;
    }
    if let Ok(mut guard) = state.alert_peek_until.lock() {
        *guard = Some(deadline);
    }
    sync_top_pill_peek_state(app, true);
}

/// Clears any active incoming-notification peek timeout immediately (e.g. when user dismisses banner).
#[tauri::command]
pub fn clear_top_pill_alert_peek(app: AppHandle) {
    if let Some(state) = app.try_state::<TopPillLayoutState>() {
        if let Ok(mut guard) = state.alert_peek_until.lock() {
            *guard = None;
        }
    }
    if let Some(state) = app.try_state::<BottomDockLayoutState>() {
        if let Ok(mut guard) = state.alert_peek_until.lock() {
            *guard = None;
        }
        state.alert_peek_only.store(false, Ordering::Release);
    }
}

/// Updates `top-pill` fullscreen visibility mode (`None`, `BorderlessOrVideo`, `ExclusiveGame`).
pub fn set_top_pill_fullscreen_mode(app: &AppHandle, mode: FullscreenMode) -> Result<(), String> {
    let mut emit_peek_clear = false;
    if let Some(state) = app.try_state::<TopPillLayoutState>() {
        state
            .core
            .fullscreen_mode
            .store(fullscreen_mode_to_u8(mode), Ordering::Release);
        if mode != FullscreenMode::None {
            if let Ok(mut guard) = state.alert_peek_until.lock() {
                *guard = None;
            }
        }
        if mode != FullscreenMode::BorderlessOrVideo {
            emit_peek_clear = state.core.edge_peeking.swap(false, Ordering::AcqRel);
        }
    }
    if emit_peek_clear {
        let _ = app.emit_to(
            "top-pill",
            TOP_PILL_PEEK_CHANGED_EVENT,
            &EdgePeekEvent {
                peeking: false,
                alert_peek_only: false,
            },
        );
    }
    sync_overlay_visibility(app, "top-pill", || {
        let window = app.get_webview_window("top-pill")?;
        resolve_top_pill_bounds(app, &window, TOP_PILL_CANVAS_WIDTH, TOP_PILL_CANVAS_HEIGHT)
            .ok()
            .map(|b| b.0)
    })
}

/// Updates `bottom-dock` fullscreen visibility mode (`None`, `BorderlessOrVideo`, `ExclusiveGame`).
pub fn set_bottom_dock_fullscreen_mode(
    app: &AppHandle,
    mode: FullscreenMode,
) -> Result<(), String> {
    let mut emit_peek_clear = false;
    if let Some(state) = app.try_state::<BottomDockLayoutState>() {
        state
            .core
            .fullscreen_mode
            .store(fullscreen_mode_to_u8(mode), Ordering::Release);
        if mode != FullscreenMode::None {
            if let Ok(mut guard) = state.alert_peek_until.lock() {
                *guard = None;
            }
            state.alert_peek_only.store(false, Ordering::Release);
        }
        if mode == FullscreenMode::ExclusiveGame || !state.core.can_peek() {
            emit_peek_clear = state.core.edge_peeking.swap(false, Ordering::AcqRel);
        }
    }
    if emit_peek_clear {
        let _ = app.emit_to(
            "bottom-dock",
            BOTTOM_DOCK_PEEK_CHANGED_EVENT,
            &EdgePeekEvent {
                peeking: false,
                alert_peek_only: false,
            },
        );
    }
    sync_overlay_visibility(app, "bottom-dock", || current_bottom_dock_bounds(app))
}

/// Temporarily forces `bottom-dock` visible while Search or Switcher is open (except in `ExclusiveGame`).
pub fn set_bottom_dock_overlay_active(app: &AppHandle, active: bool) -> Result<(), String> {
    if let Some(state) = app.try_state::<BottomDockLayoutState>() {
        state.core.overlay_active.store(active, Ordering::Release);
    }
    if active {
        crate::os::webview_memory::resume_webview(app, "bottom-dock");
    }
    let is_visible = with_overlay_core(app, "bottom-dock", |c| {
        c.desired_hwnd_mode() == OverlayHwndMode::InteractiveVisible
    })
    .unwrap_or(true);
    let target = crate::os::webview_memory::resolve_webview_memory_target(
        is_visible,
        active || is_overlay_window_active(app, "bottom-dock"),
    );
    crate::os::webview_memory::set_memory_usage_target(app, "bottom-dock", target);
    sync_overlay_visibility(app, "bottom-dock", || current_bottom_dock_bounds(app))
}

/// Hides/restores `bottom-dock` for maximized-window or idle auto-hide without overriding fullscreen priority.
pub fn set_bottom_dock_auto_hidden(app: &AppHandle, hidden: bool) -> Result<(), String> {
    let mut emit_peek_clear = false;
    if let Some(state) = app.try_state::<BottomDockLayoutState>() {
        state.core.auto_hidden.store(hidden, Ordering::Release);
        if !hidden {
            if let Ok(mut guard) = state.alert_peek_until.lock() {
                *guard = None;
            }
            state.alert_peek_only.store(false, Ordering::Release);
        }
        if !state.core.can_peek() {
            emit_peek_clear = state.core.edge_peeking.swap(false, Ordering::AcqRel);
        }
    }
    if emit_peek_clear {
        let _ = app.emit_to(
            "bottom-dock",
            BOTTOM_DOCK_PEEK_CHANGED_EVENT,
            &EdgePeekEvent {
                peeking: false,
                alert_peek_only: false,
            },
        );
    }
    sync_overlay_visibility(app, "bottom-dock", || current_bottom_dock_bounds(app))
}

/// Returns `true` when both `top-pill` and `bottom-dock` are hidden and not peeking (so background pollers can pause).
pub fn are_all_overlays_hidden_and_idle(app: &AppHandle) -> bool {
    let pill_hidden = app
        .try_state::<TopPillLayoutState>()
        .map(|s| s.core.is_hidden())
        .unwrap_or(false);
    let dock_hidden = app
        .try_state::<BottomDockLayoutState>()
        .map(|s| s.core.is_hidden())
        .unwrap_or(false);
    pill_hidden && dock_hidden
}

pub(super) fn sync_top_pill_peek_state(app: &AppHandle, peeking: bool) {
    if let Some(state) = app.try_state::<TopPillLayoutState>() {
        state.core.edge_peeking.store(peeking, Ordering::Release);
    }
    let sync_vis = || {
        let _ = sync_overlay_visibility(app, "top-pill", || {
            let window = app.get_webview_window("top-pill")?;
            resolve_top_pill_bounds(app, &window, TOP_PILL_CANVAS_WIDTH, TOP_PILL_CANVAS_HEIGHT)
                .ok()
                .map(|b| b.0)
        });
    };
    let event = EdgePeekEvent {
        peeking,
        alert_peek_only: false,
    };
    if peeking {
        // Resume and show WebView2 before emitting so the suspended renderer never drops the wake event.
        sync_vis();
        let _ = app.emit_to("top-pill", TOP_PILL_PEEK_CHANGED_EVENT, &event);
    } else {
        let _ = app.emit_to("top-pill", TOP_PILL_PEEK_CHANGED_EVENT, &event);
        sync_vis();
    }
}

pub(super) fn sync_bottom_dock_peek_state(app: &AppHandle, peeking: bool, alert_peek_only: bool) {
    let effective_alert_only = peeking && alert_peek_only;
    if let Some(state) = app.try_state::<BottomDockLayoutState>() {
        state.core.edge_peeking.store(peeking, Ordering::Release);
        state
            .alert_peek_only
            .store(effective_alert_only, Ordering::Release);
    }
    let event = EdgePeekEvent {
        peeking,
        alert_peek_only: effective_alert_only,
    };
    if peeking {
        let _ = sync_overlay_visibility(app, "bottom-dock", || current_bottom_dock_bounds(app));
        let _ = app.emit_to("bottom-dock", BOTTOM_DOCK_PEEK_CHANGED_EVENT, &event);
    } else {
        let _ = app.emit_to("bottom-dock", BOTTOM_DOCK_PEEK_CHANGED_EVENT, &event);
        let _ = sync_overlay_visibility(app, "bottom-dock", || current_bottom_dock_bounds(app));
    }
}

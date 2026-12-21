use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter, Manager, WebviewWindow};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, BringWindowToTop, GetForegroundWindow, GetWindowLongPtrW,
    GetWindowThreadProcessId, SetForegroundWindow, SetWindowLongPtrW, SetWindowPos, ShowWindow,
    ASFW_ANY, GWL_EXSTYLE, HWND_TOPMOST, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE,
    SWP_NOZORDER, SWP_SHOWWINDOW, SW_HIDE, SW_SHOW, SW_SHOWNOACTIVATE, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TRANSPARENT,
};

use crate::models::{
    sanitize_cursor_peek_delay_ms, sanitize_notification_banner_duration_ms, EdgePeekEvent,
    FullscreenMode, ShellCustomizationConfig,
};
use crate::os::fullscreen::RectBounds;

use super::subclass::{apply_frameless_win32_style, enforce_frameless_ex_style_bits};
use super::{
    fullscreen_mode_to_u8, normalize_scale, with_overlay_core, BottomDockLayoutState,
    OverlayHwndMode, TopPillLayoutState, TopPillPhysicalBounds, BOTTOM_DOCK_CANVAS_HEIGHT,
    BOTTOM_DOCK_CANVAS_WIDTH, BOTTOM_DOCK_PEEK_CHANGED_EVENT, CURSOR_EDGE_PEEK_ENABLED,
    CURSOR_PEEK_DELAY_MS, NOTIFICATION_BANNER_DURATION_MS, NOTIFICATION_EXPAND_ENABLED,
    TOP_PILL_CANVAS_HEIGHT, TOP_PILL_CANVAS_WIDTH, TOP_PILL_PEEK_CHANGED_EVENT,
};

const TOP_MARGIN_LOGICAL: f64 = 2.0;
const DEFAULT_DOCK_WIDTH: f64 = 840.0;
const DEFAULT_DOCK_HEIGHT: f64 = 120.0;
const MIN_DOCK_WIDTH: f64 = 240.0;
const MAX_DOCK_WIDTH: f64 = 1600.0;
const MIN_DOCK_HEIGHT: f64 = 44.0;
const MAX_DOCK_HEIGHT: f64 = 580.0;
const BOTTOM_MARGIN_LOGICAL: f64 = 8.0;
const BOTTOM_MARGIN_TASKBAR_HIDDEN_LOGICAL: f64 = 3.0;
const FULLSCREEN_HIDE_DELAY_MS: u64 = 260;
const FULLSCREEN_TOPMOST_SETTLE_MS: u64 = 350;

pub fn compute_dock_bottom_margin_logical(hide_taskbar: bool) -> f64 {
    if hide_taskbar {
        BOTTOM_MARGIN_TASKBAR_HIDDEN_LOGICAL
    } else {
        BOTTOM_MARGIN_LOGICAL
    }
}

pub fn sanitize_bottom_dock_logical_size(width: f64, height: f64) -> (f64, f64) {
    sanitize_logical_size(
        width,
        height,
        DEFAULT_DOCK_WIDTH,
        DEFAULT_DOCK_HEIGHT,
        MIN_DOCK_WIDTH,
        MAX_DOCK_WIDTH,
        MIN_DOCK_HEIGHT,
        MAX_DOCK_HEIGHT,
    )
}

#[allow(clippy::too_many_arguments)]
fn sanitize_logical_size(
    width: f64,
    height: f64,
    default_w: f64,
    default_h: f64,
    min_w: f64,
    max_w: f64,
    min_h: f64,
    max_h: f64,
) -> (f64, f64) {
    if !width.is_finite() || !height.is_finite() || width <= 0.0 || height <= 0.0 {
        return (default_w, default_h);
    }
    (width.clamp(min_w, max_w), height.clamp(min_h, max_h))
}

pub fn compute_top_centered_bounds(
    monitor_x: i32,
    monitor_y: i32,
    monitor_width: u32,
    scale_factor: f64,
    logical_width: f64,
    logical_height: f64,
    top_offset_logical: f64,
) -> TopPillPhysicalBounds {
    let scale = normalize_scale(scale_factor);
    let width = (logical_width.max(1.0) * scale).round().max(1.0) as u32;
    let height = (logical_height.max(1.0) * scale).round().max(1.0) as u32;
    let x = monitor_x + ((monitor_width as i64 - width as i64) / 2) as i32;
    let y = monitor_y + (top_offset_logical * scale).round() as i32;
    TopPillPhysicalBounds {
        x,
        y,
        width,
        height,
    }
}

#[allow(clippy::too_many_arguments)]
pub fn compute_bottom_centered_bounds(
    work_x: i32,
    work_y: i32,
    work_width: u32,
    work_height: u32,
    scale_factor: f64,
    logical_width: f64,
    logical_height: f64,
    bottom_margin_logical: f64,
) -> TopPillPhysicalBounds {
    let scale = normalize_scale(scale_factor);
    let margin_px = (bottom_margin_logical * scale).round() as i64;
    let max_phys_w = (work_width as i64).max(1) as u32;
    let max_phys_h = ((work_height as i64) - margin_px)
        .max(120)
        .min(work_height as i64) as u32;
    let width = ((logical_width.max(1.0) * scale).round().max(1.0) as u32).min(max_phys_w);
    let height = ((logical_height.max(1.0) * scale).round().max(1.0) as u32).min(max_phys_h);
    let x = work_x + ((work_width as i64 - width as i64) / 2) as i32;
    let work_bottom = work_y as i64 + work_height as i64;
    let y = ((work_bottom - height as i64 - margin_px).max(work_y as i64)) as i32;
    TopPillPhysicalBounds {
        x,
        y,
        width,
        height,
    }
}

/// Acquires OS keyboard focus safely on `bottom-dock` (no synthetic `VK_MENU` injection) for Search & Switcher.
pub fn focus_bottom_dock(app: &AppHandle) -> Result<(), String> {
    let window = app
        .get_webview_window("bottom-dock")
        .ok_or_else(|| String::from("bottom-dock window is not registered"))?;
    let app_handle = app.clone();
    let win = window.clone();

    app.run_on_main_thread(move || {
        let is_exclusive_hidden = with_overlay_core(&app_handle, "bottom-dock", |core| {
            core.fullscreen_mode() == FullscreenMode::ExclusiveGame
        })
        .unwrap_or(false);
        if is_exclusive_hidden || !crate::os::hooks::is_center_overlay_active() {
            return;
        }
        apply_frameless_win32_style(&win, false, true);
        if let Ok(raw_hwnd) = win.hwnd() {
            let hwnd = HWND(raw_hwnd.0);
            unsafe {
                let current_ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
                if (current_ex as u32 & WS_EX_NOACTIVATE.0) != 0 {
                    SetWindowLongPtrW(
                        hwnd,
                        GWL_EXSTYLE,
                        ((current_ex as u32) & !WS_EX_NOACTIVATE.0) as isize,
                    );
                }
                let _ = AllowSetForegroundWindow(ASFW_ANY);
                let fg = GetForegroundWindow();
                let fg_tid = if fg.0.is_null() {
                    0
                } else {
                    GetWindowThreadProcessId(fg, None)
                };
                let cur_tid = GetCurrentThreadId();
                let should_attach = fg_tid != 0 && fg_tid != cur_tid && fg != hwnd;
                let attached = should_attach && AttachThreadInput(cur_tid, fg_tid, true).as_bool();

                let _ = SetWindowPos(
                    hwnd,
                    HWND_TOPMOST,
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_SHOWWINDOW | SWP_FRAMECHANGED,
                );
                let _ = ShowWindow(hwnd, SW_SHOW);
                let _ = SetForegroundWindow(hwnd);
                let _ = BringWindowToTop(hwnd);
                let _ = SetFocus(hwnd);
                let _ = win.set_focus();

                if attached {
                    let _ = AttachThreadInput(cur_tid, fg_tid, false);
                }
            }
        } else {
            let _ = win.set_focus();
        }
    })
    .map_err(|e| format!("failed to focus bottom-dock: {e}"))
}

fn resolve_primary_monitor(
    app: &AppHandle,
    window: &WebviewWindow,
    label: &str,
) -> Result<tauri::Monitor, String> {
    window
        .primary_monitor()
        .map_err(|e| format!("failed to query primary monitor for {label}: {e}"))?
        .or_else(|| window.current_monitor().ok().flatten())
        .or_else(|| app.primary_monitor().ok().flatten())
        .ok_or_else(|| format!("no active monitor available for {label}"))
}

fn monitor_rects_from_tauri(monitor: &tauri::Monitor) -> (RectBounds, RectBounds) {
    let pos = monitor.position();
    let size = monitor.size();
    let mon_rect = RectBounds {
        left: pos.x,
        top: pos.y,
        right: pos.x + size.width as i32,
        bottom: pos.y + size.height as i32,
    };
    let work = monitor.work_area();
    let work_rect = RectBounds {
        left: work.position.x,
        top: work.position.y,
        right: work.position.x + work.size.width as i32,
        bottom: work.position.y + work.size.height as i32,
    };
    (mon_rect, work_rect)
}

fn resolve_top_pill_bounds(
    app: &AppHandle,
    window: &WebviewWindow,
    logical_width: f64,
    logical_height: f64,
) -> Result<(TopPillPhysicalBounds, f64, RectBounds, RectBounds), String> {
    let monitor = resolve_primary_monitor(app, window, "top-pill")?;
    let pos = monitor.position();
    let size = monitor.size();
    let scale = monitor.scale_factor();
    let (mon_rect, work_rect) = monitor_rects_from_tauri(&monitor);

    Ok((
        compute_top_centered_bounds(
            pos.x,
            pos.y,
            size.width,
            scale,
            logical_width,
            logical_height,
            TOP_MARGIN_LOGICAL,
        ),
        scale,
        mon_rect,
        work_rect,
    ))
}

fn resolve_bottom_dock_bounds(
    app: &AppHandle,
    window: &WebviewWindow,
    logical_width: f64,
    logical_height: f64,
) -> Result<(TopPillPhysicalBounds, f64, RectBounds, RectBounds), String> {
    let monitor = resolve_primary_monitor(app, window, "bottom-dock")?;
    let scale = monitor.scale_factor();
    let (mon_rect, work_rect) = monitor_rects_from_tauri(&monitor);
    let taskbar_hidden = app
        .try_state::<BottomDockLayoutState>()
        .map(|s| s.hide_taskbar_active.load(Ordering::Acquire))
        .unwrap_or(false);
    let margin = compute_dock_bottom_margin_logical(taskbar_hidden);

    let (area_x, area_y, area_w, area_h) = if taskbar_hidden {
        let pos = monitor.position();
        let size = monitor.size();
        (pos.x, pos.y, size.width, size.height)
    } else {
        let work = monitor.work_area();
        (
            work.position.x,
            work.position.y,
            work.size.width,
            work.size.height,
        )
    };

    Ok((
        compute_bottom_centered_bounds(
            area_x,
            area_y,
            area_w,
            area_h,
            scale,
            logical_width,
            logical_height,
            margin,
        ),
        scale,
        mon_rect,
        work_rect,
    ))
}

fn apply_physical_bounds_on_main_thread(
    app: &AppHandle,
    window: &WebviewWindow,
    bounds: TopPillPhysicalBounds,
    label: &str,
) -> Result<(), String> {
    let app_handle = app.clone();
    let win_label = label.to_string();
    let win = window.clone();
    app.run_on_main_thread(move || {
        let ensure_visible = with_overlay_core(&app_handle, &win_label, |c| {
            c.desired_hwnd_mode() != OverlayHwndMode::ExclusiveHidden
        })
        .unwrap_or(true);
        apply_frameless_win32_style(&win, false, ensure_visible);
        if let Ok(raw_hwnd) = win.hwnd() {
            let hwnd = HWND(raw_hwnd.0);
            unsafe {
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    bounds.x,
                    bounds.y,
                    bounds.width as i32,
                    bounds.height as i32,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );
            }
        }
    })
    .map_err(|e| format!("failed to schedule {label} bounds update: {e}"))
}

fn sync_overlay_visibility(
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
                let should_hide = with_overlay_core(&delayed_app, &delayed_label, |core| {
                    core.hide_generation.load(Ordering::SeqCst) == generation
                        && core.desired_hwnd_mode() == OverlayHwndMode::ExclusiveHidden
                })
                .unwrap_or(false);
                if !should_hide {
                    return;
                }
                if let Some(win) = delayed_app.get_webview_window(&delayed_label) {
                    let _ = delayed_app.run_on_main_thread(move || {
                        if let Ok(raw_hwnd) = win.hwnd() {
                            unsafe {
                                let _ = ShowWindow(HWND(raw_hwnd.0), SW_HIDE);
                            }
                        }
                    });
                }
            });
        }
        OverlayHwndMode::EdgeIndicatorClickThrough => {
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

            // Re-assert TOPMOST once after fullscreen window transition settles so Edge Indicator stays visible over video.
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

/// Centers `top-pill` along the top edge of the primary monitor with fixed canvas dimensions.
pub fn position_top_pill(app: &AppHandle) -> Result<(), String> {
    let window = app
        .get_webview_window("top-pill")
        .ok_or_else(|| String::from("top-pill window is not registered"))?;
    let (bounds, scale, mon_rect, work_rect) =
        resolve_top_pill_bounds(app, &window, TOP_PILL_CANVAS_WIDTH, TOP_PILL_CANVAS_HEIGHT)?;

    if let Some(state) = app.try_state::<TopPillLayoutState>() {
        if let Ok(mut guard) = state.core.last_bounds.lock() {
            *guard = Some(bounds);
        }
        if let Ok(mut m_guard) = state.core.monitor_rect.lock() {
            *m_guard = Some(mon_rect);
        }
        if let Ok(mut w_guard) = state.core.work_rect.lock() {
            *w_guard = Some(work_rect);
        }
        if let Ok(mut s_guard) = state.core.scale_factor.lock() {
            *s_guard = scale;
        }
    }

    apply_physical_bounds_on_main_thread(app, &window, bounds, "top-pill")
}

/// Applies live customization parameters (`cursorEdgePeekEnabled`, `cursorPeekDelayMs`,
/// `autoHidePillInFullscreen`, `topPillIdleAutoHide`, `bottomDockIdleAutoHide`, `notificationExpandEnabled`,
/// `notificationBannerDurationMs`) at runtime.
pub fn apply_customization_runtime(app: &AppHandle, config: &ShellCustomizationConfig) {
    CURSOR_EDGE_PEEK_ENABLED.store(config.cursor_edge_peek_enabled, Ordering::Release);
    CURSOR_PEEK_DELAY_MS.store(
        sanitize_cursor_peek_delay_ms(config.cursor_peek_delay_ms),
        Ordering::Release,
    );
    NOTIFICATION_EXPAND_ENABLED.store(config.notification_expand_enabled, Ordering::Release);
    NOTIFICATION_BANNER_DURATION_MS.store(
        sanitize_notification_banner_duration_ms(config.notification_banner_duration_ms),
        Ordering::Release,
    );

    let mut emit_peek_clear = false;
    if let Some(state) = app.try_state::<TopPillLayoutState>() {
        state
            .core
            .hide_in_borderless_fullscreen
            .store(config.auto_hide_pill_in_fullscreen, Ordering::Release);
        state
            .core
            .auto_hidden
            .store(config.top_pill_idle_auto_hide, Ordering::Release);
        if !config.notification_expand_enabled
            || (!config.top_pill_idle_auto_hide && !config.auto_hide_pill_in_fullscreen)
        {
            if let Ok(mut guard) = state.alert_peek_until.lock() {
                *guard = None;
            }
        }
        if !state.core.can_peek() {
            emit_peek_clear = state.core.edge_peeking.swap(false, Ordering::AcqRel);
        }
    }
    if emit_peek_clear {
        let _ = app.emit_to(
            "top-pill",
            TOP_PILL_PEEK_CHANGED_EVENT,
            &EdgePeekEvent { peeking: false },
        );
    }
    let _ = sync_overlay_visibility(app, "top-pill", || {
        let window = app.get_webview_window("top-pill")?;
        resolve_top_pill_bounds(app, &window, TOP_PILL_CANVAS_WIDTH, TOP_PILL_CANVAS_HEIGHT)
            .ok()
            .map(|b| b.0)
    });
    crate::os::taskbar::sync_idle_autohide_from_customization(
        app,
        config.bottom_dock_idle_auto_hide,
    );
}

/// Briefly peeks `top-pill` for incoming notifications only during idle auto-hide (never during fullscreen).
pub fn trigger_top_pill_alert_peek(app: &AppHandle, fallback_duration_ms: u64) {
    if !NOTIFICATION_EXPAND_ENABLED.load(Ordering::Acquire) {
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
    let banner_ms = NOTIFICATION_BANNER_DURATION_MS.load(Ordering::Acquire);
    let duration_ms = if banner_ms > 0 {
        banner_ms.saturating_add(300)
    } else {
        fallback_duration_ms
    };
    let deadline = Instant::now() + Duration::from_millis(duration_ms.max(500));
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
            &EdgePeekEvent { peeking: false },
        );
    }
    sync_overlay_visibility(app, "top-pill", || {
        let window = app.get_webview_window("top-pill")?;
        resolve_top_pill_bounds(app, &window, TOP_PILL_CANVAS_WIDTH, TOP_PILL_CANVAS_HEIGHT)
            .ok()
            .map(|b| b.0)
    })
}

/// Centers `bottom-dock` along the bottom work-area edge of the primary monitor with fixed canvas dimensions.
pub fn position_bottom_dock(app: &AppHandle) -> Result<(), String> {
    let window = app
        .get_webview_window("bottom-dock")
        .ok_or_else(|| String::from("bottom-dock window is not registered"))?;
    let (bounds, scale, mon_rect, work_rect) = resolve_bottom_dock_bounds(
        app,
        &window,
        BOTTOM_DOCK_CANVAS_WIDTH,
        BOTTOM_DOCK_CANVAS_HEIGHT,
    )?;

    if let Some(state) = app.try_state::<BottomDockLayoutState>() {
        if let Ok(mut guard) = state.core.last_bounds.lock() {
            *guard = Some(bounds);
        }
        if let Ok(mut m_guard) = state.core.monitor_rect.lock() {
            *m_guard = Some(mon_rect);
        }
        if let Ok(mut w_guard) = state.core.work_rect.lock() {
            *w_guard = Some(work_rect);
        }
        if let Ok(mut s_guard) = state.core.scale_factor.lock() {
            *s_guard = scale;
        }
    }

    apply_physical_bounds_on_main_thread(app, &window, bounds, "bottom-dock")
}

fn current_bottom_dock_bounds(app: &AppHandle) -> Option<TopPillPhysicalBounds> {
    let window = app.get_webview_window("bottom-dock")?;
    resolve_bottom_dock_bounds(
        app,
        &window,
        BOTTOM_DOCK_CANVAS_WIDTH,
        BOTTOM_DOCK_CANVAS_HEIGHT,
    )
    .ok()
    .map(|b| b.0)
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
        if mode == FullscreenMode::ExclusiveGame || !state.core.can_peek() {
            emit_peek_clear = state.core.edge_peeking.swap(false, Ordering::AcqRel);
        }
    }
    if emit_peek_clear {
        let _ = app.emit_to(
            "bottom-dock",
            BOTTOM_DOCK_PEEK_CHANGED_EVENT,
            &EdgePeekEvent { peeking: false },
        );
    }
    sync_overlay_visibility(app, "bottom-dock", || current_bottom_dock_bounds(app))
}

/// Temporarily forces `bottom-dock` visible while Search or Switcher is open (except in `ExclusiveGame`).
pub fn set_bottom_dock_overlay_active(app: &AppHandle, active: bool) -> Result<(), String> {
    if let Some(state) = app.try_state::<BottomDockLayoutState>() {
        state.core.overlay_active.store(active, Ordering::Release);
    }
    sync_overlay_visibility(app, "bottom-dock", || current_bottom_dock_bounds(app))
}

/// Hides/restores `bottom-dock` for maximized-window or idle auto-hide without overriding fullscreen priority.
pub fn set_bottom_dock_auto_hidden(app: &AppHandle, hidden: bool) -> Result<(), String> {
    let mut emit_peek_clear = false;
    if let Some(state) = app.try_state::<BottomDockLayoutState>() {
        state.core.auto_hidden.store(hidden, Ordering::Release);
        if !state.core.can_peek() {
            emit_peek_clear = state.core.edge_peeking.swap(false, Ordering::AcqRel);
        }
    }
    if emit_peek_clear {
        let _ = app.emit_to(
            "bottom-dock",
            BOTTOM_DOCK_PEEK_CHANGED_EVENT,
            &EdgePeekEvent { peeking: false },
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

/// Updates whether the Windows taskbar is hidden so `bottom-dock` anchors to monitor edge vs work area.
pub fn set_bottom_dock_taskbar_hidden_flag(app: &AppHandle, taskbar_hidden: bool) {
    if let Some(state) = app.try_state::<BottomDockLayoutState>() {
        state
            .hide_taskbar_active
            .store(taskbar_hidden, Ordering::Release);
    }
    let _ = position_bottom_dock(app);
}

pub(super) fn sync_top_pill_peek_state(app: &AppHandle, peeking: bool) {
    if let Some(state) = app.try_state::<TopPillLayoutState>() {
        state.core.edge_peeking.store(peeking, Ordering::Release);
    }
    let _ = app.emit_to(
        "top-pill",
        TOP_PILL_PEEK_CHANGED_EVENT,
        &EdgePeekEvent { peeking },
    );
    let _ = sync_overlay_visibility(app, "top-pill", || {
        let window = app.get_webview_window("top-pill")?;
        resolve_top_pill_bounds(app, &window, TOP_PILL_CANVAS_WIDTH, TOP_PILL_CANVAS_HEIGHT)
            .ok()
            .map(|b| b.0)
    });
}

pub(super) fn sync_bottom_dock_peek_state(app: &AppHandle, peeking: bool) {
    if let Some(state) = app.try_state::<BottomDockLayoutState>() {
        state.core.edge_peeking.store(peeking, Ordering::Release);
    }
    let _ = app.emit_to(
        "bottom-dock",
        BOTTOM_DOCK_PEEK_CHANGED_EVENT,
        &EdgePeekEvent { peeking },
    );
    let _ = sync_overlay_visibility(app, "bottom-dock", || current_bottom_dock_bounds(app));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compute_top_centered_bounds_handles_dpi_and_negative_monitor_origins() {
        assert_eq!(
            compute_top_centered_bounds(0, 0, 1920, 1.0, 240.0, 50.0, 4.0),
            TopPillPhysicalBounds {
                x: 840,
                y: 4,
                width: 240,
                height: 50,
            }
        );

        assert_eq!(
            compute_top_centered_bounds(0, 0, 3840, 1.5, 240.0, 50.0, 4.0),
            TopPillPhysicalBounds {
                x: 1740,
                y: 6,
                width: 360,
                height: 75,
            }
        );

        assert_eq!(
            compute_top_centered_bounds(-2560, 120, 2560, 1.25, 360.0, 200.0, 4.0),
            TopPillPhysicalBounds {
                x: -1505,
                y: 125,
                width: 450,
                height: 250,
            }
        );
    }

    #[test]
    fn compute_bottom_centered_bounds_respects_work_area_and_dpi() {
        assert_eq!(
            compute_bottom_centered_bounds(0, 0, 1920, 1032, 1.0, 840.0, 64.0, 8.0),
            TopPillPhysicalBounds {
                x: 540,
                y: 960,
                width: 840,
                height: 64,
            }
        );

        assert_eq!(
            compute_bottom_centered_bounds(0, 0, 3840, 2088, 1.5, 800.0, 60.0, 8.0),
            TopPillPhysicalBounds {
                x: 1320,
                y: 1986,
                width: 1200,
                height: 90,
            }
        );
    }

    #[test]
    fn sanitize_logical_size_clamps_and_handles_non_finite_values() {
        assert_eq!(
            sanitize_bottom_dock_logical_size(f64::INFINITY, 60.0),
            (840.0, 120.0)
        );
    }

    #[test]
    fn compute_bottom_centered_bounds_clamps_fixed_canvas_on_compact_displays() {
        let clamped = compute_bottom_centered_bounds(0, 0, 1280, 720, 1.5, 1200.0, 500.0, 8.0);
        assert!(clamped.width <= 1280);
        assert!(clamped.height <= 720);
        assert!(clamped.x >= 0);
        assert!(clamped.y >= 0);
    }

    #[test]
    fn compute_dock_bottom_margin_adapts_to_taskbar_visibility() {
        assert_eq!(compute_dock_bottom_margin_logical(true), 3.0);
        assert_eq!(compute_dock_bottom_margin_logical(false), 8.0);
    }
}

use std::sync::atomic::{AtomicU64, AtomicU8, Ordering};
use std::sync::{Mutex, OnceLock};

use tauri::{AppHandle, Emitter, Manager, WebviewWindow};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, BringWindowToTop, GetForegroundWindow, GetWindowLongPtrW,
    GetWindowRect, GetWindowThreadProcessId, SetForegroundWindow, SetWindowLongPtrW, SetWindowPos,
    ShowWindow, ASFW_ANY, GWL_EXSTYLE, HWND_TOPMOST, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SW_SHOW, WS_EX_NOACTIVATE,
};

#[link(name = "user32")]
extern "system" {
    fn GetDpiForWindow(hwnd: HWND) -> u32;
}

use crate::models::{
    sanitize_cursor_peek_delay_ms, sanitize_notification_banner_duration_ms, BottomDockLayoutMode,
    EdgePeekEvent, FullscreenMode, ShellCustomizationConfig, ShellSizePreset, TopPillLayoutMode,
    TARGET_MONITOR_PRIMARY,
};

#[cfg(test)]
use super::bounds_math::TOP_MARGIN_LOGICAL;
pub use super::bounds_math::{
    active_pill_window_label_for_layout, compute_bottom_centered_bounds,
    compute_bottom_dock_bounds_for_layout, compute_dock_bottom_margin_for_layout,
    compute_dock_bottom_margin_logical, compute_top_centered_bounds,
    compute_top_pill_top_margin_logical, sanitize_bottom_dock_logical_size,
};
use super::bounds_math::{effective_scale_from_hwnd_dpi, rect_matches_bounds};
pub use super::monitor::{
    current_target_monitor_rect, resolve_active_target_monitor, select_target_monitor_index,
};
use super::monitor::{resolve_bottom_dock_bounds, resolve_top_pill_bounds};
use super::subclass::apply_frameless_win32_style;
use super::visibility::sync_overlay_visibility;
pub use super::visibility::{
    are_all_overlays_hidden_and_idle, clear_top_pill_alert_peek, set_bottom_dock_auto_hidden,
    set_bottom_dock_fullscreen_mode, set_bottom_dock_overlay_active, set_top_pill_fullscreen_mode,
    trigger_top_pill_alert_peek,
};
use super::{
    normalize_scale, with_overlay_core, BottomDockLayoutState, OverlayHwndMode, TopPillLayoutState,
    TopPillPhysicalBounds, BOTTOM_DOCK_CANVAS_HEIGHT, BOTTOM_DOCK_CANVAS_WIDTH,
    CURSOR_EDGE_PEEK_ENABLED, CURSOR_PEEK_DELAY_MS, NOTIFICATION_BANNER_DURATION_MS,
    NOTIFICATION_EXPAND_ENABLED, TOP_PILL_CANVAS_HEIGHT, TOP_PILL_CANVAS_WIDTH,
    TOP_PILL_PEEK_CHANGED_EVENT,
};

pub fn active_pill_window_label(app: &AppHandle) -> &'static str {
    active_pill_window_label_for_layout(crate::commands::system::current_bottom_dock_layout_mode(
        app,
    ))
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

static LAST_APPLIED_TARGET_MONITOR_ID: OnceLock<Mutex<String>> = OnceLock::new();
static LAST_APPLIED_TOP_PILL_LAYOUT: AtomicU8 = AtomicU8::new(0);
static LAST_APPLIED_BOTTOM_DOCK_LAYOUT: AtomicU8 = AtomicU8::new(0);
static LAST_APPLIED_SIZE_SCALE_KEY: AtomicU64 = AtomicU64::new(0);

fn size_preset_to_u8(size: ShellSizePreset) -> u8 {
    match size {
        ShellSizePreset::Compact => 0,
        ShellSizePreset::Default => 1,
        ShellSizePreset::Large => 2,
    }
}

fn pack_size_scale_key(config: &ShellCustomizationConfig) -> u64 {
    ((size_preset_to_u8(config.top_pill_size) as u64) << 40)
        | ((size_preset_to_u8(config.bottom_dock_size) as u64) << 32)
        | ((config.top_pill_scale_percent as u64) << 16)
        | (config.bottom_dock_scale_percent as u64)
}

fn top_pill_layout_to_u8(mode: TopPillLayoutMode) -> u8 {
    match mode {
        TopPillLayoutMode::Floating => 0,
        TopPillLayoutMode::Notch => 1,
    }
}

fn bottom_dock_layout_to_u8(mode: BottomDockLayoutMode) -> u8 {
    match mode {
        BottomDockLayoutMode::Floating => 0,
        BottomDockLayoutMode::AttachedIsland => 1,
        BottomDockLayoutMode::FullWidthBar => 2,
        BottomDockLayoutMode::TopFloatingSplit => 3,
    }
}

fn apply_physical_bounds_on_main_thread(
    app: &AppHandle,
    window: &WebviewWindow,
    bounds: TopPillPhysicalBounds,
    expected_scale: f64,
    label: &str,
    recompute_for_scale: impl FnOnce(f64) -> TopPillPhysicalBounds + Send + 'static,
) -> Result<(), String> {
    let app_handle = app.clone();
    let win_label = label.to_string();
    let win = window.clone();
    let norm_expected_scale = normalize_scale(expected_scale);
    app.run_on_main_thread(move || {
        let ensure_visible = with_overlay_core(&app_handle, &win_label, |c| {
            c.desired_hwnd_mode() != OverlayHwndMode::ExclusiveHidden
        })
        .unwrap_or(true);
        apply_frameless_win32_style(&win, false, ensure_visible);
        if let Ok(raw_hwnd) = win.hwnd() {
            let hwnd = HWND(raw_hwnd.0);
            unsafe {
                let mut current_rect = RECT::default();
                let current_dpi = GetDpiForWindow(hwnd);
                let current_scale = effective_scale_from_hwnd_dpi(norm_expected_scale, current_dpi);
                if GetWindowRect(hwnd, &mut current_rect).is_ok()
                    && rect_matches_bounds(&current_rect, bounds)
                    && (current_scale - norm_expected_scale).abs() <= 0.001
                {
                    return;
                }

                // Pass 1: Move HWND to the target monitor so Windows/tao/WebView2 settle WM_DPICHANGED.
                let _ = SetWindowPos(
                    hwnd,
                    None,
                    bounds.x,
                    bounds.y,
                    bounds.width as i32,
                    bounds.height as i32,
                    SWP_NOZORDER | SWP_NOACTIVATE,
                );

                let post_dpi = GetDpiForWindow(hwnd);
                let actual_scale = effective_scale_from_hwnd_dpi(norm_expected_scale, post_dpi);
                let target_bounds = if (actual_scale - norm_expected_scale).abs() > 0.001 {
                    let adjusted = recompute_for_scale(actual_scale);
                    let _ = with_overlay_core(&app_handle, &win_label, |core| {
                        if let Ok(mut guard) = core.last_bounds.lock() {
                            *guard = Some(adjusted);
                        }
                        if let Ok(mut s_guard) = core.scale_factor.lock() {
                            *s_guard = actual_scale;
                        }
                    });
                    adjusted
                } else {
                    bounds
                };

                // Pass 2: Re-lock exact physical bounds if WM_DPICHANGED stretched or shifted the rect.
                let mut after_rect = RECT::default();
                let rect_ok = GetWindowRect(hwnd, &mut after_rect).is_ok()
                    && rect_matches_bounds(&after_rect, target_bounds);
                if !rect_ok {
                    let _ = SetWindowPos(
                        hwnd,
                        None,
                        target_bounds.x,
                        target_bounds.y,
                        target_bounds.width as i32,
                        target_bounds.height as i32,
                        SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                    );
                    apply_frameless_win32_style(&win, false, ensure_visible);
                }
            }
        }
    })
    .map_err(|e| format!("failed to schedule {label} bounds update: {e}"))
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

    let mon_w = (mon_rect.right - mon_rect.left).max(1) as u32;
    let top_margin = compute_top_pill_top_margin_logical(
        crate::commands::system::current_top_pill_layout_mode(app),
    );
    apply_physical_bounds_on_main_thread(
        app,
        &window,
        bounds,
        scale,
        "top-pill",
        move |actual_scale| {
            compute_top_centered_bounds(
                mon_rect.left,
                mon_rect.top,
                mon_w,
                actual_scale,
                TOP_PILL_CANVAS_WIDTH,
                TOP_PILL_CANVAS_HEIGHT,
                top_margin,
            )
        },
    )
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

    let is_top_split = config.bottom_dock_layout_mode == BottomDockLayoutMode::TopFloatingSplit;
    let effective_dock_idle_hide = if is_top_split {
        config.top_pill_idle_auto_hide || config.bottom_dock_idle_auto_hide
    } else {
        config.bottom_dock_idle_auto_hide
    };

    let mut emit_peek_clear = false;
    let mut unsuppressed_top_pill = false;
    if let Some(state) = app.try_state::<TopPillLayoutState>() {
        let was_suppressed = state.core.suppressed.swap(is_top_split, Ordering::AcqRel);
        unsuppressed_top_pill = was_suppressed && !is_top_split;
        state
            .core
            .hide_in_borderless_fullscreen
            .store(config.auto_hide_pill_in_fullscreen, Ordering::Release);
        state
            .core
            .auto_hidden
            .store(config.top_pill_idle_auto_hide, Ordering::Release);
        if is_top_split
            || !config.notification_expand_enabled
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
    if let Some(dock_state) = app.try_state::<BottomDockLayoutState>() {
        if !is_top_split || !config.notification_expand_enabled {
            if let Ok(mut guard) = dock_state.alert_peek_until.lock() {
                *guard = None;
            }
            dock_state.alert_peek_only.store(false, Ordering::Release);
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
    if unsuppressed_top_pill {
        let _ = position_top_pill(app);
    }
    let _ = sync_overlay_visibility(app, "top-pill", || {
        let window = app.get_webview_window("top-pill")?;
        resolve_top_pill_bounds(app, &window, TOP_PILL_CANVAS_WIDTH, TOP_PILL_CANVAS_HEIGHT)
            .ok()
            .map(|b| b.0)
    });
    crate::os::taskbar::sync_idle_autohide_from_customization(app, effective_dock_idle_hide);

    let monitor_changed = {
        let cell = LAST_APPLIED_TARGET_MONITOR_ID
            .get_or_init(|| Mutex::new(String::from(TARGET_MONITOR_PRIMARY)));
        if let Ok(mut guard) = cell.lock() {
            if *guard != config.target_monitor_id {
                *guard = config.target_monitor_id.clone();
                true
            } else {
                false
            }
        } else {
            false
        }
    };
    let pill_layout_changed = LAST_APPLIED_TOP_PILL_LAYOUT.swap(
        top_pill_layout_to_u8(config.top_pill_layout_mode),
        Ordering::AcqRel,
    ) != top_pill_layout_to_u8(config.top_pill_layout_mode);
    let dock_layout_changed = LAST_APPLIED_BOTTOM_DOCK_LAYOUT.swap(
        bottom_dock_layout_to_u8(config.bottom_dock_layout_mode),
        Ordering::AcqRel,
    ) != bottom_dock_layout_to_u8(config.bottom_dock_layout_mode);
    let next_size_scale_key = pack_size_scale_key(config);
    let size_or_scale_changed = LAST_APPLIED_SIZE_SCALE_KEY
        .swap(next_size_scale_key, Ordering::AcqRel)
        != next_size_scale_key;

    if monitor_changed || dock_layout_changed || size_or_scale_changed {
        crate::os::taskbar::refresh_work_area_on_display_change(app);
        let _ = position_top_pill(app);
        let _ = position_bottom_dock(app);
    } else if pill_layout_changed {
        let _ = position_top_pill(app);
    }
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

    let taskbar_hidden = app
        .try_state::<BottomDockLayoutState>()
        .map(|s| s.hide_taskbar_active.load(Ordering::Acquire))
        .unwrap_or(false);
    let layout_mode = crate::commands::system::current_bottom_dock_layout_mode(app);
    let area = if taskbar_hidden || layout_mode == BottomDockLayoutMode::TopFloatingSplit {
        mon_rect
    } else {
        work_rect
    };
    let area_w = (area.right - area.left).max(1) as u32;
    let area_h = (area.bottom - area.top).max(1) as u32;

    apply_physical_bounds_on_main_thread(
        app,
        &window,
        bounds,
        scale,
        "bottom-dock",
        move |actual_scale| {
            compute_bottom_dock_bounds_for_layout(
                area.left,
                area.top,
                area_w,
                area_h,
                actual_scale,
                BOTTOM_DOCK_CANVAS_WIDTH,
                BOTTOM_DOCK_CANVAS_HEIGHT,
                taskbar_hidden,
                layout_mode,
            )
        },
    )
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

    #[test]
    fn select_target_monitor_index_matches_exact_id_and_falls_back_to_primary() {
        use crate::models::MonitorInfo;

        let monitors = vec![
            MonitorInfo {
                id: r"\\.\DISPLAY2@-2560,0:2560x1440".into(),
                name: "Display 2".into(),
                width: 2560,
                height: 1440,
                x: -2560,
                y: 0,
                scale_factor: 1.25,
                is_primary: false,
            },
            MonitorInfo {
                id: r"\\.\DISPLAY1@0,0:1920x1080".into(),
                name: "Display 1".into(),
                width: 1920,
                height: 1080,
                x: 0,
                y: 0,
                scale_factor: 1.0,
                is_primary: true,
            },
        ];

        assert_eq!(select_target_monitor_index(&monitors, "primary"), Some(1));
        assert_eq!(select_target_monitor_index(&monitors, ""), Some(1));
        assert_eq!(
            select_target_monitor_index(&monitors, r"\\.\DISPLAY2@-2560,0:2560x1440"),
            Some(0)
        );
        // Unplugged monitor falls back safely to primary monitor
        assert_eq!(
            select_target_monitor_index(&monitors, r"\\.\DISPLAY3@1920,0:1920x1080"),
            Some(1)
        );
        // Empty list returns None
        assert_eq!(select_target_monitor_index(&[], "primary"), None);
        // If no primary flag is set, falls back to first monitor
        let no_primary = vec![monitors[0].clone()];
        assert_eq!(
            select_target_monitor_index(&no_primary, r"\\.\DISPLAY3@1920,0:1920x1080"),
            Some(0)
        );
    }

    #[test]
    fn mixed_dpi_1080p_bounds_stay_centered_and_clamped_across_scales() {
        for scale in [1.0_f64, 1.25, 1.5, 1.75] {
            let pill = compute_top_centered_bounds(
                0,
                0,
                1920,
                scale,
                TOP_PILL_CANVAS_WIDTH,
                TOP_PILL_CANVAS_HEIGHT,
                TOP_MARGIN_LOGICAL,
            );
            let twice_pill_center = (pill.x as i64) * 2 + pill.width as i64;
            let twice_monitor_center = 1920_i64;
            assert!(
                (twice_pill_center - twice_monitor_center).abs() <= 1,
                "top-pill off-center at scale {scale}: {pill:?}"
            );

            for (area_h, taskbar_hidden) in [(1080_u32, true), (1032_u32, false)] {
                let margin = compute_dock_bottom_margin_logical(taskbar_hidden);
                let dock = compute_bottom_centered_bounds(
                    0,
                    0,
                    1920,
                    area_h,
                    scale,
                    BOTTOM_DOCK_CANVAS_WIDTH,
                    BOTTOM_DOCK_CANVAS_HEIGHT,
                    margin,
                );
                assert!(
                    dock.y >= 0,
                    "bottom-dock top above area at scale {scale}: {dock:?}"
                );
                assert!(
                    (dock.y as i64) + (dock.height as i64) <= area_h as i64,
                    "bottom-dock bottom exceeds area at scale {scale}: {dock:?}"
                );
            }
        }
    }

    #[test]
    fn rect_matches_bounds_detects_wm_dpichanged_double_scaling_mismatch() {
        let target = compute_top_centered_bounds(
            0,
            0,
            1920,
            1.25,
            TOP_PILL_CANVAS_WIDTH,
            TOP_PILL_CANVAS_HEIGHT,
            TOP_MARGIN_LOGICAL,
        );
        let exact = RECT {
            left: target.x,
            top: target.y,
            right: target.x + target.width as i32,
            bottom: target.y + target.height as i32,
        };
        assert!(rect_matches_bounds(&exact, target));

        // Simulate WM_DPICHANGED stretching an already-scaled 1.25x rect by another 1.25x.
        let double_scaled = RECT {
            left: target.x,
            top: target.y,
            right: target.x + ((target.width as f64) * 1.25).round() as i32,
            bottom: target.y + ((target.height as f64) * 1.25).round() as i32,
        };
        assert!(!rect_matches_bounds(&double_scaled, target));

        let shifted = RECT {
            left: target.x + 75,
            top: target.y,
            right: target.x + 75 + target.width as i32,
            bottom: target.y + target.height as i32,
        };
        assert!(!rect_matches_bounds(&shifted, target));
    }

    #[test]
    fn effective_scale_prefers_actual_hwnd_dpi_over_stale_monitor_scale() {
        assert!((effective_scale_from_hwnd_dpi(1.0, 120) - 1.25).abs() < 1e-6);
        assert!((effective_scale_from_hwnd_dpi(1.0, 144) - 1.5).abs() < 1e-6);
        assert!((effective_scale_from_hwnd_dpi(1.25, 0) - 1.25).abs() < 1e-6);
    }

    #[test]
    fn layout_modes_control_top_margin_bottom_margin_and_full_width_bar_bounds() {
        use crate::models::{BottomDockLayoutMode, TopPillLayoutMode};

        // Top Pill: Notch sits flush at y = monitor.top (0.0 margin), Floating keeps 2.0 logical margin.
        assert_eq!(
            compute_top_pill_top_margin_logical(TopPillLayoutMode::Floating),
            TOP_MARGIN_LOGICAL
        );
        assert_eq!(
            compute_top_pill_top_margin_logical(TopPillLayoutMode::Notch),
            0.0
        );

        let notch_bounds = compute_top_centered_bounds(
            -2560,
            120,
            2560,
            1.25,
            TOP_PILL_CANVAS_WIDTH,
            TOP_PILL_CANVAS_HEIGHT,
            compute_top_pill_top_margin_logical(TopPillLayoutMode::Notch),
        );
        assert_eq!(notch_bounds.y, 120);

        // Bottom Dock margins: Floating adapts to taskbar visibility, Attached & FullWidthBar are flush (0.0).
        assert_eq!(
            compute_dock_bottom_margin_for_layout(true, BottomDockLayoutMode::Floating),
            3.0
        );
        assert_eq!(
            compute_dock_bottom_margin_for_layout(false, BottomDockLayoutMode::Floating),
            8.0
        );
        assert_eq!(
            compute_dock_bottom_margin_for_layout(true, BottomDockLayoutMode::AttachedIsland),
            0.0
        );
        assert_eq!(
            compute_dock_bottom_margin_for_layout(false, BottomDockLayoutMode::AttachedIsland),
            0.0
        );
        assert_eq!(
            compute_dock_bottom_margin_for_layout(true, BottomDockLayoutMode::FullWidthBar),
            0.0
        );

        // AttachedIsland stays centered at canvas width and flush at work/monitor bottom.
        let attached = compute_bottom_dock_bounds_for_layout(
            0,
            0,
            1920,
            1080,
            1.0,
            BOTTOM_DOCK_CANVAS_WIDTH,
            BOTTOM_DOCK_CANVAS_HEIGHT,
            true,
            BottomDockLayoutMode::AttachedIsland,
        );
        assert_eq!(attached.width, 1380);
        assert_eq!(attached.x, 270);
        assert_eq!(attached.y + attached.height as i32, 1080);

        // FullWidthBar spans the entire monitor width edge-to-edge and flush to bottom across mixed DPI.
        let full_bar_1x = compute_bottom_dock_bounds_for_layout(
            0,
            0,
            1920,
            1080,
            1.0,
            BOTTOM_DOCK_CANVAS_WIDTH,
            BOTTOM_DOCK_CANVAS_HEIGHT,
            true,
            BottomDockLayoutMode::FullWidthBar,
        );
        assert_eq!(full_bar_1x.x, 0);
        assert_eq!(full_bar_1x.width, 1920);
        assert_eq!(full_bar_1x.height, 560);
        assert_eq!(full_bar_1x.y + full_bar_1x.height as i32, 1080);

        let full_bar_hidpi = compute_bottom_dock_bounds_for_layout(
            -2560,
            0,
            2560,
            1440,
            1.25,
            BOTTOM_DOCK_CANVAS_WIDTH,
            BOTTOM_DOCK_CANVAS_HEIGHT,
            true,
            BottomDockLayoutMode::FullWidthBar,
        );
        assert_eq!(full_bar_hidpi.x, -2560);
        assert_eq!(full_bar_hidpi.width, 2560);
        assert_eq!(full_bar_hidpi.height, 700);
        assert_eq!(full_bar_hidpi.y + full_bar_hidpi.height as i32, 1440);
    }

    #[test]
    fn top_floating_split_anchors_to_top_edge_across_dpi_scales_and_origins() {
        use crate::models::{BottomDockLayoutMode, TopPillLayoutMode};

        // 1.0x DPI on 1920x1080 primary
        let split_1x = compute_bottom_dock_bounds_for_layout(
            0,
            0,
            1920,
            1080,
            1.0,
            BOTTOM_DOCK_CANVAS_WIDTH,
            BOTTOM_DOCK_CANVAS_HEIGHT,
            true,
            BottomDockLayoutMode::TopFloatingSplit,
        );
        let expected_top_1x =
            (compute_top_pill_top_margin_logical(TopPillLayoutMode::Floating) * 1.0).round() as i32;
        assert_eq!(split_1x.x, 0);
        assert_eq!(split_1x.y, expected_top_1x);
        assert_eq!(split_1x.width, 1920);
        assert_eq!(split_1x.height, 560);

        // 1.25x DPI on negative-origin secondary 2560x1440
        let split_125 = compute_bottom_dock_bounds_for_layout(
            -2560,
            120,
            2560,
            1440,
            1.25,
            BOTTOM_DOCK_CANVAS_WIDTH,
            BOTTOM_DOCK_CANVAS_HEIGHT,
            false,
            BottomDockLayoutMode::TopFloatingSplit,
        );
        let expected_top_125 = 120
            + (compute_top_pill_top_margin_logical(TopPillLayoutMode::Floating) * 1.25).round()
                as i32;
        assert_eq!(split_125.x, -2560);
        assert_eq!(split_125.y, expected_top_125);
        assert_eq!(split_125.width, 2560);
        assert_eq!(split_125.height, 700);

        // 1.5x DPI on 1920x1080 clamps height safely inside monitor height
        let split_150 = compute_bottom_dock_bounds_for_layout(
            0,
            0,
            1920,
            1080,
            1.5,
            BOTTOM_DOCK_CANVAS_WIDTH,
            BOTTOM_DOCK_CANVAS_HEIGHT,
            true,
            BottomDockLayoutMode::TopFloatingSplit,
        );
        let expected_top_150 =
            (compute_top_pill_top_margin_logical(TopPillLayoutMode::Floating) * 1.5).round() as i32;
        assert_eq!(split_150.x, 0);
        assert_eq!(split_150.y, expected_top_150);
        assert_eq!(split_150.width, 1920);
        assert_eq!(split_150.height, 840);
        assert!(split_150.y + split_150.height as i32 <= 1080);
    }

    #[test]
    fn active_pill_window_label_routes_to_bottom_dock_only_in_top_floating_split() {
        assert_eq!(
            active_pill_window_label_for_layout(BottomDockLayoutMode::TopFloatingSplit),
            "bottom-dock"
        );
        assert_eq!(
            active_pill_window_label_for_layout(BottomDockLayoutMode::Floating),
            "top-pill"
        );
        assert_eq!(
            active_pill_window_label_for_layout(BottomDockLayoutMode::AttachedIsland),
            "top-pill"
        );
        assert_eq!(
            active_pill_window_label_for_layout(BottomDockLayoutMode::FullWidthBar),
            "top-pill"
        );
    }

    #[test]
    fn suppressed_top_pill_state_hides_and_disables_peek_until_restored() {
        let state = TopPillLayoutState::default();
        assert_eq!(
            state.core.desired_hwnd_mode(),
            OverlayHwndMode::InteractiveVisible
        );
        state.core.suppressed.store(true, Ordering::Release);
        assert_eq!(
            state.core.desired_hwnd_mode(),
            OverlayHwndMode::ExclusiveHidden
        );
        assert!(!state.core.can_peek());
        assert!(state.core.is_hidden());

        state.core.suppressed.store(false, Ordering::Release);
        assert_eq!(
            state.core.desired_hwnd_mode(),
            OverlayHwndMode::InteractiveVisible
        );
    }
}

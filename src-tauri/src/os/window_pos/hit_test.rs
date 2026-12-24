use std::sync::atomic::Ordering;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter, Manager, WebviewWindow};
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetWindowLongPtrW, SetWindowLongPtrW, SetWindowPos, GWL_EXSTYLE,
    SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, WS_EX_LAYERED,
    WS_EX_TRANSPARENT,
};

use crate::models::{BottomDockLayoutMode, DockControlsOpenEvent, DockRect, FullscreenMode};
use crate::os::fullscreen::RectBounds;

use super::positioning::{
    active_pill_window_label, sync_bottom_dock_peek_state, sync_top_pill_peek_state,
};
use super::subclass::{apply_frameless_win32_style, enforce_frameless_ex_style_bits};
use super::{
    normalize_scale, with_overlay_core, BottomDockLayoutState, TopPillLayoutState,
    TopPillPhysicalBounds, CURSOR_EDGE_PEEK_ENABLED, CURSOR_PEEK_DELAY_MS,
    DOCK_CONTROLS_OPEN_CHANGED_EVENT, EDGE_PEEK_DWELL_MS, EDGE_PEEK_HIDE_GRACE_MS,
};

const PILL_HIT_TEST_ACTIVE_MS: u64 = 20;
const PILL_HIT_TEST_IDLE_MS: u64 = 40;
const PILL_HIT_TEST_NEAR_MARGIN_PX: i32 = 40;
const HIT_TEST_ACTIVE_MS: u64 = 18;
const HIT_TEST_IDLE_MS: u64 = 32;
const HIT_TEST_NEAR_MARGIN_PX: i32 = 40;
const DOCK_HOVER_HYSTERESIS_PX: f64 = 6.0;
const TOP_PILL_PEEK_EDGE_PX: i32 = 2;
const TOP_PILL_PEEK_BAND_HALF_LOGICAL: f64 = 200.0;
const TOP_SPLIT_SAFE_CORNER_LOGICAL: f64 = 96.0;
const BOTTOM_DOCK_PEEK_EDGE_PX: i32 = 2;
const BOTTOM_DOCK_PEEK_BAND_HALF_LOGICAL: f64 = 400.0;

#[derive(Debug, Clone, Default)]
pub struct EdgePeekTracker {
    pub peeking: bool,
    dwell_started: Option<Instant>,
    leave_started: Option<Instant>,
}

impl EdgePeekTracker {
    pub fn step(
        &mut self,
        now: Instant,
        can_peek: bool,
        in_trigger_zone: bool,
        keep_open: bool,
        dwell_ms: u64,
        grace_ms: u64,
    ) -> Option<bool> {
        self.step_with_alert(
            now,
            can_peek,
            in_trigger_zone,
            keep_open,
            false,
            dwell_ms,
            grace_ms,
        )
    }

    #[allow(clippy::too_many_arguments)]
    pub fn step_with_alert(
        &mut self,
        now: Instant,
        can_peek: bool,
        in_trigger_zone: bool,
        keep_open: bool,
        alert_peeking: bool,
        dwell_ms: u64,
        grace_ms: u64,
    ) -> Option<bool> {
        if !can_peek {
            self.dwell_started = None;
            self.leave_started = None;
            if self.peeking {
                self.peeking = false;
                return Some(false);
            }
            return None;
        }

        if alert_peeking {
            self.dwell_started = None;
            self.leave_started = None;
            if !self.peeking {
                self.peeking = true;
                return Some(true);
            }
            return None;
        }

        if !self.peeking {
            self.leave_started = None;
            if in_trigger_zone {
                let start = *self.dwell_started.get_or_insert(now);
                if now.saturating_duration_since(start).as_millis() >= dwell_ms as u128 {
                    self.peeking = true;
                    self.dwell_started = None;
                    return Some(true);
                }
            } else {
                self.dwell_started = None;
            }
            return None;
        }

        self.dwell_started = None;
        if in_trigger_zone || keep_open {
            self.leave_started = None;
            return None;
        }

        let leave_start = *self.leave_started.get_or_insert(now);
        if now.saturating_duration_since(leave_start).as_millis() >= grace_ms as u128 {
            self.peeking = false;
            self.leave_started = None;
            return Some(false);
        }
        None
    }

    fn is_dwelling(&self) -> bool {
        !self.peeking && self.dwell_started.is_some()
    }
}

pub fn is_cursor_in_top_pill_peek_zone(
    cursor_x: i32,
    cursor_y: i32,
    monitor: RectBounds,
    scale_factor: f64,
) -> bool {
    let mon_w = monitor.right - monitor.left;
    if mon_w <= 0 || monitor.bottom <= monitor.top {
        return false;
    }
    if cursor_y < monitor.top || cursor_y > monitor.top + TOP_PILL_PEEK_EDGE_PX {
        return false;
    }
    let scale = normalize_scale(scale_factor);
    let desired_half = (TOP_PILL_PEEK_BAND_HALF_LOGICAL * scale).round() as i32;
    let max_half = ((mon_w as f64) * 0.35).round() as i32;
    let half_band = desired_half.min(max_half).max(40);
    let center_x = monitor.left + mon_w / 2;
    cursor_x >= center_x - half_band && cursor_x <= center_x + half_band
}

pub fn is_cursor_in_top_split_peek_zone(
    cursor_x: i32,
    cursor_y: i32,
    monitor: RectBounds,
    scale_factor: f64,
) -> bool {
    let mon_w = monitor.right - monitor.left;
    if mon_w <= 0 || monitor.bottom <= monitor.top {
        return false;
    }
    if cursor_y < monitor.top || cursor_y > monitor.top + TOP_PILL_PEEK_EDGE_PX {
        return false;
    }
    let safe_corner_px =
        (TOP_SPLIT_SAFE_CORNER_LOGICAL * normalize_scale(scale_factor)).round() as i32;
    let left = monitor.left + safe_corner_px;
    let right = monitor.right - safe_corner_px;
    if left > right {
        return false;
    }
    cursor_x >= left && cursor_x <= right
}

pub fn is_cursor_in_bottom_dock_peek_zone(
    cursor_x: i32,
    cursor_y: i32,
    monitor: RectBounds,
    work_area: RectBounds,
    scale_factor: f64,
    hide_taskbar: bool,
    is_fullscreen: bool,
) -> bool {
    let mon_w = monitor.right - monitor.left;
    if mon_w <= 0 || monitor.bottom <= monitor.top {
        return false;
    }
    let edge_y = if hide_taskbar || is_fullscreen {
        monitor.bottom
    } else {
        work_area.bottom
    };
    if cursor_y < edge_y - BOTTOM_DOCK_PEEK_EDGE_PX || cursor_y > edge_y + BOTTOM_DOCK_PEEK_EDGE_PX
    {
        return false;
    }
    let scale = normalize_scale(scale_factor);
    let desired_half = (BOTTOM_DOCK_PEEK_BAND_HALF_LOGICAL * scale).round() as i32;
    let max_half = ((mon_w as f64) * 0.42).round() as i32;
    let half_band = desired_half.min(max_half).max(120);
    let center_x = monitor.left + mon_w / 2;
    cursor_x >= center_x - half_band && cursor_x <= center_x + half_band
}

pub fn is_point_in_interactive_rects_with_margin(
    cursor_x: i32,
    cursor_y: i32,
    bounds: TopPillPhysicalBounds,
    scale_factor: f64,
    rects: &[DockRect],
    margin_logical: f64,
) -> bool {
    if rects.is_empty() {
        return false;
    }
    let scale = normalize_scale(scale_factor);
    let rel_x = (cursor_x - bounds.x) as f64 / scale;
    let rel_y = (cursor_y - bounds.y) as f64 / scale;
    let margin = margin_logical.max(0.0);
    if rel_x < -margin || rel_y < -margin {
        return false;
    }
    rects.iter().any(|r| {
        r.width > 0.0
            && r.height > 0.0
            && rel_x >= r.x - margin
            && rel_x <= r.x + r.width + margin
            && rel_y >= r.y - margin
            && rel_y <= r.y + r.height + margin
    })
}

pub fn is_point_in_interactive_rects(
    cursor_x: i32,
    cursor_y: i32,
    bounds: TopPillPhysicalBounds,
    scale_factor: f64,
    rects: &[DockRect],
) -> bool {
    is_point_in_interactive_rects_with_margin(cursor_x, cursor_y, bounds, scale_factor, rects, 0.0)
}

/// Updates `top-pill` hit-tested interactive capsule rectangles without resizing the native HWND.
#[tauri::command]
pub fn set_top_pill_interactive_rects(
    app: AppHandle,
    rects: Vec<DockRect>,
    is_expanded: Option<bool>,
) -> Result<(), String> {
    let sanitized: Vec<DockRect> = rects
        .into_iter()
        .filter(|r| {
            r.x.is_finite()
                && r.y.is_finite()
                && r.width.is_finite()
                && r.height.is_finite()
                && r.width > 0.0
                && r.height > 0.0
        })
        .collect();

    if let Some(state) = app.try_state::<TopPillLayoutState>() {
        if let Ok(mut guard) = state.interactive_rects.lock() {
            *guard = sanitized;
        }
        if let Some(expanded) = is_expanded {
            state.is_expanded.store(expanded, Ordering::Release);
        }
    }
    Ok(())
}

/// Marks whether an overlay window (`top-pill` or `bottom-dock`) is running an outbound OLE `SHDoDragDrop`.
pub fn set_overlay_dragging_out(app: &AppHandle, label: &str, dragging: bool) {
    match label {
        "top-pill" => {
            if let Some(state) = app.try_state::<TopPillLayoutState>() {
                state.is_dragging_out.store(dragging, Ordering::Release);
            }
        }
        "bottom-dock" => {
            if let Some(state) = app.try_state::<BottomDockLayoutState>() {
                state.is_dragging_out.store(dragging, Ordering::Release);
            }
        }
        _ => {}
    }
}

/// Computes whether `top-pill` should ignore cursor input for transparent regions outside the active pill.
#[allow(clippy::too_many_arguments)]
pub fn compute_top_pill_should_ignore(
    cursor_x: i32,
    cursor_y: i32,
    bounds: TopPillPhysicalBounds,
    scale_factor: f64,
    rects: &[DockRect],
    left_button_held: bool,
    last_ignore: Option<bool>,
    is_dragging_out: bool,
) -> bool {
    if is_point_in_interactive_rects(cursor_x, cursor_y, bounds, scale_factor, rects) {
        return false;
    }
    if !is_dragging_out && left_button_held && last_ignore == Some(false) {
        return false;
    }
    true
}

/// Updates `bottom-dock` hit-tested interactive capsule/popover rects without resizing the native HWND.
#[tauri::command]
pub fn set_bottom_dock_interactive_rects(
    app: AppHandle,
    interactive_rects: Vec<DockRect>,
    has_active_overlay: Option<bool>,
    is_controls_open: Option<bool>,
) -> Result<(), String> {
    let sanitized: Vec<DockRect> = interactive_rects
        .into_iter()
        .filter(|r| {
            r.x.is_finite()
                && r.y.is_finite()
                && r.width.is_finite()
                && r.height.is_finite()
                && r.width > 0.0
                && r.height > 0.0
        })
        .collect();

    let mut controls_changed: Option<bool> = None;
    if let Some(state) = app.try_state::<BottomDockLayoutState>() {
        if let Ok(mut rects_guard) = state.interactive_rects.lock() {
            *rects_guard = sanitized;
        }
        if let Some(overlay_open) = has_active_overlay {
            state
                .has_active_overlay
                .store(overlay_open, Ordering::Release);
        }
        if let Some(open) = is_controls_open {
            if state.controls_open.swap(open, Ordering::AcqRel) != open {
                controls_changed = Some(open);
            }
        }
    }

    if let Some(open) = controls_changed {
        let target = active_pill_window_label(&app);
        let _ = app.emit_to(
            target,
            DOCK_CONTROLS_OPEN_CHANGED_EVENT,
            &DockControlsOpenEvent { open },
        );
    }

    Ok(())
}

/// Computes whether `bottom-dock` should ignore cursor input, using hysteresis when already hovered.
#[allow(clippy::too_many_arguments)]
pub fn compute_bottom_dock_should_ignore(
    cursor_x: i32,
    cursor_y: i32,
    bounds: TopPillPhysicalBounds,
    scale_factor: f64,
    rects: &[DockRect],
    left_button_held: bool,
    last_ignore: Option<bool>,
    is_dragging_out: bool,
) -> bool {
    if rects.is_empty() {
        return true;
    }
    if !is_dragging_out && left_button_held && last_ignore == Some(false) {
        return false;
    }
    let margin = if last_ignore == Some(false) {
        DOCK_HOVER_HYSTERESIS_PX
    } else {
        0.0
    };
    !is_point_in_interactive_rects_with_margin(
        cursor_x,
        cursor_y,
        bounds,
        scale_factor,
        rects,
        margin,
    )
}

/// Detects a fresh click outside all island rects while an island is expanded so it collapses cleanly.
#[allow(clippy::too_many_arguments)]
pub fn should_emit_bottom_dock_outside_click(
    cursor_x: i32,
    cursor_y: i32,
    bounds: TopPillPhysicalBounds,
    scale_factor: f64,
    rects: &[DockRect],
    has_active_overlay: bool,
    prev_mouse_down: bool,
    mouse_down: bool,
) -> bool {
    if !has_active_overlay || prev_mouse_down || !mouse_down || rects.is_empty() {
        return false;
    }
    !is_point_in_interactive_rects_with_margin(cursor_x, cursor_y, bounds, scale_factor, rects, 0.0)
}

/// Returns `true` when any dock popover/context-menu/preview is open or cursor is over the dock strip.
pub fn is_bottom_dock_cursor_inside_or_overlay_open(
    app: &AppHandle,
    cursor_x: i32,
    cursor_y: i32,
) -> bool {
    let Some(state) = app.try_state::<BottomDockLayoutState>() else {
        return false;
    };
    if state.has_active_overlay.load(Ordering::Acquire) {
        return true;
    }
    let bounds = state.core.last_bounds.lock().ok().and_then(|g| *g);
    let scale = state
        .core
        .scale_factor
        .lock()
        .ok()
        .map(|g| *g)
        .unwrap_or(1.0);
    let Some(b) = bounds else {
        return false;
    };
    let rects = state
        .interactive_rects
        .lock()
        .map(|g| g.clone())
        .unwrap_or_default();
    if !rects.is_empty() {
        return is_point_in_interactive_rects_with_margin(
            cursor_x, cursor_y, b, scale, &rects, 14.0,
        );
    }
    let norm_scale = normalize_scale(scale);
    let pad = (14.0 * norm_scale).round() as i32;
    let capsule_band_h = (64.0 * norm_scale).round() as i32;
    let center_band_w = ((640.0 * norm_scale).round() as i32).min(b.width as i32);
    let band_x = b.x + ((b.width as i32 - center_band_w) / 2);
    let capsule_top = (b.y + b.height as i32 - capsule_band_h).max(b.y);
    cursor_x >= band_x - pad
        && cursor_x <= band_x + center_band_w + pad
        && cursor_y >= capsule_top - pad
        && cursor_y <= b.y + b.height as i32 + pad
}

/// Toggles Win32 click-through (`WS_EX_TRANSPARENT | WS_EX_LAYERED`) directly via `GWL_EXSTYLE`
/// instead of `tao`'s `set_ignore_cursor_events`, avoiding `tao` overwriting `GWL_STYLE` with `WS_CAPTION`.
fn set_overlay_click_through(
    app: &AppHandle,
    label: &str,
    window: &WebviewWindow,
    ignore: bool,
) -> bool {
    let app_handle = app.clone();
    let win_label = label.to_string();
    let win = window.clone();
    app.run_on_main_thread(move || {
        let is_hidden =
            with_overlay_core(&app_handle, &win_label, |core| core.is_hidden()).unwrap_or(false);
        if is_hidden {
            return;
        }
        apply_frameless_win32_style(&win, false, true);
        if let Ok(raw_hwnd) = win.hwnd() {
            let hwnd = HWND(raw_hwnd.0);
            unsafe {
                let current_ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
                let base_ex = enforce_frameless_ex_style_bits(current_ex) as u32;
                let passthrough_bits = WS_EX_TRANSPARENT.0 | WS_EX_LAYERED.0;
                let next_ex = if ignore {
                    base_ex | passthrough_bits
                } else {
                    base_ex & !passthrough_bits
                };
                if next_ex != (current_ex as u32) {
                    SetWindowLongPtrW(hwnd, GWL_EXSTYLE, next_ex as isize);
                    let _ = SetWindowPos(
                        hwnd,
                        None,
                        0,
                        0,
                        0,
                        0,
                        SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
                    );
                }
            }
        }
    })
    .is_ok()
}

fn set_bottom_dock_click_through(app: &AppHandle, window: &WebviewWindow, ignore: bool) -> bool {
    set_overlay_click_through(app, "bottom-dock", window, ignore)
}

/// Hit-tests `GetCursorPos` against `top-pill`'s active visual capsule rectangle and handles
/// Cursor Edge Peek during `BorderlessOrVideo` fullscreen without blocking top-edge browser clicks.
pub fn start_top_pill_hit_tester(app: &AppHandle) {
    let app_handle = app.clone();
    let _ = std::thread::Builder::new()
        .name(String::from("limzshell-pill-hittest"))
        .spawn(move || {
            let mut last_ignore: Option<bool> = None;
            let mut peek_tracker = EdgePeekTracker::default();

            loop {
                let mut sleep_ms = PILL_HIT_TEST_IDLE_MS;

                if let (Some(state), Some(window)) = (
                    app_handle.try_state::<TopPillLayoutState>(),
                    app_handle.get_webview_window("top-pill"),
                ) {
                    let fs_mode = state.core.fullscreen_mode();
                    if state.core.suppressed.load(Ordering::Acquire)
                        || fs_mode == FullscreenMode::ExclusiveGame
                    {
                        if let Some(false) = peek_tracker.step(
                            Instant::now(),
                            false,
                            false,
                            false,
                            EDGE_PEEK_DWELL_MS,
                            EDGE_PEEK_HIDE_GRACE_MS,
                        ) {
                            sync_top_pill_peek_state(&app_handle, false);
                        }
                        last_ignore = None;
                        std::thread::sleep(Duration::from_millis(120));
                        continue;
                    }

                    let bounds = state.core.last_bounds.lock().ok().and_then(|g| *g);
                    let mon_rect = state.core.monitor_rect.lock().ok().and_then(|g| *g);
                    let scale = state
                        .core
                        .scale_factor
                        .lock()
                        .ok()
                        .map(|g| *g)
                        .unwrap_or(1.0);
                    let can_peek = state.core.can_peek();
                    let is_idle_auto_hide = fs_mode == FullscreenMode::None
                        && state.core.auto_hidden.load(Ordering::Acquire);
                    // Always allow hover-to-reveal during idle auto-hide even if fullscreen edge peek is off.
                    let peek_enabled =
                        is_idle_auto_hide || CURSOR_EDGE_PEEK_ENABLED.load(Ordering::Acquire);
                    let dwell_ms = CURSOR_PEEK_DELAY_MS.load(Ordering::Acquire);

                    let mut pt = POINT::default();
                    let has_cursor = unsafe { GetCursorPos(&mut pt).is_ok() };
                    let rects = state
                        .interactive_rects
                        .lock()
                        .map(|g| g.clone())
                        .unwrap_or_default();

                    let mut alert_peeking_active = false;
                    if can_peek {
                        let now = Instant::now();
                        let alert_peeking = state
                            .alert_peek_until
                            .lock()
                            .ok()
                            .and_then(|mut g| match *g {
                                Some(until) if now < until => Some(true),
                                Some(_) => {
                                    *g = None;
                                    None
                                }
                                None => None,
                            })
                            .unwrap_or(false);
                        alert_peeking_active = alert_peeking;
                        let in_zone = peek_enabled
                            && has_cursor
                            && mon_rect
                                .map(|m| is_cursor_in_top_pill_peek_zone(pt.x, pt.y, m, scale))
                                .unwrap_or(false);
                        let cursor_in_pill = has_cursor
                            && bounds
                                .map(|b| {
                                    is_point_in_interactive_rects_with_margin(
                                        pt.x, pt.y, b, scale, &rects, 6.0,
                                    )
                                })
                                .unwrap_or(false);
                        let is_expanded = state.is_expanded.load(Ordering::Acquire);
                        let keep_open = cursor_in_pill || is_expanded;
                        if let Some(next_peek) = peek_tracker.step_with_alert(
                            now,
                            true,
                            in_zone,
                            keep_open,
                            alert_peeking,
                            dwell_ms,
                            EDGE_PEEK_HIDE_GRACE_MS,
                        ) {
                            sync_top_pill_peek_state(&app_handle, next_peek);
                            if !next_peek {
                                last_ignore = None;
                            }
                        }
                    } else if let Some(false) = peek_tracker.step(
                        Instant::now(),
                        false,
                        false,
                        false,
                        dwell_ms,
                        EDGE_PEEK_HIDE_GRACE_MS,
                    ) {
                        sync_top_pill_peek_state(&app_handle, false);
                    }

                    if state.core.is_hidden() {
                        last_ignore = None;
                        if peek_tracker.is_dwelling() {
                            sleep_ms = PILL_HIT_TEST_ACTIVE_MS;
                        } else if !can_peek || (!peek_enabled && !alert_peeking_active) {
                            sleep_ms = 120;
                        }
                        std::thread::sleep(Duration::from_millis(sleep_ms));
                        continue;
                    }

                    if let (Some(b), true) = (bounds, has_cursor) {
                        let near_window = pt.x >= b.x - PILL_HIT_TEST_NEAR_MARGIN_PX
                            && pt.x <= b.x + b.width as i32 + PILL_HIT_TEST_NEAR_MARGIN_PX
                            && pt.y >= b.y - PILL_HIT_TEST_NEAR_MARGIN_PX
                            && pt.y <= b.y + b.height as i32 + PILL_HIT_TEST_NEAR_MARGIN_PX;

                        if near_window {
                            sleep_ms = PILL_HIT_TEST_ACTIVE_MS;
                        }

                        let left_button_held =
                            unsafe { (GetAsyncKeyState(VK_LBUTTON.0 as i32) as u16 & 0x8000) != 0 };
                        let dragging_out = state.is_dragging_out.load(Ordering::Acquire);

                        let should_ignore = compute_top_pill_should_ignore(
                            pt.x,
                            pt.y,
                            b,
                            scale,
                            &rects,
                            left_button_held,
                            last_ignore,
                            dragging_out,
                        );

                        if last_ignore != Some(should_ignore)
                            && set_overlay_click_through(
                                &app_handle,
                                "top-pill",
                                &window,
                                should_ignore,
                            )
                        {
                            last_ignore = Some(should_ignore);
                        }
                    }
                }

                std::thread::sleep(Duration::from_millis(sleep_ms));
            }
        });
}

/// Hit-tests the mouse cursor against `bottom-dock`'s interactive zone & popover rectangles and
/// handles Cursor Edge Peek during `BorderlessOrVideo` fullscreen and Maximize Auto-Hide.
pub fn start_bottom_dock_hit_tester(app: &AppHandle) {
    let app_handle = app.clone();
    let _ = std::thread::Builder::new()
        .name(String::from("limzshell-dock-hittest"))
        .spawn(move || {
            let mut last_ignore: Option<bool> = None;
            let mut prev_mouse_down = false;
            let mut peek_tracker = EdgePeekTracker::default();

            loop {
                let mut sleep_ms = HIT_TEST_IDLE_MS;

                if let (Some(state), Some(window)) = (
                    app_handle.try_state::<BottomDockLayoutState>(),
                    app_handle.get_webview_window("bottom-dock"),
                ) {
                    let fs_mode = state.core.fullscreen_mode();
                    if fs_mode == FullscreenMode::ExclusiveGame {
                        if let Some(false) = peek_tracker.step(
                            Instant::now(),
                            false,
                            false,
                            false,
                            EDGE_PEEK_DWELL_MS,
                            EDGE_PEEK_HIDE_GRACE_MS,
                        ) {
                            sync_bottom_dock_peek_state(&app_handle, false, false);
                        }
                        last_ignore = None;
                        prev_mouse_down = false;
                        std::thread::sleep(Duration::from_millis(120));
                        continue;
                    }

                    let bounds = state.core.last_bounds.lock().ok().and_then(|g| *g);
                    let mon_rect = state.core.monitor_rect.lock().ok().and_then(|g| *g);
                    let work_rect = state.core.work_rect.lock().ok().and_then(|g| *g);
                    let scale = state
                        .core
                        .scale_factor
                        .lock()
                        .ok()
                        .map(|g| *g)
                        .unwrap_or(1.0);
                    let has_active_overlay = state.has_active_overlay.load(Ordering::Acquire);
                    let can_peek = state.core.can_peek();
                    let is_idle_auto_hide = fs_mode == FullscreenMode::None
                        && state.core.auto_hidden.load(Ordering::Acquire);
                    let peek_enabled =
                        is_idle_auto_hide || CURSOR_EDGE_PEEK_ENABLED.load(Ordering::Acquire);
                    let dwell_ms = CURSOR_PEEK_DELAY_MS.load(Ordering::Acquire);
                    let hide_taskbar = state.hide_taskbar_active.load(Ordering::Acquire);

                    let mut pt = POINT::default();
                    let has_cursor = unsafe { GetCursorPos(&mut pt).is_ok() };
                    let rects = state
                        .interactive_rects
                        .lock()
                        .map(|g| g.clone())
                        .unwrap_or_default();

                    let mut alert_peeking_active = false;
                    if can_peek {
                        let now = Instant::now();
                        let is_top_split =
                            crate::commands::system::current_bottom_dock_layout_mode(&app_handle)
                                == BottomDockLayoutMode::TopFloatingSplit;
                        let alert_peeking = if is_top_split {
                            state
                                .alert_peek_until
                                .lock()
                                .ok()
                                .and_then(|mut g| match *g {
                                    Some(until) if now < until => Some(true),
                                    Some(_) => {
                                        *g = None;
                                        None
                                    }
                                    None => None,
                                })
                                .unwrap_or(false)
                        } else {
                            false
                        };
                        alert_peeking_active = alert_peeking;
                        let in_zone = peek_enabled
                            && has_cursor
                            && mon_rect
                                .map(|m| {
                                    if is_top_split {
                                        is_cursor_in_top_split_peek_zone(pt.x, pt.y, m, scale)
                                    } else {
                                        is_cursor_in_bottom_dock_peek_zone(
                                            pt.x,
                                            pt.y,
                                            m,
                                            work_rect.unwrap_or(m),
                                            scale,
                                            hide_taskbar,
                                            fs_mode != FullscreenMode::None,
                                        )
                                    }
                                })
                                .unwrap_or(false);
                        let cursor_in_dock = has_cursor
                            && bounds
                                .map(|b| {
                                    is_point_in_interactive_rects_with_margin(
                                        pt.x, pt.y, b, scale, &rects, 8.0,
                                    )
                                })
                                .unwrap_or(false);
                        let keep_open = has_active_overlay || cursor_in_dock;

                        // Upgrade an alert-only peek to a full top-row peek if the cursor dwells at the top edge.
                        if is_top_split
                            && peek_tracker.peeking
                            && in_zone
                            && state.alert_peek_only.load(Ordering::Acquire)
                        {
                            sync_bottom_dock_peek_state(&app_handle, true, false);
                        }

                        if let Some(next_peek) = peek_tracker.step_with_alert(
                            now,
                            true,
                            in_zone,
                            keep_open,
                            alert_peeking,
                            dwell_ms,
                            EDGE_PEEK_HIDE_GRACE_MS,
                        ) {
                            let alert_only = is_top_split && next_peek && alert_peeking && !in_zone;
                            sync_bottom_dock_peek_state(&app_handle, next_peek, alert_only);
                            if !next_peek {
                                last_ignore = None;
                                prev_mouse_down = false;
                            }
                        }
                    } else if let Some(false) = peek_tracker.step(
                        Instant::now(),
                        false,
                        false,
                        false,
                        dwell_ms,
                        EDGE_PEEK_HIDE_GRACE_MS,
                    ) {
                        sync_bottom_dock_peek_state(&app_handle, false, false);
                    }

                    if state.core.is_hidden() {
                        last_ignore = None;
                        prev_mouse_down = false;
                        if peek_tracker.is_dwelling() {
                            sleep_ms = HIT_TEST_ACTIVE_MS;
                        } else if !can_peek || (!peek_enabled && !alert_peeking_active) {
                            sleep_ms = 120;
                        }
                        std::thread::sleep(Duration::from_millis(sleep_ms));
                        continue;
                    }

                    if let (Some(b), true) = (bounds, has_cursor) {
                        let near_window = pt.x >= b.x - HIT_TEST_NEAR_MARGIN_PX
                            && pt.x <= b.x + b.width as i32 + HIT_TEST_NEAR_MARGIN_PX
                            && pt.y >= b.y - HIT_TEST_NEAR_MARGIN_PX
                            && pt.y <= b.y + b.height as i32 + HIT_TEST_NEAR_MARGIN_PX;

                        if near_window || has_active_overlay {
                            sleep_ms = HIT_TEST_ACTIVE_MS;
                        }

                        let left_button_held =
                            unsafe { (GetAsyncKeyState(VK_LBUTTON.0 as i32) as u16 & 0x8000) != 0 };
                        let right_button_held =
                            unsafe { (GetAsyncKeyState(VK_RBUTTON.0 as i32) as u16 & 0x8000) != 0 };
                        let mouse_down = left_button_held || right_button_held;

                        if should_emit_bottom_dock_outside_click(
                            pt.x,
                            pt.y,
                            b,
                            scale,
                            &rects,
                            has_active_overlay,
                            prev_mouse_down,
                            mouse_down,
                        ) {
                            let _ =
                                app_handle.emit_to("bottom-dock", "bottom-dock-outside-click", ());
                        }
                        prev_mouse_down = mouse_down;

                        let dragging_out = state.is_dragging_out.load(Ordering::Acquire);
                        let should_ignore = compute_bottom_dock_should_ignore(
                            pt.x,
                            pt.y,
                            b,
                            scale,
                            &rects,
                            left_button_held,
                            last_ignore,
                            dragging_out,
                        );

                        if last_ignore != Some(should_ignore)
                            && set_bottom_dock_click_through(&app_handle, &window, should_ignore)
                        {
                            last_ignore = Some(should_ignore);
                        }
                    }
                }

                std::thread::sleep(Duration::from_millis(sleep_ms));
            }
        });
}

#[cfg(test)]
mod tests {
    use super::super::{
        BOTTOM_DOCK_CANVAS_HEIGHT, BOTTOM_DOCK_CANVAS_WIDTH, TOP_PILL_CANVAS_HEIGHT,
        TOP_PILL_CANVAS_WIDTH,
    };
    use super::*;

    #[test]
    fn is_point_in_interactive_rects_passes_gaps_and_hits_capsules() {
        let bounds = TopPillPhysicalBounds {
            x: 500,
            y: 900,
            width: 1200,
            height: 300,
        };
        let rects = vec![
            DockRect {
                x: 10.0,
                y: 160.0,
                width: 120.0,
                height: 40.0,
            },
            DockRect {
                x: 200.0,
                y: 160.0,
                width: 300.0,
                height: 40.0,
            },
        ];

        // Inside left capsule (1.25x DPI -> physical offset x = 500 + 20*1.25 = 525, y = 900 + 180*1.25 = 1125)
        assert!(is_point_in_interactive_rects(
            525, 1125, bounds, 1.25, &rects
        ));
        // Transparent gap between left (10..130) and center (200..500) -> x = 160 -> physical x = 500 + 200 = 700
        assert!(!is_point_in_interactive_rects(
            700, 1125, bounds, 1.25, &rects
        ));
        // Transparent space above closed/empty area
        assert!(!is_point_in_interactive_rects(
            550, 950, bounds, 1.25, &rects
        ));
    }

    #[test]
    fn is_point_in_interactive_rects_passes_headroom_and_empty_rects() {
        let bounds = TopPillPhysicalBounds {
            x: 540,
            y: 904,
            width: 840,
            height: 120,
        };
        let dock_row_rect = vec![DockRect {
            x: 120.0,
            y: 64.0,
            width: 600.0,
            height: 48.0,
        }];

        // Empty rects must remain click-through before frontend mounts
        assert!(!is_point_in_interactive_rects(700, 980, bounds, 1.0, &[]));
        // Transparent top headroom (y = 920 -> rel_y = 16) passes clicks through
        assert!(!is_point_in_interactive_rects(
            700,
            920,
            bounds,
            1.0,
            &dock_row_rect
        ));
        // Actual anchored dock capsule (y = 990 -> rel_y = 86) receives clicks
        assert!(is_point_in_interactive_rects(
            700,
            990,
            bounds,
            1.0,
            &dock_row_rect
        ));
    }

    #[test]
    fn compute_top_pill_should_ignore_handles_drag_in_drag_out_and_empty_rects() {
        let bounds = TopPillPhysicalBounds {
            x: 722,
            y: 4,
            width: 476,
            height: 276,
        };
        let capsule = vec![DockRect {
            x: 138.0,
            y: 0.0,
            width: 200.0,
            height: 40.0,
        }];

        assert_eq!(TOP_PILL_CANVAS_WIDTH, 476.0);
        assert_eq!(TOP_PILL_CANVAS_HEIGHT, 276.0);
        // Empty rects before mount remain click-through.
        assert!(compute_top_pill_should_ignore(
            860,
            20,
            bounds,
            1.0,
            &[],
            false,
            None,
            false
        ));
        // Inside active capsule receives pointer events.
        assert!(!compute_top_pill_should_ignore(
            960,
            20,
            bounds,
            1.0,
            &capsule,
            false,
            Some(true),
            false
        ));
        // Transparent side area outside capsule stays click-through.
        assert!(compute_top_pill_should_ignore(
            750,
            20,
            bounds,
            1.0,
            &capsule,
            false,
            Some(false),
            false
        ));
        // Transparent lower area below idle capsule stays click-through.
        assert!(compute_top_pill_should_ignore(
            960,
            120,
            bounds,
            1.0,
            &capsule,
            false,
            Some(false),
            false
        ));
        // While dragging inside/from explorer (not dragging out), left-button hold keeps capture.
        assert!(!compute_top_pill_should_ignore(
            750,
            120,
            bounds,
            1.0,
            &capsule,
            true,
            Some(false),
            false
        ));
        // During SHDoDragDrop drag-out from Stash, leaving capsule restores click-through immediately.
        assert!(compute_top_pill_should_ignore(
            960,
            120,
            bounds,
            1.0,
            &capsule,
            true,
            Some(false),
            true
        ));
    }

    #[test]
    fn compute_bottom_dock_should_ignore_applies_hysteresis_and_drag_retention() {
        let bounds = TopPillPhysicalBounds {
            x: 360,
            y: 572,
            width: 1200,
            height: 500,
        };
        let capsule = vec![DockRect {
            x: 300.0,
            y: 440.0,
            width: 600.0,
            height: 48.0,
        }];

        assert_eq!(BOTTOM_DOCK_CANVAS_WIDTH, 1380.0);
        assert_eq!(BOTTOM_DOCK_CANVAS_HEIGHT, 560.0);
        assert_eq!(DOCK_HOVER_HYSTERESIS_PX, 6.0);

        // Empty rects before frontend mounts stay click-through.
        assert!(compute_bottom_dock_should_ignore(
            960,
            1030,
            bounds,
            1.0,
            &[],
            false,
            None,
            false
        ));

        // Inside capsule is interactive.
        assert!(!compute_bottom_dock_should_ignore(
            960,
            1030,
            bounds,
            1.0,
            &capsule,
            false,
            Some(true),
            false
        ));

        // 5px above capsule (y = 572 + 435 = 1007) stays click-through when entering from outside...
        assert!(compute_bottom_dock_should_ignore(
            960,
            1007,
            bounds,
            1.0,
            &capsule,
            false,
            Some(true),
            false
        ));
        // ...but stays interactive (hysteresis <= 6px) when already inside to stop edge flapping.
        assert!(!compute_bottom_dock_should_ignore(
            960,
            1007,
            bounds,
            1.0,
            &capsule,
            false,
            Some(false),
            false
        ));

        // 12px outside (y = 572 + 428 = 1000) restores click-through when mouse button is up...
        assert!(compute_bottom_dock_should_ignore(
            960,
            1000,
            bounds,
            1.0,
            &capsule,
            false,
            Some(false),
            false
        ));
        // ...but holds capture while left mouse button is dragged (sliders).
        assert!(!compute_bottom_dock_should_ignore(
            960,
            1000,
            bounds,
            1.0,
            &capsule,
            true,
            Some(false),
            false
        ));
        // During SHDoDragDrop drag-out from embedded Stash in TopFloatingSplit, leaving restores click-through.
        assert!(compute_bottom_dock_should_ignore(
            960,
            1000,
            bounds,
            1.0,
            &capsule,
            true,
            Some(false),
            true
        ));
    }

    #[test]
    fn should_emit_bottom_dock_outside_click_detects_fresh_outside_clicks_only() {
        let bounds = TopPillPhysicalBounds {
            x: 340,
            y: 512,
            width: 1240,
            height: 560,
        };
        let islands = vec![
            DockRect {
                x: 220.0,
                y: 496.0,
                width: 170.0,
                height: 52.0,
            },
            DockRect {
                x: 402.0,
                y: 496.0,
                width: 440.0,
                height: 52.0,
            },
            DockRect {
                x: 854.0,
                y: 200.0,
                width: 332.0,
                height: 348.0,
            },
        ];

        // Fresh left/right click outside all 3 islands while overlay is open -> emit dismiss.
        assert!(should_emit_bottom_dock_outside_click(
            120, 200, bounds, 1.0, &islands, true, false, true
        ));
        // Clicking inside an active island does not emit outside click.
        assert!(!should_emit_bottom_dock_outside_click(
            340 + 900,
            512 + 280,
            bounds,
            1.0,
            &islands,
            true,
            false,
            true,
        ));
        // Holding mouse button while dragging slider out of bounds does not dismiss.
        assert!(!should_emit_bottom_dock_outside_click(
            120, 200, bounds, 1.0, &islands, true, true, true
        ));
        // Idle dock with no expanded island does not emit outside click.
        assert!(!should_emit_bottom_dock_outside_click(
            120, 200, bounds, 1.0, &islands, false, false, true
        ));
    }

    #[test]
    fn cursor_peek_zones_restrict_to_center_edges_and_ignore_corners() {
        let mon = RectBounds {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };
        let work = RectBounds {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1032,
        };

        // Top Pill: top edge center triggers; top-right Close X and top-left tabs do NOT trigger.
        assert!(is_cursor_in_top_pill_peek_zone(960, 0, mon, 1.0));
        assert!(is_cursor_in_top_pill_peek_zone(1140, 2, mon, 1.0));
        assert!(!is_cursor_in_top_pill_peek_zone(1900, 0, mon, 1.0));
        assert!(!is_cursor_in_top_pill_peek_zone(80, 0, mon, 1.0));
        assert!(!is_cursor_in_top_pill_peek_zone(960, 8, mon, 1.0));

        // Bottom Dock: bottom edge horizontal band triggers; corners and mid-screen do NOT trigger.
        assert!(is_cursor_in_bottom_dock_peek_zone(
            960, 1079, mon, work, 1.0, true, true
        ));
        assert!(is_cursor_in_bottom_dock_peek_zone(
            1260, 1078, mon, work, 1.0, true, false
        ));
        assert!(!is_cursor_in_bottom_dock_peek_zone(
            40, 1079, mon, work, 1.0, true, true
        ));
        assert!(!is_cursor_in_bottom_dock_peek_zone(
            1890, 1079, mon, work, 1.0, true, true
        ));
        assert!(!is_cursor_in_bottom_dock_peek_zone(
            960, 1060, mon, work, 1.0, true, true
        ));
    }

    #[test]
    fn edge_peek_tracker_enforces_280ms_dwell_400ms_grace_and_exclusive_block() {
        let mut tracker = EdgePeekTracker::default();
        let t0 = Instant::now();

        // Brief flick (< 280ms) does not peek.
        assert_eq!(tracker.step(t0, true, true, false, 280, 400), None);
        assert_eq!(
            tracker.step(t0 + Duration::from_millis(200), true, true, false, 280, 400),
            None
        );
        // Leaving resets dwell timer.
        assert_eq!(
            tracker.step(
                t0 + Duration::from_millis(210),
                true,
                false,
                false,
                280,
                400
            ),
            None
        );
        // Re-entering and dwelling >= 280ms activates peek.
        let t1 = t0 + Duration::from_millis(300);
        assert_eq!(tracker.step(t1, true, true, false, 280, 400), None);
        assert_eq!(
            tracker.step(t1 + Duration::from_millis(285), true, true, false, 280, 400),
            Some(true)
        );
        assert!(tracker.peeking);

        // Moving inside pill/dock interactive rect holds peek open indefinitely.
        assert_eq!(
            tracker.step(t1 + Duration::from_millis(900), true, false, true, 280, 400),
            None
        );

        // Leaving interactive rect starts 400ms grace timer.
        let t_leave = t1 + Duration::from_millis(1000);
        assert_eq!(tracker.step(t_leave, true, false, false, 280, 400), None);
        assert_eq!(
            tracker.step(
                t_leave + Duration::from_millis(350),
                true,
                false,
                false,
                280,
                400
            ),
            None
        );
        assert_eq!(
            tracker.step(
                t_leave + Duration::from_millis(405),
                true,
                false,
                false,
                280,
                400
            ),
            Some(false)
        );
        assert!(!tracker.peeking);

        // ExclusiveGame (can_peek = false) cancels active peek immediately.
        let t2 = t_leave + Duration::from_millis(500);
        assert_eq!(tracker.step(t2, true, true, false, 280, 400), None);
        assert_eq!(
            tracker.step(t2 + Duration::from_millis(285), true, true, false, 280, 400),
            Some(true)
        );
        assert_eq!(
            tracker.step(t2 + Duration::from_millis(290), false, true, true, 280, 400),
            Some(false)
        );
        assert!(!tracker.peeking);

        // Alert peek opens immediately (0ms dwell) during BorderlessOrVideo and collapses after grace when alert ends.
        let t3 = t2 + Duration::from_millis(500);
        assert_eq!(
            tracker.step_with_alert(t3, true, false, false, true, 280, 400),
            Some(true)
        );
        assert!(tracker.peeking);
        assert_eq!(
            tracker.step_with_alert(
                t3 + Duration::from_millis(200),
                true,
                false,
                false,
                false,
                280,
                400
            ),
            None
        );
        assert_eq!(
            tracker.step_with_alert(
                t3 + Duration::from_millis(620),
                true,
                false,
                false,
                false,
                280,
                400
            ),
            Some(false)
        );
        assert!(!tracker.peeking);
    }

    #[test]
    fn top_split_peek_zone_enforces_96px_corner_dead_zones_and_shared_hold() {
        let mon = RectBounds {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1080,
        };

        // 1.0x DPI: safe corners are 0..95 and 1825..1920
        assert!(!is_cursor_in_top_split_peek_zone(0, 0, mon, 1.0));
        assert!(!is_cursor_in_top_split_peek_zone(95, 0, mon, 1.0));
        assert!(is_cursor_in_top_split_peek_zone(96, 0, mon, 1.0));
        assert!(is_cursor_in_top_split_peek_zone(960, 2, mon, 1.0));
        assert!(is_cursor_in_top_split_peek_zone(1824, 0, mon, 1.0));
        assert!(!is_cursor_in_top_split_peek_zone(1825, 0, mon, 1.0));
        assert!(!is_cursor_in_top_split_peek_zone(1919, 0, mon, 1.0));
        // Below top 2px edge does not trigger
        assert!(!is_cursor_in_top_split_peek_zone(960, 6, mon, 1.0));

        // 1.25x DPI: safe corner scales to 120px (96 * 1.25)
        assert!(!is_cursor_in_top_split_peek_zone(119, 0, mon, 1.25));
        assert!(is_cursor_in_top_split_peek_zone(120, 0, mon, 1.25));
        assert!(is_cursor_in_top_split_peek_zone(1800, 0, mon, 1.25));
        assert!(!is_cursor_in_top_split_peek_zone(1801, 0, mon, 1.25));
    }
}

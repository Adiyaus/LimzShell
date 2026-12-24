use std::sync::atomic::{AtomicU64, AtomicU8, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter, Manager, WebviewWindow};
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows::Win32::UI::WindowsAndMessaging::{
    AllowSetForegroundWindow, BringWindowToTop, GetForegroundWindow, GetWindowLongPtrW,
    GetWindowRect, GetWindowThreadProcessId, SetForegroundWindow, SetWindowLongPtrW, SetWindowPos,
    ShowWindow, ASFW_ANY, GWL_EXSTYLE, HWND_TOPMOST, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE,
    SWP_NOSIZE, SWP_NOZORDER, SWP_SHOWWINDOW, SW_HIDE, SW_SHOW, SW_SHOWNOACTIVATE, WS_EX_LAYERED,
    WS_EX_NOACTIVATE, WS_EX_TRANSPARENT,
};

#[link(name = "user32")]
extern "system" {
    fn GetDpiForWindow(hwnd: HWND) -> u32;
}

use crate::models::{
    sanitize_cursor_peek_delay_ms, sanitize_notification_banner_duration_ms, BottomDockLayoutMode,
    EdgePeekEvent, FullscreenMode, MonitorInfo, ShellCustomizationConfig, ShellSizePreset,
    TopPillLayoutMode, TARGET_MONITOR_PRIMARY,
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

pub fn active_pill_window_label_for_layout(mode: BottomDockLayoutMode) -> &'static str {
    match mode {
        BottomDockLayoutMode::TopFloatingSplit => "bottom-dock",
        BottomDockLayoutMode::Floating
        | BottomDockLayoutMode::AttachedIsland
        | BottomDockLayoutMode::FullWidthBar => "top-pill",
    }
}

pub fn active_pill_window_label(app: &AppHandle) -> &'static str {
    active_pill_window_label_for_layout(crate::commands::system::current_bottom_dock_layout_mode(
        app,
    ))
}

pub fn compute_top_pill_top_margin_logical(layout_mode: TopPillLayoutMode) -> f64 {
    match layout_mode {
        TopPillLayoutMode::Notch => 0.0,
        TopPillLayoutMode::Floating => TOP_MARGIN_LOGICAL,
    }
}

pub fn compute_dock_bottom_margin_logical(hide_taskbar: bool) -> f64 {
    if hide_taskbar {
        BOTTOM_MARGIN_TASKBAR_HIDDEN_LOGICAL
    } else {
        BOTTOM_MARGIN_LOGICAL
    }
}

pub fn compute_dock_bottom_margin_for_layout(
    hide_taskbar: bool,
    layout_mode: BottomDockLayoutMode,
) -> f64 {
    match layout_mode {
        BottomDockLayoutMode::AttachedIsland
        | BottomDockLayoutMode::FullWidthBar
        | BottomDockLayoutMode::TopFloatingSplit => 0.0,
        BottomDockLayoutMode::Floating => compute_dock_bottom_margin_logical(hide_taskbar),
    }
}

#[allow(clippy::too_many_arguments)]
pub fn compute_bottom_dock_bounds_for_layout(
    area_x: i32,
    area_y: i32,
    area_width: u32,
    area_height: u32,
    scale_factor: f64,
    logical_width: f64,
    logical_height: f64,
    hide_taskbar: bool,
    layout_mode: BottomDockLayoutMode,
) -> TopPillPhysicalBounds {
    let margin = compute_dock_bottom_margin_for_layout(hide_taskbar, layout_mode);
    match layout_mode {
        BottomDockLayoutMode::FullWidthBar => {
            let scale = normalize_scale(scale_factor);
            let max_phys_h = (area_height as i64).max(120) as u32;
            let height =
                ((logical_height.max(1.0) * scale).round().max(1.0) as u32).min(max_phys_h);
            let area_bottom = area_y as i64 + area_height as i64;
            let y = (area_bottom - height as i64).max(area_y as i64) as i32;
            TopPillPhysicalBounds {
                x: area_x,
                y,
                width: area_width.max(1),
                height,
            }
        }
        BottomDockLayoutMode::TopFloatingSplit => {
            let scale = normalize_scale(scale_factor);
            let top_margin_px = (compute_top_pill_top_margin_logical(TopPillLayoutMode::Floating)
                * scale)
                .round() as i32;
            let max_phys_h = ((area_height as i64) - (top_margin_px as i64))
                .max(120)
                .min(area_height as i64) as u32;
            let height =
                ((logical_height.max(1.0) * scale).round().max(1.0) as u32).min(max_phys_h);
            let y = area_y + top_margin_px;
            TopPillPhysicalBounds {
                x: area_x,
                y,
                width: area_width.max(1),
                height,
            }
        }
        BottomDockLayoutMode::Floating | BottomDockLayoutMode::AttachedIsland => {
            compute_bottom_centered_bounds(
                area_x,
                area_y,
                area_width,
                area_height,
                scale_factor,
                logical_width,
                logical_height,
                margin,
            )
        }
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
    let max_y = (work_bottom - height as i64).max(work_y as i64);
    let y = (work_bottom - height as i64 - margin_px).clamp(work_y as i64, max_y) as i32;
    TopPillPhysicalBounds {
        x,
        y,
        width,
        height,
    }
}

pub(super) fn rect_matches_bounds(rect: &RECT, bounds: TopPillPhysicalBounds) -> bool {
    rect.left == bounds.x
        && rect.top == bounds.y
        && (rect.right - rect.left) == bounds.width as i32
        && (rect.bottom - rect.top) == bounds.height as i32
}

fn effective_scale_from_hwnd_dpi(monitor_scale: f64, hwnd_dpi: u32) -> f64 {
    if hwnd_dpi > 0 {
        normalize_scale(hwnd_dpi as f64 / 96.0)
    } else {
        normalize_scale(monitor_scale)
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

pub fn select_target_monitor_index(
    monitors: &[MonitorInfo],
    target_monitor_id: &str,
) -> Option<usize> {
    if monitors.is_empty() {
        return None;
    }
    let trimmed = target_monitor_id.trim();
    if trimmed.is_empty() || trimmed.eq_ignore_ascii_case(TARGET_MONITOR_PRIMARY) {
        return monitors.iter().position(|m| m.is_primary).or(Some(0));
    }
    monitors
        .iter()
        .position(|m| m.id == trimmed)
        .or_else(|| monitors.iter().position(|m| m.is_primary))
        .or(Some(0))
}

pub fn resolve_active_target_monitor(
    app: &AppHandle,
    target_monitor_id: &str,
) -> Option<tauri::Monitor> {
    let primary = app.primary_monitor().ok().flatten();
    let trimmed = target_monitor_id.trim();
    if (trimmed.is_empty() || trimmed.eq_ignore_ascii_case(TARGET_MONITOR_PRIMARY))
        && primary.is_some()
    {
        return primary;
    }

    let primary_bounds = primary.as_ref().map(|m| {
        let p = m.position();
        let s = m.size();
        (p.x, p.y, s.width, s.height)
    });

    if let Ok(monitors) = app.available_monitors() {
        let infos: Vec<MonitorInfo> = monitors
            .iter()
            .enumerate()
            .map(|(idx, m)| {
                crate::commands::system::monitor_info_from_tauri(m, primary_bounds, idx + 1)
            })
            .collect();
        if let Some(idx) = select_target_monitor_index(&infos, trimmed) {
            if let Some(found) = monitors.into_iter().nth(idx) {
                return Some(found);
            }
        }
    }

    primary
}

fn resolve_target_monitor(
    app: &AppHandle,
    window: &WebviewWindow,
    label: &str,
    target_monitor_id: &str,
) -> Result<tauri::Monitor, String> {
    if let Some(monitor) = resolve_active_target_monitor(app, target_monitor_id) {
        return Ok(monitor);
    }
    window
        .primary_monitor()
        .map_err(|e| format!("failed to query primary monitor for {label}: {e}"))?
        .or_else(|| window.current_monitor().ok().flatten())
        .or_else(|| app.primary_monitor().ok().flatten())
        .ok_or_else(|| format!("no active monitor available for {label}"))
}

/// Returns the active target monitor bounds cached from the latest overlay positioning pass.
pub fn current_target_monitor_rect(app: &AppHandle) -> Option<RectBounds> {
    app.try_state::<TopPillLayoutState>()
        .and_then(|s| s.core.monitor_rect.lock().ok().and_then(|g| *g))
        .or_else(|| {
            app.try_state::<BottomDockLayoutState>()
                .and_then(|s| s.core.monitor_rect.lock().ok().and_then(|g| *g))
        })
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
    let target_id = crate::commands::system::current_target_monitor_id(app);
    let layout_mode = crate::commands::system::current_top_pill_layout_mode(app);
    let monitor = resolve_target_monitor(app, window, "top-pill", &target_id)?;
    let pos = monitor.position();
    let size = monitor.size();
    let scale = monitor.scale_factor();
    let (mon_rect, work_rect) = monitor_rects_from_tauri(&monitor);
    let top_margin = compute_top_pill_top_margin_logical(layout_mode);

    Ok((
        compute_top_centered_bounds(
            pos.x,
            pos.y,
            size.width,
            scale,
            logical_width,
            logical_height,
            top_margin,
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
    let target_id = crate::commands::system::current_target_monitor_id(app);
    let layout_mode = crate::commands::system::current_bottom_dock_layout_mode(app);
    let monitor = resolve_target_monitor(app, window, "bottom-dock", &target_id)?;
    let scale = monitor.scale_factor();
    let (mon_rect, work_rect) = monitor_rects_from_tauri(&monitor);
    let taskbar_hidden = app
        .try_state::<BottomDockLayoutState>()
        .map(|s| s.hide_taskbar_active.load(Ordering::Acquire))
        .unwrap_or(false);

    let (area_x, area_y, area_w, area_h) =
        if taskbar_hidden || layout_mode == BottomDockLayoutMode::TopFloatingSplit {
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
        compute_bottom_dock_bounds_for_layout(
            area_x,
            area_y,
            area_w,
            area_h,
            scale,
            logical_width,
            logical_height,
            taskbar_hidden,
            layout_mode,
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
        &EdgePeekEvent {
            peeking,
            alert_peek_only: false,
        },
    );
    let _ = sync_overlay_visibility(app, "top-pill", || {
        let window = app.get_webview_window("top-pill")?;
        resolve_top_pill_bounds(app, &window, TOP_PILL_CANVAS_WIDTH, TOP_PILL_CANVAS_HEIGHT)
            .ok()
            .map(|b| b.0)
    });
}

pub(super) fn sync_bottom_dock_peek_state(app: &AppHandle, peeking: bool, alert_peek_only: bool) {
    let effective_alert_only = peeking && alert_peek_only;
    if let Some(state) = app.try_state::<BottomDockLayoutState>() {
        state.core.edge_peeking.store(peeking, Ordering::Release);
        state
            .alert_peek_only
            .store(effective_alert_only, Ordering::Release);
    }
    let _ = app.emit_to(
        "bottom-dock",
        BOTTOM_DOCK_PEEK_CHANGED_EVENT,
        &EdgePeekEvent {
            peeking,
            alert_peek_only: effective_alert_only,
        },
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

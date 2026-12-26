use windows::Win32::Foundation::RECT;

use crate::models::{BottomDockLayoutMode, TopPillLayoutMode};

use super::{normalize_scale, TopPillPhysicalBounds};

pub(super) const TOP_MARGIN_LOGICAL: f64 = 2.0;
const DEFAULT_DOCK_WIDTH: f64 = 840.0;
const DEFAULT_DOCK_HEIGHT: f64 = 120.0;
const MIN_DOCK_WIDTH: f64 = 240.0;
const MAX_DOCK_WIDTH: f64 = 1600.0;
const MIN_DOCK_HEIGHT: f64 = 44.0;
const MAX_DOCK_HEIGHT: f64 = 580.0;
const BOTTOM_MARGIN_LOGICAL: f64 = 8.0;
const BOTTOM_MARGIN_TASKBAR_HIDDEN_LOGICAL: f64 = 3.0;

pub fn active_pill_window_label_for_layout(mode: BottomDockLayoutMode) -> &'static str {
    match mode {
        BottomDockLayoutMode::TopFloatingSplit => "bottom-dock",
        BottomDockLayoutMode::Floating
        | BottomDockLayoutMode::AttachedIsland
        | BottomDockLayoutMode::FullWidthBar => "top-pill",
    }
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

pub(super) fn effective_scale_from_hwnd_dpi(monitor_scale: f64, hwnd_dpi: u32) -> f64 {
    if hwnd_dpi > 0 {
        normalize_scale(hwnd_dpi as f64 / 96.0)
    } else {
        normalize_scale(monitor_scale)
    }
}

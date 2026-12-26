use std::sync::atomic::Ordering;

use tauri::{AppHandle, Manager, WebviewWindow};

use crate::models::{BottomDockLayoutMode, MonitorInfo, TARGET_MONITOR_PRIMARY};
use crate::os::fullscreen::RectBounds;

use super::bounds_math::{
    compute_bottom_dock_bounds_for_layout, compute_top_centered_bounds,
    compute_top_pill_top_margin_logical,
};
use super::{
    BottomDockLayoutState, TopPillLayoutState, TopPillPhysicalBounds, BOTTOM_DOCK_CANVAS_HEIGHT,
    BOTTOM_DOCK_CANVAS_WIDTH,
};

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

pub(super) fn resolve_target_monitor(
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

pub(super) fn resolve_top_pill_bounds(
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

pub(super) fn resolve_bottom_dock_bounds(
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

pub(super) fn current_bottom_dock_bounds(app: &AppHandle) -> Option<TopPillPhysicalBounds> {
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

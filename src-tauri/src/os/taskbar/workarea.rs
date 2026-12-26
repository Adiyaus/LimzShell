use tauri::{AppHandle, Manager};
use windows::Win32::Graphics::Gdi::HMONITOR;

pub use limzshell_core::os::taskbar::{
    apply_work_area_rect, capture_original_work_area_once, clear_work_area_state_file,
    compute_target_work_area, compute_target_work_area_with_idle_hide,
    compute_top_split_reserved_logical_px, monitor_rect_key, persist_work_area_state_file,
    read_monitor_info_at_point, read_primary_monitor_rect, read_primary_original_work_area,
    work_area_registry_cell, work_area_state_path, WorkAreaRegistry, DOCK_RESERVED_BOTTOM_LOGICAL,
};

use crate::models::{BottomDockLayoutMode, TaskbarSettings};
use crate::os::{fullscreen::RectBounds, window_pos};

use super::settings::TaskbarSharedState;

pub(super) fn resolve_target_monitor_info(
    app: &AppHandle,
) -> Option<(HMONITOR, RectBounds, RectBounds, f64)> {
    let target_id = crate::commands::system::current_target_monitor_id(app);
    if let Some(monitor) = window_pos::resolve_active_target_monitor(app, &target_id) {
        let pos = monitor.position();
        let size = monitor.size();
        let cx = pos.x.saturating_add((size.width as i32) / 2);
        let cy = pos.y.saturating_add((size.height as i32) / 2);
        if let Some((hmon, mon_rect, work_rect)) = read_monitor_info_at_point(cx, cy) {
            return Some((hmon, mon_rect, work_rect, monitor.scale_factor()));
        }
    }
    let (hmon, mon_rect, work_rect) = read_primary_monitor_rect()?;
    let scale = app
        .primary_monitor()
        .ok()
        .flatten()
        .map(|m| m.scale_factor())
        .unwrap_or(1.0);
    Some((hmon, mon_rect, work_rect, scale))
}

pub(super) fn sync_work_area_for_settings(app: &AppHandle, settings: &TaskbarSettings) {
    let Some((_, monitor_rect, current_work, scale)) = resolve_target_monitor_info(app) else {
        return;
    };
    let key = monitor_rect_key(monitor_rect);
    let (restore_prev, orig) = if let Ok(mut guard) = work_area_registry_cell().lock() {
        guard.prepare_monitor_switch(&key, current_work)
    } else {
        (None, current_work)
    };

    if let Some(prev_orig) = restore_prev {
        let _ = apply_work_area_rect(prev_orig);
    }

    let cfg = crate::commands::system::current_shell_customization(app);
    let layout_mode = cfg.bottom_dock_layout_mode;
    let idle_auto_hide = if layout_mode == BottomDockLayoutMode::TopFloatingSplit {
        cfg.top_pill_idle_auto_hide || cfg.bottom_dock_idle_auto_hide
    } else {
        cfg.bottom_dock_idle_auto_hide
    };
    let reserved_logical = if layout_mode == BottomDockLayoutMode::TopFloatingSplit {
        compute_top_split_reserved_logical_px(&cfg)
    } else {
        DOCK_RESERVED_BOTTOM_LOGICAL
    };
    let target = compute_target_work_area_with_idle_hide(
        monitor_rect,
        orig,
        scale,
        settings.hide_taskbar,
        settings.maximized_behavior,
        idle_auto_hide,
        layout_mode,
        reserved_logical,
    );
    if current_work != target {
        let _ = apply_work_area_rect(target);
    }
    if settings.hide_taskbar {
        persist_work_area_state_file();
    } else {
        clear_work_area_state_file();
    }
}

/// Re-applies work area bounds after monitor DPI or display geometry changes.
pub fn refresh_work_area_on_display_change(app: &AppHandle) {
    let settings = app
        .try_state::<TaskbarSharedState>()
        .map(|s| s.effective_settings())
        .unwrap_or_default();
    sync_work_area_for_settings(app, &settings);
}

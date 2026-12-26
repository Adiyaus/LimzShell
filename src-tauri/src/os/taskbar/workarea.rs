use std::collections::HashMap;
use std::ffi::c_void;
use std::fs;
use std::mem::size_of;
use std::path::PathBuf;
use std::sync::{Mutex, OnceLock};

use tauri::{AppHandle, Manager};
use windows::Win32::Foundation::{POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, HMONITOR, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    MONITOR_DEFAULTTOPRIMARY,
};
use windows::Win32::UI::WindowsAndMessaging::{
    SystemParametersInfoW, SPIF_SENDCHANGE, SPI_GETWORKAREA, SPI_SETWORKAREA,
    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS,
};

use crate::models::{
    BottomDockLayoutMode, MaximizedDockBehavior, ShellCustomizationConfig, ShellSizePreset,
    TaskbarSettings,
};
use crate::os::{fullscreen::RectBounds, window_pos};

use super::settings::TaskbarSharedState;

pub const DOCK_RESERVED_BOTTOM_LOGICAL: f64 = 64.0;

static WORK_AREA_REGISTRY: OnceLock<Mutex<WorkAreaRegistry>> = OnceLock::new();

#[derive(Debug, Clone, Default)]
pub struct WorkAreaRegistry {
    originals: HashMap<String, RectBounds>,
    active_monitor_key: Option<String>,
}

impl WorkAreaRegistry {
    pub fn record_original_if_absent(
        &mut self,
        monitor_key: &str,
        current_work: RectBounds,
    ) -> RectBounds {
        *self
            .originals
            .entry(monitor_key.to_string())
            .or_insert(current_work)
    }

    /// Returns `(optional_previous_monitor_original_to_restore, current_monitor_original)`.
    pub fn prepare_monitor_switch(
        &mut self,
        monitor_key: &str,
        current_work: RectBounds,
    ) -> (Option<RectBounds>, RectBounds) {
        let restore_prev = self
            .active_monitor_key
            .as_deref()
            .filter(|prev| *prev != monitor_key)
            .and_then(|prev| self.originals.get(prev).copied());
        let orig = self.record_original_if_absent(monitor_key, current_work);
        self.active_monitor_key = Some(monitor_key.to_string());
        (restore_prev, orig)
    }

    pub fn all_originals_for_restore(&self) -> Vec<RectBounds> {
        self.originals.values().copied().collect()
    }

    pub fn clear_active(&mut self) {
        self.active_monitor_key = None;
    }

    pub fn serialize_originals(&self) -> String {
        let mut lines: Vec<String> = self
            .originals
            .values()
            .map(|r| format!("{},{},{},{}", r.left, r.top, r.right, r.bottom))
            .collect();
        lines.sort();
        lines.join("\n")
    }
}

pub fn compute_top_split_reserved_logical_px(config: &ShellCustomizationConfig) -> f64 {
    let base_row = match config.bottom_dock_size {
        ShellSizePreset::Compact => 34.0_f64,
        ShellSizePreset::Default => 38.0_f64,
        ShellSizePreset::Large => 42.0_f64,
    };
    let scale = (config.bottom_dock_scale_percent.clamp(75, 115) as f64) / 100.0;
    (base_row * scale).round().max(28.0) + 8.0
}

pub fn compute_target_work_area(
    monitor: RectBounds,
    original_work: RectBounds,
    scale_factor: f64,
    hide_taskbar: bool,
    behavior: MaximizedDockBehavior,
) -> RectBounds {
    compute_target_work_area_with_idle_hide(
        monitor,
        original_work,
        scale_factor,
        hide_taskbar,
        behavior,
        false,
        BottomDockLayoutMode::Floating,
        DOCK_RESERVED_BOTTOM_LOGICAL,
    )
}

#[allow(clippy::too_many_arguments)]
pub fn compute_target_work_area_with_idle_hide(
    monitor: RectBounds,
    original_work: RectBounds,
    scale_factor: f64,
    hide_taskbar: bool,
    behavior: MaximizedDockBehavior,
    bottom_dock_idle_auto_hide: bool,
    layout_mode: BottomDockLayoutMode,
    reserved_logical_px: f64,
) -> RectBounds {
    if !hide_taskbar || behavior == MaximizedDockBehavior::Float {
        return original_work;
    }

    // Idle auto-hide releases Reserve Space so maximized apps fill to the monitor edge.
    let effective_behavior =
        if bottom_dock_idle_auto_hide && behavior == MaximizedDockBehavior::WorkArea {
            MaximizedDockBehavior::AutoHide
        } else {
            behavior
        };

    match effective_behavior {
        MaximizedDockBehavior::Float => original_work,
        MaximizedDockBehavior::AutoHide => RectBounds {
            left: original_work.left,
            top: original_work.top,
            right: original_work.right,
            bottom: monitor.bottom.max(original_work.bottom),
        },
        MaximizedDockBehavior::WorkArea => {
            let scale = if scale_factor.is_finite() && scale_factor > 0.0 {
                scale_factor
            } else {
                1.0
            };
            let reserved_px = (reserved_logical_px.max(1.0) * scale).round() as i32;
            if layout_mode == BottomDockLayoutMode::TopFloatingSplit {
                let max_top = (monitor.bottom - 200).max(monitor.top);
                let target_top = (monitor.top + reserved_px).min(max_top).max(monitor.top);
                RectBounds {
                    left: original_work.left,
                    top: target_top,
                    right: original_work.right,
                    bottom: monitor.bottom.max(original_work.bottom),
                }
            } else {
                let min_bottom = (original_work.top + 200).min(monitor.bottom);
                let target_bottom = (monitor.bottom - reserved_px)
                    .max(min_bottom)
                    .min(monitor.bottom);
                RectBounds {
                    left: original_work.left,
                    top: original_work.top,
                    right: original_work.right,
                    bottom: target_bottom,
                }
            }
        }
    }
}

fn work_area_registry_cell() -> &'static Mutex<WorkAreaRegistry> {
    WORK_AREA_REGISTRY.get_or_init(|| Mutex::new(WorkAreaRegistry::default()))
}

fn monitor_rect_key(rect: RectBounds) -> String {
    format!("{},{},{},{}", rect.left, rect.top, rect.right, rect.bottom)
}

pub(super) fn work_area_state_path() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA")
        .or_else(|| std::env::var_os("TEMP"))
        .map(|dir| {
            PathBuf::from(dir)
                .join("LimzShell")
                .join("work-areas.state")
        })
}

fn persist_work_area_state_file() {
    let Some(path) = work_area_state_path() else {
        return;
    };
    let serialized = work_area_registry_cell()
        .lock()
        .ok()
        .map(|reg| reg.serialize_originals())
        .unwrap_or_default();
    if serialized.is_empty() {
        let _ = fs::remove_file(&path);
        return;
    }
    if let Some(parent) = path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    let _ = fs::write(&path, serialized);
}

fn clear_work_area_state_file() {
    if let Some(path) = work_area_state_path() {
        let _ = fs::remove_file(path);
    }
}

fn rect_bounds_to_rect(bounds: RectBounds) -> RECT {
    RECT {
        left: bounds.left,
        top: bounds.top,
        right: bounds.right,
        bottom: bounds.bottom,
    }
}

pub(super) fn get_current_work_area() -> Option<RectBounds> {
    let mut rect = RECT::default();
    let ok = unsafe {
        SystemParametersInfoW(
            SPI_GETWORKAREA,
            0,
            Some((&mut rect as *mut RECT).cast::<c_void>()),
            SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0),
        )
        .is_ok()
    };
    if ok && rect.right > rect.left && rect.bottom > rect.top {
        Some(rect.into())
    } else {
        None
    }
}

fn apply_work_area_rect(bounds: RectBounds) -> bool {
    if bounds.right <= bounds.left || bounds.bottom <= bounds.top {
        return false;
    }
    let mut rect = rect_bounds_to_rect(bounds);
    unsafe {
        SystemParametersInfoW(
            SPI_SETWORKAREA,
            0,
            Some((&mut rect as *mut RECT).cast::<c_void>()),
            SPIF_SENDCHANGE,
        )
        .is_ok()
    }
}

pub(super) fn capture_original_work_area_once() -> Option<RectBounds> {
    if let Some((_, mon_rect, work_rect)) = read_primary_monitor_rect() {
        let key = monitor_rect_key(mon_rect);
        if let Ok(mut guard) = work_area_registry_cell().lock() {
            let orig = guard.record_original_if_absent(&key, work_rect);
            drop(guard);
            persist_work_area_state_file();
            return Some(orig);
        }
        return Some(work_rect);
    }
    get_current_work_area()
}

pub(super) fn read_primary_original_work_area() -> Option<RectBounds> {
    if let Some((_, mon_rect, _)) = read_primary_monitor_rect() {
        let key = monitor_rect_key(mon_rect);
        if let Ok(guard) = work_area_registry_cell().lock() {
            if let Some(orig) = guard.originals.get(&key).copied() {
                return Some(orig);
            }
        }
    }
    capture_original_work_area_once()
}

pub(super) fn restore_all_registered_work_areas() {
    let originals = if let Ok(mut guard) = work_area_registry_cell().lock() {
        guard.clear_active();
        guard.all_originals_for_restore()
    } else {
        Vec::new()
    };
    for orig in originals {
        let _ = apply_work_area_rect(orig);
    }
    clear_work_area_state_file();
}

fn read_monitor_info_at_point(x: i32, y: i32) -> Option<(HMONITOR, RectBounds, RectBounds)> {
    let hmon = unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST) };
    if hmon.is_invalid() {
        return None;
    }
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let ok = unsafe { GetMonitorInfoW(hmon, &mut info).as_bool() };
    if !ok {
        return None;
    }
    Some((hmon, info.rcMonitor.into(), info.rcWork.into()))
}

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

fn read_primary_monitor_rect() -> Option<(HMONITOR, RectBounds, RectBounds)> {
    let hmon = unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) };
    if hmon.is_invalid() {
        return None;
    }
    let mut info = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        ..Default::default()
    };
    let ok = unsafe { GetMonitorInfoW(hmon, &mut info).as_bool() };
    if !ok {
        return None;
    }
    Some((hmon, info.rcMonitor.into(), info.rcWork.into()))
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

#[cfg(test)]
mod tests {
    use super::*;

    const MON_1080: RectBounds = RectBounds {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1080,
    };
    const ORIG_WORK_1080: RectBounds = RectBounds {
        left: 0,
        top: 0,
        right: 1920,
        bottom: 1032,
    };

    #[test]
    fn compute_target_work_area_respects_mode_dpi_and_taskbar_toggle() {
        assert_eq!(
            compute_target_work_area(
                MON_1080,
                ORIG_WORK_1080,
                1.0,
                false,
                MaximizedDockBehavior::WorkArea
            ),
            ORIG_WORK_1080
        );

        assert_eq!(
            compute_target_work_area(
                MON_1080,
                ORIG_WORK_1080,
                1.0,
                true,
                MaximizedDockBehavior::Float
            ),
            ORIG_WORK_1080
        );

        assert_eq!(
            compute_target_work_area(
                MON_1080,
                ORIG_WORK_1080,
                1.0,
                true,
                MaximizedDockBehavior::AutoHide
            ),
            MON_1080
        );

        assert_eq!(
            compute_target_work_area(
                MON_1080,
                ORIG_WORK_1080,
                1.0,
                true,
                MaximizedDockBehavior::WorkArea
            ),
            RectBounds {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1016,
            }
        );

        let mon_4k = RectBounds {
            left: 0,
            top: 0,
            right: 3840,
            bottom: 2160,
        };
        let work_4k = RectBounds {
            left: 0,
            top: 0,
            right: 3840,
            bottom: 2088,
        };
        assert_eq!(
            compute_target_work_area(mon_4k, work_4k, 1.5, true, MaximizedDockBehavior::WorkArea),
            RectBounds {
                left: 0,
                top: 0,
                right: 3840,
                bottom: 2064,
            }
        );

        assert_eq!(
            compute_target_work_area_with_idle_hide(
                MON_1080,
                ORIG_WORK_1080,
                1.0,
                true,
                MaximizedDockBehavior::WorkArea,
                true,
                BottomDockLayoutMode::Floating,
                DOCK_RESERVED_BOTTOM_LOGICAL,
            ),
            MON_1080
        );
        assert_eq!(
            compute_target_work_area_with_idle_hide(
                MON_1080,
                ORIG_WORK_1080,
                1.0,
                true,
                MaximizedDockBehavior::WorkArea,
                false,
                BottomDockLayoutMode::Floating,
                DOCK_RESERVED_BOTTOM_LOGICAL,
            ),
            RectBounds {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1016,
            }
        );
        assert_eq!(
            compute_target_work_area_with_idle_hide(
                MON_1080,
                ORIG_WORK_1080,
                1.0,
                false,
                MaximizedDockBehavior::WorkArea,
                true,
                BottomDockLayoutMode::Floating,
                DOCK_RESERVED_BOTTOM_LOGICAL,
            ),
            ORIG_WORK_1080
        );
    }

    #[test]
    fn work_area_registry_restores_previous_monitor_before_reserving_next_and_restores_all() {
        let mut reg = WorkAreaRegistry::default();
        let mon_a = "0,0,1920,1080";
        let orig_a = RectBounds {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1032,
        };
        let mon_b = "1920,0,3840,1080";
        let orig_b = RectBounds {
            left: 1920,
            top: 0,
            right: 3840,
            bottom: 1040,
        };
        let reserved_b = RectBounds {
            left: 1920,
            top: 0,
            right: 3840,
            bottom: 1016,
        };

        let (prev, recorded_a) = reg.prepare_monitor_switch(mon_a, orig_a);
        assert_eq!(prev, None);
        assert_eq!(recorded_a, orig_a);

        let (prev, recorded_b) = reg.prepare_monitor_switch(mon_b, orig_b);
        assert_eq!(prev, Some(orig_a));
        assert_eq!(recorded_b, orig_b);

        let (prev, kept_b) = reg.prepare_monitor_switch(mon_b, reserved_b);
        assert_eq!(prev, None);
        assert_eq!(kept_b, orig_b);

        let all = reg.all_originals_for_restore();
        assert_eq!(all.len(), 2);
        assert!(all.contains(&orig_a));
        assert!(all.contains(&orig_b));

        let serialized = reg.serialize_originals();
        assert!(serialized.contains("0,0,1920,1032"));
        assert!(serialized.contains("1920,0,3840,1040"));
    }

    #[test]
    fn top_floating_split_reserves_dynamic_top_work_area_and_restores_bottom_on_switch() {
        let compact_cfg = ShellCustomizationConfig {
            bottom_dock_size: ShellSizePreset::Compact,
            bottom_dock_scale_percent: 100,
            ..Default::default()
        };
        assert_eq!(compute_top_split_reserved_logical_px(&compact_cfg), 42.0);

        let compact_floor_cfg = ShellCustomizationConfig {
            bottom_dock_size: ShellSizePreset::Compact,
            bottom_dock_scale_percent: 75,
            ..Default::default()
        };
        assert_eq!(
            compute_top_split_reserved_logical_px(&compact_floor_cfg),
            36.0
        );

        let default_cfg = ShellCustomizationConfig::default();
        assert_eq!(compute_top_split_reserved_logical_px(&default_cfg), 46.0);

        let large_scaled_cfg = ShellCustomizationConfig {
            top_pill_size: ShellSizePreset::Large,
            bottom_dock_size: ShellSizePreset::Large,
            top_pill_scale_percent: 115,
            bottom_dock_scale_percent: 115,
            ..Default::default()
        };
        assert_eq!(
            compute_top_split_reserved_logical_px(&large_scaled_cfg),
            56.0
        );

        let reserved_top = compute_target_work_area_with_idle_hide(
            MON_1080,
            ORIG_WORK_1080,
            1.25,
            true,
            MaximizedDockBehavior::WorkArea,
            false,
            BottomDockLayoutMode::TopFloatingSplit,
            46.0,
        );
        assert_eq!(
            reserved_top,
            RectBounds {
                left: 0,
                top: 58,
                right: 1920,
                bottom: 1080,
            }
        );

        let released_idle = compute_target_work_area_with_idle_hide(
            MON_1080,
            ORIG_WORK_1080,
            1.25,
            true,
            MaximizedDockBehavior::WorkArea,
            true,
            BottomDockLayoutMode::TopFloatingSplit,
            58.0,
        );
        assert_eq!(released_idle, MON_1080);

        let restored_bottom = compute_target_work_area_with_idle_hide(
            MON_1080,
            ORIG_WORK_1080,
            1.0,
            true,
            MaximizedDockBehavior::WorkArea,
            false,
            BottomDockLayoutMode::Floating,
            DOCK_RESERVED_BOTTOM_LOGICAL,
        );
        assert_eq!(
            restored_bottom,
            RectBounds {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1016,
            }
        );
    }
}

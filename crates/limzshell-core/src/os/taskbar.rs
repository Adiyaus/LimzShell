use std::collections::HashMap;
use std::env;
use std::ffi::c_void;
use std::fs;
use std::mem::size_of;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, Once, OnceLock};

use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, HMONITOR, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    MONITOR_DEFAULTTOPRIMARY,
};
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, GetClassNameW, IsWindowVisible, ShowWindow, SystemParametersInfoW, CHILDID_SELF,
    EVENT_OBJECT_SHOW, OBJID_WINDOW, SPIF_SENDCHANGE, SPI_GETWORKAREA, SPI_SETWORKAREA, SW_HIDE,
    SW_SHOW, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS,
};

use crate::models::{
    BottomDockLayoutMode, MaximizedDockBehavior, ShellCustomizationConfig, ShellSizePreset,
    TaskbarSettings,
};
use crate::os::flyout_cloak::{self, RectBounds};
use crate::services::customization::{APP_CONFIG_FALLBACK_DIR, APP_CONFIG_IDENTIFIER_DIR};

pub const DOCK_RESERVED_BOTTOM_LOGICAL: f64 = 64.0;
pub const TASKBAR_SETTINGS_FILENAME: &str = "taskbar-settings.json";

static HIDE_TASKBAR_ACTIVE: AtomicBool = AtomicBool::new(false);
static WORK_AREA_REGISTRY: OnceLock<Mutex<WorkAreaRegistry>> = OnceLock::new();
static CORE_PANIC_HOOK_ONCE: Once = Once::new();

#[derive(Debug, Clone, Default)]
pub struct WorkAreaRegistry {
    pub originals: HashMap<String, RectBounds>,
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

pub fn work_area_registry_cell() -> &'static Mutex<WorkAreaRegistry> {
    WORK_AREA_REGISTRY.get_or_init(|| Mutex::new(WorkAreaRegistry::default()))
}

pub fn monitor_rect_key(rect: RectBounds) -> String {
    format!("{},{},{},{}", rect.left, rect.top, rect.right, rect.bottom)
}

pub fn is_hide_taskbar_active() -> bool {
    HIDE_TASKBAR_ACTIVE.load(Ordering::Acquire)
}

pub fn set_hide_taskbar_active(active: bool) {
    HIDE_TASKBAR_ACTIVE.store(active, Ordering::Release);
}

pub fn collect_taskbar_hwnds() -> Vec<HWND> {
    let mut hwnds = Vec::new();
    for class_name in [w!("Shell_TrayWnd"), w!("Shell_SecondaryTrayWnd")] {
        let mut after = HWND::default();
        for _ in 0..32 {
            let found =
                unsafe { FindWindowExW(HWND::default(), after, class_name, PCWSTR::null()) };
            match found {
                Ok(hwnd) if !hwnd.0.is_null() => {
                    if !hwnds.contains(&hwnd) {
                        hwnds.push(hwnd);
                    }
                    after = hwnd;
                }
                _ => break,
            }
        }
    }
    hwnds
}

pub fn hide_visible_taskbar_windows() {
    for hwnd in collect_taskbar_hwnds() {
        unsafe {
            if IsWindowVisible(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
        }
    }
}

pub fn show_all_taskbar_windows() {
    for hwnd in collect_taskbar_hwnds() {
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOW);
        }
    }
}

pub fn read_window_class_name(hwnd: HWND) -> String {
    let mut buf = [0u16; 128];
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    if len <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..len as usize])
}

pub fn get_current_work_area() -> Option<RectBounds> {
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

pub fn is_shell_tray_ready() -> bool {
    let tray_found = unsafe {
        FindWindowExW(
            HWND::default(),
            HWND::default(),
            w!("Shell_TrayWnd"),
            PCWSTR::null(),
        )
    }
    .is_ok_and(|h| !h.0.is_null());
    tray_found && get_current_work_area().is_some()
}

pub fn work_area_state_path() -> Option<PathBuf> {
    env::var_os("LOCALAPPDATA")
        .or_else(|| env::var_os("TEMP"))
        .map(|dir| {
            PathBuf::from(dir)
                .join("LimzShell")
                .join("work-areas.state")
        })
}

pub fn persist_work_area_state_file() {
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

pub fn clear_work_area_state_file() {
    if let Some(path) = work_area_state_path() {
        let _ = fs::remove_file(path);
    }
}

pub fn apply_work_area_rect(bounds: RectBounds) -> bool {
    if bounds.right <= bounds.left || bounds.bottom <= bounds.top {
        return false;
    }
    let mut rect = RECT {
        left: bounds.left,
        top: bounds.top,
        right: bounds.right,
        bottom: bounds.bottom,
    };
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

pub fn read_primary_monitor_rect() -> Option<(HMONITOR, RectBounds, RectBounds)> {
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

pub fn read_monitor_info_at_point(x: i32, y: i32) -> Option<(HMONITOR, RectBounds, RectBounds)> {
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

pub fn capture_original_work_area_once() -> Option<RectBounds> {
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

pub fn read_primary_original_work_area() -> Option<RectBounds> {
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

pub fn restore_all_registered_work_areas() {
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

/// Hides Windows taskbar windows without launching an external watchdog.
pub fn hide_windows_taskbar_core() {
    capture_original_work_area_once();
    set_hide_taskbar_active(true);
    hide_visible_taskbar_windows();
}

/// Restores all native Windows taskbar windows and every modified monitor's original work area.
pub fn restore_windows_taskbar_core() {
    set_hide_taskbar_active(false);
    show_all_taskbar_windows();
    restore_all_registered_work_areas();
}

/// Installs a panic hook that restores cloaked flyouts and the native Windows taskbar first.
pub fn install_core_panic_restore_hook() {
    CORE_PANIC_HOOK_ONCE.call_once(|| {
        let prev_hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            crate::os::keyboard_hook::uninstall_keyboard_hook_core();
            flyout_cloak::restore_all_cloaked_windows();
            restore_windows_taskbar_core();
            prev_hook(info);
        }));
    });
}

/// RAII guard for a WinEvent hook that re-hides `Shell_TrayWnd` if Windows Explorer resurfaces it.
pub struct TaskbarHideHookGuard {
    hook: HWINEVENTHOOK,
}

unsafe extern "system" fn core_taskbar_win_event_proc(
    _hook: HWINEVENTHOOK,
    event: u32,
    hwnd: HWND,
    id_object: i32,
    id_child: i32,
    _event_thread: u32,
    _event_time: u32,
) {
    if event != EVENT_OBJECT_SHOW
        || id_object != OBJID_WINDOW.0
        || id_child != CHILDID_SELF as i32
        || hwnd.0.is_null()
        || !is_hide_taskbar_active()
    {
        return;
    }
    let class_name = read_window_class_name(hwnd);
    if class_name == "Shell_TrayWnd" || class_name == "Shell_SecondaryTrayWnd" {
        let _ = ShowWindow(hwnd, SW_HIDE);
    }
}

impl TaskbarHideHookGuard {
    pub fn install_on_current_ui_thread() -> Self {
        let hook = unsafe {
            SetWinEventHook(
                EVENT_OBJECT_SHOW,
                EVENT_OBJECT_SHOW,
                None,
                Some(core_taskbar_win_event_proc),
                0,
                0,
                WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
            )
        };
        Self { hook }
    }
}

impl Drop for TaskbarHideHookGuard {
    fn drop(&mut self) {
        if !self.hook.is_invalid() {
            unsafe {
                let _ = UnhookWinEvent(self.hook);
            }
            self.hook = HWINEVENTHOOK::default();
        }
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

/// Computes the target monitor work area for `limzshell-native`, symmetrically reserving the top
/// edge in `TopFloatingSplit` (`BarPosition::Top`) and the bottom edge in bottom dock modes
/// (`BarPosition::Bottom`) whenever taskbar hiding is active.
pub fn compute_native_target_work_area(
    monitor: RectBounds,
    original_work: RectBounds,
    scale_factor: f64,
    hide_taskbar: bool,
    behavior: MaximizedDockBehavior,
    config: &ShellCustomizationConfig,
) -> RectBounds {
    if !hide_taskbar || behavior == MaximizedDockBehavior::Float {
        return original_work;
    }
    let reserved_logical_px = compute_top_split_reserved_logical_px(config);
    // Reserve the unified bar height for both WorkArea and AutoHide so maximized apps never sit behind the bar.
    compute_target_work_area_with_idle_hide(
        monitor,
        original_work,
        scale_factor,
        hide_taskbar,
        MaximizedDockBehavior::WorkArea,
        config.bottom_dock_idle_auto_hide,
        config.bottom_dock_layout_mode,
        reserved_logical_px,
    )
}

/// Applies monitor work-area reservation for `limzshell-native` and records originals for restore.
pub fn apply_native_work_area_reservation(
    monitor: RectBounds,
    scale_factor: f64,
    hide_taskbar: bool,
    behavior: MaximizedDockBehavior,
    config: &ShellCustomizationConfig,
) -> bool {
    let key = monitor_rect_key(monitor);
    let current_work = read_monitor_info_at_point(
        monitor.left + (monitor.right - monitor.left) / 2,
        monitor.top + (monitor.bottom - monitor.top) / 2,
    )
    .map(|(_, _, w)| w)
    .or_else(get_current_work_area)
    .unwrap_or(monitor);

    let (restore_prev, original_work) = if let Ok(mut guard) = work_area_registry_cell().lock() {
        let pair = guard.prepare_monitor_switch(&key, current_work);
        drop(guard);
        persist_work_area_state_file();
        pair
    } else {
        (None, current_work)
    };

    if let Some(prev_orig) = restore_prev {
        let _ = apply_work_area_rect(prev_orig);
    }

    let target = compute_native_target_work_area(
        monitor,
        original_work,
        scale_factor,
        hide_taskbar,
        behavior,
        config,
    );
    apply_work_area_rect(target)
}

pub fn resolve_default_taskbar_settings_path() -> Option<PathBuf> {
    let appdata = env::var_os("APPDATA")?;
    let primary = PathBuf::from(&appdata)
        .join(APP_CONFIG_IDENTIFIER_DIR)
        .join(TASKBAR_SETTINGS_FILENAME);
    if primary.exists() {
        return Some(primary);
    }
    let fallback = PathBuf::from(appdata)
        .join(APP_CONFIG_FALLBACK_DIR)
        .join(TASKBAR_SETTINGS_FILENAME);
    if fallback.exists() {
        return Some(fallback);
    }
    Some(primary)
}

pub fn load_taskbar_settings_from_disk(path: Option<&Path>) -> TaskbarSettings {
    let Some(file_path) = path else {
        return TaskbarSettings::default();
    };
    fs::read_to_string(file_path)
        .ok()
        .and_then(|raw| serde_json::from_str::<TaskbarSettings>(&raw).ok())
        .unwrap_or_default()
}

pub fn load_default_taskbar_settings() -> TaskbarSettings {
    let path = resolve_default_taskbar_settings_path();
    load_taskbar_settings_from_disk(path.as_deref())
}

pub fn save_taskbar_settings_to_disk(path: Option<&Path>, settings: &TaskbarSettings) {
    let Some(file_path) = path else {
        return;
    };
    if let Some(parent) = file_path.parent() {
        let _ = fs::create_dir_all(parent);
    }
    if let Ok(json) = serde_json::to_string_pretty(settings) {
        let _ = fs::write(file_path, json);
    }
}

pub fn resolve_effective_taskbar_settings(
    persisted: &TaskbarSettings,
    session_emergency_restored: bool,
) -> TaskbarSettings {
    TaskbarSettings {
        hide_taskbar: persisted.hide_taskbar && !session_emergency_restored,
        maximized_behavior: persisted.maximized_behavior,
        enable_custom_hooks: persisted.enable_custom_hooks,
        suppress_native_toasts: persisted.suppress_native_toasts && !session_emergency_restored,
    }
}

pub fn apply_ui_taskbar_settings_update(
    persisted: &TaskbarSettings,
    session_emergency_restored: bool,
    requested_hide_taskbar: bool,
    requested_maximized_behavior: MaximizedDockBehavior,
    requested_enable_custom_hooks: Option<bool>,
    requested_suppress_native_toasts: Option<bool>,
) -> (TaskbarSettings, bool, TaskbarSettings) {
    let next_emergency_restored = if requested_hide_taskbar {
        false
    } else {
        session_emergency_restored
    };
    let next_persisted = TaskbarSettings {
        hide_taskbar: if requested_hide_taskbar {
            true
        } else if session_emergency_restored {
            persisted.hide_taskbar
        } else {
            false
        },
        maximized_behavior: requested_maximized_behavior,
        enable_custom_hooks: requested_enable_custom_hooks.unwrap_or(persisted.enable_custom_hooks),
        suppress_native_toasts: requested_suppress_native_toasts
            .unwrap_or(persisted.suppress_native_toasts),
    };
    let effective = resolve_effective_taskbar_settings(&next_persisted, next_emergency_restored);
    (next_persisted, next_emergency_restored, effective)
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
    fn compute_target_work_area_handles_all_behaviors_and_top_split() {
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
        assert_eq!(
            compute_target_work_area_with_idle_hide(
                MON_1080,
                ORIG_WORK_1080,
                1.25,
                true,
                MaximizedDockBehavior::WorkArea,
                false,
                BottomDockLayoutMode::TopFloatingSplit,
                46.0,
            ),
            RectBounds {
                left: 0,
                top: 58,
                right: 1920,
                bottom: 1080,
            }
        );

        let mut cfg = ShellCustomizationConfig {
            bottom_dock_layout_mode: BottomDockLayoutMode::TopFloatingSplit,
            ..ShellCustomizationConfig::default()
        };
        let expected_reserved_px =
            (compute_top_split_reserved_logical_px(&cfg) * 1.25).round() as i32;
        let top_work = compute_native_target_work_area(
            MON_1080,
            ORIG_WORK_1080,
            1.25,
            true,
            MaximizedDockBehavior::AutoHide,
            &cfg,
        );
        assert_eq!(top_work.top, MON_1080.top + expected_reserved_px);
        assert_eq!(top_work.bottom, MON_1080.bottom);

        cfg.bottom_dock_layout_mode = BottomDockLayoutMode::Floating;
        let bottom_work = compute_native_target_work_area(
            MON_1080,
            ORIG_WORK_1080,
            1.25,
            true,
            MaximizedDockBehavior::WorkArea,
            &cfg,
        );
        assert_eq!(bottom_work.top, ORIG_WORK_1080.top);
        assert_eq!(bottom_work.bottom, MON_1080.bottom - expected_reserved_px);
    }

    #[test]
    fn work_area_registry_tracks_and_serializes_multi_monitor_originals() {
        let mut reg = WorkAreaRegistry::default();
        let (prev_a, orig_a) = reg.prepare_monitor_switch("0,0,1920,1080", ORIG_WORK_1080);
        assert_eq!(prev_a, None);
        assert_eq!(orig_a, ORIG_WORK_1080);

        let orig_b = RectBounds {
            left: 1920,
            top: 0,
            right: 3840,
            bottom: 1040,
        };
        let (prev_b, _) = reg.prepare_monitor_switch("1920,0,3840,1080", orig_b);
        assert_eq!(prev_b, Some(ORIG_WORK_1080));
        assert_eq!(reg.all_originals_for_restore().len(), 2);
        assert!(reg.serialize_originals().contains("0,0,1920,1032"));
        assert!(reg.serialize_originals().contains("1920,0,3840,1040"));

        // Switching back to monitor A restores monitor B's original work area and keeps A's recorded original.
        let modified_a = RectBounds {
            left: 0,
            top: 0,
            right: 1920,
            bottom: 1000,
        };
        let (prev_back, orig_a_again) = reg.prepare_monitor_switch("0,0,1920,1080", modified_a);
        assert_eq!(prev_back, Some(orig_b));
        assert_eq!(orig_a_again, ORIG_WORK_1080);

        // Staying on monitor A returns None for previous restore.
        let (same_mon, _) = reg.prepare_monitor_switch("0,0,1920,1080", modified_a);
        assert_eq!(same_mon, None);
    }

    #[test]
    fn emergency_restore_settings_update_preserves_persisted_intent() {
        let persisted = TaskbarSettings {
            hide_taskbar: true,
            maximized_behavior: MaximizedDockBehavior::AutoHide,
            enable_custom_hooks: true,
            suppress_native_toasts: true,
        };
        let effective = resolve_effective_taskbar_settings(&persisted, true);
        assert!(!effective.hide_taskbar);
        assert!(!effective.suppress_native_toasts);

        let (next_persisted, next_restored, next_effective) = apply_ui_taskbar_settings_update(
            &persisted,
            true,
            true,
            MaximizedDockBehavior::WorkArea,
            None,
            None,
        );
        assert!(next_persisted.hide_taskbar);
        assert!(!next_restored);
        assert!(next_effective.hide_taskbar);
    }
}

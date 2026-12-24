use std::collections::HashMap;
use std::ffi::c_void;
use std::fs;
use std::mem::size_of;
use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::{Child, Command};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex, Once, OnceLock};
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::Notify;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, POINT, RECT, WPARAM};
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    MONITOR_DEFAULTTOPRIMARY,
};
use windows::Win32::System::Threading::{
    GetCurrentThreadId, CREATE_BREAKAWAY_FROM_JOB, CREATE_NO_WINDOW, DETACHED_PROCESS,
};
use windows::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent, HWINEVENTHOOK};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DispatchMessageW, FindWindowExW, GetClassNameW, GetForegroundWindow, GetMessageW,
    GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible, IsZoomed, PostThreadMessageW,
    ShowWindow, SystemParametersInfoW, TranslateMessage, CHILDID_SELF, EVENT_OBJECT_SHOW, MSG,
    OBJID_WINDOW, SPIF_SENDCHANGE, SPI_GETWORKAREA, SPI_SETWORKAREA, SW_HIDE, SW_SHOW,
    SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, WINEVENT_OUTOFCONTEXT, WINEVENT_SKIPOWNPROCESS, WM_HOTKEY,
    WM_QUIT,
};

use crate::models::{
    BottomDockLayoutMode, DockVisibilityEvent, EmergencyRestoreEvent, FullscreenMode,
    MaximizedDockBehavior, ShellCustomizationConfig, ShellSizePreset, TaskbarSettings,
};
use crate::os::{
    flyout_cloak,
    fullscreen::{self, is_ignored_shell_class, RectBounds},
    hooks, window_pos,
};

pub const TASKBAR_SETTINGS_CHANGED_EVENT: &str = "taskbar-settings-changed";
pub const DOCK_VISIBILITY_CHANGED_EVENT: &str = "dock-visibility-changed";
pub const EMERGENCY_RESTORE_TRIGGERED_EVENT: &str = "emergency-restore-triggered";

pub const DOCK_RESERVED_BOTTOM_LOGICAL: f64 = 64.0;
const AUTOHIDE_POLL_MS: u64 = 100;
const IDLE_GUARD_POLL_MS: u64 = 400;
const TASKBAR_GUARD_INTERVAL_MS: u64 = 1000;
const COLD_BOOT_SHELL_POLL_MS: u64 = 250;
const COLD_BOOT_SHELL_TIMEOUT_MS: u64 = 12_000;
#[cfg(test)]
const CURSOR_LEAVE_GRACE_MS: u64 = 260;
const EMERGENCY_HOTKEY_ID: i32 = 1;
const VK_R_CODE: u32 = 0x52;

static HIDE_TASKBAR_ACTIVE: AtomicBool = AtomicBool::new(false);
static WIN32_THREAD_ID: AtomicU32 = AtomicU32::new(0);
static SHUTDOWN_STARTED: AtomicBool = AtomicBool::new(false);
static PANIC_HOOK_ONCE: Once = Once::new();
static WORK_AREA_REGISTRY: OnceLock<Mutex<WorkAreaRegistry>> = OnceLock::new();
static WATCHDOG_CHILD: OnceLock<Mutex<Option<Child>>> = OnceLock::new();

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

pub struct TaskbarSharedState {
    settings: Mutex<TaskbarSettings>,
    settings_path: Mutex<Option<PathBuf>>,
    session_emergency_restored: AtomicBool,
    auto_hidden: AtomicBool,
    overlay_autohide_override: AtomicBool,
    last_non_self_hwnd: Mutex<Option<isize>>,
    watcher_notify: Arc<Notify>,
}

impl Default for TaskbarSharedState {
    fn default() -> Self {
        Self {
            settings: Mutex::new(TaskbarSettings::default()),
            settings_path: Mutex::new(None),
            session_emergency_restored: AtomicBool::new(false),
            auto_hidden: AtomicBool::new(false),
            overlay_autohide_override: AtomicBool::new(false),
            last_non_self_hwnd: Mutex::new(None),
            watcher_notify: Arc::new(Notify::new()),
        }
    }
}

impl TaskbarSharedState {
    fn effective_settings(&self) -> TaskbarSettings {
        let persisted = self
            .settings
            .lock()
            .ok()
            .map(|g| g.clone())
            .unwrap_or_default();
        let emergency_restored = self.session_emergency_restored.load(Ordering::Acquire);
        resolve_effective_taskbar_settings(&persisted, emergency_restored)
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
    // Only an explicit UI toggle resets the in-memory emergency override or changes persisted hide_taskbar.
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

pub fn should_hold_autohide_for_overlay(is_fullscreen: bool, overlay_active: bool) -> bool {
    overlay_active && !is_fullscreen
}

#[cfg(test)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AutoHideDecision {
    pub should_auto_hide: bool,
    pub next_revealed_by_cursor: bool,
    pub reset_leave_timer: bool,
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

#[cfg(test)]
pub fn is_cursor_in_bottom_reveal_zone(
    cursor_x: i32,
    cursor_y: i32,
    monitor: RectBounds,
    work_area: RectBounds,
    hide_taskbar: bool,
) -> bool {
    if cursor_x < monitor.left || cursor_x > monitor.right {
        return false;
    }
    let edge_y = if hide_taskbar {
        monitor.bottom
    } else {
        work_area.bottom
    };
    cursor_y >= edge_y - 5 && cursor_y <= edge_y + 4
}

#[cfg(test)]
#[allow(clippy::too_many_arguments)]
pub fn evaluate_auto_hide_transition(
    is_fullscreen: bool,
    behavior: MaximizedDockBehavior,
    maximized_active: bool,
    cursor_at_bottom_edge: bool,
    cursor_inside_dock_or_overlay: bool,
    was_revealed_by_cursor: bool,
    leave_elapsed_ms: Option<u64>,
) -> AutoHideDecision {
    if is_fullscreen || behavior != MaximizedDockBehavior::AutoHide || !maximized_active {
        return AutoHideDecision {
            should_auto_hide: false,
            next_revealed_by_cursor: false,
            reset_leave_timer: true,
        };
    }

    if cursor_at_bottom_edge {
        return AutoHideDecision {
            should_auto_hide: false,
            next_revealed_by_cursor: true,
            reset_leave_timer: true,
        };
    }

    if was_revealed_by_cursor {
        if cursor_inside_dock_or_overlay {
            return AutoHideDecision {
                should_auto_hide: false,
                next_revealed_by_cursor: true,
                reset_leave_timer: true,
            };
        }
        if leave_elapsed_ms.unwrap_or(0) < CURSOR_LEAVE_GRACE_MS {
            return AutoHideDecision {
                should_auto_hide: false,
                next_revealed_by_cursor: true,
                reset_leave_timer: false,
            };
        }
    }

    AutoHideDecision {
        should_auto_hide: true,
        next_revealed_by_cursor: false,
        reset_leave_timer: true,
    }
}

fn work_area_registry_cell() -> &'static Mutex<WorkAreaRegistry> {
    WORK_AREA_REGISTRY.get_or_init(|| Mutex::new(WorkAreaRegistry::default()))
}

fn monitor_rect_key(rect: RectBounds) -> String {
    format!("{},{},{},{}", rect.left, rect.top, rect.right, rect.bottom)
}

fn work_area_state_path() -> Option<PathBuf> {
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

fn watchdog_cell() -> &'static Mutex<Option<Child>> {
    WATCHDOG_CHILD.get_or_init(|| Mutex::new(None))
}

fn rect_bounds_to_rect(bounds: RectBounds) -> RECT {
    RECT {
        left: bounds.left,
        top: bounds.top,
        right: bounds.right,
        bottom: bounds.bottom,
    }
}

fn get_current_work_area() -> Option<RectBounds> {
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

fn capture_original_work_area_once() -> Option<RectBounds> {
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

fn read_primary_original_work_area() -> Option<RectBounds> {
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

fn read_monitor_info_at_point(
    x: i32,
    y: i32,
) -> Option<(
    windows::Win32::Graphics::Gdi::HMONITOR,
    RectBounds,
    RectBounds,
)> {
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

fn resolve_target_monitor_info(
    app: &AppHandle,
) -> Option<(
    windows::Win32::Graphics::Gdi::HMONITOR,
    RectBounds,
    RectBounds,
    f64,
)> {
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

fn read_primary_monitor_rect() -> Option<(
    windows::Win32::Graphics::Gdi::HMONITOR,
    RectBounds,
    RectBounds,
)> {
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

fn collect_taskbar_hwnds() -> Vec<HWND> {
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

fn hide_visible_taskbar_windows() {
    for hwnd in collect_taskbar_hwnds() {
        unsafe {
            if IsWindowVisible(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_HIDE);
            }
        }
    }
}

fn show_all_taskbar_windows() {
    for hwnd in collect_taskbar_hwnds() {
        unsafe {
            let _ = ShowWindow(hwnd, SW_SHOW);
        }
    }
}

/// Resolves `limzshell-watchdog.exe` adjacent to the main binary (`tauri dev` and NSIS install dir).
pub(crate) fn resolve_watchdog_path_from_exe(current_exe: &Path) -> Result<PathBuf, String> {
    let exe_dir = current_exe
        .parent()
        .ok_or_else(|| String::from("current_exe has no parent directory"))?;
    let direct = exe_dir.join("limzshell-watchdog.exe");
    if direct.is_file() {
        return Ok(direct);
    }
    let fallback = exe_dir.join("resources").join("limzshell-watchdog.exe");
    if fallback.is_file() {
        return Ok(fallback);
    }
    Err(format!("watchdog binary not found at {}", direct.display()))
}

/// Ensures the standalone `limzshell-watchdog.exe` is running against the current PID.
pub fn ensure_watchdog_running() -> Result<(), String> {
    let mut guard = watchdog_cell()
        .lock()
        .map_err(|_| String::from("watchdog mutex poisoned"))?;

    if let Some(child) = guard.as_mut() {
        match child.try_wait() {
            Ok(None) => return Ok(()),
            Ok(Some(_)) | Err(_) => {
                *guard = None;
            }
        }
    }

    let current_exe =
        std::env::current_exe().map_err(|e| format!("failed to resolve current_exe: {e}"))?;
    let watchdog_path = resolve_watchdog_path_from_exe(&current_exe)?;

    let pid_arg = std::process::id().to_string();
    let work_arg = read_primary_original_work_area()
        .map(|r| format!("{},{},{},{}", r.left, r.top, r.right, r.bottom));
    let work_area_state_arg = work_area_state_path();
    let flyout_state_arg = flyout_cloak::cloaked_flyout_state_path();

    let spawn_with_flags = |flags: u32| -> std::io::Result<Child> {
        let mut cmd = Command::new(&watchdog_path);
        cmd.arg("--pid").arg(&pid_arg);
        if let Some(ref wa) = work_arg {
            cmd.arg("--work-area").arg(wa);
        }
        if let Some(ref wa_state_path) = work_area_state_arg {
            cmd.arg("--work-area-state").arg(wa_state_path);
        }
        if let Some(ref state_path) = flyout_state_arg {
            cmd.arg("--flyout-state").arg(state_path);
        }
        cmd.creation_flags(flags);
        cmd.spawn()
    };

    let base_flags = CREATE_NO_WINDOW.0 | DETACHED_PROCESS.0;
    let child = spawn_with_flags(base_flags | CREATE_BREAKAWAY_FROM_JOB.0)
        .or_else(|_| spawn_with_flags(base_flags))
        .map_err(|e| format!("failed to spawn limzshell-watchdog.exe: {e}"))?;

    *guard = Some(child);
    Ok(())
}

/// Hides `Shell_TrayWnd` / `Shell_SecondaryTrayWnd` after ensuring watchdog protection is active.
pub fn hide_windows_taskbar() -> Result<(), String> {
    capture_original_work_area_once();
    if let Err(err) = ensure_watchdog_running() {
        tracing::warn!(target: "limzshell::taskbar", "Watchdog warning: {err}");
        crate::commands::system::log_autostart_error("ensure_watchdog_running", &err);
    }
    HIDE_TASKBAR_ACTIVE.store(true, Ordering::Release);
    hide_visible_taskbar_windows();
    Ok(())
}

/// Restores all native Windows taskbar windows and every modified monitor's original work area.
pub fn restore_windows_taskbar() -> Result<(), String> {
    HIDE_TASKBAR_ACTIVE.store(false, Ordering::Release);
    show_all_taskbar_windows();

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
    Ok(())
}

/// Installs a panic hook that preserves the existing hook and restores the Windows taskbar and cloaked flyouts first.
pub fn install_panic_restore_hook() {
    PANIC_HOOK_ONCE.call_once(|| {
        let prev_hook = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            flyout_cloak::restore_all_cloaked_windows();
            let _ = restore_windows_taskbar();
            prev_hook(info);
        }));
    });
}

fn sync_work_area_for_settings(app: &AppHandle, settings: &TaskbarSettings) {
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

/// Releases or restores bottom work-area reservation and re-evaluates dock visibility when idle auto-hide changes.
pub fn sync_idle_autohide_from_customization(app: &AppHandle, idle_auto_hide: bool) {
    let settings = app
        .try_state::<TaskbarSharedState>()
        .map(|s| s.effective_settings())
        .unwrap_or_default();
    sync_work_area_for_settings(app, &settings);
    if !idle_auto_hide && settings.maximized_behavior != MaximizedDockBehavior::AutoHide {
        set_dock_auto_hidden(app, false, None);
    }
    if let Some(state) = app.try_state::<TaskbarSharedState>() {
        state.watcher_notify.notify_one();
    }
}

fn resolve_settings_path(app: &AppHandle) -> Option<PathBuf> {
    if let Ok(config_dir) = app.path().app_config_dir() {
        return Some(config_dir.join("taskbar-settings.json"));
    }
    std::env::var_os("APPDATA").map(|dir| {
        PathBuf::from(dir)
            .join("LimzShell")
            .join("taskbar-settings.json")
    })
}

fn load_settings_from_disk(path: Option<&PathBuf>) -> TaskbarSettings {
    let Some(file_path) = path else {
        return TaskbarSettings::default();
    };
    fs::read_to_string(file_path)
        .ok()
        .and_then(|raw| serde_json::from_str::<TaskbarSettings>(&raw).ok())
        .unwrap_or_default()
}

fn save_settings_to_disk(path: Option<&PathBuf>, settings: &TaskbarSettings) {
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

fn set_dock_auto_hidden(app: &AppHandle, hidden: bool, reason: Option<&str>) {
    let changed = app
        .try_state::<TaskbarSharedState>()
        .map(|s| s.auto_hidden.swap(hidden, Ordering::AcqRel) != hidden)
        .unwrap_or(false);
    if !changed {
        return;
    }

    let _ = window_pos::set_bottom_dock_auto_hidden(app, hidden);
    let _ = app.emit(
        DOCK_VISIBILITY_CHANGED_EVENT,
        &DockVisibilityEvent {
            auto_hidden: hidden,
            reason: reason.map(str::to_string),
        },
    );
}

/// Temporarily overrides auto-hide and fullscreen dock hide while Search or Switcher is open (except `ExclusiveGame`).
pub fn sync_overlay_autohide_override(app: &AppHandle) {
    let overlay_active = hooks::is_center_overlay_active();
    let is_exclusive_game =
        fullscreen::current_fullscreen_mode(app) == FullscreenMode::ExclusiveGame;
    let hold = should_hold_autohide_for_overlay(is_exclusive_game, overlay_active);

    if let Some(state) = app.try_state::<TaskbarSharedState>() {
        state
            .overlay_autohide_override
            .store(hold, Ordering::Release);
        if hold {
            set_dock_auto_hidden(app, false, None);
        } else {
            state.watcher_notify.notify_one();
        }
    }
    let _ = window_pos::set_bottom_dock_overlay_active(app, hold);
}

fn apply_settings_to_os(app: &AppHandle, settings: &TaskbarSettings) {
    if settings.hide_taskbar {
        let _ = hide_windows_taskbar();
    } else {
        let _ = restore_windows_taskbar();
    }

    let emergency_restored = app
        .try_state::<TaskbarSharedState>()
        .map(|s| s.session_emergency_restored.load(Ordering::Acquire))
        .unwrap_or(false);
    flyout_cloak::set_emergency_restored(emergency_restored);
    flyout_cloak::set_toast_suppression_enabled(settings.suppress_native_toasts);
    flyout_cloak::set_hardware_osd_suppression_enabled(
        !emergency_restored && crate::commands::system::current_hardware_hud_enabled(app),
    );

    sync_work_area_for_settings(app, settings);
    window_pos::set_bottom_dock_taskbar_hidden_flag(app, settings.hide_taskbar);
    hooks::set_hooks_enabled(Some(app), settings.enable_custom_hooks);

    if settings.maximized_behavior != MaximizedDockBehavior::AutoHide
        && !crate::commands::system::current_bottom_dock_idle_auto_hide(app)
    {
        set_dock_auto_hidden(app, false, None);
    }

    if let Some(state) = app.try_state::<TaskbarSharedState>() {
        state.watcher_notify.notify_one();
    }
}

pub fn trigger_emergency_restore(app: &AppHandle) -> TaskbarSettings {
    let updated = if let Some(state) = app.try_state::<TaskbarSharedState>() {
        // Keep disk preference intact; only mark the in-memory session override as restored.
        state
            .session_emergency_restored
            .store(true, Ordering::Release);
        state.effective_settings()
    } else {
        TaskbarSettings {
            hide_taskbar: false,
            suppress_native_toasts: false,
            ..Default::default()
        }
    };

    flyout_cloak::set_emergency_restored(true);
    flyout_cloak::set_toast_suppression_enabled(false);
    flyout_cloak::set_hardware_osd_suppression_enabled(false);
    flyout_cloak::restore_all_cloaked_windows();
    let _ = restore_windows_taskbar();
    window_pos::set_bottom_dock_taskbar_hidden_flag(app, false);
    set_dock_auto_hidden(app, false, None);
    hooks::close_all_overlays(app);

    if let Some(state) = app.try_state::<TaskbarSharedState>() {
        state.watcher_notify.notify_one();
    }

    let _ = app.emit(TASKBAR_SETTINGS_CHANGED_EVENT, &updated);
    let _ = app.emit(
        EMERGENCY_RESTORE_TRIGGERED_EVENT,
        &EmergencyRestoreEvent {
            message: String::from("Windows Taskbar Restored"),
        },
    );

    updated
}

fn read_window_class_name(hwnd: HWND) -> String {
    let mut buf = [0u16; 128];
    let len = unsafe { GetClassNameW(hwnd, &mut buf) };
    if len <= 0 {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..len as usize])
}

fn is_window_maximized_on_primary(
    hwnd: HWND,
    primary_hmon: windows::Win32::Graphics::Gdi::HMONITOR,
) -> bool {
    if hwnd.0.is_null() {
        return false;
    }
    unsafe {
        if !IsWindow(hwnd).as_bool() || !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool()
        {
            return false;
        }
        let class_name = read_window_class_name(hwnd);
        if is_ignored_shell_class(&class_name) {
            return false;
        }
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(
            hwnd,
            DWMWA_CLOAKED,
            (&mut cloaked as *mut u32).cast::<c_void>(),
            size_of::<u32>() as u32,
        );
        if cloaked != 0 {
            return false;
        }
        if !IsZoomed(hwnd).as_bool() {
            return false;
        }
        MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) == primary_hmon
    }
}

fn detect_primary_foreground_maximized(
    state: &TaskbarSharedState,
    primary_hmon: windows::Win32::Graphics::Gdi::HMONITOR,
) -> bool {
    let fg = unsafe { GetForegroundWindow() };
    if fg.0.is_null() {
        return false;
    }
    let mut pid = 0u32;
    unsafe {
        GetWindowThreadProcessId(fg, Some(&mut pid));
    }
    if pid == std::process::id() {
        let prev = state.last_non_self_hwnd.lock().ok().and_then(|g| *g);
        return prev
            .map(|raw| is_window_maximized_on_primary(HWND(raw as *mut c_void), primary_hmon))
            .unwrap_or(false);
    }

    if let Ok(mut guard) = state.last_non_self_hwnd.lock() {
        *guard = Some(fg.0 as isize);
    }
    is_window_maximized_on_primary(fg, primary_hmon)
}

unsafe extern "system" fn taskbar_win_event_proc(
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
        || !HIDE_TASKBAR_ACTIVE.load(Ordering::Acquire)
    {
        return;
    }
    let class_name = read_window_class_name(hwnd);
    if class_name == "Shell_TrayWnd" || class_name == "Shell_SecondaryTrayWnd" {
        let _ = ShowWindow(hwnd, SW_HIDE);
    }
}

fn start_taskbar_win32_thread(app: &AppHandle) {
    let app_handle = app.clone();
    let _ = std::thread::Builder::new()
        .name(String::from("limzshell-taskbar-win32"))
        .spawn(move || unsafe {
            let tid = GetCurrentThreadId();
            WIN32_THREAD_ID.store(tid, Ordering::Release);

            let hotkey_ok = RegisterHotKey(
                HWND::default(),
                EMERGENCY_HOTKEY_ID,
                MOD_CONTROL | MOD_ALT | MOD_SHIFT | MOD_NOREPEAT,
                VK_R_CODE,
            )
            .is_ok();
            if !hotkey_ok {
                tracing::warn!(target: "limzshell::taskbar", "Failed to register Ctrl+Alt+Shift+R hotkey");
            }

            let hook = SetWinEventHook(
                EVENT_OBJECT_SHOW,
                EVENT_OBJECT_SHOW,
                None,
                Some(taskbar_win_event_proc),
                0,
                0,
                WINEVENT_OUTOFCONTEXT | WINEVENT_SKIPOWNPROCESS,
            );

            let mut msg = MSG::default();
            loop {
                let ret = GetMessageW(&mut msg, HWND::default(), 0, 0);
                if ret.0 <= 0 {
                    break;
                }
                if msg.message == WM_HOTKEY && msg.wParam.0 == EMERGENCY_HOTKEY_ID as usize {
                    let _ = trigger_emergency_restore(&app_handle);
                }
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }

            if !hook.is_invalid() {
                let _ = UnhookWinEvent(hook);
            }
            if hotkey_ok {
                let _ = UnregisterHotKey(HWND::default(), EMERGENCY_HOTKEY_ID);
            }
            WIN32_THREAD_ID.store(0, Ordering::Release);
        });
}

fn start_taskbar_and_autohide_watcher(app: &AppHandle) {
    let app_handle = app.clone();
    let notify = app
        .try_state::<TaskbarSharedState>()
        .map(|s| Arc::clone(&s.watcher_notify))
        .unwrap_or_else(|| Arc::new(Notify::new()));

    tauri::async_runtime::spawn(async move {
        let mut last_guard_check = Instant::now();

        loop {
            let settings = app_handle
                .try_state::<TaskbarSharedState>()
                .map(|s| s.effective_settings())
                .unwrap_or_default();

            if settings.hide_taskbar
                && HIDE_TASKBAR_ACTIVE.load(Ordering::Acquire)
                && last_guard_check.elapsed().as_millis() >= TASKBAR_GUARD_INTERVAL_MS as u128
            {
                last_guard_check = Instant::now();
                let _ = ensure_watchdog_running();
                hide_visible_taskbar_windows();
            }

            let fs_mode = fullscreen::current_fullscreen_mode(&app_handle);
            let is_fullscreen = fs_mode != FullscreenMode::None;
            let is_exclusive_game = fs_mode == FullscreenMode::ExclusiveGame;
            let cfg = crate::commands::system::current_shell_customization(&app_handle);
            let idle_autohide =
                if cfg.bottom_dock_layout_mode == BottomDockLayoutMode::TopFloatingSplit {
                    cfg.top_pill_idle_auto_hide || cfg.bottom_dock_idle_auto_hide
                } else {
                    cfg.bottom_dock_idle_auto_hide
                };
            let is_autohide_mode = settings.maximized_behavior == MaximizedDockBehavior::AutoHide;
            let overlay_hold = app_handle
                .try_state::<TaskbarSharedState>()
                .map(|state| {
                    should_hold_autohide_for_overlay(
                        is_exclusive_game,
                        state.overlay_autohide_override.load(Ordering::Acquire)
                            || hooks::is_center_overlay_active(),
                    )
                })
                .unwrap_or(false);

            if idle_autohide {
                let hide_dock = !overlay_hold;
                set_dock_auto_hidden(&app_handle, hide_dock, hide_dock.then_some("idle"));
            } else if is_autohide_mode {
                if let (Some(state), Some((target_hmon, _monitor_rect, _, _))) = (
                    app_handle.try_state::<TaskbarSharedState>(),
                    resolve_target_monitor_info(&app_handle),
                ) {
                    let maximized_active = if is_fullscreen {
                        false
                    } else {
                        detect_primary_foreground_maximized(&state, target_hmon)
                    };

                    if overlay_hold || is_fullscreen {
                        set_dock_auto_hidden(&app_handle, false, None);
                    } else {
                        set_dock_auto_hidden(
                            &app_handle,
                            maximized_active,
                            if maximized_active {
                                Some("maximized")
                            } else {
                                None
                            },
                        );
                    }
                }
            } else {
                set_dock_auto_hidden(&app_handle, false, None);
            }

            let interval_ms = if is_autohide_mode && !is_fullscreen {
                AUTOHIDE_POLL_MS
            } else {
                IDLE_GUARD_POLL_MS
            };

            tokio::select! {
                _ = tokio::time::sleep(Duration::from_millis(interval_ms)) => {}
                _ = notify.notified() => {}
            }
        }
    });
}

/// Re-applies work area bounds after monitor DPI or display geometry changes.
pub fn refresh_work_area_on_display_change(app: &AppHandle) {
    let settings = app
        .try_state::<TaskbarSharedState>()
        .map(|s| s.effective_settings())
        .unwrap_or_default();
    sync_work_area_for_settings(app, &settings);
}

fn is_shell_tray_ready() -> bool {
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

/// Initializes native taskbar replacement, failsafe watchdog, global hotkey, and watchers.
pub fn init_taskbar_subsystem(app: &AppHandle, launched_via_autostart: bool) {
    let path = resolve_settings_path(app);
    let loaded = load_settings_from_disk(path.as_ref());

    if let Some(state) = app.try_state::<TaskbarSharedState>() {
        state
            .session_emergency_restored
            .store(false, Ordering::Release);
        if let Ok(mut path_guard) = state.settings_path.lock() {
            *path_guard = path;
        }
        if let Ok(mut settings_guard) = state.settings.lock() {
            *settings_guard = loaded.clone();
        }
    }

    start_taskbar_win32_thread(app);
    start_taskbar_and_autohide_watcher(app);

    if launched_via_autostart && !is_shell_tray_ready() {
        let app_handle = app.clone();
        let initial_settings = loaded;
        tauri::async_runtime::spawn(async move {
            let started = Instant::now();
            while !is_shell_tray_ready() {
                if started.elapsed().as_millis() >= COLD_BOOT_SHELL_TIMEOUT_MS as u128 {
                    crate::commands::system::log_autostart_error(
                        "cold_boot_shell_wait",
                        "Timed out waiting for Shell_TrayWnd readiness after 12s; applying shell layout anyway",
                    );
                    break;
                }
                tokio::time::sleep(Duration::from_millis(COLD_BOOT_SHELL_POLL_MS)).await;
            }
            tokio::time::sleep(Duration::from_millis(350)).await;

            capture_original_work_area_once();
            apply_settings_to_os(&app_handle, &initial_settings);
            let _ = window_pos::position_top_pill(&app_handle);
            let _ = window_pos::position_bottom_dock(&app_handle);
            window_pos::enforce_window_frameless(&app_handle, "top-pill");
            window_pos::enforce_window_frameless(&app_handle, "bottom-dock");
        });
    } else {
        capture_original_work_area_once();
        apply_settings_to_os(app, &loaded);
    }
}

/// Gracefully restores the Windows taskbar, cloaked flyouts, Win32 hooks/hotkey, Caffeine state, privacy monitor, and watchdog.
pub fn shutdown_and_restore(_app: Option<&AppHandle>) {
    crate::os::caffeine::shutdown_caffeine();
    crate::os::privacy::shutdown_privacy_monitor();
    flyout_cloak::stop_flyout_cloak_watcher();
    crate::commands::controls::stop_controls_watchers();
    crate::commands::notifications::stop_notification_watcher();
    let _ = restore_windows_taskbar();
    let _ = hooks::uninstall_keyboard_hook();

    if !SHUTDOWN_STARTED.swap(true, Ordering::AcqRel) {
        let tid = WIN32_THREAD_ID.swap(0, Ordering::AcqRel);
        if tid != 0 {
            unsafe {
                let _ = PostThreadMessageW(tid, WM_QUIT, WPARAM(0), LPARAM(0));
            }
        }
        if let Ok(mut guard) = watchdog_cell().lock() {
            if let Some(mut child) = guard.take() {
                let _ = child.kill();
                let _ = child.wait();
            }
        }
    }
}

/// Returns whether emergency restore (`Ctrl+Alt+Shift+R`) is active for the current session.
pub fn is_session_emergency_restored(app: &AppHandle) -> bool {
    app.try_state::<TaskbarSharedState>()
        .map(|s| s.session_emergency_restored.load(Ordering::Acquire))
        .unwrap_or(false)
}

/// Returns the persisted `suppress_native_toasts` value from `TaskbarSharedState`.
pub fn current_persisted_suppress_native_toasts(app: &AppHandle) -> bool {
    app.try_state::<TaskbarSharedState>()
        .and_then(|s| s.settings.lock().ok().map(|g| g.suppress_native_toasts))
        .unwrap_or(true)
}

/// Synchronizes `suppress_native_toasts` into `TaskbarSharedState` + `flyout_cloak` when updated via `ShellCustomizationConfig`.
pub fn sync_suppress_native_toasts_from_customization(
    app: &AppHandle,
    suppress_native_toasts: bool,
) {
    let mut changed_effective: Option<TaskbarSettings> = None;
    if let Some(state) = app.try_state::<TaskbarSharedState>() {
        let mut persisted_changed = false;
        if let Ok(mut guard) = state.settings.lock() {
            if guard.suppress_native_toasts != suppress_native_toasts {
                guard.suppress_native_toasts = suppress_native_toasts;
                persisted_changed = true;
            }
            if persisted_changed {
                let path = state.settings_path.lock().ok().and_then(|p| p.clone());
                save_settings_to_disk(path.as_ref(), &guard);
            }
        }
        let effective = state.effective_settings();
        flyout_cloak::set_toast_suppression_enabled(effective.suppress_native_toasts);
        if persisted_changed {
            changed_effective = Some(effective);
        }
    } else {
        flyout_cloak::set_toast_suppression_enabled(suppress_native_toasts);
    }

    if let Some(effective) = changed_effective {
        let _ = app.emit(TASKBAR_SETTINGS_CHANGED_EVENT, &effective);
    }
}

/// Returns the current effective Shell & Taskbar state for the active session.
#[tauri::command]
pub fn get_taskbar_settings(app: AppHandle) -> TaskbarSettings {
    app.try_state::<TaskbarSharedState>()
        .map(|s| s.effective_settings())
        .unwrap_or_default()
}

/// Updates Shell & Taskbar configuration live and persists user preference locally.
#[tauri::command]
pub fn set_taskbar_settings(
    app: AppHandle,
    hide_taskbar: bool,
    maximized_behavior: MaximizedDockBehavior,
    enable_custom_hooks: Option<bool>,
    suppress_native_toasts: Option<bool>,
) -> Result<TaskbarSettings, String> {
    let effective = if let Some(state) = app.try_state::<TaskbarSharedState>() {
        let current_persisted = state
            .settings
            .lock()
            .ok()
            .map(|g| g.clone())
            .unwrap_or_default();
        let was_restored = state.session_emergency_restored.load(Ordering::Acquire);
        let (next_persisted, next_restored, effective) = apply_ui_taskbar_settings_update(
            &current_persisted,
            was_restored,
            hide_taskbar,
            maximized_behavior,
            enable_custom_hooks,
            suppress_native_toasts,
        );

        state
            .session_emergency_restored
            .store(next_restored, Ordering::Release);
        if let Ok(mut guard) = state.settings.lock() {
            *guard = next_persisted.clone();
        }
        let path = state.settings_path.lock().ok().and_then(|p| p.clone());
        save_settings_to_disk(path.as_ref(), &next_persisted);
        effective
    } else {
        TaskbarSettings {
            hide_taskbar,
            maximized_behavior,
            enable_custom_hooks: enable_custom_hooks.unwrap_or(true),
            suppress_native_toasts: suppress_native_toasts.unwrap_or(true),
        }
    };

    apply_settings_to_os(&app, &effective);
    if let Some(toast_pref) = suppress_native_toasts {
        crate::commands::system::sync_customization_suppress_native_toasts(&app, toast_pref);
    }
    let _ = app.emit(TASKBAR_SETTINGS_CHANGED_EVENT, &effective);
    Ok(effective)
}

/// Returns current maximized auto-hide visibility state for `bottom-dock`.
#[tauri::command]
pub fn get_dock_visibility_state(app: AppHandle) -> DockVisibilityEvent {
    let auto_hidden = app
        .try_state::<TaskbarSharedState>()
        .map(|s| s.auto_hidden.load(Ordering::Acquire))
        .unwrap_or(false);
    DockVisibilityEvent {
        auto_hidden,
        reason: if auto_hidden {
            Some(String::from("maximized"))
        } else {
            None
        },
    }
}

/// Immediately restores the Windows taskbar and turns `hide_taskbar` off (same as `Ctrl+Alt+Shift+R`).
#[tauri::command]
pub fn emergency_restore_taskbar(app: AppHandle) -> TaskbarSettings {
    trigger_emergency_restore(&app)
}

/// Restores the native Windows taskbar synchronously and quits LimzShell cleanly.
#[tauri::command]
pub fn quit_limzshell(app: AppHandle) {
    shutdown_and_restore(Some(&app));
    app.exit(0);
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

        // Idle auto-hide releases Reserve Space -> 0 when taskbar is hidden, and restores when turned off.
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
    fn is_cursor_in_bottom_reveal_zone_checks_edge_within_five_pixels() {
        assert!(is_cursor_in_bottom_reveal_zone(
            960,
            1079,
            MON_1080,
            ORIG_WORK_1080,
            true
        ));
        assert!(is_cursor_in_bottom_reveal_zone(
            960,
            1075,
            MON_1080,
            ORIG_WORK_1080,
            true
        ));
        assert!(!is_cursor_in_bottom_reveal_zone(
            960,
            1060,
            MON_1080,
            ORIG_WORK_1080,
            true
        ));
        assert!(!is_cursor_in_bottom_reveal_zone(
            -10,
            1079,
            MON_1080,
            ORIG_WORK_1080,
            true
        ));
        assert!(is_cursor_in_bottom_reveal_zone(
            960,
            1030,
            MON_1080,
            ORIG_WORK_1080,
            false
        ));
    }

    #[test]
    fn evaluate_auto_hide_transition_handles_fullscreen_cursor_and_overlay_hold() {
        let fs = evaluate_auto_hide_transition(
            true,
            MaximizedDockBehavior::AutoHide,
            true,
            true,
            false,
            false,
            None,
        );
        assert!(!fs.should_auto_hide);
        assert!(!fs.next_revealed_by_cursor);

        let hidden = evaluate_auto_hide_transition(
            false,
            MaximizedDockBehavior::AutoHide,
            true,
            false,
            false,
            false,
            None,
        );
        assert!(hidden.should_auto_hide);
        assert!(!hidden.next_revealed_by_cursor);

        let revealed = evaluate_auto_hide_transition(
            false,
            MaximizedDockBehavior::AutoHide,
            true,
            true,
            false,
            false,
            None,
        );
        assert!(!revealed.should_auto_hide);
        assert!(revealed.next_revealed_by_cursor);

        let held = evaluate_auto_hide_transition(
            false,
            MaximizedDockBehavior::AutoHide,
            true,
            false,
            true,
            true,
            Some(500),
        );
        assert!(!held.should_auto_hide);
        assert!(held.next_revealed_by_cursor);
        assert!(held.reset_leave_timer);

        let rehidden = evaluate_auto_hide_transition(
            false,
            MaximizedDockBehavior::AutoHide,
            true,
            false,
            false,
            true,
            Some(300),
        );
        assert!(rehidden.should_auto_hide);
        assert!(!rehidden.next_revealed_by_cursor);
    }

    #[test]
    fn overlay_autohide_override_yields_to_fullscreen_and_holds_when_active() {
        assert!(should_hold_autohide_for_overlay(false, true));
        assert!(!should_hold_autohide_for_overlay(true, true));
        assert!(!should_hold_autohide_for_overlay(false, false));
    }

    #[test]
    fn emergency_restore_override_preserves_disk_preference_and_allows_rehide() {
        let persisted = TaskbarSettings {
            hide_taskbar: true,
            maximized_behavior: MaximizedDockBehavior::AutoHide,
            enable_custom_hooks: true,
            suppress_native_toasts: true,
        };

        // Emergency restore turns effective hide and toast suppression off without mutating persisted preference.
        let effective_after_restore = resolve_effective_taskbar_settings(&persisted, true);
        assert!(!effective_after_restore.hide_taskbar);
        assert!(!effective_after_restore.suppress_native_toasts);
        assert!(persisted.hide_taskbar);
        assert!(persisted.suppress_native_toasts);

        // Changing maximized mode while restored does not overwrite persisted hide_taskbar=true.
        let (persisted_after_mode, restored_still_on, effective_after_mode) =
            apply_ui_taskbar_settings_update(
                &persisted,
                true,
                false,
                MaximizedDockBehavior::WorkArea,
                Some(false),
                None,
            );
        assert!(persisted_after_mode.hide_taskbar);
        assert_eq!(
            persisted_after_mode.maximized_behavior,
            MaximizedDockBehavior::WorkArea
        );
        assert!(!persisted_after_mode.enable_custom_hooks);
        assert!(persisted_after_mode.suppress_native_toasts);
        assert!(restored_still_on);
        assert!(!effective_after_mode.hide_taskbar);

        // Re-enabling Hide Windows Taskbar in UI clears the emergency override in the same session.
        let (persisted_rehidden, restored_cleared, effective_rehidden) =
            apply_ui_taskbar_settings_update(
                &persisted_after_mode,
                restored_still_on,
                true,
                MaximizedDockBehavior::WorkArea,
                None,
                Some(false),
            );
        assert!(persisted_rehidden.hide_taskbar);
        assert!(!persisted_rehidden.enable_custom_hooks);
        assert!(!persisted_rehidden.suppress_native_toasts);
        assert!(!restored_cleared);
        assert!(effective_rehidden.hide_taskbar);
        assert!(!effective_rehidden.suppress_native_toasts);

        // Explicit toggle OFF persists false to disk.
        let (persisted_off, restored_off, effective_off) = apply_ui_taskbar_settings_update(
            &persisted_rehidden,
            restored_cleared,
            false,
            MaximizedDockBehavior::Float,
            Some(true),
            Some(true),
        );
        assert!(!persisted_off.hide_taskbar);
        assert!(persisted_off.enable_custom_hooks);
        assert!(persisted_off.suppress_native_toasts);
        assert!(!restored_off);
        assert!(!effective_off.hide_taskbar);
    }

    #[test]
    fn resolve_watchdog_path_handles_dev_and_installed_layouts() {
        let base = std::env::temp_dir().join(format!("limzshell_wd_test_{}", std::process::id()));
        let dev_dir = base.join("target").join("debug");
        let prod_dir = base.join("install");
        let res_dir = base.join("install_res").join("resources");
        let _ = fs::remove_dir_all(&base);
        fs::create_dir_all(&dev_dir).unwrap();
        fs::create_dir_all(&prod_dir).unwrap();
        fs::create_dir_all(&res_dir).unwrap();

        let dev_watchdog = dev_dir.join("limzshell-watchdog.exe");
        let prod_watchdog = prod_dir.join("limzshell-watchdog.exe");
        let res_watchdog = res_dir.join("limzshell-watchdog.exe");
        fs::write(&dev_watchdog, b"").unwrap();
        fs::write(&prod_watchdog, b"").unwrap();
        fs::write(&res_watchdog, b"").unwrap();

        assert_eq!(
            resolve_watchdog_path_from_exe(&dev_dir.join("limzshell.exe")).unwrap(),
            dev_watchdog
        );
        assert_eq!(
            resolve_watchdog_path_from_exe(&prod_dir.join("limzshell.exe")).unwrap(),
            prod_watchdog
        );
        assert_eq!(
            resolve_watchdog_path_from_exe(&base.join("install_res").join("limzshell.exe"))
                .unwrap(),
            res_watchdog
        );
        assert!(
            resolve_watchdog_path_from_exe(&base.join("missing").join("limzshell.exe")).is_err()
        );

        let _ = fs::remove_dir_all(&base);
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

        // First monitor A: no prior monitor to restore, original A captured
        let (prev, recorded_a) = reg.prepare_monitor_switch(mon_a, orig_a);
        assert_eq!(prev, None);
        assert_eq!(recorded_a, orig_a);

        // Switching A -> B returns original A to restore first, and captures original B
        let (prev, recorded_b) = reg.prepare_monitor_switch(mon_b, orig_b);
        assert_eq!(prev, Some(orig_a));
        assert_eq!(recorded_b, orig_b);

        // Re-syncing on B while B is already reserved keeps original B intact
        let (prev, kept_b) = reg.prepare_monitor_switch(mon_b, reserved_b);
        assert_eq!(prev, None);
        assert_eq!(kept_b, orig_b);

        // Full restore covers both A and B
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
        use crate::models::{BottomDockLayoutMode, ShellCustomizationConfig, ShellSizePreset};

        let compact_cfg = ShellCustomizationConfig {
            bottom_dock_size: ShellSizePreset::Compact,
            bottom_dock_scale_percent: 100,
            ..Default::default()
        };
        // Compact 100%: 34 + 8 = 42 logical px
        assert_eq!(compute_top_split_reserved_logical_px(&compact_cfg), 42.0);

        let compact_floor_cfg = ShellCustomizationConfig {
            bottom_dock_size: ShellSizePreset::Compact,
            bottom_dock_scale_percent: 75,
            ..Default::default()
        };
        // Compact 75%: max(round(34*0.75)=26, 28) + 8 = 36 logical px (safety floor 28px)
        assert_eq!(
            compute_top_split_reserved_logical_px(&compact_floor_cfg),
            36.0
        );

        let default_cfg = ShellCustomizationConfig::default();
        // Default 100%: 38 + 8 = 46 logical px
        assert_eq!(compute_top_split_reserved_logical_px(&default_cfg), 46.0);

        let large_scaled_cfg = ShellCustomizationConfig {
            top_pill_size: ShellSizePreset::Large,
            bottom_dock_size: ShellSizePreset::Large,
            top_pill_scale_percent: 115,
            bottom_dock_scale_percent: 115,
            ..Default::default()
        };
        // Large 115%: round(42*1.15)=48 + 8 = 56 logical px
        assert_eq!(
            compute_top_split_reserved_logical_px(&large_scaled_cfg),
            56.0
        );

        // TopFloatingSplit + WorkArea reserves top and frees bottom edge (1080)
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

        // Idle auto-hide in TopFloatingSplit releases top reservation back to monitor bounds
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

        // Switching back to Floating restores top = original_work.top and reserves bottom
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

use std::ffi::c_void;
use std::mem::size_of;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::Notify;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Dwm::{DwmGetWindowAttribute, DWMWA_CLOAKED};
use windows::Win32::Graphics::Gdi::{MonitorFromWindow, HMONITOR, MONITOR_DEFAULTTONEAREST};
use windows::Win32::UI::WindowsAndMessaging::{
    GetForegroundWindow, GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible, IsZoomed,
};

use crate::models::{
    BottomDockLayoutMode, DockVisibilityEvent, FullscreenMode, MaximizedDockBehavior,
};
use crate::os::{
    fullscreen::{self, is_ignored_shell_class},
    hooks, window_pos,
};

use super::restore::{
    ensure_watchdog_running, hide_visible_taskbar_windows, is_hide_taskbar_active,
    read_window_class_name,
};
use super::settings::TaskbarSharedState;
use super::workarea::{resolve_target_monitor_info, sync_work_area_for_settings};

pub const DOCK_VISIBILITY_CHANGED_EVENT: &str = "dock-visibility-changed";

const AUTOHIDE_POLL_MS: u64 = 100;
const IDLE_GUARD_POLL_MS: u64 = 400;
const TASKBAR_GUARD_INTERVAL_MS: u64 = 1000;
#[cfg(test)]
const CURSOR_LEAVE_GRACE_MS: u64 = 260;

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

#[cfg(test)]
pub fn is_cursor_in_bottom_reveal_zone(
    cursor_x: i32,
    cursor_y: i32,
    monitor: crate::os::fullscreen::RectBounds,
    work_area: crate::os::fullscreen::RectBounds,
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

pub(super) fn set_dock_auto_hidden(app: &AppHandle, hidden: bool, reason: Option<&str>) {
    let changed = app
        .try_state::<TaskbarSharedState>()
        .map(|s| s.swap_auto_hidden(hidden) != hidden)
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

/// Releases or restores work-area reservation and re-evaluates dock visibility when idle auto-hide changes.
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
        state.notify_watcher();
    }
}

/// Temporarily overrides auto-hide and fullscreen dock hide while Search or Switcher is open (except `ExclusiveGame`).
pub fn sync_overlay_autohide_override(app: &AppHandle) {
    let overlay_active = hooks::is_center_overlay_active();
    let is_exclusive_game =
        fullscreen::current_fullscreen_mode(app) == FullscreenMode::ExclusiveGame;
    let hold = should_hold_autohide_for_overlay(is_exclusive_game, overlay_active);

    if let Some(state) = app.try_state::<TaskbarSharedState>() {
        state.set_overlay_autohide_override(hold);
        if hold {
            set_dock_auto_hidden(app, false, None);
        } else {
            state.notify_watcher();
        }
    }
    let _ = window_pos::set_bottom_dock_overlay_active(app, hold);
}

fn is_window_maximized_on_primary(hwnd: HWND, primary_hmon: HMONITOR) -> bool {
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

fn detect_primary_foreground_maximized(state: &TaskbarSharedState, primary_hmon: HMONITOR) -> bool {
    let fg = unsafe { GetForegroundWindow() };
    if fg.0.is_null() {
        return false;
    }
    let mut pid = 0u32;
    unsafe {
        GetWindowThreadProcessId(fg, Some(&mut pid));
    }
    if pid == std::process::id() {
        let prev = state.last_non_self_hwnd();
        return prev
            .map(|raw| is_window_maximized_on_primary(HWND(raw as *mut c_void), primary_hmon))
            .unwrap_or(false);
    }

    state.set_last_non_self_hwnd(fg.0 as isize);
    is_window_maximized_on_primary(fg, primary_hmon)
}

pub(super) fn start_taskbar_and_autohide_watcher(app: &AppHandle) {
    let app_handle = app.clone();
    let notify = app
        .try_state::<TaskbarSharedState>()
        .map(|s| s.watcher_notify())
        .unwrap_or_else(|| Arc::new(Notify::new()));

    tauri::async_runtime::spawn(async move {
        let mut last_guard_check = Instant::now();

        loop {
            let settings = app_handle
                .try_state::<TaskbarSharedState>()
                .map(|s| s.effective_settings())
                .unwrap_or_default();

            if settings.hide_taskbar
                && is_hide_taskbar_active()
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::os::fullscreen::RectBounds;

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
}

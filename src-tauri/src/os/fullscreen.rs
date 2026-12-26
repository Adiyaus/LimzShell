use std::sync::Mutex;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter, Manager};
use windows::Win32::UI::Shell::SHQueryUserNotificationState;

pub use limzshell_core::os::fullscreen::{
    classify_fullscreen_mode, classify_fullscreen_mode_for_monitor, detect_fullscreen_detail,
    detect_fullscreen_state, has_maximized_frame_overhang, is_ignored_shell_class,
    is_normal_or_maximized_window_style, is_window_fullscreen_rect, matches_target_monitor,
    FullscreenHysteresis, RectBounds, FULLSCREEN_EXIT_HYSTERESIS_MS,
};

use crate::models::{FullscreenEvent, FullscreenMode};
use crate::os::{hooks, window_pos};

pub const FULLSCREEN_CHANGED_EVENT: &str = "fullscreen-changed";
const FULLSCREEN_POLL_INTERVAL_MS: u64 = 350;

#[derive(Default)]
pub struct FullscreenSharedState {
    last_event: Mutex<FullscreenEvent>,
}

/// Returns the latest detected fullscreen state so the frontend can sync on mount.
#[tauri::command]
pub fn get_fullscreen_state(app: AppHandle) -> FullscreenEvent {
    app.try_state::<FullscreenSharedState>()
        .and_then(|s| s.last_event.lock().ok().map(|g| g.clone()))
        .unwrap_or_else(detect_fullscreen_state)
}

/// Returns `true` when Smart Fullscreen Auto-Hide is currently hiding shell overlays.
pub fn is_fullscreen_active(app: &AppHandle) -> bool {
    app.try_state::<FullscreenSharedState>()
        .and_then(|s| s.last_event.lock().ok().map(|g| g.is_fullscreen))
        .unwrap_or(false)
}

/// Returns the active fullscreen mode (`None`, `BorderlessOrVideo`, or `ExclusiveGame`).
pub fn current_fullscreen_mode(app: &AppHandle) -> FullscreenMode {
    app.try_state::<FullscreenSharedState>()
        .and_then(|s| s.last_event.lock().ok().map(|g| g.mode))
        .unwrap_or(FullscreenMode::None)
}

/// Starts a lightweight 350ms background watcher that emits `fullscreen-changed` only on state transitions.
pub fn start_fullscreen_watcher(app: &AppHandle) {
    let app_handle = app.clone();
    tauri::async_runtime::spawn(async move {
        let mut last_state: Option<(bool, FullscreenMode)> = None;
        let mut last_emitted_event = FullscreenEvent::default();
        let mut last_fullscreen_hwnd: Option<isize> = None;
        let mut hysteresis = FullscreenHysteresis::new(FULLSCREEN_EXIT_HYSTERESIS_MS);

        loop {
            let target_monitor = window_pos::current_target_monitor_rect(&app_handle);
            let detected = detect_fullscreen_detail(last_fullscreen_hwnd, target_monitor);
            if detected.event.is_fullscreen {
                last_fullscreen_hwnd = detected.evaluated_hwnd;
            }
            let effective_mode = hysteresis.step(Instant::now(), detected.event.mode);
            let event = if effective_mode == detected.event.mode {
                if effective_mode == FullscreenMode::None {
                    last_fullscreen_hwnd = None;
                }
                detected.event
            } else {
                last_emitted_event.clone()
            };

            if let Some(state) = app_handle.try_state::<FullscreenSharedState>() {
                if let Ok(mut guard) = state.last_event.lock() {
                    *guard = event.clone();
                }
            }

            let next_state = (event.is_fullscreen, event.mode);
            let changed = match last_state {
                Some(prev) => prev != next_state,
                None => event.is_fullscreen,
            };

            if changed {
                last_state = Some(next_state);
                last_emitted_event = event.clone();
                let exe_name = crate::commands::system::resolve_process_exe_path(detected.pid)
                    .and_then(|p| {
                        std::path::Path::new(&p)
                            .file_name()
                            .and_then(|n| n.to_str())
                            .map(str::to_string)
                    })
                    .unwrap_or_else(|| String::from("unknown"));
                let quns_val = detected.quns_val.unwrap_or_else(|| {
                    unsafe { SHQueryUserNotificationState() }
                        .map(|q| q.0)
                        .unwrap_or(-1)
                });
                tracing::info!(
                    target: "limzshell::fullscreen",
                    "[FULLSCREEN] mode={:?} exe={} primary={} zoomed={} style=0x{:X} ex_style=0x{:X} rect={:?} dwm={:?} rcMonitor={:?} rcWork={:?} quns={} reason={:?}",
                    event.mode,
                    exe_name,
                    detected.is_primary,
                    detected.is_zoomed,
                    detected.style,
                    detected.ex_style,
                    detected.win_rect,
                    detected.dwm_rect,
                    detected.monitor_rect,
                    detected.work_rect,
                    quns_val,
                    event.reason
                );
                crate::os::flyout_cloak::set_fullscreen_active(event.is_fullscreen);
                hooks::set_fullscreen_bypass(
                    Some(&app_handle),
                    event.mode == FullscreenMode::ExclusiveGame,
                );
                let _ = window_pos::set_top_pill_fullscreen_mode(&app_handle, event.mode);
                let _ = window_pos::set_bottom_dock_fullscreen_mode(&app_handle, event.mode);
                let _ = app_handle.emit(FULLSCREEN_CHANGED_EVENT, &event);
            } else if last_state.is_none() {
                last_state = Some((false, FullscreenMode::None));
            }

            tokio::time::sleep(Duration::from_millis(FULLSCREEN_POLL_INTERVAL_MS)).await;
        }
    });
}

use std::sync::Arc;
use std::time::{Duration, Instant};

use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::Notify;
use windows::Win32::Foundation::HWND;
use windows::Win32::Graphics::Gdi::{MonitorFromWindow, MONITOR_DEFAULTTONEAREST};

pub use limzshell_core::services::apps::{
    order_windows_mru, read_window_title, resolve_process_exe_path, should_include_window_flags,
};
pub use limzshell_core::services::stats::{
    aggregate_running_app_usage, format_clean_app_name, should_release_process_table,
    ProcessSample, SystemMetricsInner, SystemSharedState, PROCESS_TABLE_IDLE_COOLDOWN,
};

use crate::models::{RunningApp, SystemStats, WindowInfo};

use super::AppsSharedState;

pub const RUNNING_APPS_CHANGED_EVENT: &str = "running-apps-changed";
const APPS_POLL_INTERVAL_MS: u64 = 1500;

pub(super) fn collect_running_apps(app: Option<&AppHandle>) -> Vec<RunningApp> {
    let apps_state = app.and_then(|a| a.try_state::<AppsSharedState>());
    let icon_cache = apps_state.as_ref().map(|s| &s.icon_cache);
    let apps = limzshell_core::services::apps::collect_running_apps_core(icon_cache, true);

    if let Some(state) = apps_state.as_ref() {
        if let Ok(mut guard) = state.launch_allowlist.lock() {
            guard.replace_running_apps(&apps);
        }
    }

    apps
}

/// Enumerates visible windows in Z-order with optional foreground handle promoted to slot 0.
pub(crate) fn collect_running_apps_ordered(
    app: Option<&AppHandle>,
    preferred_fg: Option<isize>,
) -> Vec<RunningApp> {
    let apps = collect_running_apps(app);
    order_windows_mru(apps, preferred_fg)
}

pub(super) fn trigger_apps_refresh(app: &AppHandle) {
    if let Some(state) = app.try_state::<AppsSharedState>() {
        state.refresh_notify.notify_one();
    }
}

/// Starts a lightweight watcher emitting `running-apps-changed` only when open app state differs.
pub fn start_running_apps_watcher(app: &AppHandle) {
    let app_handle = app.clone();
    let notify = app
        .try_state::<AppsSharedState>()
        .map(|s| Arc::clone(&s.refresh_notify))
        .unwrap_or_else(|| Arc::new(Notify::new()));

    tauri::async_runtime::spawn(async move {
        loop {
            let app_clone = app_handle.clone();
            if let Ok(apps) =
                tokio::task::spawn_blocking(move || collect_running_apps(Some(&app_clone))).await
            {
                let mut changed = false;
                if let Some(state) = app_handle.try_state::<AppsSharedState>() {
                    if let Ok(mut guard) = state.last_apps.lock() {
                        if *guard != apps {
                            *guard = apps.clone();
                            changed = true;
                        }
                    }
                }
                if changed {
                    let _ = app_handle.emit(RUNNING_APPS_CHANGED_EVENT, &apps);
                }
            }

            tokio::select! {
                _ = tokio::time::sleep(Duration::from_millis(APPS_POLL_INTERVAL_MS)) => {}
                _ = notify.notified() => {
                    tokio::time::sleep(Duration::from_millis(90)).await;
                }
            }
        }
    });
}

/// Collects CPU, memory, uptime, and optionally per-app resource usage via `limzshell-core`.
#[tauri::command]
pub async fn get_system_stats(
    app: AppHandle,
    include_processes: Option<bool>,
) -> Result<SystemStats, String> {
    let include_procs = include_processes.unwrap_or(false);

    tokio::task::spawn_blocking(move || {
        let state = app
            .try_state::<SystemSharedState>()
            .ok_or_else(|| String::from("System state is not initialized"))?;
        let sample = state.sample_metrics(include_procs, Instant::now())?;

        let running_apps = if include_procs {
            let open_apps = collect_running_apps(Some(&app));
            aggregate_running_app_usage(&open_apps, &sample.process_samples)
        } else {
            Vec::new()
        };

        Ok(SystemStats {
            cpu_usage_percent: sample.cpu_usage_percent,
            memory_used_mb: sample.memory_used_mb,
            memory_total_mb: sample.memory_total_mb,
            memory_usage_percent: sample.memory_usage_percent,
            uptime_secs: sample.uptime_secs,
            top_processes: Vec::new(),
            running_apps,
        })
    })
    .await
    .map_err(|e| format!("System stats task failed: {e}"))?
}

/// Enumerates visible top-level desktop apps with cached PNG icons for the Bottom Dock.
#[tauri::command]
pub async fn get_running_apps(app: AppHandle) -> Result<Vec<RunningApp>, String> {
    let app_clone = app.clone();
    let apps = tokio::task::spawn_blocking(move || collect_running_apps(Some(&app_clone)))
        .await
        .map_err(|e| format!("Running apps enumeration failed: {e}"))?;

    if let Some(state) = app.try_state::<AppsSharedState>() {
        if let Ok(mut guard) = state.last_apps.lock() {
            *guard = apps.clone();
        }
    }
    Ok(apps)
}

/// Always activates/restores a target window to the foreground (never toggles to minimize).
pub(crate) fn activate_window_hwnd(app: &AppHandle, hwnd: isize) -> Result<(), String> {
    let res = limzshell_core::services::apps::activate_window_hwnd_core(hwnd);
    trigger_apps_refresh(app);
    res
}

/// Focuses an existing window (restoring if minimized) or minimizes it if already foreground.
#[tauri::command]
pub async fn focus_or_toggle_window(app: AppHandle, hwnd: isize) -> Result<(), String> {
    let res = limzshell_core::services::apps::focus_or_toggle_window_core(hwnd);
    trigger_apps_refresh(&app);
    res
}

/// Requests a graceful close (`WM_CLOSE`) on the target window.
#[tauri::command]
pub async fn close_window(app: AppHandle, hwnd: isize) -> Result<(), String> {
    let res = limzshell_core::services::apps::close_window_hwnd_core(hwnd);
    trigger_apps_refresh(&app);
    res
}

/// Enumerates visible top-level desktop windows (Phase 0/4 `WindowInfo` contract).
#[tauri::command]
pub async fn list_open_windows(app: AppHandle) -> Result<Vec<WindowInfo>, String> {
    let apps = get_running_apps(app).await?;
    Ok(apps
        .into_iter()
        .map(|a| {
            let monitor = unsafe {
                let hmon = MonitorFromWindow(HWND(a.hwnd as *mut _), MONITOR_DEFAULTTONEAREST);
                if hmon.is_invalid() {
                    None
                } else {
                    Some(format!("{:?}", hmon.0))
                }
            };
            WindowInfo {
                hwnd: a.hwnd,
                title: a.title,
                process_name: a.process_name,
                executable_path: a.executable_path,
                is_minimized: a.is_minimized,
                is_focused: a.is_focused,
                monitor_id: monitor,
            }
        })
        .collect())
}

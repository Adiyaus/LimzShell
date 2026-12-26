use std::os::windows::process::CommandExt;
use std::process::Command;

use tauri::{AppHandle, Manager};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Threading::CREATE_NO_WINDOW;
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

use crate::models::WindowsPinnedApp;

use super::allowlist::save_validated_pins_to_disk;
pub use super::allowlist::{
    init_launch_allowlist, is_safe_launcher_uri, normalize_launch_args, strip_apps_folder_prefix,
    AuthorizedLaunchEntry, LaunchAllowlist,
};
pub use super::icon_cache::{BoundedIconCache, ICON_CACHE_CAPACITY};
use super::stats::{collect_running_apps, trigger_apps_refresh};
pub(crate) use super::win32_icons::get_or_extract_icon;
use super::AppsSharedState;

pub use limzshell_core::services::apps::{
    clean_shortcut_display_name, deduplicate_windows_pins_preserving_order,
    resolve_pin_target_and_key,
};
pub use limzshell_core::services::stats::normalize_app_key;

fn collect_windows_taskbar_pins(app: &AppHandle) -> Vec<WindowsPinnedApp> {
    let apps_state = app.try_state::<AppsSharedState>();
    let icon_cache = apps_state.as_ref().map(|s| &s.icon_cache);
    let deduped =
        limzshell_core::services::apps::collect_windows_taskbar_pins_core(icon_cache, true);
    if let Some(state) = apps_state {
        if let Ok(mut guard) = state.launch_allowlist.lock() {
            guard.replace_taskbar_pins(&deduped);
        }
    }
    deduped
}

/// Reads pinned `.lnk` shortcuts from the Windows 11 Taskbar `User Pinned\TaskBar` folder.
#[tauri::command]
pub async fn get_windows_taskbar_pins(app: AppHandle) -> Result<Vec<WindowsPinnedApp>, String> {
    let app_clone = app.clone();
    tokio::task::spawn_blocking(move || collect_windows_taskbar_pins(&app_clone))
        .await
        .map_err(|e| format!("Failed to read Windows taskbar pins: {e}"))
}

/// Resolves and caches an icon PNG data URI for a pinned executable path or name.
#[tauri::command]
pub async fn get_app_icon(app: AppHandle, path: String) -> Result<Option<String>, String> {
    tokio::task::spawn_blocking(move || {
        let state = app.try_state::<AppsSharedState>();
        let cache = state.as_ref().map(|s| &s.icon_cache);
        get_or_extract_icon(cache, None, Some(&path))
    })
    .await
    .map_err(|e| format!("App icon extraction failed: {e}"))
}

/// Validates and registers user-pinned dock apps into the backend launch allowlist.
#[tauri::command]
pub async fn sync_pinned_apps_allowlist(
    app: AppHandle,
    pins: Vec<WindowsPinnedApp>,
) -> Result<usize, String> {
    let needs_index_hydration = {
        let state = app
            .try_state::<AppsSharedState>()
            .ok_or_else(|| String::from("Apps state is not initialized"))?;
        let guard = state
            .launch_allowlist
            .lock()
            .map_err(|_| String::from("Apps allowlist lock poisoned"))?;
        guard.needs_index_hydration()
    };

    if needs_index_hydration {
        let _ = crate::commands::search::get_installed_apps(app.clone(), Some(false)).await;
        let app_clone = app.clone();
        let _ = tokio::task::spawn_blocking(move || collect_windows_taskbar_pins(&app_clone)).await;
    }

    let state = app
        .try_state::<AppsSharedState>()
        .ok_or_else(|| String::from("Apps state is not initialized"))?;
    let validated = {
        let mut guard = state
            .launch_allowlist
            .lock()
            .map_err(|_| String::from("Apps allowlist lock poisoned"))?;
        guard.sync_validated_pins(&pins)
    };
    let path = state
        .validated_pins_path
        .lock()
        .ok()
        .and_then(|p| p.clone());
    save_validated_pins_to_disk(path.as_ref(), &validated);
    Ok(validated.len())
}

/// Launches an allowlisted application, executable, or `shell:AppsFolder\<AUMID>` UWP/MSIX app cleanly.
#[tauri::command]
pub async fn launch_app(app: AppHandle, path: String, args: Option<String>) -> Result<(), String> {
    let trimmed = path.trim().to_string();
    if trimmed.is_empty() {
        return Err(String::from("Launch path is empty"));
    }

    let try_authorize = || -> Result<AuthorizedLaunchEntry, String> {
        let state = app
            .try_state::<AppsSharedState>()
            .ok_or_else(|| String::from("Apps state is not initialized"))?;
        let guard = state
            .launch_allowlist
            .lock()
            .map_err(|_| String::from("Apps allowlist lock poisoned"))?;
        guard.authorize(&trimmed, args.as_deref())
    };

    let authorized = match try_authorize() {
        Ok(entry) => entry,
        Err(first_err) => {
            let _ = crate::commands::search::get_installed_apps(app.clone(), Some(false)).await;
            let app_clone = app.clone();
            let _ = tokio::task::spawn_blocking(move || {
                let _ = collect_windows_taskbar_pins(&app_clone);
                let _ = collect_running_apps(Some(&app_clone));
            })
            .await;

            match try_authorize() {
                Ok(entry) => entry,
                Err(_) => {
                    tracing::warn!(target: "limzshell::apps", path = %trimmed, "launch_app rejected by allowlist: {first_err}");
                    return Err(first_err);
                }
            }
        }
    };

    let launch_target = authorized.launch_path.clone();
    tokio::task::spawn_blocking(move || {
        limzshell_core::services::apps::launch_app_target_blocking(
            &authorized.launch_path,
            authorized.args.as_deref(),
        )
    })
    .await
    .map_err(|e| format!("Launch task failed: {e}"))?
    .map_err(|err| {
        tracing::warn!(target: "limzshell::apps", path = %launch_target, "launch_app failed: {err}");
        err
    })?;

    trigger_apps_refresh(&app);
    Ok(())
}

/// Opens Windows Task Manager safely via `ShellExecuteW` with `cmd /C start` UAC-safe fallback.
#[tauri::command]
pub async fn open_task_manager() -> Result<(), String> {
    tokio::task::spawn_blocking(|| {
        let instance = unsafe {
            ShellExecuteW(
                HWND::default(),
                w!("open"),
                w!("taskmgr.exe"),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            )
        };
        if (instance.0 as isize) > 32 {
            return Ok(());
        }

        Command::new("cmd")
            .args(["/C", "start", "", "taskmgr.exe"])
            .creation_flags(CREATE_NO_WINDOW.0)
            .spawn()
            .map(|_| ())
            .map_err(|e| format!("Failed to open Task Manager: {e}"))
    })
    .await
    .map_err(|e| format!("Task Manager launch failed: {e}"))?
}

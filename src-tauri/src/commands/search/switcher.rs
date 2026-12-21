use tauri::{AppHandle, Emitter};

use crate::commands::preview::purge_window_preview_cache;
use crate::commands::system::{activate_window_hwnd, collect_running_apps_ordered};
use crate::models::RunningApp;
use crate::os::{hooks, taskbar};

#[tauri::command]
pub fn hide_window_switcher(app: AppHandle, from_blur: Option<bool>) -> Result<(), String> {
    if from_blur.unwrap_or(false) {
        hooks::dismiss_switcher_on_blur(&app);
        return Ok(());
    }
    hooks::set_switcher_overlay_state(false, false);
    purge_window_preview_cache(&app);
    let _ = app.emit_to("bottom-dock", hooks::SWITCHER_CANCEL_EVENT, ());
    taskbar::sync_overlay_autohide_override(&app);
    Ok(())
}

#[tauri::command]
pub fn set_switcher_sticky_mode(sticky: bool) -> Result<(), String> {
    hooks::set_switcher_sticky_flag(sticky);
    Ok(())
}

#[tauri::command]
pub fn sync_switcher_selection(
    hwnd: Option<isize>,
    custom_filtered: Option<bool>,
) -> Result<(), String> {
    hooks::set_switcher_selected_hwnd(hwnd, custom_filtered.unwrap_or(false));
    Ok(())
}

#[tauri::command]
pub async fn commit_switcher_window(app: AppHandle, hwnd: isize) -> Result<(), String> {
    hooks::set_switcher_overlay_state(false, false);
    purge_window_preview_cache(&app);
    let _ = app.emit_to("bottom-dock", hooks::SWITCHER_CANCEL_EVENT, ());
    let res = activate_window_hwnd(&app, hwnd);
    taskbar::sync_overlay_autohide_override(&app);
    res
}

#[tauri::command]
pub async fn get_switcher_windows(app: AppHandle) -> Result<Vec<RunningApp>, String> {
    let app_clone = app.clone();
    tokio::task::spawn_blocking(move || collect_running_apps_ordered(Some(&app_clone), None))
        .await
        .map_err(|e| format!("Failed to enumerate switcher windows: {e}"))
}

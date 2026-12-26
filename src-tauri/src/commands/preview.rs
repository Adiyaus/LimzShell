use std::collections::HashSet;

use tauri::{AppHandle, Manager};

pub use limzshell_core::services::preview::{
    capture_window_preview, compute_extended_crop_rect, sample_buffer_has_content,
    try_cached_live_preview, WindowPreviewCache,
};

use crate::models::WindowPreview;

const PREVIEW_BATCH_LIMIT: usize = 8;

pub(crate) fn purge_window_preview_cache(app: &AppHandle) {
    if let Some(cache) = app.try_state::<WindowPreviewCache>() {
        cache.clear_and_shrink();
    }
}

/// Captures a single window thumbnail preview for the dock hover card or Alt+Tab switcher.
#[tauri::command]
pub async fn get_window_preview(app: AppHandle, hwnd: isize) -> Result<WindowPreview, String> {
    if let Some(cache) = app.try_state::<WindowPreviewCache>() {
        if let Some(cached) = try_cached_live_preview(hwnd, Some(cache.inner()))? {
            return Ok(cached);
        }
    }

    tokio::task::spawn_blocking(move || {
        let cache = app.try_state::<WindowPreviewCache>();
        capture_window_preview(hwnd, cache.as_deref())
    })
    .await
    .map_err(|e| format!("Window preview task failed: {e}"))?
}

/// Captures thumbnail previews for one or more windows belonging to a running dock app.
#[tauri::command]
pub async fn get_app_window_previews(
    app: AppHandle,
    hwnds: Vec<isize>,
) -> Result<Vec<WindowPreview>, String> {
    let mut unique_hwnds = Vec::new();
    let mut seen = HashSet::new();
    for hwnd in hwnds {
        if seen.insert(hwnd) {
            unique_hwnds.push(hwnd);
            if unique_hwnds.len() >= PREVIEW_BATCH_LIMIT {
                break;
            }
        }
    }

    if unique_hwnds.is_empty() {
        return Ok(Vec::new());
    }

    if let Some(cache) = app.try_state::<WindowPreviewCache>() {
        let mut cached_all = Vec::with_capacity(unique_hwnds.len());
        let mut all_resolved = true;
        for &hwnd in &unique_hwnds {
            match try_cached_live_preview(hwnd, Some(cache.inner())) {
                Ok(Some(preview)) => cached_all.push(preview),
                Ok(None) => {
                    all_resolved = false;
                    break;
                }
                Err(_) => {}
            }
        }
        if all_resolved {
            return Ok(cached_all);
        }
    }

    tokio::task::spawn_blocking(move || {
        let cache = app.try_state::<WindowPreviewCache>();
        let mut results = Vec::with_capacity(unique_hwnds.len());
        for hwnd in unique_hwnds {
            if let Ok(preview) = capture_window_preview(hwnd, cache.as_deref()) {
                results.push(preview);
            }
        }
        Ok(results)
    })
    .await
    .map_err(|e| format!("App window previews task failed: {e}"))?
}

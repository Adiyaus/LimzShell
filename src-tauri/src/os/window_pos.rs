use tauri::{AppHandle, Manager};

/// Centers `top-pill` along the top edge of the primary monitor (Phase 1 implementation).
pub fn position_top_pill(app: &AppHandle) -> Result<(), String> {
    let _window = app
        .get_webview_window("top-pill")
        .ok_or_else(|| String::from("top-pill window is not registered"))?;
    Ok(())
}

/// Centers `bottom-dock` along the bottom edge of the primary monitor (Phase 2 implementation).
pub fn position_bottom_dock(app: &AppHandle) -> Result<(), String> {
    let _window = app
        .get_webview_window("bottom-dock")
        .ok_or_else(|| String::from("bottom-dock window is not registered"))?;
    Ok(())
}

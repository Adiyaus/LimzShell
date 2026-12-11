use std::path::Path;
use std::time::{SystemTime, UNIX_EPOCH};

use crate::models::StashItem;

/// Returns the current items held in the File Stash shelf (Phase 2).
#[tauri::command]
pub async fn get_stash_items() -> Result<Vec<StashItem>, String> {
    Ok(Vec::new())
}

/// Validates and stages a file path dropped into the File Stash shelf (Phase 2).
#[tauri::command]
pub async fn add_stash_item(path: String) -> Result<StashItem, String> {
    let file_path = Path::new(&path);
    let name = file_path
        .file_name()
        .and_then(|n| n.to_str())
        .unwrap_or("unknown")
        .to_string();

    let added_at_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);

    Ok(StashItem {
        id: format!("stash-{added_at_ms}"),
        name,
        path,
        size_bytes: 0,
        mime_hint: None,
        added_at_ms,
    })
}

/// Removes a single item from the File Stash by ID (Phase 2).
#[tauri::command]
pub async fn remove_stash_item(_id: String) -> Result<bool, String> {
    Ok(false)
}

/// Clears all references from the File Stash without deleting source files (Phase 2).
#[tauri::command]
pub async fn clear_stash() -> Result<(), String> {
    Ok(())
}

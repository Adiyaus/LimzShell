pub use limzshell_core::services::dropzone::{
    collision_safe_output_path, is_supported_dropzone_image_ext, process_images_blocking,
    resize_preset_max_edge, resize_preset_suffix, reveal_path_blocking, sanitize_zip_entry_name,
    validate_local_dropzone_path, zip_files_blocking, MAX_DROPZONE_IMAGE_BYTES,
    MAX_DROPZONE_ZIP_BYTES, MAX_DROPZONE_ZIP_FILES,
};

use crate::models::{DropzoneActionResult, DropzoneImageFormat, DropzoneResizePreset};

/// Archives one or more local files/folders into a collision-safe `.zip` next to the first item.
#[tauri::command]
pub async fn dropzone_zip_files(paths: Vec<String>) -> Result<DropzoneActionResult, String> {
    tokio::task::spawn_blocking(move || zip_files_blocking(paths))
        .await
        .map_err(|e| format!("Dropzone zip task failed: {e}"))?
}

/// Converts and/or proportionally downscales local image files via WIC without overwriting originals.
#[tauri::command]
pub async fn dropzone_process_images(
    paths: Vec<String>,
    format: DropzoneImageFormat,
    resize: DropzoneResizePreset,
) -> Result<DropzoneActionResult, String> {
    tokio::task::spawn_blocking(move || process_images_blocking(paths, format, resize))
        .await
        .map_err(|e| format!("Dropzone image task failed: {e}"))?
}

/// Reveals a validated local file or folder in Windows Explorer with the item selected.
#[tauri::command]
pub async fn dropzone_reveal_path(path: String) -> Result<(), String> {
    tokio::task::spawn_blocking(move || reveal_path_blocking(path))
        .await
        .map_err(|e| format!("Dropzone reveal task failed: {e}"))?
}

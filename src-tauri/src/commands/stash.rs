use std::path::Path;
use std::sync::{mpsc, Arc};

use tauri::{AppHandle, Emitter, Manager};
use windows::core::PCWSTR;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::IDataObject;
use windows::Win32::System::Ole::{
    IDropSource, OleInitialize, DROPEFFECT_COPY, DROPEFFECT_LINK, DROPEFFECT_NONE,
};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{
    ILCreateFromPathW, ILFree, IShellFolder, SHBindToParent, SHDoDragDrop,
};

pub use limzshell_core::services::stash::{
    build_dropfiles_buffer, classify_extension_mime, copy_stash_item_to_clipboard_blocking,
    copy_unicode_text_to_clipboard, decode_clipboard_privacy_dword, is_previewable_image_extension,
    open_stash_item_blocking, should_exclude_clipboard_for_privacy, stop_clipboard_watcher,
    upsert_stash_item, validate_stash_open_target, ClipboardSharedState, StashSharedState,
    ValidatedStashOpenTarget,
};

use crate::models::{ClipboardItem, StashItem};
use crate::os::tauri_event_sink;
use crate::os::wic::to_wide_null;

pub const STASH_UPDATED_EVENT: &str = "stash-updated";
pub const CLIPBOARD_UPDATED_EVENT: &str = "clipboard-updated";

struct PidlGuard(*mut ITEMIDLIST);

impl Drop for PidlGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                ILFree(Some(self.0));
            }
        }
    }
}

pub fn start_clipboard_watcher(app: &AppHandle) {
    let Some(state) = app.try_state::<Arc<ClipboardSharedState>>() else {
        return;
    };
    limzshell_core::services::stash::start_clipboard_watcher(
        Arc::clone(&state),
        tauri_event_sink(app),
        true,
    );
}

#[tauri::command]
pub async fn get_clipboard_history(app: AppHandle) -> Result<Vec<ClipboardItem>, String> {
    let state = app
        .try_state::<Arc<ClipboardSharedState>>()
        .ok_or_else(|| String::from("Clipboard state is not initialized"))?;
    state.list()
}

#[tauri::command]
pub async fn copy_clipboard_item(app: AppHandle, id: String) -> Result<(), String> {
    let state = app
        .try_state::<Arc<ClipboardSharedState>>()
        .ok_or_else(|| String::from("Clipboard state is not initialized"))?;
    let shared = Arc::clone(&state);
    tokio::task::spawn_blocking(move || shared.copy_item_blocking(&id))
        .await
        .map_err(|e| format!("Clipboard copy task failed: {e}"))?
}

#[tauri::command]
pub async fn toggle_pin_clipboard_item(app: AppHandle, id: String) -> Result<bool, String> {
    let state = app
        .try_state::<Arc<ClipboardSharedState>>()
        .ok_or_else(|| String::from("Clipboard state is not initialized"))?;
    let (pinned, items) = state.toggle_pin(&id)?;
    let _ = app.emit(CLIPBOARD_UPDATED_EVENT, &items);
    Ok(pinned)
}

#[tauri::command]
pub async fn delete_clipboard_item(app: AppHandle, id: String) -> Result<bool, String> {
    let state = app
        .try_state::<Arc<ClipboardSharedState>>()
        .ok_or_else(|| String::from("Clipboard state is not initialized"))?;
    let (removed, items) = state.delete_item(&id)?;
    if removed {
        let _ = app.emit(CLIPBOARD_UPDATED_EVENT, &items);
    }
    Ok(removed)
}

#[tauri::command]
pub async fn clear_clipboard_history(app: AppHandle) -> Result<(), String> {
    let state = app
        .try_state::<Arc<ClipboardSharedState>>()
        .ok_or_else(|| String::from("Clipboard state is not initialized"))?;
    let items = state.clear_unpinned()?;
    let _ = app.emit(CLIPBOARD_UPDATED_EVENT, &items);
    Ok(())
}

/// Returns the current items held in the File Stash shelf.
#[tauri::command]
pub async fn get_stash_items(app: AppHandle) -> Result<Vec<StashItem>, String> {
    let state = app
        .try_state::<Arc<StashSharedState>>()
        .ok_or_else(|| String::from("Stash state is not initialized"))?;
    state.list()
}

/// Validates and stages a file/folder reference dropped into the File Stash shelf.
#[tauri::command]
pub async fn add_stash_item(app: AppHandle, path: String) -> Result<StashItem, String> {
    let state = app
        .try_state::<Arc<StashSharedState>>()
        .ok_or_else(|| String::from("Stash state is not initialized"))?;
    let shared = Arc::clone(&state);
    let (item, snapshot) = tokio::task::spawn_blocking(move || shared.add_path(&path, true))
        .await
        .map_err(|e| format!("Stash metadata task failed: {e}"))??;
    let _ = app.emit(STASH_UPDATED_EVENT, &snapshot);
    Ok(item)
}

/// Removes a single reference from the File Stash by ID (never deletes the original file).
#[tauri::command]
pub async fn remove_stash_item(app: AppHandle, id: String) -> Result<bool, String> {
    let state = app
        .try_state::<Arc<StashSharedState>>()
        .ok_or_else(|| String::from("Stash state is not initialized"))?;
    let (removed, snapshot) = state.remove(&id)?;
    if removed {
        let _ = app.emit(STASH_UPDATED_EVENT, &snapshot);
    }
    Ok(removed)
}

/// Clears all references from the File Stash without modifying source files on disk.
#[tauri::command]
pub async fn clear_stash(app: AppHandle) -> Result<(), String> {
    let state = app
        .try_state::<Arc<StashSharedState>>()
        .ok_or_else(|| String::from("Stash state is not initialized"))?;
    let snapshot = state.clear()?;
    let _ = app.emit(STASH_UPDATED_EVENT, &snapshot);
    Ok(())
}

/// Opens a registered, validated stashed file, folder, or HTTP(S) link with its default Windows OS handler.
#[tauri::command]
pub async fn open_stash_item(app: AppHandle, path: String) -> Result<(), String> {
    let stash_items = {
        let state = app
            .try_state::<Arc<StashSharedState>>()
            .ok_or_else(|| String::from("Stash state is not initialized"))?;
        state.list()?
    };

    tokio::task::spawn_blocking(move || open_stash_item_blocking(&path, &stash_items))
        .await
        .map_err(|e| format!("Open stash task failed: {e}"))?
}

/// Copies a stashed item to the Windows clipboard either as a file drop (`CF_HDROP`) or text path.
#[tauri::command]
pub async fn copy_stash_item_to_clipboard(
    path: String,
    mode: Option<String>,
) -> Result<(), String> {
    copy_stash_item_to_clipboard_blocking(&path, mode.as_deref())
}

/// Initiates a native Windows OLE/Shell drag-out (`SHDoDragDrop`) from the File Stash shelf.
#[tauri::command]
pub async fn start_stash_drag(app: AppHandle, paths: Vec<String>) -> Result<String, String> {
    let first_existing = paths
        .into_iter()
        .find(|p| Path::new(p).exists())
        .ok_or_else(|| String::from("No existing file path provided for drag"))?;

    let target_label = crate::os::window_pos::active_pill_window_label(&app);
    let window = app
        .get_webview_window(target_label)
        .ok_or_else(|| format!("{target_label} window is not registered"))?;
    let hwnd_raw = window
        .hwnd()
        .map_err(|e| format!("Failed to resolve {target_label} HWND: {e}"))?
        .0 as isize;

    let (tx, rx) = mpsc::channel::<Result<String, String>>();
    crate::os::window_pos::set_overlay_dragging_out(&app, target_label, true);

    if let Err(err) = app.run_on_main_thread(move || {
        let outcome = (|| -> Result<String, String> {
            let wide = to_wide_null(&first_existing);
            unsafe {
                let _ = OleInitialize(None);
                let abs_pidl = ILCreateFromPathW(PCWSTR(wide.as_ptr()));
                if abs_pidl.is_null() {
                    return Err(format!(
                        "Failed to create Shell PIDL for '{first_existing}'"
                    ));
                }
                let _pidl_guard = PidlGuard(abs_pidl);

                let mut rel_pidl: *mut ITEMIDLIST = std::ptr::null_mut();
                let folder: IShellFolder = SHBindToParent(abs_pidl, Some(&mut rel_pidl))
                    .map_err(|e| format!("SHBindToParent failed: {e}"))?;
                if rel_pidl.is_null() {
                    return Err(String::from("SHBindToParent returned null child PIDL"));
                }

                let data_obj: IDataObject = folder
                    .GetUIObjectOf(HWND(hwnd_raw as *mut _), &[rel_pidl as *const _], None)
                    .map_err(|e| format!("GetUIObjectOf<IDataObject> failed: {e}"))?;

                let effect = SHDoDragDrop(
                    HWND(hwnd_raw as *mut _),
                    &data_obj,
                    None::<&IDropSource>,
                    DROPEFFECT_COPY | DROPEFFECT_LINK,
                )
                .map_err(|e| format!("SHDoDragDrop failed: {e}"))?;

                if effect == DROPEFFECT_NONE {
                    Ok(String::from("cancelled"))
                } else {
                    Ok(String::from("dropped"))
                }
            }
        })();
        let _ = tx.send(outcome);
    }) {
        crate::os::window_pos::set_overlay_dragging_out(&app, target_label, false);
        return Err(format!("Failed to schedule drag-out on main thread: {err}"));
    }

    let result = tokio::task::spawn_blocking(move || {
        rx.recv()
            .map_err(|e| format!("Drag-out completion channel failed: {e}"))?
    })
    .await
    .map_err(|e| format!("Drag-out join failed: {e}"))?;
    crate::os::window_pos::set_overlay_dragging_out(&app, target_label, false);
    result
}

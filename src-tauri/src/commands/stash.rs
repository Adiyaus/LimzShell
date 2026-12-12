use std::fs;
use std::mem::size_of;
use std::path::Path;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{mpsc, Mutex};
use std::time::{SystemTime, UNIX_EPOCH};

use tauri::{AppHandle, Emitter, Manager};
use windows::Win32::Foundation::{BOOL, HANDLE, HWND, POINT};
use windows::Win32::System::Com::IDataObject;
use windows::Win32::System::DataExchange::{
    CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData,
};
use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
use windows::Win32::System::Ole::{
    IDropSource, OleInitialize, CF_HDROP, CF_UNICODETEXT, DROPEFFECT_COPY, DROPEFFECT_LINK,
    DROPEFFECT_NONE,
};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{
    ILCreateFromPathW, ILFree, IShellFolder, SHBindToParent, SHDoDragDrop, ShellExecuteW, DROPFILES,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{w, PCWSTR};

use crate::models::StashItem;
use crate::os::wic::{image_file_thumbnail_base64, to_wide_null};

pub const STASH_UPDATED_EVENT: &str = "stash-updated";
const MAX_STASH_ITEMS: usize = 50;
const MAX_THUMBNAIL_SOURCE_BYTES: u64 = 15 * 1024 * 1024;
const THUMBNAIL_MAX_DIM: u32 = 96;

static NEXT_STASH_SEQ: AtomicU64 = AtomicU64::new(1);

#[derive(Default)]
pub struct StashSharedState {
    items: Mutex<Vec<StashItem>>,
}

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

struct ClipboardGuard;

impl Drop for ClipboardGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = CloseClipboard();
        }
    }
}

pub fn is_previewable_image_extension(ext: &str) -> bool {
    matches!(
        ext,
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "bmp" | "ico" | "tif" | "tiff"
    )
}

pub fn classify_extension_mime(path: &Path, is_dir: bool) -> (String, Option<String>) {
    if is_dir {
        return (String::from("dir"), Some(String::from("inode/directory")));
    }

    let ext = path
        .extension()
        .and_then(|e| e.to_str())
        .map(|s| s.trim().to_ascii_lowercase())
        .unwrap_or_default();

    let mime = match ext.as_str() {
        "png" => Some("image/png"),
        "jpg" | "jpeg" => Some("image/jpeg"),
        "webp" => Some("image/webp"),
        "gif" => Some("image/gif"),
        "bmp" => Some("image/bmp"),
        "ico" => Some("image/x-icon"),
        "svg" => Some("image/svg+xml"),
        "tif" | "tiff" => Some("image/tiff"),
        "pdf" => Some("application/pdf"),
        "txt" | "md" | "log" | "csv" => Some("text/plain"),
        "json" => Some("application/json"),
        "zip" | "7z" | "rar" => Some("application/zip"),
        "mp3" | "wav" | "flac" | "ogg" => Some("audio/mpeg"),
        "mp4" | "mkv" | "webm" | "mov" => Some("video/mp4"),
        _ => None,
    }
    .map(String::from);

    (ext, mime)
}

pub fn upsert_stash_item(items: &mut Vec<StashItem>, item: StashItem) {
    items.retain(|existing| !existing.path.eq_ignore_ascii_case(&item.path));
    items.insert(0, item);
    if items.len() > MAX_STASH_ITEMS {
        items.truncate(MAX_STASH_ITEMS);
    }
}

pub fn build_dropfiles_buffer(paths: &[&str]) -> Vec<u8> {
    let header = DROPFILES {
        pFiles: size_of::<DROPFILES>() as u32,
        pt: POINT { x: 0, y: 0 },
        fNC: BOOL(0),
        fWide: BOOL(1),
    };

    let mut wide_chars: Vec<u16> = Vec::new();
    for path in paths {
        wide_chars.extend(path.encode_utf16());
        wide_chars.push(0);
    }
    wide_chars.push(0);

    let mut buffer = vec![0u8; size_of::<DROPFILES>() + wide_chars.len() * 2];
    unsafe {
        std::ptr::write_unaligned(buffer.as_mut_ptr() as *mut DROPFILES, header);
    }
    let payload_offset = size_of::<DROPFILES>();
    for (idx, code_unit) in wide_chars.into_iter().enumerate() {
        let bytes = code_unit.to_le_bytes();
        buffer[payload_offset + idx * 2] = bytes[0];
        buffer[payload_offset + idx * 2 + 1] = bytes[1];
    }
    buffer
}

fn build_stash_item_from_disk(raw_path: &str) -> Result<StashItem, String> {
    let trimmed = raw_path.trim();
    if trimmed.is_empty() {
        return Err(String::from("File path is empty"));
    }

    let file_path = Path::new(trimmed);
    let metadata = fs::metadata(file_path)
        .map_err(|e| format!("Cannot inspect '{trimmed}': {e}"))?;

    let canonical_path = file_path
        .canonicalize()
        .ok()
        .and_then(|p| p.to_str().map(|s| s.strip_prefix(r"\\?\").unwrap_or(s).to_string()))
        .unwrap_or_else(|| trimmed.to_string());

    let display_path = Path::new(&canonical_path);
    let name = display_path
        .file_name()
        .and_then(|n| n.to_str())
        .map(String::from)
        .unwrap_or_else(|| canonical_path.clone());

    let is_dir = metadata.is_dir();
    let size_bytes = if is_dir { 0 } else { metadata.len() };
    let (extension, mime_hint) = classify_extension_mime(display_path, is_dir);

    let thumbnail_base64 = if !is_dir
        && size_bytes <= MAX_THUMBNAIL_SOURCE_BYTES
        && is_previewable_image_extension(&extension)
    {
        image_file_thumbnail_base64(&canonical_path, THUMBNAIL_MAX_DIM)
    } else {
        None
    };

    let added_at_ms = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let seq = NEXT_STASH_SEQ.fetch_add(1, Ordering::Relaxed);

    Ok(StashItem {
        id: format!("stash-{added_at_ms}-{seq}"),
        name,
        path: canonical_path,
        extension,
        is_dir,
        size_bytes,
        mime_hint,
        thumbnail_base64,
        added_at_ms,
    })
}

fn emit_stash_snapshot(app: &AppHandle) {
    if let Some(state) = app.try_state::<StashSharedState>() {
        if let Ok(guard) = state.items.lock() {
            let _ = app.emit(STASH_UPDATED_EVENT, &*guard);
        }
    }
}

fn write_bytes_to_clipboard(format: u32, bytes: &[u8]) -> Result<(), String> {
    unsafe {
        OpenClipboard(HWND::default())
            .map_err(|e| format!("Failed to open Windows clipboard: {e}"))?;
        let _clip_guard = ClipboardGuard;

        EmptyClipboard().map_err(|e| format!("Failed to clear clipboard: {e}"))?;

        let hmem = GlobalAlloc(GMEM_MOVEABLE, bytes.len())
            .map_err(|e| format!("Failed to allocate clipboard buffer: {e}"))?;
        let locked = GlobalLock(hmem) as *mut u8;
        if locked.is_null() {
            return Err(String::from("Failed to lock clipboard buffer"));
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), locked, bytes.len());
        let _ = GlobalUnlock(hmem);

        SetClipboardData(format, HANDLE(hmem.0))
            .map_err(|e| format!("Failed to write clipboard data: {e}"))?;
        Ok(())
    }
}

/// Returns the current items held in the File Stash shelf.
#[tauri::command]
pub async fn get_stash_items(app: AppHandle) -> Result<Vec<StashItem>, String> {
    let state = app
        .try_state::<StashSharedState>()
        .ok_or_else(|| String::from("Stash state is not initialized"))?;
    let guard = state
        .items
        .lock()
        .map_err(|_| String::from("Stash state lock poisoned"))?;
    Ok(guard.clone())
}

/// Validates and stages a file/folder reference dropped into the File Stash shelf.
#[tauri::command]
pub async fn add_stash_item(app: AppHandle, path: String) -> Result<StashItem, String> {
    let item = tokio::task::spawn_blocking(move || build_stash_item_from_disk(&path))
        .await
        .map_err(|e| format!("Stash metadata task failed: {e}"))??;

    let state = app
        .try_state::<StashSharedState>()
        .ok_or_else(|| String::from("Stash state is not initialized"))?;
    {
        let mut guard = state
            .items
            .lock()
            .map_err(|_| String::from("Stash state lock poisoned"))?;
        upsert_stash_item(&mut guard, item.clone());
    }
    emit_stash_snapshot(&app);
    Ok(item)
}

/// Removes a single reference from the File Stash by ID (never deletes the original file).
#[tauri::command]
pub async fn remove_stash_item(app: AppHandle, id: String) -> Result<bool, String> {
    let state = app
        .try_state::<StashSharedState>()
        .ok_or_else(|| String::from("Stash state is not initialized"))?;
    let removed = {
        let mut guard = state
            .items
            .lock()
            .map_err(|_| String::from("Stash state lock poisoned"))?;
        let before = guard.len();
        guard.retain(|item| item.id != id);
        guard.len() != before
    };
    if removed {
        emit_stash_snapshot(&app);
    }
    Ok(removed)
}

/// Clears all references from the File Stash without modifying source files on disk.
#[tauri::command]
pub async fn clear_stash(app: AppHandle) -> Result<(), String> {
    let state = app
        .try_state::<StashSharedState>()
        .ok_or_else(|| String::from("Stash state is not initialized"))?;
    {
        let mut guard = state
            .items
            .lock()
            .map_err(|_| String::from("Stash state lock poisoned"))?;
        guard.clear();
    }
    emit_stash_snapshot(&app);
    Ok(())
}

/// Opens a stashed file or folder with its default Windows OS handler.
#[tauri::command]
pub async fn open_stash_item(path: String) -> Result<(), String> {
    if !Path::new(&path).exists() {
        return Err(format!("File no longer exists: {path}"));
    }
    let wide = to_wide_null(&path);
    let instance = unsafe {
        ShellExecuteW(
            HWND::default(),
            w!("open"),
            PCWSTR(wide.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if (instance.0 as isize) <= 32 {
        return Err(format!("Windows ShellExecute failed for '{path}'"));
    }
    Ok(())
}

pub(crate) fn copy_unicode_text_to_clipboard(text: &str) -> Result<(), String> {
    let wide = to_wide_null(text);
    let byte_slice: &[u8] =
        unsafe { std::slice::from_raw_parts(wide.as_ptr() as *const u8, wide.len() * 2) };
    write_bytes_to_clipboard(CF_UNICODETEXT.0 as u32, byte_slice)
}

/// Copies a stashed item to the Windows clipboard either as a file drop (`CF_HDROP`) or text path.
#[tauri::command]
pub async fn copy_stash_item_to_clipboard(
    path: String,
    mode: Option<String>,
) -> Result<(), String> {
    if mode.as_deref() == Some("path") {
        return copy_unicode_text_to_clipboard(&path);
    }

    if !Path::new(&path).exists() {
        return Err(format!("File no longer exists: {path}"));
    }
    let payload = build_dropfiles_buffer(&[&path]);
    write_bytes_to_clipboard(CF_HDROP.0 as u32, &payload)
}

/// Initiates a native Windows OLE/Shell drag-out (`SHDoDragDrop`) from the File Stash shelf.
#[tauri::command]
pub async fn start_stash_drag(app: AppHandle, paths: Vec<String>) -> Result<String, String> {
    let first_existing = paths
        .into_iter()
        .find(|p| Path::new(p).exists())
        .ok_or_else(|| String::from("No existing file path provided for drag"))?;

    let window = app
        .get_webview_window("top-pill")
        .ok_or_else(|| String::from("top-pill window is not registered"))?;
    let hwnd_raw = window
        .hwnd()
        .map_err(|e| format!("Failed to resolve top-pill HWND: {e}"))?
        .0 as isize;

    let (tx, rx) = mpsc::channel::<Result<String, String>>();

    app.run_on_main_thread(move || {
        let outcome = (|| -> Result<String, String> {
            let wide = to_wide_null(&first_existing);
            unsafe {
                let _ = OleInitialize(None);
                let abs_pidl = ILCreateFromPathW(PCWSTR(wide.as_ptr()));
                if abs_pidl.is_null() {
                    return Err(format!("Failed to create Shell PIDL for '{first_existing}'"));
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
    })
    .map_err(|e| format!("Failed to schedule drag-out on main thread: {e}"))?;

    tokio::task::spawn_blocking(move || {
        rx.recv()
            .map_err(|e| format!("Drag-out completion channel failed: {e}"))?
    })
    .await
    .map_err(|e| format!("Drag-out join failed: {e}"))?
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sample_item(id: &str, path: &str, name: &str) -> StashItem {
        StashItem {
            id: id.into(),
            name: name.into(),
            path: path.into(),
            extension: "png".into(),
            is_dir: false,
            size_bytes: 128,
            mime_hint: Some("image/png".into()),
            thumbnail_base64: None,
            added_at_ms: 1,
        }
    }

    #[test]
    fn classify_extension_mime_handles_dirs_and_common_types() {
        assert_eq!(
            classify_extension_mime(Path::new("C:\\Docs"), true),
            (String::from("dir"), Some(String::from("inode/directory")))
        );
        assert_eq!(
            classify_extension_mime(Path::new("C:\\photo.JPG"), false),
            (String::from("jpg"), Some(String::from("image/jpeg")))
        );
        assert_eq!(
            classify_extension_mime(Path::new("C:\\notes.pdf"), false),
            (String::from("pdf"), Some(String::from("application/pdf")))
        );
        assert_eq!(
            classify_extension_mime(Path::new("C:\\README"), false),
            (String::new(), None)
        );
    }

    #[test]
    fn upsert_stash_item_deduplicates_case_insensitively_and_caps_size() {
        let mut items = vec![
            sample_item("1", "C:\\Alpha.txt", "Alpha.txt"),
            sample_item("2", "C:\\Beta.txt", "Beta.txt"),
        ];
        upsert_stash_item(&mut items, sample_item("3", "c:\\alpha.txt", "Alpha.txt"));
        assert_eq!(items.len(), 2);
        assert_eq!(items[0].id, "3");
        assert_eq!(items[1].id, "2");

        for i in 0..60 {
            upsert_stash_item(
                &mut items,
                sample_item(&format!("cap-{i}"), &format!("C:\\f{i}.txt"), "f.txt"),
            );
        }
        assert_eq!(items.len(), MAX_STASH_ITEMS);
    }

    #[test]
    fn build_dropfiles_buffer_creates_wide_double_null_terminated_header() {
        let buf = build_dropfiles_buffer(&["C:\\a.txt"]);
        assert_eq!(size_of::<DROPFILES>(), 20);
        assert_eq!(u32::from_le_bytes(buf[0..4].try_into().unwrap()), 20);
        // fWide is the last 4-byte BOOL at bytes 16..20
        assert_eq!(u32::from_le_bytes(buf[16..20].try_into().unwrap()), 1);
        // Must end with two UTF-16 null terminators (4 zero bytes)
        assert_eq!(&buf[buf.len() - 4..], &[0, 0, 0, 0]);
    }
}

use std::collections::hash_map::DefaultHasher;
use std::fs;
use std::hash::{Hash, Hasher};
use std::mem::size_of;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicU64, Ordering};
use std::sync::{mpsc, Mutex, OnceLock};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use tauri::{AppHandle, Emitter, Manager};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{BOOL, HANDLE, HGLOBAL, HWND, LPARAM, LRESULT, POINT, WPARAM};
use windows::Win32::System::Com::IDataObject;
use windows::Win32::System::DataExchange::{
    AddClipboardFormatListener, CloseClipboard, EmptyClipboard, GetClipboardData,
    GetClipboardSequenceNumber, IsClipboardFormatAvailable, OpenClipboard,
    RegisterClipboardFormatW, RemoveClipboardFormatListener, SetClipboardData,
};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::System::Memory::{
    GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock, GMEM_MOVEABLE,
};
use windows::Win32::System::Ole::{
    IDropSource, OleInitialize, CF_DIB, CF_HDROP, CF_UNICODETEXT, DROPEFFECT_COPY, DROPEFFECT_LINK,
    DROPEFFECT_NONE,
};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{
    DragQueryFileW, ILCreateFromPathW, ILFree, IShellFolder, SHBindToParent, SHDoDragDrop,
    ShellExecuteW, DROPFILES, HDROP,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, GetMessageW, PostMessageW,
    PostQuitMessage, RegisterClassW, TranslateMessage, HWND_MESSAGE, MSG, SW_SHOWNORMAL,
    WINDOW_EX_STYLE, WINDOW_STYLE, WM_CLIPBOARDUPDATE, WM_CLOSE, WM_DESTROY, WNDCLASSW,
};

use crate::models::{ClipboardItem, ClipboardItemKind, StashItem};
use crate::os::wic::{dib_bytes_to_thumbnail_data_uri, image_file_thumbnail_base64, to_wide_null};

pub const STASH_UPDATED_EVENT: &str = "stash-updated";
pub const CLIPBOARD_UPDATED_EVENT: &str = "clipboard-updated";
const MAX_STASH_ITEMS: usize = 50;
const MAX_CLIPBOARD_ITEMS: usize = 30;
const MAX_CLIPBOARD_TEXT_UNITS: usize = 128 * 1024;
const MAX_CLIPBOARD_DIB_BYTES: usize = 32 * 1024 * 1024;
const MAX_CLIPBOARD_FILES: u32 = 32;
const CLIPBOARD_THUMBNAIL_MAX_DIM: u32 = 128;
const MAX_THUMBNAIL_SOURCE_BYTES: u64 = 15 * 1024 * 1024;
const THUMBNAIL_MAX_DIM: u32 = 96;

static NEXT_STASH_SEQ: AtomicU64 = AtomicU64::new(1);
static NEXT_CLIP_SEQ: AtomicU64 = AtomicU64::new(1);
static CLIPBOARD_WATCHER_HWND: AtomicIsize = AtomicIsize::new(0);
static CLIPBOARD_WATCHER_STOP: AtomicBool = AtomicBool::new(false);

struct ClipboardWatcherContext {
    app: AppHandle,
    cache_dir: PathBuf,
}

static CLIPBOARD_WATCHER_CTX: OnceLock<Mutex<Option<ClipboardWatcherContext>>> = OnceLock::new();

fn clipboard_watcher_ctx() -> &'static Mutex<Option<ClipboardWatcherContext>> {
    CLIPBOARD_WATCHER_CTX.get_or_init(|| Mutex::new(None))
}

/// Decodes a little-endian Windows clipboard privacy DWORD payload.
pub fn decode_clipboard_privacy_dword(bytes: &[u8]) -> Option<u32> {
    let arr: [u8; 4] = bytes.get(0..4)?.try_into().ok()?;
    Some(u32::from_le_bytes(arr))
}

/// Returns `true` when Windows password-manager privacy formats forbid recording clipboard content.
pub fn should_exclude_clipboard_for_privacy(
    has_exclude_from_monitor_format: bool,
    can_include_history_dword: Option<u32>,
) -> bool {
    has_exclude_from_monitor_format || can_include_history_dword == Some(0)
}

unsafe fn is_clipboard_excluded_for_privacy() -> bool {
    let exclude_fmt = RegisterClipboardFormatW(w!("ExcludeClipboardContentFromMonitorProcessing"));
    let has_exclude = exclude_fmt != 0 && IsClipboardFormatAvailable(exclude_fmt).is_ok();

    let history_fmt = RegisterClipboardFormatW(w!("CanIncludeInClipboardHistory"));
    let can_include_dword = if history_fmt != 0 && IsClipboardFormatAvailable(history_fmt).is_ok() {
        GetClipboardData(history_fmt).ok().and_then(|handle| {
            let hglobal = HGLOBAL(handle.0);
            let byte_len = GlobalSize(hglobal);
            if byte_len < 4 {
                return None;
            }
            let ptr = GlobalLock(hglobal) as *const u8;
            if ptr.is_null() {
                return None;
            }
            let _lock_guard = GlobalLockGuard(hglobal);
            let slice = std::slice::from_raw_parts(ptr, 4);
            decode_clipboard_privacy_dword(slice)
        })
    } else {
        None
    };

    should_exclude_clipboard_for_privacy(has_exclude, can_include_dword)
}

#[derive(Default)]
pub struct StashSharedState {
    items: Mutex<Vec<StashItem>>,
}

#[derive(Clone)]
struct StoredClipboardEntry {
    item: ClipboardItem,
    full_text: Option<String>,
    file_paths: Vec<String>,
    dib_cache_path: Option<PathBuf>,
    content_hash: u64,
}

#[derive(Default)]
struct ClipboardStore {
    entries: Vec<StoredClipboardEntry>,
    last_seen_seq: Option<u32>,
    last_top_hash: Option<u64>,
}

#[derive(Default)]
pub struct ClipboardSharedState {
    store: Mutex<ClipboardStore>,
    clipboard_io_lock: Mutex<()>,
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

struct GlobalLockGuard(HGLOBAL);

impl Drop for GlobalLockGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = GlobalUnlock(self.0);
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
    let metadata =
        fs::metadata(file_path).map_err(|e| format!("Cannot inspect '{trimmed}': {e}"))?;

    let canonical_path = file_path
        .canonicalize()
        .ok()
        .and_then(|p| {
            p.to_str()
                .map(|s| s.strip_prefix(r"\\?\").unwrap_or(s).to_string())
        })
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
        {
            let _lock_guard = GlobalLockGuard(hmem);
            std::ptr::copy_nonoverlapping(bytes.as_ptr(), locked, bytes.len());
        }

        SetClipboardData(format, HANDLE(hmem.0))
            .map_err(|e| format!("Failed to write clipboard data: {e}"))?;
        Ok(())
    }
}

fn clipboard_cache_dir() -> PathBuf {
    std::env::temp_dir().join("limzshell-clipboard")
}

fn remove_cache_paths(paths: Vec<PathBuf>) {
    for path in paths {
        let _ = fs::remove_file(path);
    }
}

fn hash_clipboard_payload(tag: &str, bytes: &[u8]) -> u64 {
    let mut hasher = DefaultHasher::new();
    tag.hash(&mut hasher);
    bytes.hash(&mut hasher);
    hasher.finish()
}

fn build_text_preview(text: &str) -> String {
    let normalized: String = text.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut out = String::new();
    for (idx, ch) in normalized.chars().enumerate() {
        if idx >= 140 {
            out.push_str("...");
            break;
        }
        out.push(ch);
    }
    out
}

fn format_files_preview(paths: &[String]) -> String {
    let names: Vec<String> = paths
        .iter()
        .map(|p| {
            Path::new(p)
                .file_name()
                .and_then(|n| n.to_str())
                .map(String::from)
                .unwrap_or_else(|| p.clone())
        })
        .collect();
    if names.len() <= 1 {
        return names.into_iter().next().unwrap_or_default();
    }
    let shown: Vec<&str> = names.iter().take(3).map(|s| s.as_str()).collect();
    let suffix = if names.len() > 3 { ", ..." } else { "" };
    format!("{} files: {}{}", names.len(), shown.join(", "), suffix)
}

fn decode_utf16_clipboard_slice(units: &[u16]) -> Option<String> {
    let end = units.iter().position(|&c| c == 0).unwrap_or(units.len());
    let decoded = String::from_utf16_lossy(&units[..end]);
    if decoded.trim().is_empty() {
        None
    } else {
        Some(decoded)
    }
}

fn sort_clipboard_entries(entries: &mut [StoredClipboardEntry]) {
    entries.sort_by(|a, b| {
        b.item
            .pinned
            .cmp(&a.item.pinned)
            .then_with(|| b.item.timestamp.cmp(&a.item.timestamp))
    });
}

fn upsert_clipboard_entry(
    store: &mut ClipboardStore,
    entry: StoredClipboardEntry,
) -> (bool, Vec<PathBuf>) {
    let mut removed_paths = Vec::new();
    if store.last_top_hash == Some(entry.content_hash) {
        if let Some(p) = entry.dib_cache_path {
            removed_paths.push(p);
        }
        return (false, removed_paths);
    }
    store.last_top_hash = Some(entry.content_hash);
    store.entries.insert(0, entry);
    sort_clipboard_entries(&mut store.entries);

    while store.entries.len() > MAX_CLIPBOARD_ITEMS {
        if let Some(evict_idx) = store.entries.iter().rposition(|e| !e.item.pinned) {
            let evicted = store.entries.remove(evict_idx);
            if let Some(p) = evicted.dib_cache_path {
                removed_paths.push(p);
            }
        } else {
            break;
        }
    }
    (true, removed_paths)
}

fn clear_unpinned_entries(store: &mut ClipboardStore) -> Vec<PathBuf> {
    let mut removed_paths = Vec::new();
    let mut kept = Vec::with_capacity(store.entries.len());
    for entry in store.entries.drain(..) {
        if entry.item.pinned {
            kept.push(entry);
        } else if let Some(p) = entry.dib_cache_path {
            removed_paths.push(p);
        }
    }
    store.entries = kept;
    store.last_top_hash = None;
    removed_paths
}

fn emit_clipboard_snapshot(app: &AppHandle) {
    if let Some(state) = app.try_state::<ClipboardSharedState>() {
        if let Ok(guard) = state.store.lock() {
            let items: Vec<ClipboardItem> = guard.entries.iter().map(|e| e.item.clone()).collect();
            let _ = app.emit(CLIPBOARD_UPDATED_EVENT, &items);
        }
    }
}

enum RawClipboardCapture {
    Files(Vec<String>),
    Text(String),
    Dib(Vec<u8>),
}

unsafe fn read_clipboard_raw() -> Result<Option<RawClipboardCapture>, ()> {
    let mut opened = false;
    for attempt in 0..3 {
        if OpenClipboard(HWND::default()).is_ok() {
            opened = true;
            break;
        }
        if attempt < 2 {
            std::thread::sleep(Duration::from_millis(15));
        }
    }
    if !opened {
        return Err(());
    }
    let _clip_guard = ClipboardGuard;

    if is_clipboard_excluded_for_privacy() {
        return Ok(None);
    }

    if IsClipboardFormatAvailable(CF_HDROP.0 as u32).is_ok() {
        if let Ok(handle) = GetClipboardData(CF_HDROP.0 as u32) {
            let hdrop = HDROP(handle.0);
            let count = DragQueryFileW(hdrop, u32::MAX, None);
            let mut paths = Vec::new();
            for idx in 0..count.min(MAX_CLIPBOARD_FILES) {
                let len = DragQueryFileW(hdrop, idx, None);
                if len == 0 || len > 4096 {
                    continue;
                }
                let mut buf = vec![0u16; (len + 1) as usize];
                let copied = DragQueryFileW(hdrop, idx, Some(&mut buf));
                if copied > 0 {
                    let path = String::from_utf16_lossy(&buf[..copied as usize]);
                    if !path.trim().is_empty() {
                        paths.push(path);
                    }
                }
            }
            if !paths.is_empty() {
                return Ok(Some(RawClipboardCapture::Files(paths)));
            }
        }
    }

    if IsClipboardFormatAvailable(CF_UNICODETEXT.0 as u32).is_ok() {
        if let Ok(handle) = GetClipboardData(CF_UNICODETEXT.0 as u32) {
            let hglobal = HGLOBAL(handle.0);
            let byte_len = GlobalSize(hglobal);
            if byte_len >= 2 {
                let ptr = GlobalLock(hglobal) as *const u16;
                if !ptr.is_null() {
                    let _lock_guard = GlobalLockGuard(hglobal);
                    let unit_len = (byte_len / 2).min(MAX_CLIPBOARD_TEXT_UNITS);
                    let slice = std::slice::from_raw_parts(ptr, unit_len);
                    if let Some(text) = decode_utf16_clipboard_slice(slice) {
                        return Ok(Some(RawClipboardCapture::Text(text)));
                    }
                }
            }
        }
    }

    if IsClipboardFormatAvailable(CF_DIB.0 as u32).is_ok() {
        if let Ok(handle) = GetClipboardData(CF_DIB.0 as u32) {
            let hglobal = HGLOBAL(handle.0);
            let byte_len = GlobalSize(hglobal);
            if (40..=MAX_CLIPBOARD_DIB_BYTES).contains(&byte_len) {
                let ptr = GlobalLock(hglobal) as *const u8;
                if !ptr.is_null() {
                    let _lock_guard = GlobalLockGuard(hglobal);
                    let bytes = std::slice::from_raw_parts(ptr, byte_len).to_vec();
                    return Ok(Some(RawClipboardCapture::Dib(bytes)));
                }
            }
        }
    }

    Ok(None)
}

fn build_clipboard_entry(
    capture: RawClipboardCapture,
    cache_dir: &Path,
) -> Option<StoredClipboardEntry> {
    let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0);
    let seq = NEXT_CLIP_SEQ.fetch_add(1, Ordering::Relaxed);
    let id = format!("clip-{timestamp}-{seq}");

    match capture {
        RawClipboardCapture::Files(paths) => {
            let joined = paths.join("\n");
            let content_hash = hash_clipboard_payload("files", joined.as_bytes());
            let preview_text = format_files_preview(&paths);
            Some(StoredClipboardEntry {
                item: ClipboardItem {
                    id,
                    kind: ClipboardItemKind::Files,
                    preview_text,
                    thumbnail_base64: None,
                    timestamp,
                    pinned: false,
                },
                full_text: None,
                file_paths: paths,
                dib_cache_path: None,
                content_hash,
            })
        }
        RawClipboardCapture::Text(text) => {
            let content_hash = hash_clipboard_payload("text", text.as_bytes());
            let preview_text = build_text_preview(&text);
            Some(StoredClipboardEntry {
                item: ClipboardItem {
                    id,
                    kind: ClipboardItemKind::Text,
                    preview_text,
                    thumbnail_base64: None,
                    timestamp,
                    pinned: false,
                },
                full_text: Some(text),
                file_paths: Vec::new(),
                dib_cache_path: None,
                content_hash,
            })
        }
        RawClipboardCapture::Dib(dib_bytes) => {
            let content_hash = hash_clipboard_payload("image", &dib_bytes);
            let width = i32::from_le_bytes(dib_bytes.get(4..8)?.try_into().ok()?).unsigned_abs();
            let height = i32::from_le_bytes(dib_bytes.get(8..12)?.try_into().ok()?).unsigned_abs();
            let thumbnail_base64 =
                dib_bytes_to_thumbnail_data_uri(&dib_bytes, CLIPBOARD_THUMBNAIL_MAX_DIM);
            let _ = fs::create_dir_all(cache_dir);
            let cache_path = cache_dir.join(format!("{id}.dib"));
            if fs::write(&cache_path, &dib_bytes).is_err() {
                return None;
            }
            Some(StoredClipboardEntry {
                item: ClipboardItem {
                    id,
                    kind: ClipboardItemKind::Image,
                    preview_text: format!("Image {width}×{height}"),
                    thumbnail_base64,
                    timestamp,
                    pinned: false,
                },
                full_text: None,
                file_paths: Vec::new(),
                dib_cache_path: Some(cache_path),
                content_hash,
            })
        }
    }
}

fn process_clipboard_update(app_handle: &AppHandle, cache_dir: &Path) {
    let Some(state) = app_handle.try_state::<ClipboardSharedState>() else {
        return;
    };
    let Ok(_io_guard) = state.clipboard_io_lock.try_lock() else {
        return;
    };

    let current_seq = unsafe { GetClipboardSequenceNumber() };
    let known_seq = state.store.lock().ok().and_then(|s| s.last_seen_seq);
    if known_seq == Some(current_seq) {
        return;
    }

    let capture = match unsafe { read_clipboard_raw() } {
        Ok(Some(c)) => c,
        Ok(None) => {
            if let Ok(mut store) = state.store.lock() {
                store.last_seen_seq = Some(current_seq);
            }
            return;
        }
        Err(()) => return,
    };

    let entry = build_clipboard_entry(capture, cache_dir);
    let mut changed = false;
    let mut to_remove = Vec::new();
    if let Ok(mut store) = state.store.lock() {
        store.last_seen_seq = Some(current_seq);
        if let Some(new_entry) = entry {
            let (inserted, paths) = upsert_clipboard_entry(&mut store, new_entry);
            changed = inserted;
            to_remove = paths;
        }
    }
    remove_cache_paths(to_remove);
    if changed {
        emit_clipboard_snapshot(app_handle);
    }
}

unsafe extern "system" fn clipboard_watcher_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    match msg {
        WM_CLIPBOARDUPDATE => {
            let ctx = clipboard_watcher_ctx()
                .lock()
                .ok()
                .and_then(|g| g.as_ref().map(|c| (c.app.clone(), c.cache_dir.clone())));
            if let Some((app, cache_dir)) = ctx {
                process_clipboard_update(&app, &cache_dir);
            }
            LRESULT(0)
        }
        WM_CLOSE => {
            let _ = DestroyWindow(hwnd);
            LRESULT(0)
        }
        WM_DESTROY => {
            let _ = RemoveClipboardFormatListener(hwnd);
            CLIPBOARD_WATCHER_HWND.store(0, Ordering::Release);
            PostQuitMessage(0);
            LRESULT(0)
        }
        _ => DefWindowProcW(hwnd, msg, wparam, lparam),
    }
}

/// Starts an event-driven `HWND_MESSAGE` + `AddClipboardFormatListener` watcher emitting `clipboard-updated`.
pub fn start_clipboard_watcher(app: &AppHandle) {
    CLIPBOARD_WATCHER_STOP.store(false, Ordering::Release);
    let cache_dir = clipboard_cache_dir();
    let _ = fs::remove_dir_all(&cache_dir);
    let _ = fs::create_dir_all(&cache_dir);

    let app_handle = app.clone();
    let _ = std::thread::Builder::new()
        .name(String::from("limzshell-clipboard"))
        .spawn(move || {
            let initial_seq = unsafe { GetClipboardSequenceNumber() };
            if let Some(state) = app_handle.try_state::<ClipboardSharedState>() {
                if let Ok(mut store) = state.store.lock() {
                    store.last_seen_seq = Some(initial_seq);
                }
            }
            if let Ok(mut guard) = clipboard_watcher_ctx().lock() {
                *guard = Some(ClipboardWatcherContext {
                    app: app_handle.clone(),
                    cache_dir: cache_dir.clone(),
                });
            }

            unsafe {
                let hinstance = GetModuleHandleW(None).unwrap_or_default();
                let class_name = w!("LimzShellClipboardWatcher");
                let wc = WNDCLASSW {
                    lpfnWndProc: Some(clipboard_watcher_wndproc),
                    hInstance: hinstance.into(),
                    lpszClassName: class_name,
                    ..Default::default()
                };
                let _ = RegisterClassW(&wc);

                let Ok(hwnd) = CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    class_name,
                    w!("LimzShell Clipboard"),
                    WINDOW_STYLE(0),
                    0,
                    0,
                    0,
                    0,
                    HWND_MESSAGE,
                    None,
                    hinstance,
                    None,
                ) else {
                    tracing::warn!(
                        target: "limzshell::stash",
                        "Failed to create HWND_MESSAGE window for clipboard watcher"
                    );
                    return;
                };

                if CLIPBOARD_WATCHER_STOP.load(Ordering::Acquire) {
                    let _ = DestroyWindow(hwnd);
                    return;
                }

                if let Err(err) = AddClipboardFormatListener(hwnd) {
                    tracing::warn!(
                        target: "limzshell::stash",
                        "AddClipboardFormatListener failed: {err}"
                    );
                    let _ = DestroyWindow(hwnd);
                    return;
                }

                CLIPBOARD_WATCHER_HWND.store(hwnd.0 as isize, Ordering::Release);
                if CLIPBOARD_WATCHER_STOP.load(Ordering::Acquire) {
                    let _ = DestroyWindow(hwnd);
                } else {
                    let mut msg = MSG::default();
                    loop {
                        let ret = GetMessageW(&mut msg, HWND::default(), 0, 0);
                        if ret.0 <= 0 {
                            break;
                        }
                        let _ = TranslateMessage(&msg);
                        DispatchMessageW(&msg);
                    }
                }

                CLIPBOARD_WATCHER_HWND.store(0, Ordering::Release);
            }

            if let Ok(mut guard) = clipboard_watcher_ctx().lock() {
                *guard = None;
            }
        });
}

/// Detaches the Win32 clipboard format listener and exits the hidden `HWND_MESSAGE` loop cleanly.
pub fn stop_clipboard_watcher() {
    CLIPBOARD_WATCHER_STOP.store(true, Ordering::Release);
    let raw = CLIPBOARD_WATCHER_HWND.swap(0, Ordering::AcqRel);
    if raw != 0 {
        unsafe {
            let _ = PostMessageW(
                HWND(raw as *mut std::ffi::c_void),
                WM_CLOSE,
                WPARAM(0),
                LPARAM(0),
            );
        }
    }
}

#[tauri::command]
pub async fn get_clipboard_history(app: AppHandle) -> Result<Vec<ClipboardItem>, String> {
    let state = app
        .try_state::<ClipboardSharedState>()
        .ok_or_else(|| String::from("Clipboard state is not initialized"))?;
    let guard = state
        .store
        .lock()
        .map_err(|_| String::from("Clipboard state lock poisoned"))?;
    Ok(guard.entries.iter().map(|e| e.item.clone()).collect())
}

#[tauri::command]
pub async fn copy_clipboard_item(app: AppHandle, id: String) -> Result<(), String> {
    let state = app
        .try_state::<ClipboardSharedState>()
        .ok_or_else(|| String::from("Clipboard state is not initialized"))?;

    let entry = {
        let guard = state
            .store
            .lock()
            .map_err(|_| String::from("Clipboard state lock poisoned"))?;
        guard
            .entries
            .iter()
            .find(|e| e.item.id == id)
            .cloned()
            .ok_or_else(|| String::from("Clipboard history item no longer exists"))?
    };

    let app_handle = app.clone();
    tokio::task::spawn_blocking(move || -> Result<(), String> {
        let state = app_handle
            .try_state::<ClipboardSharedState>()
            .ok_or_else(|| String::from("Clipboard state is not initialized"))?;
        let dib_bytes = match entry.item.kind {
            ClipboardItemKind::Image => {
                let path = entry
                    .dib_cache_path
                    .as_ref()
                    .ok_or_else(|| String::from("Cached clipboard image unavailable"))?;
                Some(fs::read(path).map_err(|e| format!("Failed to read cached image: {e}"))?)
            }
            _ => None,
        };

        let _io_guard = state
            .clipboard_io_lock
            .lock()
            .map_err(|_| String::from("Clipboard IO lock poisoned"))?;

        match entry.item.kind {
            ClipboardItemKind::Text => {
                let text = entry
                    .full_text
                    .as_deref()
                    .unwrap_or(&entry.item.preview_text);
                copy_unicode_text_to_clipboard(text)?;
            }
            ClipboardItemKind::Files => {
                let refs: Vec<&str> = entry.file_paths.iter().map(|s| s.as_str()).collect();
                if refs.is_empty() {
                    return Err(String::from("Clipboard file list is empty"));
                }
                let payload = build_dropfiles_buffer(&refs);
                write_bytes_to_clipboard(CF_HDROP.0 as u32, &payload)?;
            }
            ClipboardItemKind::Image => {
                let bytes = dib_bytes.as_deref().unwrap_or(&[]);
                write_bytes_to_clipboard(CF_DIB.0 as u32, bytes)?;
            }
        }

        let seq = unsafe { GetClipboardSequenceNumber() };
        if let Ok(mut store) = state.store.lock() {
            store.last_seen_seq = Some(seq);
        }
        Ok(())
    })
    .await
    .map_err(|e| format!("Clipboard copy task failed: {e}"))?
}

#[tauri::command]
pub async fn toggle_pin_clipboard_item(app: AppHandle, id: String) -> Result<bool, String> {
    let state = app
        .try_state::<ClipboardSharedState>()
        .ok_or_else(|| String::from("Clipboard state is not initialized"))?;
    let next_pinned = {
        let mut guard = state
            .store
            .lock()
            .map_err(|_| String::from("Clipboard state lock poisoned"))?;
        let Some(entry) = guard.entries.iter_mut().find(|e| e.item.id == id) else {
            return Err(String::from("Clipboard history item not found"));
        };
        entry.item.pinned = !entry.item.pinned;
        let pinned = entry.item.pinned;
        sort_clipboard_entries(&mut guard.entries);
        pinned
    };
    emit_clipboard_snapshot(&app);
    Ok(next_pinned)
}

#[tauri::command]
pub async fn delete_clipboard_item(app: AppHandle, id: String) -> Result<bool, String> {
    let state = app
        .try_state::<ClipboardSharedState>()
        .ok_or_else(|| String::from("Clipboard state is not initialized"))?;
    let mut removed_paths = Vec::new();
    let removed = {
        let mut guard = state
            .store
            .lock()
            .map_err(|_| String::from("Clipboard state lock poisoned"))?;
        if let Some(idx) = guard.entries.iter().position(|e| e.item.id == id) {
            let entry = guard.entries.remove(idx);
            if let Some(p) = entry.dib_cache_path {
                removed_paths.push(p);
            }
            true
        } else {
            false
        }
    };
    remove_cache_paths(removed_paths);
    if removed {
        emit_clipboard_snapshot(&app);
    }
    Ok(removed)
}

#[tauri::command]
pub async fn clear_clipboard_history(app: AppHandle) -> Result<(), String> {
    let state = app
        .try_state::<ClipboardSharedState>()
        .ok_or_else(|| String::from("Clipboard state is not initialized"))?;
    let removed_paths = {
        let mut guard = state
            .store
            .lock()
            .map_err(|_| String::from("Clipboard state lock poisoned"))?;
        clear_unpinned_entries(&mut guard)
    };
    remove_cache_paths(removed_paths);
    emit_clipboard_snapshot(&app);
    Ok(())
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

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ValidatedStashOpenTarget {
    Path(String),
    Url(String),
}

const DISALLOWED_STASH_OPEN_EXTS: &[&str] = &[
    "exe", "bat", "cmd", "ps1", "psm1", "psd1", "vbs", "vbe", "js", "jse", "wsf", "wsh", "hta",
    "scr", "pif", "reg", "msi", "msp", "com", "cpl", "lnk",
];

fn has_non_drive_scheme_prefix(raw: &str) -> bool {
    if raw.contains("://") {
        return true;
    }
    if let Some(colon_idx) = raw.find(':') {
        let bytes = raw.as_bytes();
        let is_drive_root = colon_idx == 1
            && bytes[0].is_ascii_alphabetic()
            && matches!(bytes.get(2), Some(b'\\') | Some(b'/'));
        return !is_drive_root;
    }
    false
}

fn is_disallowed_stash_open_extension(path: &Path) -> bool {
    path.extension()
        .and_then(|e| e.to_str())
        .map(|s| s.trim().to_ascii_lowercase())
        .is_some_and(|ext| DISALLOWED_STASH_OPEN_EXTS.contains(&ext.as_str()))
}

fn canonicalize_local_stash_path(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim();
    if trimmed.starts_with(r"\\") || trimmed.starts_with("//") {
        return Err(format!("Network UNC paths are not allowed: {trimmed}"));
    }
    let candidate = Path::new(trimmed);
    if trimmed.contains("..")
        || candidate
            .components()
            .any(|c| matches!(c, std::path::Component::ParentDir))
    {
        return Err(format!("Path traversal is not allowed: {trimmed}"));
    }
    if !candidate.exists() {
        return Err(format!("File no longer exists: {trimmed}"));
    }
    let canon = fs::canonicalize(candidate)
        .map_err(|e| format!("Failed to resolve canonical path for '{trimmed}': {e}"))?;
    let canon_str = canon.to_string_lossy();
    if canon_str.starts_with(r"\\?\UNC\") {
        return Err(format!("Network UNC paths are not allowed: {trimmed}"));
    }
    let clean = canon_str
        .strip_prefix(r"\\?\")
        .unwrap_or(&canon_str)
        .to_string();
    if clean.starts_with(r"\\") {
        return Err(format!("Network UNC paths are not allowed: {trimmed}"));
    }
    Ok(clean)
}

pub fn validate_stash_open_target(
    raw_target: &str,
    stash_items: &[StashItem],
) -> Result<ValidatedStashOpenTarget, String> {
    let trimmed = raw_target.trim();
    if trimmed.is_empty() || trimmed.chars().any(char::is_control) {
        return Err(String::from(
            "Stash target path is empty or contains invalid characters",
        ));
    }

    let lower = trimmed.to_ascii_lowercase();
    if lower.starts_with("http://") || lower.starts_with("https://") {
        if trimmed.chars().any(char::is_whitespace) {
            return Err(String::from("Stash URL contains invalid whitespace"));
        }
        let authority_part = trimmed
            .split_once("://")
            .map(|(_, rest)| rest)
            .unwrap_or("");
        let host = authority_part.split(['/', '?', '#']).next().unwrap_or("");
        if host.is_empty() {
            return Err(String::from("Stash URL is missing host"));
        }
        let matched = stash_items
            .iter()
            .find(|item| item.path.trim().eq_ignore_ascii_case(trimmed))
            .ok_or_else(|| String::from("Link is not registered in File Stash"))?;
        return Ok(ValidatedStashOpenTarget::Url(
            matched.path.trim().to_string(),
        ));
    }

    if has_non_drive_scheme_prefix(trimmed) {
        return Err(format!("Disallowed URI scheme in stash target: {trimmed}"));
    }

    let canonical_target = canonicalize_local_stash_path(trimmed)?;
    let is_registered = stash_items.iter().any(|item| {
        let item_trimmed = item.path.trim();
        if item_trimmed.eq_ignore_ascii_case(&canonical_target) {
            return true;
        }
        canonicalize_local_stash_path(item_trimmed)
            .map(|c| c.eq_ignore_ascii_case(&canonical_target))
            .unwrap_or(false)
    });
    if !is_registered {
        return Err(format!("Target is not registered in File Stash: {trimmed}"));
    }

    let canon_path = Path::new(&canonical_target);
    if !canon_path.is_dir() && is_disallowed_stash_open_extension(canon_path) {
        return Err(format!(
            "Direct execution of executable or script files from File Stash is blocked: {canonical_target}"
        ));
    }

    Ok(ValidatedStashOpenTarget::Path(canonical_target))
}

/// Opens a registered, validated stashed file, folder, or HTTP(S) link with its default Windows OS handler.
#[tauri::command]
pub async fn open_stash_item(app: AppHandle, path: String) -> Result<(), String> {
    let stash_items = {
        let state = app
            .try_state::<StashSharedState>()
            .ok_or_else(|| String::from("Stash state is not initialized"))?;
        let guard = state
            .items
            .lock()
            .map_err(|_| String::from("Stash state lock poisoned"))?;
        guard.clone()
    };

    tokio::task::spawn_blocking(move || {
        let validated = validate_stash_open_target(&path, &stash_items)?;
        let open_target = match validated {
            ValidatedStashOpenTarget::Path(p) | ValidatedStashOpenTarget::Url(p) => p,
        };
        let wide = to_wide_null(&open_target);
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
            return Err(format!("Windows ShellExecute failed for '{open_target}'"));
        }
        Ok(())
    })
    .await
    .map_err(|e| format!("Open stash task failed: {e}"))?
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

    #[test]
    fn decode_utf16_clipboard_slice_stops_at_null_and_filters_blank_text() {
        let valid: Vec<u16> = "Hello\r\nWorld\0extra".encode_utf16().collect();
        assert_eq!(
            decode_utf16_clipboard_slice(&valid).as_deref(),
            Some("Hello\r\nWorld")
        );

        let blank: Vec<u16> = "   \t\r\n \0".encode_utf16().collect();
        assert_eq!(decode_utf16_clipboard_slice(&blank), None);
    }

    #[test]
    fn clipboard_history_dedup_pin_retention_and_cap_work_as_specified() {
        let mut store = ClipboardStore::default();
        let mk_text = |id: &str, text: &str, ts: u64| StoredClipboardEntry {
            item: ClipboardItem {
                id: id.into(),
                kind: ClipboardItemKind::Text,
                preview_text: build_text_preview(text),
                thumbnail_base64: None,
                timestamp: ts,
                pinned: false,
            },
            full_text: Some(text.into()),
            file_paths: Vec::new(),
            dib_cache_path: None,
            content_hash: hash_clipboard_payload("text", text.as_bytes()),
        };

        assert!(upsert_clipboard_entry(&mut store, mk_text("c1", "alpha", 10)).0);
        // Duplicate of latest entry must be ignored.
        assert!(!upsert_clipboard_entry(&mut store, mk_text("c2", "alpha", 20)).0);
        assert_eq!(store.entries.len(), 1);

        // Pin c1, then push 35 more items -> cap is 30 total and pinned item stays intact.
        store.entries[0].item.pinned = true;
        for i in 0..35 {
            let _ = upsert_clipboard_entry(
                &mut store,
                mk_text(&format!("n-{i}"), &format!("item-{i}"), 100 + i as u64),
            );
        }
        assert_eq!(store.entries.len(), MAX_CLIPBOARD_ITEMS);
        assert!(store
            .entries
            .iter()
            .any(|e| e.item.id == "c1" && e.item.pinned));

        let removed_paths = clear_unpinned_entries(&mut store);
        assert!(removed_paths.is_empty());
        assert_eq!(store.entries.len(), 1);
        assert_eq!(store.entries[0].item.id, "c1");
    }

    #[test]
    fn format_files_preview_summarizes_single_and_multiple_paths() {
        assert_eq!(
            format_files_preview(&[String::from("C:\\Docs\\report.pdf")]),
            "report.pdf"
        );
        assert_eq!(
            format_files_preview(&[
                String::from("C:\\a.png"),
                String::from("C:\\b.txt"),
                String::from("C:\\c.zip")
            ]),
            "3 files: a.png, b.txt, c.zip"
        );
    }

    #[test]
    fn validate_stash_open_target_enforces_registered_items_safe_schemes_and_non_script_files() {
        let base_dir =
            std::env::temp_dir().join(format!("limzshell_stash_test_{}", std::process::id()));
        let _ = fs::remove_dir_all(&base_dir);
        fs::create_dir_all(&base_dir).unwrap();

        let safe_note = base_dir.join("notes.txt");
        let unregistered_note = base_dir.join("outside.txt");
        let stashed_script = base_dir.join("payload.ps1");
        let sub_dir = base_dir.join("folder");
        fs::write(&safe_note, b"hello").unwrap();
        fs::write(&unregistered_note, b"secret").unwrap();
        fs::write(&stashed_script, b"Write-Host test").unwrap();
        fs::create_dir_all(&sub_dir).unwrap();

        let safe_note_canon = canonicalize_local_stash_path(safe_note.to_str().unwrap()).unwrap();
        let script_canon = canonicalize_local_stash_path(stashed_script.to_str().unwrap()).unwrap();
        let dir_canon = canonicalize_local_stash_path(sub_dir.to_str().unwrap()).unwrap();

        let stash = vec![
            sample_item("s-note", &safe_note_canon, "notes.txt"),
            sample_item("s-script", &script_canon, "payload.ps1"),
            StashItem {
                id: "s-dir".into(),
                name: "folder".into(),
                path: dir_canon.clone(),
                extension: "dir".into(),
                is_dir: true,
                size_bytes: 0,
                mime_hint: Some("inode/directory".into()),
                thumbnail_base64: None,
                added_at_ms: 2,
            },
            sample_item("s-link", "https://open-meteo.com/en/docs", "Open-Meteo"),
        ];

        // Valid registered document, directory, and https link succeed
        assert_eq!(
            validate_stash_open_target(safe_note.to_str().unwrap(), &stash),
            Ok(ValidatedStashOpenTarget::Path(safe_note_canon))
        );
        assert_eq!(
            validate_stash_open_target(sub_dir.to_str().unwrap(), &stash),
            Ok(ValidatedStashOpenTarget::Path(dir_canon))
        );
        assert_eq!(
            validate_stash_open_target("https://open-meteo.com/en/docs", &stash),
            Ok(ValidatedStashOpenTarget::Url(String::from(
                "https://open-meteo.com/en/docs"
            )))
        );

        // Unregistered paths, dangerous scripts, traversal, UNC, and disallowed schemes fail
        assert!(validate_stash_open_target(unregistered_note.to_str().unwrap(), &stash).is_err());
        assert!(validate_stash_open_target(stashed_script.to_str().unwrap(), &stash).is_err());
        assert!(validate_stash_open_target("javascript:alert(1)", &stash).is_err());
        assert!(validate_stash_open_target("file:///C:/Windows/win.ini", &stash).is_err());
        assert!(validate_stash_open_target("ms-msdt:/id", &stash).is_err());
        assert!(validate_stash_open_target("https://evil.example/phish", &stash).is_err());
        assert!(validate_stash_open_target(r"\\attacker\share\file.txt", &stash).is_err());
        assert!(validate_stash_open_target(r"C:\Temp\..\Windows\win.ini", &stash).is_err());

        let _ = fs::remove_dir_all(&base_dir);
    }

    #[test]
    fn clipboard_privacy_guard_blocks_password_manager_formats() {
        // ExcludeClipboardContentFromMonitorProcessing always blocks capture.
        assert!(should_exclude_clipboard_for_privacy(true, None));
        assert!(should_exclude_clipboard_for_privacy(true, Some(1)));

        // CanIncludeInClipboardHistory == 0 blocks capture even without exclude format.
        assert!(should_exclude_clipboard_for_privacy(false, Some(0)));

        // Absent or non-zero CanIncludeInClipboardHistory allows normal clipboard capture.
        assert!(!should_exclude_clipboard_for_privacy(false, None));
        assert!(!should_exclude_clipboard_for_privacy(false, Some(1)));

        // Little-endian DWORD decoding handles valid 4-byte buffers and rejects short ones.
        assert_eq!(decode_clipboard_privacy_dword(&[0, 0, 0, 0]), Some(0));
        assert_eq!(decode_clipboard_privacy_dword(&[1, 0, 0, 0]), Some(1));
        assert_eq!(decode_clipboard_privacy_dword(&[0, 0]), None);
    }
}

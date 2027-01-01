use std::collections::{HashMap, HashSet};
use std::env;
use std::ffi::{c_char, c_int, c_uchar, c_void, CStr, CString};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use windows::core::{w, PCSTR, PCWSTR};
use windows::Win32::Foundation::{FreeLibrary, HANDLE, HMODULE, WAIT_OBJECT_0};
use windows::Win32::Storage::FileSystem::{
    FindCloseChangeNotification, FindFirstChangeNotificationW, FindNextChangeNotification,
    FILE_NOTIFY_CHANGE_LAST_WRITE, FILE_NOTIFY_CHANGE_SIZE,
};
use windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows::Win32::System::Threading::WaitForSingleObject;
use windows::UI::Notifications::Management::{
    UserNotificationListener, UserNotificationListenerAccessStatus,
};
use windows::UI::Notifications::NotificationKinds;

use crate::events::{ShellEvent, ShellEventSink};
use crate::models::{NotificationSource, NotificationsState, ShellNotification};
use crate::os::wic::to_wide_null;

const WINDOWS_TO_UNIX_EPOCH_100NS: i64 = 116_444_736_000_000_000;
const MAX_NOTIFICATIONS_STORED: usize = 30;
const WATCHER_POLL_INTERVAL_MS: u64 = 4000;
const SQLITE_OPEN_READONLY: c_int = 1;
const SQLITE_OK: c_int = 0;
const SQLITE_ROW: c_int = 100;

static TEMP_COPY_SEQ: AtomicU64 = AtomicU64::new(1);
static INTERNAL_SEQ: AtomicU64 = AtomicU64::new(1);
static NOTIF_WATCHER_STOP: AtomicBool = AtomicBool::new(false);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NotificationAccessStatus {
    Allowed,
    DatabaseFallback,
    Denied,
    Unavailable,
}

fn current_unix_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub struct NotificationsSharedState {
    session_started_ms: u64,
    dnd_enabled: AtomicBool,
    inner: Mutex<NotificationsInner>,
}

struct NotificationsInner {
    internal: Vec<ShellNotification>,
    windows: Vec<ShellNotification>,
    seen_windows_ids: HashSet<String>,
    initial_sync_done: bool,
    read_ids: HashSet<String>,
    dismissed_ids: HashSet<String>,
    cleared_before_ms: u64,
    last_emitted: Option<NotificationsState>,
}

impl Default for NotificationsSharedState {
    fn default() -> Self {
        let now_ms = current_unix_ms();
        Self {
            session_started_ms: now_ms,
            dnd_enabled: AtomicBool::new(false),
            inner: Mutex::new(NotificationsInner {
                internal: Vec::new(),
                windows: Vec::new(),
                seen_windows_ids: HashSet::new(),
                initial_sync_done: false,
                read_ids: HashSet::new(),
                dismissed_ids: HashSet::new(),
                cleared_before_ms: 0,
                last_emitted: None,
            }),
        }
    }
}

impl NotificationsSharedState {
    pub fn is_dnd_enabled(&self) -> bool {
        self.dnd_enabled.load(Ordering::Acquire)
    }

    pub fn current_snapshot(&self) -> Result<NotificationsState, String> {
        let dnd = self.dnd_enabled.load(Ordering::Acquire);
        let inner = self
            .inner
            .lock()
            .map_err(|_| String::from("Notifications lock poisoned"))?;
        Ok(merge_notifications_snapshot(
            &inner.internal,
            &inner.windows,
            &inner.dismissed_ids,
            &inner.read_ids,
            inner.cleared_before_ms,
            dnd,
        ))
    }

    pub fn sync_windows_items(
        &self,
        mut windows_items: Vec<ShellNotification>,
    ) -> (Option<NotificationsState>, Option<ShellNotification>) {
        let dnd = self.dnd_enabled.load(Ordering::Acquire);
        let Ok(mut inner) = self.inner.lock() else {
            return (None, None);
        };

        let was_initial_sync_done = inner.initial_sync_done;
        let session_started_ms = self.session_started_ms;
        let cleared_before_ms = inner.cleared_before_ms;
        let mut arrived: Option<ShellNotification> = None;

        for item in &mut windows_items {
            let first_seen = inner.seen_windows_ids.insert(item.id.clone());
            if first_seen && item.timestamp_ms <= session_started_ms {
                inner.read_ids.insert(item.id.clone());
            }
            if inner.read_ids.contains(&item.id) {
                item.is_read = true;
            }
            if !item.is_read
                && is_arrived_notification_eligible(
                    item,
                    first_seen,
                    was_initial_sync_done,
                    session_started_ms,
                    cleared_before_ms,
                    &inner.dismissed_ids,
                    dnd,
                )
            {
                let replace = arrived
                    .as_ref()
                    .map(|prev| item.timestamp_ms >= prev.timestamp_ms)
                    .unwrap_or(true);
                if replace {
                    arrived = Some(item.clone());
                }
            }
        }

        inner.initial_sync_done = true;
        inner.windows = windows_items;
        let snapshot = merge_notifications_snapshot(
            &inner.internal,
            &inner.windows,
            &inner.dismissed_ids,
            &inner.read_ids,
            inner.cleared_before_ms,
            dnd,
        );

        if inner.last_emitted.as_ref() == Some(&snapshot) {
            return (None, arrived);
        }
        inner.last_emitted = Some(snapshot.clone());
        (Some(snapshot), arrived)
    }

    pub fn push_internal(
        &self,
        id: Option<String>,
        app_name: String,
        title: String,
        body: String,
        suppress_banner: bool,
    ) -> Result<(NotificationsState, Option<ShellNotification>), String> {
        let clean_title = title.trim().to_string();
        let clean_body = body.trim().to_string();
        if clean_title.is_empty() && clean_body.is_empty() {
            return Ok((self.current_snapshot()?, None));
        }

        let dnd = self.dnd_enabled.load(Ordering::Acquire);
        let now_ms = current_unix_ms();
        let notif_id = id
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
            .unwrap_or_else(|| {
                let seq = INTERNAL_SEQ.fetch_add(1, Ordering::Relaxed);
                format!("internal-{now_ms}-{seq}")
            });

        let entry = ShellNotification {
            id: notif_id.clone(),
            app_name: if app_name.trim().is_empty() {
                String::from("LimzShell")
            } else {
                app_name.trim().to_string()
            },
            title: clean_title,
            body: clean_body,
            timestamp_ms: now_ms,
            source: NotificationSource::Internal,
            is_read: false,
        };

        let snapshot = {
            let mut inner = self
                .inner
                .lock()
                .map_err(|_| String::from("Notifications lock poisoned"))?;
            inner.dismissed_ids.remove(&notif_id);
            inner.read_ids.remove(&notif_id);
            inner.internal.retain(|n| n.id != notif_id);
            inner.internal.insert(0, entry.clone());
            inner.internal.truncate(MAX_NOTIFICATIONS_STORED);

            let snap = merge_notifications_snapshot(
                &inner.internal,
                &inner.windows,
                &inner.dismissed_ids,
                &inner.read_ids,
                inner.cleared_before_ms,
                dnd,
            );
            inner.last_emitted = Some(snap.clone());
            snap
        };

        let banner = if !dnd && !suppress_banner {
            Some(entry)
        } else {
            None
        };
        Ok((snapshot, banner))
    }

    pub fn dismiss(&self, id: &str) -> Result<NotificationsState, String> {
        let trimmed = id.trim();
        let dnd = self.dnd_enabled.load(Ordering::Acquire);

        let mut inner = self
            .inner
            .lock()
            .map_err(|_| String::from("Notifications lock poisoned"))?;
        if !trimmed.is_empty() {
            inner.dismissed_ids.insert(trimmed.to_string());
            inner.internal.retain(|n| n.id != trimmed);
        }
        let snap = merge_notifications_snapshot(
            &inner.internal,
            &inner.windows,
            &inner.dismissed_ids,
            &inner.read_ids,
            inner.cleared_before_ms,
            dnd,
        );
        inner.last_emitted = Some(snap.clone());
        Ok(snap)
    }

    pub fn clear_all(&self) -> Result<NotificationsState, String> {
        let dnd = self.dnd_enabled.load(Ordering::Acquire);
        let now_ms = current_unix_ms();

        let mut inner = self
            .inner
            .lock()
            .map_err(|_| String::from("Notifications lock poisoned"))?;
        let max_ts = inner
            .internal
            .iter()
            .chain(inner.windows.iter())
            .map(|n| n.timestamp_ms)
            .max()
            .unwrap_or(0);
        inner.cleared_before_ms = inner.cleared_before_ms.max(now_ms).max(max_ts);
        let ids_to_dismiss: Vec<String> = inner
            .internal
            .iter()
            .chain(inner.windows.iter())
            .map(|n| n.id.clone())
            .collect();
        inner.dismissed_ids.extend(ids_to_dismiss);
        inner.internal.clear();

        let snap = merge_notifications_snapshot(
            &inner.internal,
            &inner.windows,
            &inner.dismissed_ids,
            &inner.read_ids,
            inner.cleared_before_ms,
            dnd,
        );
        inner.last_emitted = Some(snap.clone());
        Ok(snap)
    }

    pub fn mark_all_read(&self) -> Result<NotificationsState, String> {
        let dnd = self.dnd_enabled.load(Ordering::Acquire);

        let mut inner = self
            .inner
            .lock()
            .map_err(|_| String::from("Notifications lock poisoned"))?;
        let inner_ref = &mut *inner;
        for n in &mut inner_ref.internal {
            n.is_read = true;
            inner_ref.read_ids.insert(n.id.clone());
        }
        for n in &mut inner_ref.windows {
            n.is_read = true;
            inner_ref.read_ids.insert(n.id.clone());
        }
        let snap = merge_notifications_snapshot(
            &inner.internal,
            &inner.windows,
            &inner.dismissed_ids,
            &inner.read_ids,
            inner.cleared_before_ms,
            dnd,
        );
        inner.last_emitted = Some(snap.clone());
        Ok(snap)
    }

    pub fn set_dnd(&self, enabled: bool) -> Result<NotificationsState, String> {
        self.dnd_enabled.store(enabled, Ordering::Release);

        let mut inner = self
            .inner
            .lock()
            .map_err(|_| String::from("Notifications lock poisoned"))?;
        let snap = merge_notifications_snapshot(
            &inner.internal,
            &inner.windows,
            &inner.dismissed_ids,
            &inner.read_ids,
            inner.cleared_before_ms,
            enabled,
        );
        inner.last_emitted = Some(snap.clone());
        Ok(snap)
    }
}

struct ChangeNotifyGuard(HANDLE);

impl Drop for ChangeNotifyGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = FindCloseChangeNotification(self.0);
            }
        }
    }
}

struct TempDirGuard(PathBuf);

impl Drop for TempDirGuard {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

struct WinSqliteLib(HMODULE);

impl Drop for WinSqliteLib {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = FreeLibrary(self.0);
            }
        }
    }
}

type SqliteOpenV2Fn =
    unsafe extern "C" fn(*const c_char, *mut *mut c_void, c_int, *const c_char) -> c_int;
type SqlitePrepareV2Fn = unsafe extern "C" fn(
    *mut c_void,
    *const c_char,
    c_int,
    *mut *mut c_void,
    *mut *const c_char,
) -> c_int;
type SqliteStepFn = unsafe extern "C" fn(*mut c_void) -> c_int;
type SqliteColumnInt64Fn = unsafe extern "C" fn(*mut c_void, c_int) -> i64;
type SqliteColumnTextFn = unsafe extern "C" fn(*mut c_void, c_int) -> *const c_uchar;
type SqliteColumnBlobFn = unsafe extern "C" fn(*mut c_void, c_int) -> *const c_void;
type SqliteColumnBytesFn = unsafe extern "C" fn(*mut c_void, c_int) -> c_int;
type SqliteFinalizeFn = unsafe extern "C" fn(*mut c_void) -> c_int;
type SqliteCloseFn = unsafe extern "C" fn(*mut c_void) -> c_int;

struct SqliteDbGuard {
    db: *mut c_void,
    close_fn: SqliteCloseFn,
}

impl Drop for SqliteDbGuard {
    fn drop(&mut self) {
        if !self.db.is_null() {
            unsafe {
                let _ = (self.close_fn)(self.db);
            }
        }
    }
}

struct SqliteStmtGuard {
    stmt: *mut c_void,
    finalize_fn: SqliteFinalizeFn,
}

impl Drop for SqliteStmtGuard {
    fn drop(&mut self) {
        if !self.stmt.is_null() {
            unsafe {
                let _ = (self.finalize_fn)(self.stmt);
            }
        }
    }
}

unsafe fn load_proc<T>(module: HMODULE, name: &[u8]) -> Option<T> {
    if name.last().copied() != Some(0) {
        return None;
    }
    let sym = GetProcAddress(module, PCSTR(name.as_ptr()))?;
    Some(std::mem::transmute_copy::<_, T>(&sym))
}

struct WinSqliteApi {
    _lib: WinSqliteLib,
    open_v2: SqliteOpenV2Fn,
    prepare_v2: SqlitePrepareV2Fn,
    step: SqliteStepFn,
    column_int64: SqliteColumnInt64Fn,
    column_text: SqliteColumnTextFn,
    column_blob: SqliteColumnBlobFn,
    column_bytes: SqliteColumnBytesFn,
    finalize: SqliteFinalizeFn,
    close: SqliteCloseFn,
}

impl WinSqliteApi {
    fn load() -> Option<Self> {
        let module = unsafe { LoadLibraryW(w!("winsqlite3.dll")).ok()? };
        if module.is_invalid() {
            return None;
        }
        let lib = WinSqliteLib(module);
        unsafe {
            Some(Self {
                open_v2: load_proc(module, b"sqlite3_open_v2\0")?,
                prepare_v2: load_proc(module, b"sqlite3_prepare_v2\0")?,
                step: load_proc(module, b"sqlite3_step\0")?,
                column_int64: load_proc(module, b"sqlite3_column_int64\0")?,
                column_text: load_proc(module, b"sqlite3_column_text\0")?,
                column_blob: load_proc(module, b"sqlite3_column_blob\0")?,
                column_bytes: load_proc(module, b"sqlite3_column_bytes\0")?,
                finalize: load_proc(module, b"sqlite3_finalize\0")?,
                close: load_proc(module, b"sqlite3_close\0")?,
                _lib: lib,
            })
        }
    }
}

/// Converts Windows FILETIME (100ns intervals since 1601-01-01 UTC) to Unix epoch milliseconds.
pub fn filetime_to_unix_ms(filetime: i64) -> u64 {
    if filetime <= WINDOWS_TO_UNIX_EPOCH_100NS {
        return 0;
    }
    ((filetime - WINDOWS_TO_UNIX_EPOCH_100NS) / 10_000) as u64
}

pub fn unescape_xml_entities(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(amp_idx) = rest.find('&') {
        out.push_str(&rest[..amp_idx]);
        let after_amp = &rest[amp_idx + 1..];
        if let Some(semi_idx) = after_amp.find(';').filter(|&idx| idx <= 12) {
            let entity = &after_amp[..semi_idx];
            let decoded_char = match entity {
                "amp" => Some('&'),
                "lt" => Some('<'),
                "gt" => Some('>'),
                "quot" => Some('"'),
                "apos" => Some('\''),
                _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                    u32::from_str_radix(&entity[2..], 16)
                        .ok()
                        .and_then(char::from_u32)
                }
                _ if entity.starts_with('#') => {
                    entity[1..].parse::<u32>().ok().and_then(char::from_u32)
                }
                _ => None,
            };
            if let Some(ch) = decoded_char {
                out.push(ch);
                rest = &after_amp[semi_idx + 1..];
                continue;
            }
        }
        out.push('&');
        rest = after_amp;
    }
    out.push_str(rest);
    out
}

/// Extracts `(title, body)` from Windows Toast XML `<text ...>...</text>` nodes safely.
pub fn parse_toast_xml_texts(xml: &str) -> (String, String) {
    let mut texts = Vec::new();
    let mut cursor = xml;

    while let Some(start) = cursor.find("<text") {
        let after_tag = &cursor[start + 5..];
        let Some(next_ch) = after_tag.as_bytes().first().copied() else {
            break;
        };
        if !matches!(next_ch, b'>' | b' ' | b'\t' | b'\r' | b'\n' | b'/') {
            cursor = after_tag;
            continue;
        }
        let Some(gt_idx) = after_tag.find('>') else {
            break;
        };
        let tag_header = &after_tag[..gt_idx];
        let after_gt = &after_tag[gt_idx + 1..];
        if tag_header.trim_end().ends_with('/') {
            cursor = after_gt;
            continue;
        }
        let Some(end_idx) = after_gt.find("</text>") else {
            break;
        };
        let raw_inner = &after_gt[..end_idx];
        let clean = unescape_xml_entities(raw_inner)
            .split_whitespace()
            .collect::<Vec<_>>()
            .join(" ");
        if !clean.is_empty() {
            texts.push(clean);
        }
        cursor = &after_gt[end_idx + 7..];
    }

    if texts.is_empty() {
        return (String::new(), String::new());
    }
    let title = texts[0].clone();
    let body = if texts.len() > 1 {
        texts[1..].join(" · ")
    } else {
        String::new()
    };
    (title, body)
}

pub fn clean_notification_app_name(raw_id: &str) -> String {
    let trimmed = raw_id.trim();
    if trimmed.is_empty() {
        return String::from("Windows");
    }

    let lower = trimmed.to_ascii_lowercase();
    let known = [
        ("microsoft.screensketch", "Snipping Tool"),
        ("microsoft.visualstudiocode", "Visual Studio Code"),
        ("com.google.gemini", "Gemini"),
        ("com.nvidia.nvapp", "NVIDIA App"),
        ("windows.defender", "Windows Security"),
        ("microsoft.windows.explorer", "File Explorer"),
        ("windows.system.appinitiateddownload", "Windows"),
        ("microsoft.yourphone", "Phone Link"),
        ("microsoft.windowsterminal", "Windows Terminal"),
        ("spotify", "Spotify"),
        ("discord", "Discord"),
        ("chrome", "Google Chrome"),
        ("msedge", "Microsoft Edge"),
    ];
    for (needle, label) in known {
        if lower.contains(needle) {
            return label.to_string();
        }
    }

    if !trimmed.contains('!')
        && !trimmed.contains('_')
        && !lower.starts_with("com.")
        && !lower.starts_with("org.")
        && !lower.starts_with("microsoft.")
        && !lower.starts_with("windows.")
    {
        return trimmed.to_string();
    }

    let before_bang = trimmed.split('!').next().unwrap_or(trimmed);
    let before_pkg_hash = before_bang.split('_').next().unwrap_or(before_bang);
    let tail = before_pkg_hash
        .split('.')
        .rfind(|part| !part.is_empty() && !part.eq_ignore_ascii_case("windows"))
        .unwrap_or(before_pkg_hash)
        .trim();

    if tail.is_empty() {
        String::from("Windows")
    } else {
        let mut chars = tail.chars();
        match chars.next() {
            Some(first) => format!("{}{}", first.to_uppercase(), chars.as_str()),
            None => String::from("Windows"),
        }
    }
}

pub fn merge_notifications_snapshot(
    internal: &[ShellNotification],
    windows: &[ShellNotification],
    dismissed_ids: &HashSet<String>,
    read_ids: &HashSet<String>,
    cleared_before_ms: u64,
    dnd_enabled: bool,
) -> NotificationsState {
    let mut by_id: HashMap<String, ShellNotification> = HashMap::new();

    for item in windows.iter().chain(internal.iter()) {
        if dismissed_ids.contains(&item.id) {
            continue;
        }
        if cleared_before_ms > 0 && item.timestamp_ms <= cleared_before_ms {
            continue;
        }
        if item.title.trim().is_empty() && item.body.trim().is_empty() {
            continue;
        }
        let mut normalized = item.clone();
        if read_ids.contains(&normalized.id) {
            normalized.is_read = true;
        }
        by_id.insert(normalized.id.clone(), normalized);
    }

    let mut items: Vec<ShellNotification> = by_id.into_values().collect();
    items.sort_by(|a, b| {
        b.timestamp_ms
            .cmp(&a.timestamp_ms)
            .then_with(|| a.id.cmp(&b.id))
    });
    items.truncate(MAX_NOTIFICATIONS_STORED);

    let unread_count = items.iter().filter(|n| !n.is_read).count() as u32;
    NotificationsState {
        items,
        unread_count,
        dnd_enabled,
    }
}

pub fn resolve_notification_access_status(
    winrt_status: Option<UserNotificationListenerAccessStatus>,
    wpn_db_exists: bool,
) -> NotificationAccessStatus {
    match winrt_status {
        Some(UserNotificationListenerAccessStatus::Allowed) => NotificationAccessStatus::Allowed,
        Some(UserNotificationListenerAccessStatus::Denied) => NotificationAccessStatus::Denied,
        _ if wpn_db_exists => NotificationAccessStatus::DatabaseFallback,
        _ => NotificationAccessStatus::Unavailable,
    }
}

pub fn effective_toast_suppression_enabled(
    suppress_native_toasts: bool,
    access: NotificationAccessStatus,
) -> bool {
    suppress_native_toasts && access != NotificationAccessStatus::Denied
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct NotificationAccessTransition {
    pub access_changed: bool,
    pub clear_windows_items: bool,
    pub reload_windows_items: bool,
    pub suppress_arrived_banner: bool,
    pub effective_toast_suppression: bool,
}

pub fn evaluate_notification_access_transition(
    previous: Option<NotificationAccessStatus>,
    current: NotificationAccessStatus,
    suppress_native_toasts_pref: bool,
) -> NotificationAccessTransition {
    let access_changed = previous != Some(current);
    let effective_toast_suppression =
        effective_toast_suppression_enabled(suppress_native_toasts_pref, current);
    let clear_windows_items = access_changed && current == NotificationAccessStatus::Denied;
    let reload_windows_items = previous == Some(NotificationAccessStatus::Denied)
        && current != NotificationAccessStatus::Denied;
    NotificationAccessTransition {
        access_changed,
        clear_windows_items,
        reload_windows_items,
        suppress_arrived_banner: reload_windows_items,
        effective_toast_suppression,
    }
}

fn query_winrt_access_status() -> Option<UserNotificationListenerAccessStatus> {
    let _com = crate::services::hud::enter_com_mta();
    UserNotificationListener::Current()
        .ok()?
        .GetAccessStatus()
        .ok()
}

pub fn query_notification_access_status() -> NotificationAccessStatus {
    let winrt_status = query_winrt_access_status();
    let wpn_db_exists = default_wpn_dir()
        .map(|d| d.join("wpndatabase.db").is_file())
        .unwrap_or(false);
    resolve_notification_access_status(winrt_status, wpn_db_exists)
}

fn read_winrt_user_notifications() -> Option<Vec<ShellNotification>> {
    let _com = crate::services::hud::enter_com_mta();
    let listener = UserNotificationListener::Current().ok()?;
    let status = listener.GetAccessStatus().ok()?;
    if status != UserNotificationListenerAccessStatus::Allowed {
        return None;
    }
    let list = listener
        .GetNotificationsAsync(NotificationKinds::Toast)
        .ok()?
        .get()
        .ok()?;
    let count = list.Size().ok()?;
    let mut out = Vec::with_capacity(count as usize);

    for i in 0..count {
        let Ok(un) = list.GetAt(i) else {
            continue;
        };
        let id_num = un.Id().unwrap_or(i);
        let app_name = un
            .AppInfo()
            .ok()
            .and_then(|info| info.DisplayInfo().ok())
            .and_then(|disp| disp.DisplayName().ok())
            .map(|h| h.to_string())
            .filter(|s| !s.trim().is_empty())
            .unwrap_or_else(|| String::from("Windows"));

        let timestamp_ms = un
            .CreationTime()
            .ok()
            .map(|dt| filetime_to_unix_ms(dt.UniversalTime))
            .unwrap_or_else(current_unix_ms);

        let mut lines = Vec::new();
        if let Ok(notif) = un.Notification() {
            if let Ok(visual) = notif.Visual() {
                if let Ok(bindings) = visual.Bindings() {
                    let b_count = bindings.Size().unwrap_or(0);
                    for bi in 0..b_count {
                        if let Ok(binding) = bindings.GetAt(bi) {
                            if let Ok(els) = binding.GetTextElements() {
                                let t_count = els.Size().unwrap_or(0);
                                for ti in 0..t_count {
                                    if let Ok(el) = els.GetAt(ti) {
                                        if let Ok(txt) = el.Text() {
                                            let trimmed = txt.to_string().trim().to_string();
                                            if !trimmed.is_empty() {
                                                lines.push(trimmed);
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        if lines.is_empty() {
            continue;
        }
        let title = lines[0].clone();
        let body = if lines.len() > 1 {
            lines[1..].join(" · ")
        } else {
            String::new()
        };

        out.push(ShellNotification {
            id: format!("winrt-{id_num}"),
            app_name: clean_notification_app_name(&app_name),
            title,
            body,
            timestamp_ms,
            source: NotificationSource::Windows,
            is_read: false,
        });
    }

    Some(out)
}

pub fn read_wpndatabase_from_dir(src_dir: &Path) -> Vec<ShellNotification> {
    let db_src = src_dir.join("wpndatabase.db");
    if !db_src.is_file() {
        return Vec::new();
    }

    let Some(api) = WinSqliteApi::load() else {
        return Vec::new();
    };

    let seq = TEMP_COPY_SEQ.fetch_add(1, Ordering::Relaxed);
    let temp_dir = env::temp_dir().join(format!("limzshell-wpn-{}-{seq}", std::process::id()));
    if fs::create_dir_all(&temp_dir).is_err() {
        return Vec::new();
    }
    let _temp_guard = TempDirGuard(temp_dir.clone());

    let db_copy = temp_dir.join("wpndatabase.db");
    if fs::copy(&db_src, &db_copy).is_err() {
        return Vec::new();
    }
    for suffix in ["-wal", "-shm"] {
        let sidecar = src_dir.join(format!("wpndatabase.db{suffix}"));
        if sidecar.is_file() {
            let _ = fs::copy(&sidecar, temp_dir.join(format!("wpndatabase.db{suffix}")));
        }
    }

    let Ok(db_cstr) = CString::new(db_copy.to_string_lossy().as_bytes()) else {
        return Vec::new();
    };
    let mut db_ptr: *mut c_void = std::ptr::null_mut();
    let open_rc = unsafe {
        (api.open_v2)(
            db_cstr.as_ptr(),
            &mut db_ptr,
            SQLITE_OPEN_READONLY,
            std::ptr::null(),
        )
    };
    if open_rc != SQLITE_OK || db_ptr.is_null() {
        if !db_ptr.is_null() {
            unsafe {
                let _ = (api.close)(db_ptr);
            }
        }
        return Vec::new();
    }
    let _db_guard = SqliteDbGuard {
        db: db_ptr,
        close_fn: api.close,
    };

    const QUERY: &[u8] = b"SELECT n.Id, COALESCE(NULLIF(a.AssetValue, ''), h.PrimaryId, 'Windows'), n.ArrivalTime, n.Payload FROM Notification n LEFT JOIN NotificationHandler h ON n.HandlerId = h.RecordId LEFT JOIN HandlerAssets a ON a.HandlerId = h.RecordId AND a.AssetKey = 'DisplayName' WHERE n.Type = 'toast' ORDER BY n.ArrivalTime DESC LIMIT 25\0";
    let mut stmt_ptr: *mut c_void = std::ptr::null_mut();
    let prep_rc = unsafe {
        (api.prepare_v2)(
            db_ptr,
            QUERY.as_ptr().cast::<c_char>(),
            -1,
            &mut stmt_ptr,
            std::ptr::null_mut(),
        )
    };
    if prep_rc != SQLITE_OK || stmt_ptr.is_null() {
        return Vec::new();
    }
    let _stmt_guard = SqliteStmtGuard {
        stmt: stmt_ptr,
        finalize_fn: api.finalize,
    };

    let mut out = Vec::new();
    loop {
        let step_rc = unsafe { (api.step)(stmt_ptr) };
        if step_rc != SQLITE_ROW {
            break;
        }

        let id_num = unsafe { (api.column_int64)(stmt_ptr, 0) };
        let app_raw = unsafe {
            let ptr = (api.column_text)(stmt_ptr, 1);
            if ptr.is_null() {
                String::from("Windows")
            } else {
                CStr::from_ptr(ptr.cast::<c_char>())
                    .to_string_lossy()
                    .into_owned()
            }
        };
        let arrival_filetime = unsafe { (api.column_int64)(stmt_ptr, 2) };
        let payload_xml = unsafe {
            let blob_ptr = (api.column_blob)(stmt_ptr, 3);
            if blob_ptr.is_null() {
                String::new()
            } else {
                let len = (api.column_bytes)(stmt_ptr, 3);
                if len <= 0 {
                    String::new()
                } else {
                    let bytes = std::slice::from_raw_parts(blob_ptr.cast::<u8>(), len as usize);
                    String::from_utf8_lossy(bytes).into_owned()
                }
            }
        };

        let (title, body) = parse_toast_xml_texts(&payload_xml);
        if title.is_empty() && body.is_empty() {
            continue;
        }

        out.push(ShellNotification {
            id: format!("wpn-{id_num}"),
            app_name: clean_notification_app_name(&app_raw),
            title,
            body,
            timestamp_ms: filetime_to_unix_ms(arrival_filetime),
            source: NotificationSource::Windows,
            is_read: false,
        });
    }

    out
}

fn default_wpn_dir() -> Option<PathBuf> {
    let local_app = env::var_os("LOCALAPPDATA")?;
    Some(
        PathBuf::from(local_app)
            .join("Microsoft")
            .join("Windows")
            .join("Notifications"),
    )
}

fn fetch_windows_notifications_for_status(
    access: NotificationAccessStatus,
    wpn_dir: Option<&Path>,
) -> Vec<ShellNotification> {
    match access {
        NotificationAccessStatus::Denied | NotificationAccessStatus::Unavailable => Vec::new(),
        NotificationAccessStatus::Allowed => {
            if let Some(winrt_items) = read_winrt_user_notifications() {
                if !winrt_items.is_empty() {
                    return winrt_items;
                }
            }
            wpn_dir.map(read_wpndatabase_from_dir).unwrap_or_default()
        }
        NotificationAccessStatus::DatabaseFallback => {
            wpn_dir.map(read_wpndatabase_from_dir).unwrap_or_default()
        }
    }
}

pub fn fetch_windows_notifications() -> Vec<ShellNotification> {
    let wpn_dir = default_wpn_dir();
    let wpn_db_exists = wpn_dir
        .as_ref()
        .map(|d| d.join("wpndatabase.db").is_file())
        .unwrap_or(false);
    let access = resolve_notification_access_status(query_winrt_access_status(), wpn_db_exists);
    fetch_windows_notifications_for_status(access, wpn_dir.as_deref())
}

pub fn is_arrived_notification_eligible(
    item: &ShellNotification,
    first_seen: bool,
    initial_sync_done: bool,
    session_started_ms: u64,
    cleared_before_ms: u64,
    dismissed_ids: &HashSet<String>,
    dnd_enabled: bool,
) -> bool {
    !dnd_enabled
        && initial_sync_done
        && first_seen
        && item.timestamp_ms > session_started_ms
        && item.timestamp_ms > cleared_before_ms
        && !dismissed_ids.contains(&item.id)
        && !(item.title.trim().is_empty() && item.body.trim().is_empty())
}

fn read_wpn_mtime_stamp(dir: &Path) -> Option<(SystemTime, Option<SystemTime>)> {
    let db = dir.join("wpndatabase.db");
    let db_mod = fs::metadata(&db).and_then(|m| m.modified()).ok()?;
    let wal_mod = fs::metadata(dir.join("wpndatabase.db-wal"))
        .and_then(|m| m.modified())
        .ok();
    Some((db_mod, wal_mod))
}

/// Watches `%LOCALAPPDATA%\Microsoft\Windows\Notifications` via `FindFirstChangeNotificationW`
/// for near-instant (<100ms) incoming toast ingestion, with 4s WinRT fallback.
pub fn start_notification_watcher(
    state: Arc<NotificationsSharedState>,
    sink: Arc<dyn ShellEventSink>,
    on_access_changed: Arc<dyn Fn(NotificationAccessStatus) + Send + Sync>,
) {
    NOTIF_WATCHER_STOP.store(false, Ordering::Release);

    let _ = std::thread::Builder::new()
        .name(String::from("limzshell-notifications"))
        .spawn(move || {
            let wpn_dir = default_wpn_dir();
            let change_guard = wpn_dir.as_ref().and_then(|dir| {
                let wide = to_wide_null(&dir.to_string_lossy());
                unsafe {
                    FindFirstChangeNotificationW(
                        PCWSTR(wide.as_ptr()),
                        false,
                        FILE_NOTIFY_CHANGE_LAST_WRITE | FILE_NOTIFY_CHANGE_SIZE,
                    )
                }
                .ok()
                .filter(|h| !h.is_invalid())
                .map(ChangeNotifyGuard)
            });

            let mut last_access: Option<NotificationAccessStatus> = None;
            let mut last_stamp: Option<(SystemTime, Option<SystemTime>)> = None;
            let mut initial_done = false;
            let mut force_refresh = true;

            while !NOTIF_WATCHER_STOP.load(Ordering::Acquire) {
                let current_access = query_notification_access_status();
                let transition =
                    evaluate_notification_access_transition(last_access, current_access, false);
                if transition.access_changed {
                    last_access = Some(current_access);
                    on_access_changed(current_access);
                }

                if transition.clear_windows_items {
                    initial_done = true;
                    force_refresh = false;
                    let (snapshot, _) = state.sync_windows_items(Vec::new());
                    if let Some(snap) = snapshot {
                        sink.emit(ShellEvent::NotificationsUpdated(snap));
                    }
                } else if current_access != NotificationAccessStatus::Denied {
                    let current_stamp = wpn_dir.as_ref().and_then(|dir| read_wpn_mtime_stamp(dir));
                    if !initial_done
                        || force_refresh
                        || transition.reload_windows_items
                        || current_stamp != last_stamp
                    {
                        initial_done = true;
                        force_refresh = false;
                        last_stamp = current_stamp;
                        let items = fetch_windows_notifications_for_status(
                            current_access,
                            wpn_dir.as_deref(),
                        );
                        let (snapshot, arrived) = state.sync_windows_items(items);
                        if let Some(snap) = snapshot {
                            sink.emit(ShellEvent::NotificationsUpdated(snap));
                        }
                        if !transition.suppress_arrived_banner {
                            if let Some(notif) = arrived {
                                crate::os::flyout_cloak::record_toast_arrived_trigger();
                                sink.emit(ShellEvent::IncomingNotification(notif));
                            }
                        }
                    }
                } else {
                    initial_done = true;
                    force_refresh = false;
                }

                if let Some(ref guard) = change_guard {
                    let wait =
                        unsafe { WaitForSingleObject(guard.0, WATCHER_POLL_INTERVAL_MS as u32) };
                    if wait == WAIT_OBJECT_0 {
                        force_refresh = true;
                        if initial_done && current_access != NotificationAccessStatus::Denied {
                            crate::os::flyout_cloak::record_toast_arrived_trigger();
                        }
                        std::thread::sleep(Duration::from_millis(80));
                        unsafe {
                            let _ = FindNextChangeNotification(guard.0);
                        }
                    }
                } else {
                    std::thread::sleep(Duration::from_millis(WATCHER_POLL_INTERVAL_MS));
                }
            }
        });
}

pub fn stop_notification_watcher() {
    NOTIF_WATCHER_STOP.store(true, Ordering::Release);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn filetime_to_unix_ms_converts_ticks_and_clamps_pre_epoch() {
        assert_eq!(filetime_to_unix_ms(0), 0);
        assert_eq!(filetime_to_unix_ms(WINDOWS_TO_UNIX_EPOCH_100NS), 0);
        assert_eq!(
            filetime_to_unix_ms(134_415_474_733_317_283),
            1_797_073_873_331
        );
    }

    #[test]
    fn parse_toast_xml_texts_extracts_title_body_and_unescapes_entities() {
        let xml = r#"<toast><visual><binding template="ToastGeneric"><image id="1" src="foo.png"/><text id="1">Build &amp; Check</text><text>All 3 checks passed &lt;ok&gt;</text><text/></binding></visual></toast>"#;
        let (title, body) = parse_toast_xml_texts(xml);
        assert_eq!(title, "Build & Check");
        assert_eq!(body, "All 3 checks passed <ok>");

        let empty_xml = r#"<toast><visual><binding template="ToastGeneric"><image placement="hero" src="x.png"/></binding></visual></toast>"#;
        assert_eq!(
            parse_toast_xml_texts(empty_xml),
            (String::new(), String::new())
        );
    }

    #[test]
    fn clean_notification_app_name_humanizes_aumids_and_preserves_display_names() {
        assert_eq!(clean_notification_app_name("Messages"), "Messages");
        assert_eq!(
            clean_notification_app_name("Microsoft.ScreenSketch_8wekyb3d8bbwe!App"),
            "Snipping Tool"
        );
        assert_eq!(
            clean_notification_app_name("com.google.gemini.windows"),
            "Gemini"
        );
        assert_eq!(
            clean_notification_app_name("com.example.MyApp!Main"),
            "MyApp"
        );
    }

    #[test]
    fn merge_notifications_snapshot_respects_dismiss_clear_read_and_dnd() {
        let internal = vec![
            ShellNotification {
                id: "int-1".into(),
                app_name: "LimzShell".into(),
                title: "Pomodoro Done".into(),
                body: "Take a 5m break".into(),
                timestamp_ms: 5000,
                source: NotificationSource::Internal,
                is_read: false,
            },
            ShellNotification {
                id: "int-old".into(),
                app_name: "LimzShell".into(),
                title: "Old Item".into(),
                body: "".into(),
                timestamp_ms: 1500,
                source: NotificationSource::Internal,
                is_read: false,
            },
        ];
        let windows = vec![
            ShellNotification {
                id: "wpn-10".into(),
                app_name: "Gemini".into(),
                title: "Reply".into(),
                body: "Ready".into(),
                timestamp_ms: 4000,
                source: NotificationSource::Windows,
                is_read: false,
            },
            ShellNotification {
                id: "wpn-dismissed".into(),
                app_name: "System".into(),
                title: "Dismissed".into(),
                body: "Hidden".into(),
                timestamp_ms: 6000,
                source: NotificationSource::Windows,
                is_read: false,
            },
        ];
        let dismissed = HashSet::from([String::from("wpn-dismissed")]);
        let read = HashSet::from([String::from("wpn-10")]);

        let snap = merge_notifications_snapshot(&internal, &windows, &dismissed, &read, 2000, true);
        assert!(snap.dnd_enabled);
        assert_eq!(snap.items.len(), 2);
        assert_eq!(snap.items[0].id, "int-1");
        assert_eq!(snap.items[1].id, "wpn-10");
        assert!(snap.items[1].is_read);
        assert_eq!(snap.unread_count, 1);
    }

    #[test]
    fn read_wpndatabase_from_dir_handles_missing_directory_gracefully() {
        let missing = env::temp_dir().join("limzshell-nonexistent-wpn-dir-test");
        assert!(read_wpndatabase_from_dir(&missing).is_empty());
    }

    #[test]
    fn is_arrived_notification_eligible_filters_startup_history_dnd_and_dismissed() {
        let notif = ShellNotification {
            id: "wpn-42".into(),
            app_name: "Discord".into(),
            title: "Ping".into(),
            body: "Hello".into(),
            timestamp_ms: 5000,
            source: NotificationSource::Windows,
            is_read: false,
        };
        let empty = HashSet::new();
        let dismissed = HashSet::from([String::from("wpn-42")]);

        assert!(is_arrived_notification_eligible(
            &notif, true, true, 4000, 0, &empty, false
        ));
        assert!(!is_arrived_notification_eligible(
            &notif, true, false, 4000, 0, &empty, false
        ));
        assert!(!is_arrived_notification_eligible(
            &notif, true, true, 5000, 0, &empty, false
        ));
        assert!(!is_arrived_notification_eligible(
            &notif, false, true, 4000, 0, &empty, false
        ));
        assert!(!is_arrived_notification_eligible(
            &notif, true, true, 4000, 0, &empty, true
        ));
        assert!(!is_arrived_notification_eligible(
            &notif, true, true, 4000, 0, &dismissed, false
        ));
    }

    #[test]
    fn resolve_notification_access_status_honors_denied_and_keeps_non_denied_fallback() {
        assert_eq!(
            resolve_notification_access_status(
                Some(UserNotificationListenerAccessStatus::Allowed),
                false
            ),
            NotificationAccessStatus::Allowed
        );
        assert_eq!(
            resolve_notification_access_status(
                Some(UserNotificationListenerAccessStatus::Allowed),
                true
            ),
            NotificationAccessStatus::Allowed
        );

        // Denied must never fall back to wpndatabase.db even when the file exists.
        assert_eq!(
            resolve_notification_access_status(
                Some(UserNotificationListenerAccessStatus::Denied),
                true
            ),
            NotificationAccessStatus::Denied
        );
        assert_eq!(
            resolve_notification_access_status(
                Some(UserNotificationListenerAccessStatus::Denied),
                false
            ),
            NotificationAccessStatus::Denied
        );

        // Unspecified or listener creation failure keeps database fallback when available.
        assert_eq!(
            resolve_notification_access_status(
                Some(UserNotificationListenerAccessStatus::Unspecified),
                true
            ),
            NotificationAccessStatus::DatabaseFallback
        );
        assert_eq!(
            resolve_notification_access_status(
                Some(UserNotificationListenerAccessStatus::Unspecified),
                false
            ),
            NotificationAccessStatus::Unavailable
        );
        assert_eq!(
            resolve_notification_access_status(None, true),
            NotificationAccessStatus::DatabaseFallback
        );
        assert_eq!(
            resolve_notification_access_status(None, false),
            NotificationAccessStatus::Unavailable
        );
    }

    #[test]
    fn effective_toast_suppression_enabled_disables_suppression_when_access_denied() {
        let cases = [
            (true, NotificationAccessStatus::Allowed, true),
            (true, NotificationAccessStatus::DatabaseFallback, true),
            (true, NotificationAccessStatus::Unavailable, true),
            (true, NotificationAccessStatus::Denied, false),
            (false, NotificationAccessStatus::Allowed, false),
            (false, NotificationAccessStatus::DatabaseFallback, false),
            (false, NotificationAccessStatus::Unavailable, false),
            (false, NotificationAccessStatus::Denied, false),
        ];
        for (pref, access, expected) in cases {
            assert_eq!(
                effective_toast_suppression_enabled(pref, access),
                expected,
                "pref={pref}, access={access:?}"
            );
        }
    }

    #[test]
    fn evaluate_notification_access_transition_covers_denied_recovery_steady_and_pref_off() {
        // Allowed -> Denied: clear Windows items, disable toast suppression.
        let to_denied = evaluate_notification_access_transition(
            Some(NotificationAccessStatus::Allowed),
            NotificationAccessStatus::Denied,
            true,
        );
        assert!(to_denied.access_changed);
        assert!(to_denied.clear_windows_items);
        assert!(!to_denied.reload_windows_items);
        assert!(!to_denied.suppress_arrived_banner);
        assert!(!to_denied.effective_toast_suppression);

        // Denied -> Allowed: reload Windows items without old banners, restore suppression.
        let to_allowed = evaluate_notification_access_transition(
            Some(NotificationAccessStatus::Denied),
            NotificationAccessStatus::Allowed,
            true,
        );
        assert!(to_allowed.access_changed);
        assert!(!to_allowed.clear_windows_items);
        assert!(to_allowed.reload_windows_items);
        assert!(to_allowed.suppress_arrived_banner);
        assert!(to_allowed.effective_toast_suppression);

        // Unchanged status: no repeated access-change event, no forced clear/reload.
        let steady_allowed = evaluate_notification_access_transition(
            Some(NotificationAccessStatus::Allowed),
            NotificationAccessStatus::Allowed,
            true,
        );
        assert!(!steady_allowed.access_changed);
        assert!(!steady_allowed.clear_windows_items);
        assert!(!steady_allowed.reload_windows_items);
        assert!(steady_allowed.effective_toast_suppression);

        let steady_denied = evaluate_notification_access_transition(
            Some(NotificationAccessStatus::Denied),
            NotificationAccessStatus::Denied,
            true,
        );
        assert!(!steady_denied.access_changed);
        assert!(!steady_denied.clear_windows_items);
        assert!(!steady_denied.reload_windows_items);
        assert!(!steady_denied.effective_toast_suppression);

        // User suppression preference disabled: stays false even after Denied -> Allowed.
        let pref_off_recovery = evaluate_notification_access_transition(
            Some(NotificationAccessStatus::Denied),
            NotificationAccessStatus::Allowed,
            false,
        );
        assert!(pref_off_recovery.access_changed);
        assert!(pref_off_recovery.reload_windows_items);
        assert!(pref_off_recovery.suppress_arrived_banner);
        assert!(!pref_off_recovery.effective_toast_suppression);
    }

    #[test]
    fn clearing_windows_notifications_on_denied_preserves_internal_notifications() {
        let shared = NotificationsSharedState::default();
        let _ = shared
            .push_internal(
                Some(String::from("int-keep")),
                String::from("LimzShell"),
                String::from("Pomodoro"),
                String::from("Break time"),
                true,
            )
            .expect("push internal");
        let _ = shared.sync_windows_items(vec![ShellNotification {
            id: String::from("win-drop"),
            app_name: String::from("Mail"),
            title: String::from("New message"),
            body: String::from("Hello"),
            timestamp_ms: current_unix_ms() + 1000,
            source: NotificationSource::Windows,
            is_read: false,
        }]);

        let (snap_opt, arrived) = shared.sync_windows_items(Vec::new());
        assert!(arrived.is_none());
        let snap = snap_opt.expect("clearing windows items should emit updated snapshot");
        assert_eq!(snap.items.len(), 1);
        assert_eq!(snap.items[0].id, "int-keep");
        assert_eq!(snap.items[0].source, NotificationSource::Internal);
    }
}

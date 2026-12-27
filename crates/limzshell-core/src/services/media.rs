use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use base64::Engine as _;
use windows::core::{GUID, PCWSTR, PWSTR};
use windows::Foundation::{EventRegistrationToken, TypedEventHandler};
use windows::Media::Control::{
    CurrentSessionChangedEventArgs, GlobalSystemMediaTransportControlsSession,
    GlobalSystemMediaTransportControlsSessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus, MediaPropertiesChangedEventArgs,
    PlaybackInfoChangedEventArgs, SessionsChangedEventArgs, TimelinePropertiesChangedEventArgs,
};
use windows::Storage::Streams::DataReader;
use windows::Win32::System::Com::{
    CoInitializeEx, CoTaskMemFree, CoUninitialize, COINIT_MULTITHREADED,
};
use windows::Win32::UI::Shell::PropertiesSystem::PROPERTYKEY;
use windows::Win32::UI::Shell::{IShellItem2, SHCreateItemFromParsingName, SIGDN_NORMALDISPLAY};

use crate::events::{ShellEvent, ShellEventSink};
use crate::models::MediaState;
use crate::os::wic;

pub const MEDIA_CHANGED_EVENT: &str = "media-changed";
pub const MEDIA_THUMBNAIL_MAX_DIM: u32 = 160;
pub const MAX_THUMBNAIL_FALLBACK_BYTES: usize = 256 * 1024;
const MAX_THUMBNAIL_BYTES: u64 = 4 * 1024 * 1024;
const TICKS_PER_SECOND: f64 = 10_000_000.0;
const TICKS_PER_MILLISECOND: u64 = 10_000;
const UNIX_EPOCH_FILETIME_100NS: i64 = 116_444_736_000_000_000;
const SMTC_DEBOUNCE_MS: u64 = 45;
const SMTC_RESYNC_FIRST_DELAY_MS: u64 = 300;
const SMTC_RESYNC_SECOND_DELAY_MS: u64 = 900;
const SMTC_RECONCILE_INTERVAL: Duration = Duration::from_secs(3);
const SMTC_INIT_BACKOFF_INITIAL_MS: u64 = 400;
const SMTC_INIT_BACKOFF_MAX_MS: u64 = 5000;
const AUMID_LOOKUP_CACHE_LIMIT: usize = 64;

/// `PKEY_ItemNameDisplay`: `{B725F130-47EF-101A-A5F1-02608C9EEBAC}`, pid 10.
const PKEY_ITEM_NAME_DISPLAY: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0xb725f130_47ef_101a_a5f1_02608c9eebac),
    pid: 10,
};

static AUMID_DISPLAY_CACHE: OnceLock<Mutex<HashMap<String, Option<String>>>> = OnceLock::new();

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SmtcPlaybackKind {
    Closed,
    Opened,
    Changing,
    Stopped,
    Playing,
    Paused,
}

fn playback_status_to_kind(
    status: GlobalSystemMediaTransportControlsSessionPlaybackStatus,
) -> SmtcPlaybackKind {
    if status == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing {
        SmtcPlaybackKind::Playing
    } else if status == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Paused {
        SmtcPlaybackKind::Paused
    } else if status == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Stopped {
        SmtcPlaybackKind::Stopped
    } else if status == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Changing {
        SmtcPlaybackKind::Changing
    } else if status == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Opened {
        SmtcPlaybackKind::Opened
    } else {
        SmtcPlaybackKind::Closed
    }
}

/// Returns true only when an SMTC session is genuinely active (Playing, Changing, or Paused/Opened with metadata).
pub fn is_live_smtc_session(
    status: SmtcPlaybackKind,
    title: &str,
    artist: &str,
    album: Option<&str>,
) -> bool {
    match status {
        SmtcPlaybackKind::Closed | SmtcPlaybackKind::Stopped => false,
        SmtcPlaybackKind::Playing | SmtcPlaybackKind::Changing => true,
        SmtcPlaybackKind::Paused | SmtcPlaybackKind::Opened => {
            !title.trim().is_empty()
                || !artist.trim().is_empty()
                || album.is_some_and(|a| !a.trim().is_empty())
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaAction {
    PlayPause,
    Next,
    Previous,
}

impl MediaAction {
    pub fn from_command_str(action: &str) -> Result<Self, String> {
        match action {
            "play_pause" => Ok(Self::PlayPause),
            "next" => Ok(Self::Next),
            "previous" => Ok(Self::Previous),
            other => Err(format!("Unsupported media control action: {other}")),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MediaThumbnailRgba {
    pub track_key: String,
    pub width: u32,
    pub height: u32,
    pub bytes: Vec<u8>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum ThumbnailMode {
    Disabled,
    Base64DataUri,
    RawRgba(u32),
}

#[derive(Debug, Clone, Copy)]
enum SmtcSignal {
    SessionChanged,
    MediaPropertiesChanged,
    PlaybackOrTimelineChanged,
    ScheduleDelayedResync { generation: u64 },
    Action(MediaAction),
    Seek(u64),
    Shutdown,
}

#[derive(Debug, Clone, Copy)]
struct TimelineAnchor {
    start_100ns: i64,
    end_100ns: i64,
    pos_100ns: i64,
    last_updated_100ns: i64,
    is_playing: bool,
}

#[derive(Default, Clone)]
struct CachedMediaSnapshot {
    state: MediaState,
    timeline: Option<TimelineAnchor>,
    thumbnail_rgba: Option<Arc<MediaThumbnailRgba>>,
}

pub struct MediaSharedState {
    thumbnail_mode: ThumbnailMode,
    ready: AtomicBool,
    snapshot: Mutex<CachedMediaSnapshot>,
    signal_tx: Mutex<Option<Sender<SmtcSignal>>>,
    worker: Mutex<Option<JoinHandle<()>>>,
    resync_generation: AtomicU64,
}

impl Default for MediaSharedState {
    fn default() -> Self {
        Self::new(true)
    }
}

impl MediaSharedState {
    pub fn new(include_thumbnails: bool) -> Self {
        Self::with_thumbnail_mode(if include_thumbnails {
            ThumbnailMode::Base64DataUri
        } else {
            ThumbnailMode::Disabled
        })
    }

    /// Creates a media watcher state that decodes album art directly into compact RGBA bytes for native D2D rendering.
    pub fn new_native_rgba(max_dim: u32) -> Self {
        Self::with_thumbnail_mode(ThumbnailMode::RawRgba(max_dim.clamp(32, 160)))
    }

    fn with_thumbnail_mode(thumbnail_mode: ThumbnailMode) -> Self {
        Self {
            thumbnail_mode,
            ready: AtomicBool::new(false),
            snapshot: Mutex::new(CachedMediaSnapshot::default()),
            signal_tx: Mutex::new(None),
            worker: Mutex::new(None),
            resync_generation: AtomicU64::new(0),
        }
    }

    /// Returns the cached raw RGBA album art buffer when active, or `None` when idle or unavailable.
    pub fn current_thumbnail_rgba(&self) -> Option<Arc<MediaThumbnailRgba>> {
        self.snapshot
            .lock()
            .ok()
            .and_then(|guard| guard.thumbnail_rgba.clone())
    }

    pub fn is_ready(&self) -> bool {
        self.ready.load(Ordering::Acquire)
    }

    /// Returns the cached `MediaState` with live extrapolated timeline if the watcher is ready.
    pub fn current_state_if_ready(&self) -> Option<MediaState> {
        if !self.is_ready() {
            return None;
        }
        Some(self.current_state())
    }

    /// Returns the latest cached `MediaState` with live extrapolated timeline.
    pub fn current_state(&self) -> MediaState {
        let Ok(guard) = self.snapshot.lock() else {
            return MediaState::default();
        };
        let mut state = guard.state.clone();
        if let Some(anchor) = guard.timeline {
            let (pos, dur) = compute_timeline_secs(
                anchor.start_100ns,
                anchor.end_100ns,
                anchor.pos_100ns,
                anchor.last_updated_100ns,
                now_filetime_100ns(),
                anchor.is_playing,
            );
            state.position_secs = pos;
            state.duration_secs = dur;
            state.duration_ms = secs_to_ms(dur);
            state.position_ms = clamp_seek_position_ms(secs_to_ms(pos), state.duration_ms);
        }
        state
    }

    /// Returns live extrapolated `(position_secs, duration_secs)` without cloning strings.
    pub fn live_timeline_secs(&self) -> (f64, f64) {
        let Ok(guard) = self.snapshot.lock() else {
            return (0.0, 0.0);
        };
        if !guard.state.has_session {
            return (0.0, 0.0);
        }
        guard
            .timeline
            .map(|anchor| {
                compute_timeline_secs(
                    anchor.start_100ns,
                    anchor.end_100ns,
                    anchor.pos_100ns,
                    anchor.last_updated_100ns,
                    now_filetime_100ns(),
                    anchor.is_playing,
                )
            })
            .unwrap_or((guard.state.position_secs, guard.state.duration_secs))
    }

    /// Dispatches a transport control action asynchronously to the SMTC worker thread.
    pub fn send_action(&self, action: MediaAction) {
        if let Ok(guard) = self.signal_tx.lock() {
            if let Some(ref tx) = *guard {
                let _ = tx.send(SmtcSignal::Action(action));
            }
        }
    }

    /// Dispatches an asynchronous playback position seek to the SMTC worker thread.
    pub fn send_seek(&self, position_ms: u64) {
        if let Ok(guard) = self.signal_tx.lock() {
            if let Some(ref tx) = *guard {
                let _ = tx.send(SmtcSignal::Seek(position_ms));
            }
        }
    }

    /// Updates cached seek position and emits the updated state through `sink`.
    pub fn apply_seek_update(&self, sink: &dyn ShellEventSink, clamped_ms: u64, target_ticks: i64) {
        let next_state = if let Ok(mut guard) = self.snapshot.lock() {
            guard.state.position_ms = clamped_ms;
            guard.state.position_secs = (clamped_ms as f64) / 1000.0;
            if let Some(ref mut anchor) = guard.timeline {
                anchor.pos_100ns = target_ticks;
                anchor.last_updated_100ns = now_filetime_100ns();
            }
            Some(guard.state.clone())
        } else {
            None
        };
        if let Some(state) = next_state {
            sink.emit(ShellEvent::MediaUpdated(state));
        }
    }

    /// Signals the SMTC watcher thread to detach WinRT handlers and exit cleanly.
    pub fn shutdown(&self) {
        if let Ok(mut tx_guard) = self.signal_tx.lock() {
            if let Some(tx) = tx_guard.take() {
                let _ = tx.send(SmtcSignal::Shutdown);
            }
        }
        if let Ok(mut handle_guard) = self.worker.lock() {
            if let Some(handle) = handle_guard.take() {
                let _ = handle.join();
            }
        }
    }
}

struct ComMtaGuard(bool);

impl ComMtaGuard {
    fn init() -> Self {
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        Self(hr.is_ok())
    }
}

impl Drop for ComMtaGuard {
    fn drop(&mut self) {
        if self.0 {
            unsafe {
                CoUninitialize();
            }
        }
    }
}

struct TrackedSession {
    session: GlobalSystemMediaTransportControlsSession,
    media_token: EventRegistrationToken,
    playback_token: EventRegistrationToken,
    timeline_token: EventRegistrationToken,
}

impl TrackedSession {
    fn attach(session: GlobalSystemMediaTransportControlsSession, tx: &Sender<SmtcSignal>) -> Self {
        let tx_props = tx.clone();
        let media_token = session
            .MediaPropertiesChanged(&TypedEventHandler::<
                GlobalSystemMediaTransportControlsSession,
                MediaPropertiesChangedEventArgs,
            >::new(move |_, _| {
                let _ = tx_props.send(SmtcSignal::MediaPropertiesChanged);
                Ok(())
            }))
            .unwrap_or_default();

        let tx_playback = tx.clone();
        let playback_token = session
            .PlaybackInfoChanged(&TypedEventHandler::<
                GlobalSystemMediaTransportControlsSession,
                PlaybackInfoChangedEventArgs,
            >::new(move |_, _| {
                let _ = tx_playback.send(SmtcSignal::PlaybackOrTimelineChanged);
                Ok(())
            }))
            .unwrap_or_default();

        let tx_timeline = tx.clone();
        let timeline_token = session
            .TimelinePropertiesChanged(&TypedEventHandler::<
                GlobalSystemMediaTransportControlsSession,
                TimelinePropertiesChangedEventArgs,
            >::new(move |_, _| {
                let _ = tx_timeline.send(SmtcSignal::PlaybackOrTimelineChanged);
                Ok(())
            }))
            .unwrap_or_default();

        Self {
            session,
            media_token,
            playback_token,
            timeline_token,
        }
    }

    fn detach(self) {
        let _ = self.session.RemoveMediaPropertiesChanged(self.media_token);
        let _ = self.session.RemovePlaybackInfoChanged(self.playback_token);
        let _ = self
            .session
            .RemoveTimelinePropertiesChanged(self.timeline_token);
    }
}

pub fn detect_image_mime<'a>(bytes: &[u8], content_type_hint: Option<&'a str>) -> &'a str {
    if bytes.starts_with(&[0x89, 0x50, 0x4E, 0x47]) {
        return "image/png";
    }
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        return "image/jpeg";
    }
    if bytes.len() >= 12 && &bytes[0..4] == b"RIFF" && &bytes[8..12] == b"WEBP" {
        return "image/webp";
    }
    if bytes.starts_with(b"GIF8") {
        return "image/gif";
    }
    if bytes.starts_with(b"BM") {
        return "image/bmp";
    }
    if let Some(hint) = content_type_hint {
        let trimmed = hint.trim();
        if trimmed.starts_with("image/") {
            return trimmed;
        }
    }
    "image/png"
}

/// Downscales raw album art bytes to `<= 160x160` via `downscale`, falling back to raw base64
/// only when `bytes.len() <= MAX_THUMBNAIL_FALLBACK_BYTES` (256 KB).
pub fn encode_thumbnail_bytes_with_downscaler<F>(
    bytes: &[u8],
    content_type_hint: Option<&str>,
    downscale: F,
) -> Option<String>
where
    F: FnOnce(&[u8], u32) -> Option<String>,
{
    if bytes.is_empty() || (bytes.len() as u64) > MAX_THUMBNAIL_BYTES {
        return None;
    }
    if let Some(scaled) = downscale(bytes, MEDIA_THUMBNAIL_MAX_DIM) {
        return Some(scaled);
    }
    if bytes.len() > MAX_THUMBNAIL_FALLBACK_BYTES {
        return None;
    }
    let mime = detect_image_mime(bytes, content_type_hint);
    Some(format!(
        "data:{mime};base64,{}",
        BASE64_STANDARD.encode(bytes)
    ))
}

pub fn build_media_track_key(
    source_app: Option<&str>,
    title: &str,
    artist: &str,
    album: Option<&str>,
) -> String {
    format!(
        "{}|{}|{}|{}",
        source_app.unwrap_or(""),
        title,
        artist,
        album.unwrap_or("")
    )
}

pub fn is_same_media_track(prev: &MediaState, next: &MediaState) -> bool {
    prev.has_session
        && next.has_session
        && prev.title == next.title
        && prev.artist == next.artist
        && prev.album == next.album
        && prev.source_app == next.source_app
}

pub fn invalidate_stale_media_on_skip(mut state: MediaState) -> MediaState {
    state.thumbnail_base64 = None;
    state.position_secs = 0.0;
    state.duration_secs = 0.0;
    state.position_ms = 0;
    state.duration_ms = 0;
    state.can_seek = false;
    state
}

pub fn should_refresh_thumbnail(
    refresh_requested: bool,
    same_track: bool,
    prev_has_thumbnail: bool,
) -> bool {
    refresh_requested || !same_track || !prev_has_thumbnail
}

pub fn sanitize_media_state(mut state: MediaState) -> MediaState {
    if !state.has_session {
        return MediaState::default();
    }

    if state.duration_ms > 0 {
        state.position_ms = clamp_seek_position_ms(state.position_ms, state.duration_ms);
    }
    if state.duration_secs > 0.0 && state.position_secs > state.duration_secs {
        state.position_secs = state.duration_secs;
    }
    state
}

fn secs_to_ms(secs: f64) -> u64 {
    if !secs.is_finite() || secs <= 0.0 {
        return 0;
    }
    let ms = (secs * 1000.0).round();
    if ms >= u64::MAX as f64 {
        u64::MAX
    } else {
        ms as u64
    }
}

pub fn clamp_seek_position_ms(position_ms: u64, duration_ms: u64) -> u64 {
    if duration_ms > 0 {
        position_ms.min(duration_ms)
    } else {
        position_ms
    }
}

pub fn ms_to_windows_ticks(position_ms: u64) -> Result<i64, String> {
    let ticks_u64 = position_ms.saturating_mul(TICKS_PER_MILLISECOND);
    if position_ms > 0 && ticks_u64 / TICKS_PER_MILLISECOND != position_ms {
        return Err(String::from("seek position exceeds 64-bit ticks range"));
    }
    i64::try_from(ticks_u64).map_err(|_| String::from("seek position exceeds 64-bit ticks range"))
}

pub fn compute_seek_target_ticks(
    position_ms: u64,
    duration_ms: u64,
    start_100ns: i64,
) -> Result<i64, String> {
    let clamped_ms = clamp_seek_position_ms(position_ms, duration_ms);
    let offset_ticks = ms_to_windows_ticks(clamped_ms)?;
    start_100ns
        .max(0)
        .checked_add(offset_ticks)
        .ok_or_else(|| String::from("seek target ticks overflow"))
}

pub fn compute_timeline_secs(
    start_100ns: i64,
    end_100ns: i64,
    pos_100ns: i64,
    last_updated_100ns: i64,
    now_filetime_100ns: i64,
    is_playing: bool,
) -> (f64, f64) {
    let duration_secs = ((end_100ns - start_100ns).max(0) as f64) / TICKS_PER_SECOND;
    let mut position_secs = ((pos_100ns - start_100ns).max(0) as f64) / TICKS_PER_SECOND;

    if is_playing
        && last_updated_100ns > UNIX_EPOCH_FILETIME_100NS
        && now_filetime_100ns > last_updated_100ns
    {
        let elapsed_secs = ((now_filetime_100ns - last_updated_100ns) as f64) / TICKS_PER_SECOND;
        position_secs += elapsed_secs;
    }

    if duration_secs > 0.0 {
        position_secs = position_secs.clamp(0.0, duration_secs);
    } else {
        position_secs = position_secs.max(0.0);
    }

    (position_secs, duration_secs)
}

pub fn format_mm_ss(secs: f64) -> String {
    if !secs.is_finite() || secs <= 0.0 {
        return String::from("0:00");
    }
    let total = secs.floor() as u64;
    let mins = total / 60;
    let rem = total % 60;
    format!("{mins}:{rem:02}")
}

pub fn progress_ratio(pos_secs: f64, dur_secs: f64) -> f32 {
    if !pos_secs.is_finite() || !dur_secs.is_finite() || dur_secs <= 0.0 {
        return 0.0;
    }
    (pos_secs / dur_secs).clamp(0.0, 1.0) as f32
}

/// Detects raw hex/hash browser AUMIDs (such as `F0DC299D809B9C88` or GUIDs) that must never leak to UI.
pub fn is_raw_hex_aumid(value: &str) -> bool {
    let trimmed = value.trim();
    if trimmed.is_empty() {
        return false;
    }
    if trimmed.starts_with('{') && trimmed.ends_with('}') && trimmed.len() >= 10 {
        return true;
    }
    let alnum: String = trimmed
        .chars()
        .filter(|c| !matches!(c, '-' | '_' | '.'))
        .collect();
    if alnum.len() < 8 || !alnum.chars().all(|c| c.is_ascii_hexdigit()) {
        return false;
    }
    alnum.chars().any(|c| c.is_ascii_digit()) || alnum.len() >= 12
}

fn strip_exe_suffix(value: &str) -> &str {
    let trimmed = value.trim();
    if trimmed.len() >= 4 && trimmed[trimmed.len() - 4..].eq_ignore_ascii_case(".exe") {
        trimmed[..trimmed.len() - 4].trim()
    } else {
        trimmed
    }
}

fn match_known_source_app(raw_aumid: &str, token: &str) -> Option<&'static str> {
    let raw_lower = raw_aumid.trim().to_ascii_lowercase();
    let tok_lower = strip_exe_suffix(token).to_ascii_lowercase();

    for candidate in [tok_lower.as_str(), raw_lower.as_str()] {
        if candidate.is_empty() {
            continue;
        }
        if candidate == "spotify" || candidate.contains("spotify") {
            return Some("Spotify");
        }
        if candidate == "chrome"
            || candidate.starts_with("chrome.")
            || candidate.contains("google.chrome")
        {
            return Some("Chrome");
        }
        if candidate == "msedge"
            || candidate == "edge"
            || candidate.starts_with("msedge.")
            || candidate.contains("microsoft.edge")
            || candidate.contains("microsoft.microsoftedge")
        {
            return Some("Edge");
        }
        if candidate == "firefox"
            || candidate.starts_with("firefox.")
            || candidate.contains("mozilla.firefox")
            || candidate == "308046b0af4a39cb"
        {
            return Some("Firefox");
        }
        if candidate == "brave"
            || candidate.starts_with("brave.")
            || candidate.contains("brave-browser")
            || candidate.contains("bravesoftware")
        {
            return Some("Brave");
        }
        if candidate == "opera"
            || candidate.starts_with("opera.")
            || candidate.starts_with("opera_")
            || candidate.contains("operasoftware")
        {
            return Some("Opera");
        }
        if candidate == "vivaldi"
            || candidate.starts_with("vivaldi.")
            || candidate.contains("vivaldi")
        {
            return Some("Vivaldi");
        }
        if candidate == "zephium"
            || candidate.starts_with("zephium.")
            || candidate.contains("zephium")
        {
            return Some("Zephium");
        }
        if candidate == "vlc" || candidate.contains("videolan.vlc") {
            return Some("VLC");
        }
        if candidate.contains("zunemusic")
            || candidate.contains("windowsmediaplayer")
            || candidate == "wmplayer"
            || candidate == "media player"
        {
            return Some("Media Player");
        }
        if candidate.contains("applemusic") {
            return Some("Apple Music");
        }
        if candidate == "discord" || candidate.contains("squirrel.discord") {
            return Some("Discord");
        }
    }
    None
}

unsafe fn take_pwstr_and_free(pwstr: PWSTR) -> Option<String> {
    if pwstr.is_null() {
        return None;
    }
    let text = pwstr.to_string().ok();
    CoTaskMemFree(Some(pwstr.0 as *const _));
    text.map(|s| s.trim().to_string()).filter(|s| !s.is_empty())
}

fn lookup_aumid_display_name_win32(raw_aumid: &str) -> Option<String> {
    let key = raw_aumid.trim().to_ascii_lowercase();
    if key.is_empty() {
        return None;
    }
    let cache = AUMID_DISPLAY_CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(guard) = cache.lock() {
        if let Some(cached) = guard.get(&key) {
            return cached.clone();
        }
    }

    let parsing_path = format!("shell:AppsFolder\\{}", raw_aumid.trim());
    let wide = wic::to_wide_null(&parsing_path);
    let resolved = unsafe {
        SHCreateItemFromParsingName::<_, _, IShellItem2>(PCWSTR(wide.as_ptr()), None)
            .ok()
            .and_then(|item| {
                item.GetString(&PKEY_ITEM_NAME_DISPLAY)
                    .ok()
                    .and_then(|pw| take_pwstr_and_free(pw))
                    .or_else(|| {
                        item.GetDisplayName(SIGDN_NORMALDISPLAY)
                            .ok()
                            .and_then(|pw| take_pwstr_and_free(pw))
                    })
            })
    };

    if let Ok(mut guard) = cache.lock() {
        if guard.len() >= AUMID_LOOKUP_CACHE_LIMIT {
            guard.clear();
        }
        guard.insert(key, resolved.clone());
    }
    resolved
}

/// Resolves an SMTC `SourceAppUserModelId` to a friendly app name using an injectable Shell resolver.
pub fn format_source_app_name_with_resolver<F>(raw_aumid: &str, shell_lookup: F) -> Option<String>
where
    F: FnOnce(&str) -> Option<String>,
{
    let trimmed = raw_aumid.trim();
    if trimmed.is_empty() {
        return None;
    }

    let after_bang = trimmed.rsplit('!').next().unwrap_or(trimmed).trim();
    let basename = if after_bang.contains(['\\', '/']) {
        Path::new(after_bang)
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or(after_bang)
    } else {
        after_bang
    };
    let clean_token = strip_exe_suffix(basename);

    if let Some(known) = match_known_source_app(trimmed, clean_token) {
        return Some(known.to_string());
    }

    if is_raw_hex_aumid(clean_token)
        || is_raw_hex_aumid(trimmed)
        || trimmed
            .split_once('!')
            .is_some_and(|(pkg, _)| is_raw_hex_aumid(pkg))
    {
        if let Some(display) = shell_lookup(trimmed) {
            let clean_display = strip_exe_suffix(&display);
            if !clean_display.is_empty() && !is_raw_hex_aumid(clean_display) {
                if let Some(known) = match_known_source_app(clean_display, clean_display) {
                    return Some(known.to_string());
                }
                return Some(clean_display.to_string());
            }
        }
        return Some(String::from("Web Browser"));
    }

    if clean_token.is_empty() {
        None
    } else {
        Some(clean_token.to_string())
    }
}

/// Resolves an SMTC `SourceAppUserModelId` to a friendly display name, never exposing raw hex hashes.
pub fn format_source_app_name(raw_aumid: &str) -> Option<String> {
    format_source_app_name_with_resolver(raw_aumid, lookup_aumid_display_name_win32)
}

fn now_filetime_100ns() -> i64 {
    const UNIX_TO_FILETIME_SECS: u64 = 11_644_473_600;
    let Ok(dur) = SystemTime::now().duration_since(UNIX_EPOCH) else {
        return 0;
    };
    let secs = dur.as_secs().saturating_add(UNIX_TO_FILETIME_SECS);
    (secs as i64)
        .saturating_mul(10_000_000)
        .saturating_add((dur.subsec_nanos() / 100) as i64)
}

fn ensure_com_mta() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
}

fn session_playback_kind(session: &GlobalSystemMediaTransportControlsSession) -> SmtcPlaybackKind {
    session
        .GetPlaybackInfo()
        .ok()
        .and_then(|info| info.PlaybackStatus().ok())
        .map(playback_status_to_kind)
        .unwrap_or(SmtcPlaybackKind::Closed)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SmtcSessionCandidate {
    pub status: SmtcPlaybackKind,
    pub is_current: bool,
    pub has_title: bool,
    pub has_artist: bool,
    pub has_album: bool,
}

/// Deterministic multi-session priority: Playing > Changing > live Paused/Opened, with CurrentSession and metadata tie-breakers.
pub fn select_best_smtc_candidate(candidates: &[SmtcSessionCandidate]) -> Option<usize> {
    let mut best: Option<(usize, (u8, u8, u8))> = None;
    for (idx, c) in candidates.iter().enumerate() {
        let title = if c.has_title { "t" } else { "" };
        let artist = if c.has_artist { "a" } else { "" };
        let album = c.has_album.then_some("b");
        if !is_live_smtc_session(c.status, title, artist, album) {
            continue;
        }
        let tier = match c.status {
            SmtcPlaybackKind::Playing => 3,
            SmtcPlaybackKind::Changing => 2,
            SmtcPlaybackKind::Paused | SmtcPlaybackKind::Opened => 1,
            SmtcPlaybackKind::Closed | SmtcPlaybackKind::Stopped => 0,
        };
        let meta_score = u8::from(c.has_title) + u8::from(c.has_artist) + u8::from(c.has_album);
        let score = (tier, u8::from(c.is_current), meta_score);
        if best.is_none_or(|(_, best_score)| score > best_score) {
            best = Some((idx, score));
        }
    }
    best.map(|(idx, _)| idx)
}

fn read_session_metadata_presence(
    session: &GlobalSystemMediaTransportControlsSession,
) -> (bool, bool, bool) {
    let Some(props) = session
        .TryGetMediaPropertiesAsync()
        .ok()
        .and_then(|op| op.get().ok())
    else {
        return (false, false, false);
    };
    let has_title = props
        .Title()
        .ok()
        .is_some_and(|s| !s.to_string().trim().is_empty());
    let has_artist = props
        .Artist()
        .ok()
        .is_some_and(|s| !s.to_string().trim().is_empty())
        || props
            .AlbumArtist()
            .ok()
            .is_some_and(|s| !s.to_string().trim().is_empty());
    let has_album = props
        .AlbumTitle()
        .ok()
        .is_some_and(|s| !s.to_string().trim().is_empty());
    (has_title, has_artist, has_album)
}

fn collect_all_smtc_sessions(
    manager: &GlobalSystemMediaTransportControlsSessionManager,
) -> Vec<GlobalSystemMediaTransportControlsSession> {
    let mut out = Vec::new();
    if let Ok(sessions) = manager.GetSessions() {
        if let Ok(count) = sessions.Size() {
            for idx in 0..count {
                if let Ok(s) = sessions.GetAt(idx) {
                    if !out.iter().any(|existing| existing == &s) {
                        out.push(s);
                    }
                }
            }
        }
    }
    if let Ok(current) = manager.GetCurrentSession() {
        if !out.iter().any(|existing| existing == &current) {
            out.push(current);
        }
    }
    out
}

fn resolve_active_session(
    manager: &GlobalSystemMediaTransportControlsSessionManager,
) -> Option<GlobalSystemMediaTransportControlsSession> {
    let sessions = collect_all_smtc_sessions(manager);
    if sessions.is_empty() {
        return None;
    }
    let current = manager.GetCurrentSession().ok();
    let mut candidates = Vec::with_capacity(sessions.len());
    for session in &sessions {
        let status = session_playback_kind(session);
        let is_current = current.as_ref().is_some_and(|cur| cur == session);
        let (has_title, has_artist, has_album) =
            if matches!(status, SmtcPlaybackKind::Closed | SmtcPlaybackKind::Stopped) {
                (false, false, false)
            } else {
                read_session_metadata_presence(session)
            };
        candidates.push(SmtcSessionCandidate {
            status,
            is_current,
            has_title,
            has_artist,
            has_album,
        });
    }
    select_best_smtc_candidate(&candidates).map(|idx| sessions[idx].clone())
}

fn sync_tracked_sessions(
    manager: &GlobalSystemMediaTransportControlsSessionManager,
    tracked: &mut Vec<TrackedSession>,
    tx: &Sender<SmtcSignal>,
) {
    let current_sessions = collect_all_smtc_sessions(manager);
    let mut retained = Vec::with_capacity(current_sessions.len());
    for entry in tracked.drain(..) {
        if current_sessions.iter().any(|s| s == &entry.session) {
            retained.push(entry);
        } else {
            entry.detach();
        }
    }
    for session in current_sessions {
        if !retained.iter().any(|entry| entry.session == session) {
            retained.push(TrackedSession::attach(session, tx));
        }
    }
    *tracked = retained;
}

fn read_thumbnail_raw_bytes(
    props: &windows::Media::Control::GlobalSystemMediaTransportControlsSessionMediaProperties,
) -> Option<(Vec<u8>, String)> {
    let thumb_ref = props.Thumbnail().ok()?;
    let stream = thumb_ref.OpenReadAsync().ok()?.get().ok()?;
    let size = stream.Size().ok()?;
    if size == 0 || size > MAX_THUMBNAIL_BYTES {
        let _ = stream.Close();
        return None;
    }

    let content_type = stream
        .ContentType()
        .ok()
        .map(|s| s.to_string())
        .unwrap_or_default();

    let input = stream.GetInputStreamAt(0).ok()?;
    let reader = DataReader::CreateDataReader(&input).ok()?;
    let mut bytes = Vec::with_capacity(size as usize);
    let mut remaining = size as u32;

    while remaining > 0 {
        let Ok(loaded) = reader.LoadAsync(remaining).and_then(|op| op.get()) else {
            break;
        };
        if loaded == 0 {
            break;
        }
        let mut chunk = vec![0u8; loaded as usize];
        if reader.ReadBytes(&mut chunk).is_err() {
            break;
        }
        bytes.extend_from_slice(&chunk);
        remaining = remaining.saturating_sub(loaded);
    }

    let _ = reader.Close();
    let _ = stream.Close();

    if bytes.is_empty() {
        return None;
    }
    Some((bytes, content_type))
}

fn read_thumbnail_data_uri(
    props: &windows::Media::Control::GlobalSystemMediaTransportControlsSessionMediaProperties,
) -> Option<String> {
    let (bytes, content_type) = read_thumbnail_raw_bytes(props)?;
    encode_thumbnail_bytes_with_downscaler(
        &bytes,
        Some(&content_type),
        wic::image_bytes_to_thumbnail_data_uri,
    )
}

fn read_thumbnail_rgba(
    props: &windows::Media::Control::GlobalSystemMediaTransportControlsSessionMediaProperties,
    track_key: String,
    max_dim: u32,
) -> Option<Arc<MediaThumbnailRgba>> {
    let (bytes, _) = read_thumbnail_raw_bytes(props)?;
    let (width, height, rgba) = wic::image_bytes_to_rgba(&bytes, max_dim)?;
    Some(Arc::new(MediaThumbnailRgba {
        track_key,
        width,
        height,
        bytes: rgba,
    }))
}

fn read_session_snapshot(
    session: &GlobalSystemMediaTransportControlsSession,
    previous: Option<&CachedMediaSnapshot>,
    refresh_thumbnail: bool,
    thumbnail_mode: ThumbnailMode,
) -> CachedMediaSnapshot {
    let source_app = session
        .SourceAppUserModelId()
        .ok()
        .and_then(|s| format_source_app_name(&s.to_string()));

    let playback_info = session.GetPlaybackInfo().ok();
    let status_kind = playback_info
        .as_ref()
        .and_then(|info| info.PlaybackStatus().ok())
        .map(playback_status_to_kind)
        .unwrap_or(SmtcPlaybackKind::Closed);
    if matches!(
        status_kind,
        SmtcPlaybackKind::Closed | SmtcPlaybackKind::Stopped
    ) {
        return CachedMediaSnapshot::default();
    }
    let is_playing = status_kind == SmtcPlaybackKind::Playing;
    let controls_can_seek = playback_info
        .as_ref()
        .and_then(|info| info.Controls().ok())
        .and_then(|controls| controls.IsPlaybackPositionEnabled().ok())
        .unwrap_or(false);

    let props = session
        .TryGetMediaPropertiesAsync()
        .ok()
        .and_then(|op| op.get().ok());

    let (title, artist, album) = if let Some(ref p) = props {
        let title = p
            .Title()
            .ok()
            .map(|s| s.to_string().trim().to_string())
            .unwrap_or_default();
        let artist = p
            .Artist()
            .ok()
            .map(|s| s.to_string().trim().to_string())
            .filter(|s| !s.is_empty())
            .or_else(|| {
                p.AlbumArtist()
                    .ok()
                    .map(|s| s.to_string().trim().to_string())
                    .filter(|s| !s.is_empty())
            })
            .unwrap_or_default();
        let album = p
            .AlbumTitle()
            .ok()
            .map(|s| s.to_string().trim().to_string())
            .filter(|s| !s.is_empty());
        (title, artist, album)
    } else {
        (String::new(), String::new(), None)
    };

    if !is_live_smtc_session(status_kind, &title, &artist, album.as_deref()) {
        return CachedMediaSnapshot::default();
    }

    let prev_state = previous.map(|p| &p.state);
    let same_track = prev_state.is_some_and(|prev| {
        prev.has_session
            && prev.title == title
            && prev.artist == artist
            && prev.album == album
            && prev.source_app == source_app
    });

    let (thumbnail_base64, thumbnail_rgba) = match thumbnail_mode {
        ThumbnailMode::Disabled => (None, None),
        ThumbnailMode::Base64DataUri => {
            let prev_has = prev_state.is_some_and(|p| p.thumbnail_base64.is_some());
            let uri = if !should_refresh_thumbnail(refresh_thumbnail, same_track, prev_has) {
                prev_state.and_then(|p| p.thumbnail_base64.clone())
            } else if let Some(ref p) = props {
                read_thumbnail_data_uri(p)
            } else {
                None
            };
            (uri, None)
        }
        ThumbnailMode::RawRgba(max_dim) => {
            let prev_has = previous.is_some_and(|p| p.thumbnail_rgba.is_some());
            let rgba = if !should_refresh_thumbnail(refresh_thumbnail, same_track, prev_has) {
                previous.and_then(|p| p.thumbnail_rgba.clone())
            } else if let Some(ref p) = props {
                let key =
                    build_media_track_key(source_app.as_deref(), &title, &artist, album.as_deref());
                read_thumbnail_rgba(p, key, max_dim)
            } else {
                None
            };
            (None, rgba)
        }
    };

    let timeline = session.GetTimelineProperties().ok().and_then(|tl| {
        let start = tl.StartTime().ok()?.Duration;
        let end = tl.EndTime().ok()?.Duration;
        let pos = tl.Position().ok()?.Duration;
        let last_updated = tl
            .LastUpdatedTime()
            .ok()
            .map(|dt| dt.UniversalTime)
            .unwrap_or(0);
        Some(TimelineAnchor {
            start_100ns: start,
            end_100ns: end,
            pos_100ns: pos,
            last_updated_100ns: last_updated,
            is_playing,
        })
    });

    let now_ft = now_filetime_100ns();
    let (position_secs, duration_secs) = timeline
        .map(|a| {
            compute_timeline_secs(
                a.start_100ns,
                a.end_100ns,
                a.pos_100ns,
                a.last_updated_100ns,
                now_ft,
                a.is_playing,
            )
        })
        .unwrap_or((0.0, 0.0));

    let duration_ms = secs_to_ms(duration_secs);
    let position_ms = clamp_seek_position_ms(secs_to_ms(position_secs), duration_ms);
    let can_seek = controls_can_seek && duration_ms > 0;

    let state = MediaState {
        has_session: true,
        is_playing,
        title,
        artist,
        album,
        thumbnail_base64,
        position_secs,
        duration_secs,
        position_ms,
        duration_ms,
        can_seek,
        source_app,
    };

    CachedMediaSnapshot {
        state,
        timeline,
        thumbnail_rgba,
    }
}

fn update_shared_and_emit(
    sink: &dyn ShellEventSink,
    shared: &MediaSharedState,
    mut next: CachedMediaSnapshot,
) {
    next.state = sanitize_media_state(next.state);
    if !next.state.has_session {
        next.thumbnail_rgba = None;
    }
    let mut should_emit = false;
    if let Ok(mut guard) = shared.snapshot.lock() {
        let thumb_changed = match (&guard.thumbnail_rgba, &next.thumbnail_rgba) {
            (None, None) => false,
            (Some(a), Some(b)) => {
                a.track_key != b.track_key || a.width != b.width || a.height != b.height
            }
            _ => true,
        };
        if guard.state != next.state || thumb_changed {
            should_emit = true;
        }
        *guard = next.clone();
    }
    shared.ready.store(true, Ordering::Release);

    if should_emit {
        sink.emit(ShellEvent::MediaUpdated(next.state));
    }
}

fn arm_delayed_resync(shared: &MediaSharedState) {
    let generation = shared
        .resync_generation
        .fetch_add(1, Ordering::AcqRel)
        .wrapping_add(1);
    if let Ok(guard) = shared.signal_tx.lock() {
        if let Some(ref tx) = *guard {
            let _ = tx.send(SmtcSignal::ScheduleDelayedResync { generation });
        }
    }
}

/// Immediately clears stale thumbnail/timeline after a skip and schedules delayed SMTC resyncs.
pub fn invalidate_and_resync_after_skip(shared: &MediaSharedState, sink: &dyn ShellEventSink) {
    let invalidated_state = if let Ok(mut guard) = shared.snapshot.lock() {
        if guard.state.has_session {
            guard.state = sanitize_media_state(invalidate_stale_media_on_skip(guard.state.clone()));
            guard.timeline = None;
            guard.thumbnail_rgba = None;
            Some(guard.state.clone())
        } else {
            None
        }
    } else {
        None
    };

    if let Some(state) = invalidated_state {
        sink.emit(ShellEvent::MediaUpdated(state));
    }
    arm_delayed_resync(shared);
}

fn execute_session_action(
    manager: &GlobalSystemMediaTransportControlsSessionManager,
    action: MediaAction,
) -> bool {
    let Some(session) = resolve_active_session(manager) else {
        return false;
    };
    match action {
        MediaAction::PlayPause => {
            let toggled = session
                .TryTogglePlayPauseAsync()
                .and_then(|op| op.get())
                .unwrap_or(false);
            if toggled {
                true
            } else {
                let is_playing = session
                    .GetPlaybackInfo()
                    .ok()
                    .and_then(|i| i.PlaybackStatus().ok())
                    .is_some_and(|s| {
                        s == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing
                    });
                if is_playing {
                    session
                        .TryPauseAsync()
                        .and_then(|op| op.get())
                        .unwrap_or(false)
                } else {
                    session
                        .TryPlayAsync()
                        .and_then(|op| op.get())
                        .unwrap_or(false)
                }
            }
        }
        MediaAction::Next => session
            .TrySkipNextAsync()
            .and_then(|op| op.get())
            .unwrap_or(false),
        MediaAction::Previous => session
            .TrySkipPreviousAsync()
            .and_then(|op| op.get())
            .unwrap_or(false),
    }
}

fn detach_all(
    manager: &GlobalSystemMediaTransportControlsSessionManager,
    cur_token: Option<EventRegistrationToken>,
    sessions_token: Option<EventRegistrationToken>,
    tracked: Vec<TrackedSession>,
) {
    for t in tracked {
        t.detach();
    }
    if let Some(token) = cur_token {
        let _ = manager.RemoveCurrentSessionChanged(token);
    }
    if let Some(token) = sessions_token {
        let _ = manager.RemoveSessionsChanged(token);
    }
}

/// Starts the event-driven WinRT SMTC watcher thread (zero tight polling, single COM MTA thread).
pub fn start_media_watcher(shared: Arc<MediaSharedState>, sink: Arc<dyn ShellEventSink>) {
    let Ok(mut worker_guard) = shared.worker.lock() else {
        return;
    };
    if worker_guard.is_some() {
        return;
    }

    // Create and publish the signal channel before spawning so an immediate `shutdown()` cannot race.
    let (tx, rx) = mpsc::channel::<SmtcSignal>();
    if let Ok(mut tx_guard) = shared.signal_tx.lock() {
        *tx_guard = Some(tx.clone());
    }

    let worker_shared = Arc::clone(&shared);
    let handle = thread::Builder::new()
        .name(String::from("limzshell-smtc"))
        .spawn(move || {
            let _com = ComMtaGuard::init();

            let mut backoff_ms = SMTC_INIT_BACKOFF_INITIAL_MS;
            let manager = loop {
                if matches!(rx.try_recv(), Ok(SmtcSignal::Shutdown)) {
                    worker_shared.ready.store(true, Ordering::Release);
                    return;
                }
                if let Ok(op) = GlobalSystemMediaTransportControlsSessionManager::RequestAsync() {
                    if let Ok(mgr) = op.get() {
                        break mgr;
                    }
                }
                match rx.recv_timeout(Duration::from_millis(backoff_ms)) {
                    Ok(SmtcSignal::Shutdown) | Err(RecvTimeoutError::Disconnected) => {
                        worker_shared.ready.store(true, Ordering::Release);
                        return;
                    }
                    _ => {}
                }
                backoff_ms = (backoff_ms * 2).min(SMTC_INIT_BACKOFF_MAX_MS);
            };

            let tx_cur = tx.clone();
            let cur_token = manager
                .CurrentSessionChanged(&TypedEventHandler::<
                    GlobalSystemMediaTransportControlsSessionManager,
                    CurrentSessionChangedEventArgs,
                >::new(move |_, _| {
                    let _ = tx_cur.send(SmtcSignal::SessionChanged);
                    Ok(())
                }))
                .ok();

            let tx_sessions = tx.clone();
            let sessions_token = manager
                .SessionsChanged(&TypedEventHandler::<
                    GlobalSystemMediaTransportControlsSessionManager,
                    SessionsChangedEventArgs,
                >::new(move |_, _| {
                    let _ = tx_sessions.send(SmtcSignal::SessionChanged);
                    Ok(())
                }))
                .ok();

            let mut tracked: Vec<TrackedSession> = Vec::new();
            let mut active_session_ref: Option<GlobalSystemMediaTransportControlsSession> = None;
            let mut pending_resyncs: [Option<(u64, Instant)>; 2] = [None, None];

            sync_tracked_sessions(&manager, &mut tracked, &tx);
            if let Some(session) = resolve_active_session(&manager) {
                active_session_ref = Some(session.clone());
                let snap =
                    read_session_snapshot(&session, None, true, worker_shared.thumbnail_mode);
                update_shared_and_emit(sink.as_ref(), &worker_shared, snap);
            } else {
                worker_shared.ready.store(true, Ordering::Release);
            }

            loop {
                let now = Instant::now();
                let next_deadline = pending_resyncs
                    .iter()
                    .filter_map(|slot| slot.map(|(_, at)| at))
                    .min();

                let wait_dur = match next_deadline {
                    Some(deadline) => deadline
                        .saturating_duration_since(now)
                        .min(SMTC_RECONCILE_INTERVAL),
                    None => SMTC_RECONCILE_INTERVAL,
                };
                let recv_res = rx.recv_timeout(wait_dur);

                let mut rebind_session = false;
                let mut refresh_thumb = false;
                let mut from_delayed_resync = false;
                let mut should_refresh = false;
                let mut shutdown = false;

                match recv_res {
                    Ok(SmtcSignal::Shutdown) | Err(RecvTimeoutError::Disconnected) => break,
                    Err(RecvTimeoutError::Timeout) => {
                        let current_gen = worker_shared.resync_generation.load(Ordering::Acquire);
                        let fired_now = Instant::now();
                        for slot in &mut pending_resyncs {
                            if let Some((gen, at)) = *slot {
                                if at <= fired_now {
                                    *slot = None;
                                    if gen == current_gen {
                                        refresh_thumb = true;
                                        from_delayed_resync = true;
                                        should_refresh = true;
                                    }
                                }
                            }
                        }
                        if !from_delayed_resync {
                            // Safety-net reconciliation catches missed Windows SMTC notifications.
                            rebind_session = true;
                            should_refresh = true;
                        }
                    }
                    Ok(SmtcSignal::ScheduleDelayedResync { generation }) => {
                        if generation == worker_shared.resync_generation.load(Ordering::Acquire) {
                            let base = Instant::now();
                            pending_resyncs = [
                                Some((
                                    generation,
                                    base + Duration::from_millis(SMTC_RESYNC_FIRST_DELAY_MS),
                                )),
                                Some((
                                    generation,
                                    base + Duration::from_millis(SMTC_RESYNC_SECOND_DELAY_MS),
                                )),
                            ];
                        }
                        continue;
                    }
                    Ok(SmtcSignal::Action(action)) => {
                        let executed = execute_session_action(&manager, action);
                        if executed && matches!(action, MediaAction::Next | MediaAction::Previous) {
                            invalidate_and_resync_after_skip(&worker_shared, sink.as_ref());
                        }
                        should_refresh = true;
                    }
                    Ok(SmtcSignal::Seek(pos_ms)) => {
                        if let Ok(Some((clamped_ms, target_ticks))) =
                            perform_seek_on_manager(&manager, pos_ms)
                        {
                            worker_shared.apply_seek_update(
                                sink.as_ref(),
                                clamped_ms,
                                target_ticks,
                            );
                        }
                        continue;
                    }
                    Ok(first_signal) => {
                        match first_signal {
                            SmtcSignal::SessionChanged => {
                                rebind_session = true;
                                refresh_thumb = true;
                                should_refresh = true;
                            }
                            SmtcSignal::MediaPropertiesChanged => {
                                refresh_thumb = true;
                                should_refresh = true;
                            }
                            SmtcSignal::PlaybackOrTimelineChanged => {
                                should_refresh = true;
                            }
                            _ => {}
                        }

                        // Coalesce bursty SMTC notifications over the debounce window.
                        let debounce_end = Instant::now() + Duration::from_millis(SMTC_DEBOUNCE_MS);
                        loop {
                            let rem = debounce_end.saturating_duration_since(Instant::now());
                            if rem.is_zero() {
                                break;
                            }
                            match rx.recv_timeout(rem) {
                                Ok(SmtcSignal::Shutdown) | Err(RecvTimeoutError::Disconnected) => {
                                    shutdown = true;
                                    break;
                                }
                                Ok(SmtcSignal::SessionChanged) => {
                                    rebind_session = true;
                                    refresh_thumb = true;
                                }
                                Ok(SmtcSignal::MediaPropertiesChanged) => {
                                    refresh_thumb = true;
                                }
                                Ok(SmtcSignal::PlaybackOrTimelineChanged) => {}
                                Ok(SmtcSignal::ScheduleDelayedResync { generation }) => {
                                    if generation
                                        == worker_shared.resync_generation.load(Ordering::Acquire)
                                    {
                                        let base = Instant::now();
                                        pending_resyncs = [
                                            Some((
                                                generation,
                                                base + Duration::from_millis(
                                                    SMTC_RESYNC_FIRST_DELAY_MS,
                                                ),
                                            )),
                                            Some((
                                                generation,
                                                base + Duration::from_millis(
                                                    SMTC_RESYNC_SECOND_DELAY_MS,
                                                ),
                                            )),
                                        ];
                                    }
                                }
                                Ok(SmtcSignal::Action(action)) => {
                                    let executed = execute_session_action(&manager, action);
                                    if executed
                                        && matches!(
                                            action,
                                            MediaAction::Next | MediaAction::Previous
                                        )
                                    {
                                        invalidate_and_resync_after_skip(
                                            &worker_shared,
                                            sink.as_ref(),
                                        );
                                    }
                                }
                                Ok(SmtcSignal::Seek(pos_ms)) => {
                                    if let Ok(Some((clamped_ms, target_ticks))) =
                                        perform_seek_on_manager(&manager, pos_ms)
                                    {
                                        worker_shared.apply_seek_update(
                                            sink.as_ref(),
                                            clamped_ms,
                                            target_ticks,
                                        );
                                    }
                                }
                                Err(RecvTimeoutError::Timeout) => break,
                            }
                        }
                    }
                }

                if shutdown {
                    break;
                }
                if !should_refresh {
                    continue;
                }

                if rebind_session {
                    sync_tracked_sessions(&manager, &mut tracked, &tx);
                }

                let active_session = resolve_active_session(&manager);
                let session_changed = match (&active_session_ref, &active_session) {
                    (Some(prev), Some(next)) => prev != next,
                    (None, None) => false,
                    _ => true,
                };
                if session_changed {
                    active_session_ref = active_session.clone();
                    if !rebind_session {
                        sync_tracked_sessions(&manager, &mut tracked, &tx);
                    }
                    refresh_thumb = true;
                }

                let prev_snap = worker_shared
                    .snapshot
                    .lock()
                    .ok()
                    .map(|g| g.clone())
                    .unwrap_or_default();

                let next_snapshot = match active_session {
                    Some(ref session) => read_session_snapshot(
                        session,
                        Some(&prev_snap),
                        refresh_thumb,
                        worker_shared.thumbnail_mode,
                    ),
                    None => CachedMediaSnapshot::default(),
                };

                let track_switched = prev_snap.state.has_session
                    && next_snapshot.state.has_session
                    && !is_same_media_track(&prev_snap.state, &next_snapshot.state);

                update_shared_and_emit(sink.as_ref(), &worker_shared, next_snapshot);

                if track_switched && !from_delayed_resync {
                    let generation = worker_shared
                        .resync_generation
                        .fetch_add(1, Ordering::AcqRel)
                        .wrapping_add(1);
                    let base = Instant::now();
                    pending_resyncs = [
                        Some((
                            generation,
                            base + Duration::from_millis(SMTC_RESYNC_FIRST_DELAY_MS),
                        )),
                        Some((
                            generation,
                            base + Duration::from_millis(SMTC_RESYNC_SECOND_DELAY_MS),
                        )),
                    ];
                }
            }

            detach_all(&manager, cur_token, sessions_token, tracked);
        })
        .ok();

    *worker_guard = handle;
}

pub fn read_live_snapshot_from_smtc() -> MediaState {
    ensure_com_mta();
    let Ok(op) = GlobalSystemMediaTransportControlsSessionManager::RequestAsync() else {
        return MediaState::default();
    };
    let Ok(manager) = op.get() else {
        return MediaState::default();
    };
    let Some(session) = resolve_active_session(&manager) else {
        return MediaState::default();
    };
    read_session_snapshot(&session, None, true, ThumbnailMode::Base64DataUri).state
}

pub fn perform_transport_command(action: &str) -> Result<bool, String> {
    let parsed = MediaAction::from_command_str(action)?;
    ensure_com_mta();
    let manager = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
        .and_then(|op| op.get())
        .map_err(|e| format!("failed to access SMTC session manager: {e}"))?;
    Ok(execute_session_action(&manager, parsed))
}

fn perform_seek_on_manager(
    manager: &GlobalSystemMediaTransportControlsSessionManager,
    position_ms: u64,
) -> Result<Option<(u64, i64)>, String> {
    let Some(session) = resolve_active_session(manager) else {
        return Ok(None);
    };

    let controls_can_seek = session
        .GetPlaybackInfo()
        .ok()
        .and_then(|info| info.Controls().ok())
        .and_then(|controls| controls.IsPlaybackPositionEnabled().ok())
        .unwrap_or(false);
    if !controls_can_seek {
        return Ok(None);
    }

    let Ok(tl) = session.GetTimelineProperties() else {
        return Ok(None);
    };
    let start_100ns = tl.StartTime().ok().map(|t| t.Duration).unwrap_or(0);
    let end_100ns = tl.EndTime().ok().map(|t| t.Duration).unwrap_or(0);
    let duration_secs = ((end_100ns - start_100ns).max(0) as f64) / TICKS_PER_SECOND;
    let duration_ms = secs_to_ms(duration_secs);
    if duration_ms == 0 {
        return Ok(None);
    }

    let clamped_ms = clamp_seek_position_ms(position_ms, duration_ms);
    let target_ticks = compute_seek_target_ticks(clamped_ms, duration_ms, start_100ns)?;
    let changed = session
        .TryChangePlaybackPositionAsync(target_ticks)
        .and_then(|op| op.get())
        .map_err(|e| format!("SMTC seek failed: {e}"))?;

    if changed {
        Ok(Some((clamped_ms, target_ticks)))
    } else {
        Ok(None)
    }
}

pub fn perform_seek_position(position_ms: u64) -> Result<Option<(u64, i64)>, String> {
    ensure_com_mta();
    let manager = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
        .and_then(|op| op.get())
        .map_err(|e| format!("failed to access SMTC session manager: {e}"))?;
    perform_seek_on_manager(&manager, position_ms)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn detect_image_mime_identifies_magic_bytes_and_fallbacks() {
        assert_eq!(
            detect_image_mime(&[0x89, 0x50, 0x4E, 0x47, 0x0D], None),
            "image/png"
        );
        assert_eq!(
            detect_image_mime(&[0xFF, 0xD8, 0xFF, 0xE0], None),
            "image/jpeg"
        );
        assert_eq!(
            detect_image_mime(b"RIFF\x00\x00\x00\x00WEBP", None),
            "image/webp"
        );
        assert_eq!(detect_image_mime(b"GIF89a", None), "image/gif");
        assert_eq!(
            detect_image_mime(b"unknown", Some("image/avif")),
            "image/avif"
        );
        assert_eq!(
            detect_image_mime(b"unknown", Some("application/octet-stream")),
            "image/png"
        );
    }

    #[test]
    fn compute_timeline_secs_handles_extrapolation_and_clamping() {
        const TICKS_PER_SEC: i64 = 10_000_000;
        const BASE_TIME: i64 = 133_000_000_000_000_000;

        let (pos, dur) = compute_timeline_secs(
            0,
            180 * TICKS_PER_SEC,
            30 * TICKS_PER_SEC,
            BASE_TIME,
            BASE_TIME + 5 * TICKS_PER_SEC,
            true,
        );
        assert!((dur - 180.0).abs() < 1e-6);
        assert!((pos - 35.0).abs() < 1e-6);

        let (pos_paused, _) = compute_timeline_secs(
            0,
            180 * TICKS_PER_SEC,
            30 * TICKS_PER_SEC,
            BASE_TIME,
            BASE_TIME + 20 * TICKS_PER_SEC,
            false,
        );
        assert!((pos_paused - 30.0).abs() < 1e-6);

        let (pos_clamped, _) = compute_timeline_secs(
            0,
            60 * TICKS_PER_SEC,
            55 * TICKS_PER_SEC,
            BASE_TIME,
            BASE_TIME + 30 * TICKS_PER_SEC,
            true,
        );
        assert!((pos_clamped - 60.0).abs() < 1e-6);
    }

    #[test]
    fn format_source_app_name_maps_popular_apps_and_clean_executables() {
        let no_shell = |_: &str| None;

        assert_eq!(
            format_source_app_name_with_resolver("Spotify.exe", no_shell),
            Some(String::from("Spotify"))
        );
        assert_eq!(
            format_source_app_name_with_resolver(
                "SpotifyAB.SpotifyMusic_zpdnekdrzrea0!Spotify",
                no_shell
            ),
            Some(String::from("Spotify"))
        );
        assert_eq!(
            format_source_app_name_with_resolver("Chrome.F0DC299D809B", no_shell),
            Some(String::from("Chrome"))
        );
        assert_eq!(
            format_source_app_name_with_resolver("Microsoft.Edge_8wekyb3d8bbwe!MSEdge", no_shell),
            Some(String::from("Edge"))
        );
        assert_eq!(
            format_source_app_name_with_resolver("308046B0AF4A39CB", no_shell),
            Some(String::from("Firefox"))
        );
        assert_eq!(
            format_source_app_name_with_resolver("brave.exe", no_shell),
            Some(String::from("Brave"))
        );
        assert_eq!(
            format_source_app_name_with_resolver("opera.exe", no_shell),
            Some(String::from("Opera"))
        );
        assert_eq!(
            format_source_app_name_with_resolver("Vivaldi.exe", no_shell),
            Some(String::from("Vivaldi"))
        );
        assert_eq!(
            format_source_app_name_with_resolver("Zephium.exe", no_shell),
            Some(String::from("Zephium"))
        );
        assert_eq!(
            format_source_app_name_with_resolver(
                "C:\\Program Files\\VideoLAN\\VLC\\vlc.exe",
                no_shell
            ),
            Some(String::from("VLC"))
        );
        assert_eq!(
            format_source_app_name_with_resolver(
                "Microsoft.ZuneMusic_8wekyb3d8bbwe!Microsoft.ZuneMusic",
                no_shell
            ),
            Some(String::from("Media Player"))
        );
        assert_eq!(
            format_source_app_name_with_resolver("C:\\Apps\\Foobar2000\\foobar2000.exe", no_shell),
            Some(String::from("foobar2000"))
        );
        assert_eq!(format_source_app_name_with_resolver("   ", no_shell), None);
    }

    #[test]
    fn format_source_app_name_resolves_raw_hex_aumid_and_never_leaks_hash() {
        assert!(is_raw_hex_aumid("F0DC299D809B9C88"));
        assert!(is_raw_hex_aumid("F0DC299D809B"));
        assert!(is_raw_hex_aumid("{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}"));
        assert!(!is_raw_hex_aumid("Spotify"));
        assert!(!is_raw_hex_aumid("foobar2000"));

        // Shell lookup succeeds -> return friendly display name.
        assert_eq!(
            format_source_app_name_with_resolver("F0DC299D809B9C88", |_| Some(String::from(
                "Zen Browser"
            ))),
            Some(String::from("Zen Browser"))
        );

        // Shell lookup fails -> clean fallback, never raw hex string.
        assert_eq!(
            format_source_app_name_with_resolver("F0DC299D809B9C88", |_| None),
            Some(String::from("Web Browser"))
        );

        // Shell lookup echoing the raw hex string itself -> still falls back cleanly.
        assert_eq!(
            format_source_app_name_with_resolver("F0DC299D809B9C88", |_| Some(String::from(
                "F0DC299D809B9C88"
            ))),
            Some(String::from("Web Browser"))
        );

        // Hex package ID with `!App` suffix must also resolve cleanly instead of showing "App".
        assert_eq!(
            format_source_app_name_with_resolver("F0DC299D809B9C88!App", |_| None),
            Some(String::from("Web Browser"))
        );
        assert_eq!(
            format_source_app_name_with_resolver("F0DC299D809B9C88!App", |_| Some(String::from(
                "Zen Browser"
            ))),
            Some(String::from("Zen Browser"))
        );
    }

    #[test]
    fn format_mm_ss_and_progress_ratio_handle_edge_cases() {
        assert_eq!(format_mm_ss(0.0), "0:00");
        assert_eq!(format_mm_ss(65.4), "1:05");
        assert_eq!(format_mm_ss(-10.0), "0:00");
        assert_eq!(format_mm_ss(f64::NAN), "0:00");

        assert_eq!(progress_ratio(30.0, 120.0), 0.25);
        assert_eq!(progress_ratio(200.0, 120.0), 1.0);
        assert_eq!(progress_ratio(10.0, 0.0), 0.0);
    }

    #[test]
    fn encode_thumbnail_bytes_downscales_and_enforces_fallback_size_cap() {
        assert_eq!(
            encode_thumbnail_bytes_with_downscaler(&[], None, |_, _| None),
            None
        );

        let large_raw = vec![0xFFu8; 512 * 1024];
        let scaled = encode_thumbnail_bytes_with_downscaler(&large_raw, None, |bytes, max_dim| {
            assert_eq!(bytes.len(), 512 * 1024);
            assert_eq!(max_dim, MEDIA_THUMBNAIL_MAX_DIM);
            Some(String::from("data:image/png;base64,scaled"))
        });
        assert_eq!(scaled.as_deref(), Some("data:image/png;base64,scaled"));

        let small_png = vec![0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
        let fallback = encode_thumbnail_bytes_with_downscaler(&small_png, None, |_, _| None);
        assert!(fallback
            .as_deref()
            .is_some_and(|u| u.starts_with("data:image/png;base64,")));

        let oversized_raw = vec![0xFFu8; MAX_THUMBNAIL_FALLBACK_BYTES + 1];
        assert_eq!(
            encode_thumbnail_bytes_with_downscaler(&oversized_raw, Some("image/jpeg"), |_, _| None),
            None
        );
    }

    #[test]
    fn sanitize_media_state_clears_thumbnail_when_no_session() {
        let stale = MediaState {
            has_session: false,
            is_playing: false,
            title: String::from("Old Track"),
            artist: String::from("Artist"),
            album: None,
            thumbnail_base64: Some(String::from("data:image/png;base64,stale")),
            position_secs: 10.0,
            duration_secs: 100.0,
            position_ms: 10_000,
            duration_ms: 100_000,
            can_seek: true,
            source_app: Some(String::from("Spotify")),
        };
        let cleaned = sanitize_media_state(stale);
        assert!(!cleaned.has_session);
        assert!(!cleaned.is_playing);
        assert!(cleaned.title.is_empty());
        assert!(cleaned.artist.is_empty());
        assert_eq!(cleaned.album, None);
        assert_eq!(cleaned.source_app, None);
        assert_eq!(cleaned.thumbnail_base64, None);

        let active = MediaState {
            has_session: true,
            thumbnail_base64: Some(String::from("data:image/png;base64,live")),
            ..MediaState::default()
        };
        assert_eq!(
            sanitize_media_state(active).thumbnail_base64.as_deref(),
            Some("data:image/png;base64,live")
        );
    }

    #[test]
    fn seek_position_clamping_and_100ns_tick_conversion_are_overflow_safe() {
        assert_eq!(clamp_seek_position_ms(45_000, 180_000), 45_000);
        assert_eq!(clamp_seek_position_ms(250_000, 180_000), 180_000);
        assert_eq!(clamp_seek_position_ms(45_000, 0), 45_000);

        assert_eq!(ms_to_windows_ticks(0), Ok(0));
        assert_eq!(ms_to_windows_ticks(1_500), Ok(15_000_000));
        assert!(ms_to_windows_ticks(u64::MAX).is_err());

        assert_eq!(
            compute_seek_target_ticks(20_000, 120_000, 5_000 * 10_000),
            Ok((20_000 + 5_000) * 10_000)
        );
        assert_eq!(
            compute_seek_target_ticks(999_000, 120_000, 0),
            Ok(120_000 * 10_000)
        );
    }

    #[test]
    fn track_change_detection_invalidates_stale_thumbnail_and_timeline_and_clamps_position() {
        let track_a = MediaState {
            has_session: true,
            is_playing: true,
            title: String::from("Song A"),
            artist: String::from("Artist A"),
            album: Some(String::from("Album A")),
            thumbnail_base64: Some(String::from("data:image/png;base64,coverA")),
            position_secs: 95.0,
            duration_secs: 180.0,
            position_ms: 95_000,
            duration_ms: 180_000,
            can_seek: true,
            source_app: Some(String::from("Spotify")),
        };
        let track_b = MediaState {
            title: String::from("Song B"),
            ..track_a.clone()
        };

        assert!(is_same_media_track(&track_a, &track_a));
        assert!(!is_same_media_track(&track_a, &track_b));

        let invalidated = invalidate_stale_media_on_skip(track_a);
        assert!(invalidated.has_session);
        assert_eq!(invalidated.thumbnail_base64, None);
        assert_eq!(invalidated.position_ms, 0);
        assert_eq!(invalidated.duration_ms, 0);
        assert_eq!(invalidated.position_secs, 0.0);
        assert_eq!(invalidated.duration_secs, 0.0);
        assert!(!invalidated.can_seek);

        assert!(should_refresh_thumbnail(true, true, true));
        assert!(should_refresh_thumbnail(false, false, true));
        assert!(should_refresh_thumbnail(false, true, false));
        assert!(!should_refresh_thumbnail(false, true, true));

        let over_pos = MediaState {
            has_session: true,
            position_ms: 250_000,
            duration_ms: 180_000,
            position_secs: 250.0,
            duration_secs: 180.0,
            ..MediaState::default()
        };
        let clamped = sanitize_media_state(over_pos);
        assert_eq!(clamped.position_ms, 180_000);
        assert!((clamped.position_secs - 180.0).abs() < 1e-6);
    }

    #[test]
    fn native_rgba_thumbnail_clears_when_session_ends_or_skips() {
        struct NoopSink;
        impl ShellEventSink for NoopSink {
            fn emit(&self, _event: ShellEvent) {}
        }

        let shared = MediaSharedState::new_native_rgba(112);
        let track_key = build_media_track_key(Some("Spotify"), "Track", "Artist", None);
        let thumb = Arc::new(MediaThumbnailRgba {
            track_key: track_key.clone(),
            width: 4,
            height: 4,
            bytes: vec![255; 64],
        });

        update_shared_and_emit(
            &NoopSink,
            &shared,
            CachedMediaSnapshot {
                state: MediaState {
                    has_session: true,
                    title: String::from("Track"),
                    artist: String::from("Artist"),
                    source_app: Some(String::from("Spotify")),
                    ..MediaState::default()
                },
                timeline: None,
                thumbnail_rgba: Some(thumb),
            },
        );
        assert_eq!(
            shared
                .current_thumbnail_rgba()
                .as_ref()
                .map(|t| t.track_key.as_str()),
            Some(track_key.as_str())
        );

        invalidate_and_resync_after_skip(&shared, &NoopSink);
        assert!(shared.current_thumbnail_rgba().is_none());

        update_shared_and_emit(&NoopSink, &shared, CachedMediaSnapshot::default());
        assert!(shared.current_thumbnail_rgba().is_none());
        assert!(!shared.current_state().has_session);
        assert!(shared.current_state().title.is_empty());
    }

    #[test]
    fn smtc_stopped_closed_and_empty_paused_sessions_are_treated_as_inactive() {
        assert!(!is_live_smtc_session(
            SmtcPlaybackKind::Stopped,
            "Old Track",
            "Artist",
            Some("Album")
        ));
        assert!(!is_live_smtc_session(
            SmtcPlaybackKind::Closed,
            "Old Track",
            "Artist",
            None
        ));
        assert!(!is_live_smtc_session(
            SmtcPlaybackKind::Paused,
            "   ",
            "",
            None
        ));
        assert!(!is_live_smtc_session(
            SmtcPlaybackKind::Opened,
            "",
            "",
            None
        ));
        assert!(is_live_smtc_session(
            SmtcPlaybackKind::Paused,
            "Paused Song",
            "",
            None
        ));
        assert!(is_live_smtc_session(
            SmtcPlaybackKind::Playing,
            "",
            "",
            None
        ));
        assert!(is_live_smtc_session(
            SmtcPlaybackKind::Changing,
            "",
            "",
            None
        ));
    }

    #[test]
    fn select_best_smtc_candidate_prefers_playing_over_paused_current_session() {
        let candidates = [
            SmtcSessionCandidate {
                status: SmtcPlaybackKind::Paused,
                is_current: true,
                has_title: true,
                has_artist: true,
                has_album: true,
            },
            SmtcSessionCandidate {
                status: SmtcPlaybackKind::Playing,
                is_current: false,
                has_title: true,
                has_artist: false,
                has_album: false,
            },
        ];
        assert_eq!(select_best_smtc_candidate(&candidates), Some(1));
    }

    #[test]
    fn select_best_smtc_candidate_ranks_playing_changing_live_paused_and_ignores_dead() {
        // Two playing sessions: prefer current session, else richer metadata.
        let both_playing = [
            SmtcSessionCandidate {
                status: SmtcPlaybackKind::Playing,
                is_current: false,
                has_title: true,
                has_artist: true,
                has_album: true,
            },
            SmtcSessionCandidate {
                status: SmtcPlaybackKind::Playing,
                is_current: true,
                has_title: true,
                has_artist: false,
                has_album: false,
            },
        ];
        assert_eq!(select_best_smtc_candidate(&both_playing), Some(1));

        // Changing beats live Paused even if Paused is current.
        let changing_vs_paused = [
            SmtcSessionCandidate {
                status: SmtcPlaybackKind::Paused,
                is_current: true,
                has_title: true,
                has_artist: true,
                has_album: false,
            },
            SmtcSessionCandidate {
                status: SmtcPlaybackKind::Changing,
                is_current: false,
                has_title: false,
                has_artist: false,
                has_album: false,
            },
        ];
        assert_eq!(select_best_smtc_candidate(&changing_vs_paused), Some(1));

        // Empty Paused current session must not shadow a live Paused secondary session.
        let empty_paused_vs_live_paused = [
            SmtcSessionCandidate {
                status: SmtcPlaybackKind::Paused,
                is_current: true,
                has_title: false,
                has_artist: false,
                has_album: false,
            },
            SmtcSessionCandidate {
                status: SmtcPlaybackKind::Paused,
                is_current: false,
                has_title: true,
                has_artist: false,
                has_album: false,
            },
        ];
        assert_eq!(
            select_best_smtc_candidate(&empty_paused_vs_live_paused),
            Some(1)
        );

        // Stopped/Closed/empty Opened return None.
        let dead = [
            SmtcSessionCandidate {
                status: SmtcPlaybackKind::Stopped,
                is_current: true,
                has_title: true,
                has_artist: true,
                has_album: true,
            },
            SmtcSessionCandidate {
                status: SmtcPlaybackKind::Closed,
                is_current: false,
                has_title: true,
                has_artist: true,
                has_album: false,
            },
            SmtcSessionCandidate {
                status: SmtcPlaybackKind::Opened,
                is_current: false,
                has_title: false,
                has_artist: false,
                has_album: false,
            },
        ];
        assert_eq!(select_best_smtc_candidate(&dead), None);
    }
}

use std::collections::HashMap;
use std::path::Path;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use windows::core::{PCWSTR, PWSTR};
use windows::Foundation::{EventRegistrationToken, TypedEventHandler};
use windows::Media::Control::{
    GlobalSystemMediaTransportControlsSession,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus, MediaPropertiesChangedEventArgs,
    PlaybackInfoChangedEventArgs, TimelinePropertiesChangedEventArgs,
};
use windows::Win32::System::Com::{
    CoInitializeEx, CoTaskMemFree, CoUninitialize, COINIT_MULTITHREADED,
};
use windows::Win32::UI::Shell::{IShellItem2, SHCreateItemFromParsingName, SIGDN_NORMALDISPLAY};

use crate::events::{ShellEvent, ShellEventSink};
use crate::models::MediaState;
use crate::os::wic;

use super::watcher::now_filetime_100ns;
use super::{
    AUMID_DISPLAY_CACHE, AUMID_LOOKUP_CACHE_LIMIT, PKEY_ITEM_NAME_DISPLAY, TICKS_PER_MILLISECOND,
    TICKS_PER_SECOND, UNIX_EPOCH_FILETIME_100NS,
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SmtcPlaybackKind {
    Closed,
    Opened,
    Changing,
    Stopped,
    Playing,
    Paused,
}

pub(super) fn playback_status_to_kind(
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
pub(super) enum ThumbnailMode {
    Disabled,
    Base64DataUri,
    RawRgba(u32),
}

#[derive(Debug, Clone, Copy)]
pub(super) enum SmtcSignal {
    SessionChanged,
    MediaPropertiesChanged,
    PlaybackOrTimelineChanged,
    ScheduleDelayedResync { generation: u64 },
    Action(MediaAction),
    Seek(u64),
    Shutdown,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct TimelineAnchor {
    pub(super) start_100ns: i64,
    pub(super) end_100ns: i64,
    pub(super) pos_100ns: i64,
    pub(super) last_updated_100ns: i64,
    pub(super) is_playing: bool,
}

#[derive(Default, Clone)]
pub(super) struct CachedMediaSnapshot {
    pub(super) state: MediaState,
    pub(super) timeline: Option<TimelineAnchor>,
    pub(super) thumbnail_rgba: Option<Arc<MediaThumbnailRgba>>,
}

pub struct MediaSharedState {
    pub(super) thumbnail_mode: ThumbnailMode,
    pub(super) ready: AtomicBool,
    pub(super) snapshot: Mutex<CachedMediaSnapshot>,
    pub(super) signal_tx: Mutex<Option<Sender<SmtcSignal>>>,
    pub(super) worker: Mutex<Option<JoinHandle<()>>>,
    pub(super) resync_generation: AtomicU64,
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

    pub(super) fn with_thumbnail_mode(thumbnail_mode: ThumbnailMode) -> Self {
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

pub(super) struct ComMtaGuard(bool);

impl ComMtaGuard {
    pub(super) fn init() -> Self {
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

pub(super) struct TrackedSession {
    pub(super) session: GlobalSystemMediaTransportControlsSession,
    pub(super) media_token: EventRegistrationToken,
    pub(super) playback_token: EventRegistrationToken,
    pub(super) timeline_token: EventRegistrationToken,
}

impl TrackedSession {
    pub(super) fn attach(
        session: GlobalSystemMediaTransportControlsSession,
        tx: &Sender<SmtcSignal>,
    ) -> Self {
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

    pub(super) fn detach(self) {
        let _ = self.session.RemoveMediaPropertiesChanged(self.media_token);
        let _ = self.session.RemovePlaybackInfoChanged(self.playback_token);
        let _ = self
            .session
            .RemoveTimelinePropertiesChanged(self.timeline_token);
    }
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

pub(super) fn secs_to_ms(secs: f64) -> u64 {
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

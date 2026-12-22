use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use base64::engine::general_purpose::STANDARD as BASE64_STANDARD;
use base64::Engine as _;
use tauri::{AppHandle, Emitter, Manager};
use tokio::sync::mpsc::{unbounded_channel, UnboundedSender};
use windows::Foundation::{EventRegistrationToken, TypedEventHandler};
use windows::Media::Control::{
    CurrentSessionChangedEventArgs, GlobalSystemMediaTransportControlsSession,
    GlobalSystemMediaTransportControlsSessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus, MediaPropertiesChangedEventArgs,
    PlaybackInfoChangedEventArgs, SessionsChangedEventArgs, TimelinePropertiesChangedEventArgs,
};
use windows::Storage::Streams::DataReader;
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};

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
const SMTC_RESYNC_SECOND_DELTA_MS: u64 = 600;

#[derive(Debug, Clone, Copy)]
#[allow(clippy::enum_variant_names)]
enum SmtcSignal {
    SessionChanged,
    MediaPropertiesChanged,
    PlaybackOrTimelineChanged,
    DelayedResync { generation: u64 },
}

#[derive(Debug, Clone, Copy)]
struct TimelineAnchor {
    start_100ns: i64,
    end_100ns: i64,
    pos_100ns: i64,
    last_updated_100ns: i64,
    is_playing: bool,
}

#[derive(Default)]
pub struct MediaSharedState {
    ready: AtomicBool,
    snapshot: Mutex<CachedMediaSnapshot>,
    signal_tx: Mutex<Option<UnboundedSender<SmtcSignal>>>,
    resync_generation: AtomicU64,
}

#[derive(Default, Clone)]
struct CachedMediaSnapshot {
    state: MediaState,
    timeline: Option<TimelineAnchor>,
}

struct TrackedSession {
    session: GlobalSystemMediaTransportControlsSession,
    media_token: EventRegistrationToken,
    playback_token: EventRegistrationToken,
    timeline_token: EventRegistrationToken,
}

impl TrackedSession {
    fn attach(
        session: GlobalSystemMediaTransportControlsSession,
        tx: &UnboundedSender<SmtcSignal>,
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

/// Returns true when two active `MediaState` snapshots represent the exact same track.
pub fn is_same_media_track(prev: &MediaState, next: &MediaState) -> bool {
    prev.has_session
        && next.has_session
        && prev.title == next.title
        && prev.artist == next.artist
        && prev.album == next.album
        && prev.source_app == next.source_app
}

/// Immediately clears stale thumbnail and timeline fields after a skip command
/// so the UI never displays the previous track's cover art or progress bar.
pub fn invalidate_stale_media_on_skip(mut state: MediaState) -> MediaState {
    state.thumbnail_base64 = None;
    state.position_secs = 0.0;
    state.duration_secs = 0.0;
    state.position_ms = 0;
    state.duration_ms = 0;
    state.can_seek = false;
    state
}

/// Decides whether SMTC thumbnail bytes should be re-read on a snapshot refresh.
pub fn should_refresh_thumbnail(
    refresh_requested: bool,
    same_track: bool,
    prev_has_thumbnail: bool,
) -> bool {
    refresh_requested || !same_track || !prev_has_thumbnail
}

/// Ensures inactive media sessions never retain album art payloads or stale seek state,
/// and active sessions always clamp `position_ms <= duration_ms`.
pub fn sanitize_media_state(mut state: MediaState) -> MediaState {
    if !state.has_session {
        state.thumbnail_base64 = None;
        state.can_seek = false;
        state.position_ms = 0;
        state.duration_ms = 0;
        state.position_secs = 0.0;
        state.duration_secs = 0.0;
        return state;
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

pub fn format_source_app_name(raw_aumid: &str) -> Option<String> {
    let trimmed = raw_aumid.trim();
    if trimmed.is_empty() {
        return None;
    }
    let after_bang = trimmed.rsplit('!').next().unwrap_or(trimmed).trim();
    let without_exe = after_bang
        .strip_suffix(".exe")
        .or_else(|| after_bang.strip_suffix(".EXE"))
        .unwrap_or(after_bang)
        .trim();
    if without_exe.is_empty() {
        None
    } else {
        Some(without_exe.to_string())
    }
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

fn resolve_active_session(
    manager: &GlobalSystemMediaTransportControlsSessionManager,
) -> Option<GlobalSystemMediaTransportControlsSession> {
    if let Ok(current) = manager.GetCurrentSession() {
        return Some(current);
    }
    let sessions = manager.GetSessions().ok()?;
    let count = sessions.Size().ok()?;
    let mut fallback: Option<GlobalSystemMediaTransportControlsSession> = None;
    for idx in 0..count {
        let Ok(candidate) = sessions.GetAt(idx) else {
            continue;
        };
        if let Ok(info) = candidate.GetPlaybackInfo() {
            if let Ok(status) = info.PlaybackStatus() {
                if status == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing {
                    return Some(candidate);
                }
                if fallback.is_none()
                    && status != GlobalSystemMediaTransportControlsSessionPlaybackStatus::Closed
                {
                    fallback = Some(candidate);
                }
            }
        }
    }
    fallback
}

fn read_thumbnail_data_uri(
    props: &windows::Media::Control::GlobalSystemMediaTransportControlsSessionMediaProperties,
) -> Option<String> {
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

    encode_thumbnail_bytes_with_downscaler(
        &bytes,
        Some(&content_type),
        wic::image_bytes_to_thumbnail_data_uri,
    )
}

fn read_session_snapshot(
    session: &GlobalSystemMediaTransportControlsSession,
    previous: Option<&MediaState>,
    refresh_thumbnail: bool,
) -> CachedMediaSnapshot {
    let source_app = session
        .SourceAppUserModelId()
        .ok()
        .and_then(|s| format_source_app_name(&s.to_string()));

    let playback_info = session.GetPlaybackInfo().ok();
    let is_playing = playback_info
        .as_ref()
        .and_then(|info| info.PlaybackStatus().ok())
        .map(|status| status == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing)
        .unwrap_or(false);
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

    let same_track = previous.is_some_and(|prev| {
        prev.has_session
            && prev.title == title
            && prev.artist == artist
            && prev.album == album
            && prev.source_app == source_app
    });
    let prev_has_thumbnail = previous.is_some_and(|prev| prev.thumbnail_base64.is_some());

    let thumbnail_base64 =
        if !should_refresh_thumbnail(refresh_thumbnail, same_track, prev_has_thumbnail) {
            previous.and_then(|p| p.thumbnail_base64.clone())
        } else if let Some(ref p) = props {
            read_thumbnail_data_uri(p)
        } else {
            None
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

    CachedMediaSnapshot { state, timeline }
}

fn update_shared_and_emit(
    app: &AppHandle,
    shared: &Arc<MediaSharedState>,
    mut next: CachedMediaSnapshot,
) {
    next.state = sanitize_media_state(next.state);
    let mut should_emit = false;
    if let Ok(mut guard) = shared.snapshot.lock() {
        if guard.state != next.state {
            should_emit = true;
        }
        *guard = next.clone();
    }
    shared.ready.store(true, Ordering::Release);

    if should_emit {
        let _ = app.emit(MEDIA_CHANGED_EVENT, &next.state);
    }
}

/// Schedules a coalesced, generational 2-shot follow-up SMTC re-read (300ms and 900ms)
/// to capture late-arriving cover art and timeline updates from players like Chrome/Spotify.
fn schedule_delayed_resync(shared: &Arc<MediaSharedState>) {
    let generation = shared
        .resync_generation
        .fetch_add(1, Ordering::AcqRel)
        .wrapping_add(1);
    let shared_clone = Arc::clone(shared);

    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_millis(SMTC_RESYNC_FIRST_DELAY_MS)).await;
        if shared_clone.resync_generation.load(Ordering::Acquire) != generation {
            return;
        }
        if let Ok(guard) = shared_clone.signal_tx.lock() {
            if let Some(ref tx) = *guard {
                let _ = tx.send(SmtcSignal::DelayedResync { generation });
            }
        }

        tokio::time::sleep(Duration::from_millis(SMTC_RESYNC_SECOND_DELTA_MS)).await;
        if shared_clone.resync_generation.load(Ordering::Acquire) != generation {
            return;
        }
        if let Ok(guard) = shared_clone.signal_tx.lock() {
            if let Some(ref tx) = *guard {
                let _ = tx.send(SmtcSignal::DelayedResync { generation });
            }
        }
    });
}

fn invalidate_and_resync_after_skip(app: &AppHandle) {
    let Some(shared) = app.try_state::<Arc<MediaSharedState>>() else {
        return;
    };
    let shared = Arc::clone(&shared);
    let invalidated_state = if let Ok(mut guard) = shared.snapshot.lock() {
        if guard.state.has_session {
            guard.state = sanitize_media_state(invalidate_stale_media_on_skip(guard.state.clone()));
            guard.timeline = None;
            Some(guard.state.clone())
        } else {
            None
        }
    } else {
        None
    };

    if let Some(state) = invalidated_state {
        let _ = app.emit(MEDIA_CHANGED_EVENT, &state);
    }
    schedule_delayed_resync(&shared);
}

/// Starts the event-driven WinRT SMTC watcher thread (zero tight polling).
pub fn start_media_watcher(app: &AppHandle) {
    let shared = app
        .try_state::<Arc<MediaSharedState>>()
        .map(|s| Arc::clone(&s))
        .unwrap_or_else(|| Arc::new(MediaSharedState::default()));

    let app_handle = app.clone();
    let _ = std::thread::Builder::new()
        .name(String::from("limzshell-smtc"))
        .spawn(move || {
            ensure_com_mta();

            let mut manager: Option<GlobalSystemMediaTransportControlsSessionManager> = None;
            for attempt in 0..4 {
                if let Ok(op) = GlobalSystemMediaTransportControlsSessionManager::RequestAsync() {
                    if let Ok(mgr) = op.get() {
                        manager = Some(mgr);
                        break;
                    }
                }
                if attempt < 3 {
                    std::thread::sleep(Duration::from_millis(400));
                }
            }

            let Some(manager) = manager else {
                shared.ready.store(true, Ordering::Release);
                return;
            };

            let (tx, mut rx) = unbounded_channel::<SmtcSignal>();
            if let Ok(mut tx_guard) = shared.signal_tx.lock() {
                *tx_guard = Some(tx.clone());
            }

            let tx_cur = tx.clone();
            let _cur_token = manager.CurrentSessionChanged(&TypedEventHandler::<
                GlobalSystemMediaTransportControlsSessionManager,
                CurrentSessionChangedEventArgs,
            >::new(move |_, _| {
                let _ = tx_cur.send(SmtcSignal::SessionChanged);
                Ok(())
            }));

            let tx_sessions = tx.clone();
            let _sessions_token = manager.SessionsChanged(&TypedEventHandler::<
                GlobalSystemMediaTransportControlsSessionManager,
                SessionsChangedEventArgs,
            >::new(move |_, _| {
                let _ = tx_sessions.send(SmtcSignal::SessionChanged);
                Ok(())
            }));

            let mut tracked: Option<TrackedSession> = None;

            // Initial sync on startup.
            let initial_session = resolve_active_session(&manager);
            if let Some(session) = initial_session {
                tracked = Some(TrackedSession::attach(session.clone(), &tx));
                let snap = read_session_snapshot(&session, None, true);
                update_shared_and_emit(&app_handle, &shared, snap);
            } else {
                shared.ready.store(true, Ordering::Release);
            }

            // Event-driven loop: blocks until SMTC notifies of session/media/playback changes.
            while let Some(first_signal) = rx.blocking_recv() {
                let current_gen = shared.resync_generation.load(Ordering::Acquire);
                if let SmtcSignal::DelayedResync { generation } = first_signal {
                    if generation != current_gen {
                        continue;
                    }
                } else {
                    std::thread::sleep(Duration::from_millis(SMTC_DEBOUNCE_MS));
                }

                let mut rebind_session = matches!(first_signal, SmtcSignal::SessionChanged);
                let mut refresh_thumb = matches!(
                    first_signal,
                    SmtcSignal::SessionChanged
                        | SmtcSignal::MediaPropertiesChanged
                        | SmtcSignal::DelayedResync { .. }
                );
                let mut from_delayed_resync =
                    matches!(first_signal, SmtcSignal::DelayedResync { .. });

                while let Ok(sig) = rx.try_recv() {
                    match sig {
                        SmtcSignal::SessionChanged => {
                            rebind_session = true;
                            refresh_thumb = true;
                            from_delayed_resync = false;
                        }
                        SmtcSignal::MediaPropertiesChanged => {
                            refresh_thumb = true;
                            from_delayed_resync = false;
                        }
                        SmtcSignal::PlaybackOrTimelineChanged => {
                            from_delayed_resync = false;
                        }
                        SmtcSignal::DelayedResync { generation } => {
                            if generation == shared.resync_generation.load(Ordering::Acquire) {
                                refresh_thumb = true;
                            }
                        }
                    }
                }

                let active_session = resolve_active_session(&manager);
                let session_changed = match (&tracked, &active_session) {
                    (Some(t), Some(s)) => &t.session != s,
                    (None, None) => false,
                    _ => true,
                };

                if rebind_session || session_changed {
                    if let Some(old) = tracked.take() {
                        old.detach();
                    }
                    if let Some(ref next_session) = active_session {
                        tracked = Some(TrackedSession::attach(next_session.clone(), &tx));
                        refresh_thumb = true;
                    }
                }

                let prev_state = shared
                    .snapshot
                    .lock()
                    .ok()
                    .map(|g| g.state.clone())
                    .unwrap_or_default();

                let next_snapshot = match active_session {
                    Some(ref session) => {
                        read_session_snapshot(session, Some(&prev_state), refresh_thumb)
                    }
                    None => CachedMediaSnapshot::default(),
                };

                let track_switched = prev_state.has_session
                    && next_snapshot.state.has_session
                    && !is_same_media_track(&prev_state, &next_snapshot.state);

                update_shared_and_emit(&app_handle, &shared, next_snapshot);

                if track_switched && !from_delayed_resync {
                    schedule_delayed_resync(&shared);
                }
            }
        });
}

fn read_live_snapshot_from_smtc() -> MediaState {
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
    read_session_snapshot(&session, None, true).state
}

fn perform_transport_command(action: &str) -> Result<bool, String> {
    ensure_com_mta();
    let manager = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
        .and_then(|op| op.get())
        .map_err(|e| format!("failed to access SMTC session manager: {e}"))?;

    let Some(session) = resolve_active_session(&manager) else {
        return Ok(false);
    };

    let executed = match action {
        "play_pause" => {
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
        "next" => session
            .TrySkipNextAsync()
            .and_then(|op| op.get())
            .unwrap_or(false),
        "previous" => session
            .TrySkipPreviousAsync()
            .and_then(|op| op.get())
            .unwrap_or(false),
        other => return Err(format!("Unsupported media control action: {other}")),
    };

    Ok(executed)
}

fn perform_seek_position(position_ms: u64) -> Result<Option<(u64, i64)>, String> {
    ensure_com_mta();
    let manager = GlobalSystemMediaTransportControlsSessionManager::RequestAsync()
        .and_then(|op| op.get())
        .map_err(|e| format!("failed to access SMTC session manager: {e}"))?;

    let Some(session) = resolve_active_session(&manager) else {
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

/// Retrieves the active WinRT SMTC media session state.
#[tauri::command]
pub async fn get_current_media(app: AppHandle) -> Result<MediaState, String> {
    if let Some(shared) = app.try_state::<Arc<MediaSharedState>>() {
        if shared.ready.load(Ordering::Acquire) {
            if let Ok(guard) = shared.snapshot.lock() {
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
                return Ok(state);
            }
        }
    }

    tokio::task::spawn_blocking(read_live_snapshot_from_smtc)
        .await
        .map_err(|e| format!("media snapshot task failed: {e}"))
}

/// Seeks the active SMTC media session to `position_ms` (clamped to `[0, duration_ms]`).
#[tauri::command]
pub async fn seek_media_position(app: AppHandle, position_ms: u64) -> Result<(), String> {
    let applied = tokio::task::spawn_blocking(move || perform_seek_position(position_ms))
        .await
        .map_err(|e| format!("media seek task failed: {e}"))??;

    if let Some((clamped_ms, target_ticks)) = applied {
        if let Some(shared) = app.try_state::<Arc<MediaSharedState>>() {
            let mut next_state: Option<MediaState> = None;
            if let Ok(mut guard) = shared.snapshot.lock() {
                guard.state.position_ms = clamped_ms;
                guard.state.position_secs = (clamped_ms as f64) / 1000.0;
                if let Some(ref mut anchor) = guard.timeline {
                    anchor.pos_100ns = target_ticks;
                    anchor.last_updated_100ns = now_filetime_100ns();
                }
                next_state = Some(guard.state.clone());
            }
            if let Some(state) = next_state {
                let _ = app.emit(MEDIA_CHANGED_EVENT, &state);
            }
        }
    }

    Ok(())
}

/// Toggles play/pause on the active Windows SMTC media session.
#[tauri::command]
pub async fn media_play_pause() -> Result<bool, String> {
    tokio::task::spawn_blocking(|| perform_transport_command("play_pause"))
        .await
        .map_err(|e| format!("media play/pause task failed: {e}"))?
}

/// Skips to the next track on the active Windows SMTC media session.
#[tauri::command]
pub async fn media_next(app: AppHandle) -> Result<bool, String> {
    let executed = tokio::task::spawn_blocking(|| perform_transport_command("next"))
        .await
        .map_err(|e| format!("media next task failed: {e}"))??;
    if executed {
        invalidate_and_resync_after_skip(&app);
    }
    Ok(executed)
}

/// Skips to the previous track on the active Windows SMTC media session.
#[tauri::command]
pub async fn media_previous(app: AppHandle) -> Result<bool, String> {
    let executed = tokio::task::spawn_blocking(|| perform_transport_command("previous"))
        .await
        .map_err(|e| format!("media previous task failed: {e}"))??;
    if executed {
        invalidate_and_resync_after_skip(&app);
    }
    Ok(executed)
}

/// Alias command preserved for Phase 0 IPC compatibility (`get_current_media`).
#[tauri::command]
pub async fn get_media_state(app: AppHandle) -> Result<MediaState, String> {
    get_current_media(app).await
}

/// Dispatches transport control action (`play_pause`, `next`, `previous`) to SMTC.
#[tauri::command]
pub async fn media_control(app: AppHandle, action: String) -> Result<bool, String> {
    let is_skip = action == "next" || action == "previous";
    let executed = tokio::task::spawn_blocking(move || perform_transport_command(&action))
        .await
        .map_err(|e| format!("media control task failed: {e}"))??;
    if executed && is_skip {
        invalidate_and_resync_after_skip(&app);
    }
    Ok(executed)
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
    fn format_source_app_name_cleans_exe_and_aumid() {
        assert_eq!(
            format_source_app_name("Spotify.exe"),
            Some(String::from("Spotify"))
        );
        assert_eq!(
            format_source_app_name("Microsoft.Edge_8wekyb3d8bbwe!MSEdge"),
            Some(String::from("MSEdge"))
        );
        assert_eq!(format_source_app_name("   "), None);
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

        // Safe fallback when WIC fails on small image (<= 256 KB).
        let small_png = vec![0x89, 0x50, 0x4E, 0x47, 0x0D, 0x0A, 0x1A, 0x0A];
        let fallback = encode_thumbnail_bytes_with_downscaler(&small_png, None, |_, _| None);
        assert!(fallback
            .as_deref()
            .is_some_and(|u| u.starts_with("data:image/png;base64,")));

        // Oversized raw blob (> 256 KB) must be dropped when WIC decode fails.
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

        // Skip invalidation must drop stale cover art and old timeline immediately.
        let invalidated = invalidate_stale_media_on_skip(track_a.clone());
        assert!(invalidated.has_session);
        assert_eq!(invalidated.thumbnail_base64, None);
        assert_eq!(invalidated.position_ms, 0);
        assert_eq!(invalidated.duration_ms, 0);
        assert_eq!(invalidated.position_secs, 0.0);
        assert_eq!(invalidated.duration_secs, 0.0);
        assert!(!invalidated.can_seek);

        // Thumbnail refresh must run on explicit refresh, track change, or missing previous cover.
        assert!(should_refresh_thumbnail(true, true, true));
        assert!(should_refresh_thumbnail(false, false, true));
        assert!(should_refresh_thumbnail(false, true, false));
        assert!(!should_refresh_thumbnail(false, true, true));

        // sanitize_media_state must clamp position_ms <= duration_ms whenever duration_ms > 0.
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
}

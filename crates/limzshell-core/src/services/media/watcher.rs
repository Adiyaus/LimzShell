use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use windows::Foundation::{EventRegistrationToken, TypedEventHandler};
use windows::Media::Control::{
    CurrentSessionChangedEventArgs, GlobalSystemMediaTransportControlsSession,
    GlobalSystemMediaTransportControlsSessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus, SessionsChangedEventArgs,
};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};

use crate::events::{ShellEvent, ShellEventSink};
use crate::models::MediaState;

use super::thumbnail::{read_thumbnail_data_uri, read_thumbnail_rgba};
use super::types::{
    build_media_track_key, clamp_seek_position_ms, compute_seek_target_ticks,
    compute_timeline_secs, format_source_app_name, invalidate_stale_media_on_skip,
    is_live_smtc_session, is_same_media_track, playback_status_to_kind, sanitize_media_state,
    secs_to_ms, should_refresh_thumbnail, CachedMediaSnapshot, ComMtaGuard, MediaAction,
    MediaSharedState, SmtcPlaybackKind, SmtcSignal, ThumbnailMode, TimelineAnchor, TrackedSession,
};
use super::{
    SMTC_DEBOUNCE_MS, SMTC_INIT_BACKOFF_INITIAL_MS, SMTC_INIT_BACKOFF_MAX_MS,
    SMTC_RECONCILE_INTERVAL, SMTC_RESYNC_FIRST_DELAY_MS, SMTC_RESYNC_SECOND_DELAY_MS,
    TICKS_PER_SECOND,
};

pub(super) fn now_filetime_100ns() -> i64 {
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

pub(super) fn update_shared_and_emit(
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

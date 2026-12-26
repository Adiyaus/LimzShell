use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use windows::Foundation::{EventRegistrationToken, TypedEventHandler};
use windows::Media::Control::{
    CurrentSessionChangedEventArgs, GlobalSystemMediaTransportControlsSession,
    GlobalSystemMediaTransportControlsSessionManager,
    GlobalSystemMediaTransportControlsSessionPlaybackStatus, MediaPropertiesChangedEventArgs,
    PlaybackInfoChangedEventArgs, SessionsChangedEventArgs, TimelinePropertiesChangedEventArgs,
};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::System::Com::{CoInitializeEx, CoUninitialize, COINIT_MULTITHREADED};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

pub const WM_APP_MEDIA_UPDATED: u32 = WM_APP + 1;

const TICKS_PER_SECOND: f64 = 10_000_000.0;
const UNIX_EPOCH_FILETIME_100NS: i64 = 116_444_736_000_000_000;
const SMTC_DEBOUNCE_MS: u64 = 45;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MediaAction {
    PlayPause,
    Next,
    Previous,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct MediaSnapshot {
    pub has_session: bool,
    pub is_playing: bool,
    pub title: String,
    pub artist: String,
    pub source_app: Option<String>,
    pub has_timeline: bool,
    pub start_100ns: i64,
    pub end_100ns: i64,
    pub pos_100ns: i64,
    pub last_updated_100ns: i64,
}

impl MediaSnapshot {
    pub fn live_timeline_secs(&self) -> (f64, f64) {
        if !self.has_session || !self.has_timeline {
            return (0.0, 0.0);
        }
        compute_timeline_secs(
            self.start_100ns,
            self.end_100ns,
            self.pos_100ns,
            self.last_updated_100ns,
            now_filetime_100ns(),
            self.is_playing,
        )
    }
}

enum WorkerSignal {
    SessionChanged,
    MediaOrPlaybackChanged,
    Action(MediaAction),
    Shutdown,
}

struct ComMtaGuard {
    should_uninit: bool,
}

impl ComMtaGuard {
    fn init() -> Self {
        let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
        Self {
            should_uninit: hr.is_ok(),
        }
    }
}

impl Drop for ComMtaGuard {
    fn drop(&mut self) {
        if self.should_uninit {
            unsafe { CoUninitialize() };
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
    fn attach(
        session: GlobalSystemMediaTransportControlsSession,
        tx: &Sender<WorkerSignal>,
    ) -> Self {
        let tx_props = tx.clone();
        let media_token = session
            .MediaPropertiesChanged(&TypedEventHandler::<
                GlobalSystemMediaTransportControlsSession,
                MediaPropertiesChangedEventArgs,
            >::new(move |_, _| {
                let _ = tx_props.send(WorkerSignal::MediaOrPlaybackChanged);
                Ok(())
            }))
            .unwrap_or_default();

        let tx_playback = tx.clone();
        let playback_token = session
            .PlaybackInfoChanged(&TypedEventHandler::<
                GlobalSystemMediaTransportControlsSession,
                PlaybackInfoChangedEventArgs,
            >::new(move |_, _| {
                let _ = tx_playback.send(WorkerSignal::MediaOrPlaybackChanged);
                Ok(())
            }))
            .unwrap_or_default();

        let tx_timeline = tx.clone();
        let timeline_token = session
            .TimelinePropertiesChanged(&TypedEventHandler::<
                GlobalSystemMediaTransportControlsSession,
                TimelinePropertiesChangedEventArgs,
            >::new(move |_, _| {
                let _ = tx_timeline.send(WorkerSignal::MediaOrPlaybackChanged);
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

pub struct SmtcBridge {
    snapshot: Arc<Mutex<MediaSnapshot>>,
    tx: Sender<WorkerSignal>,
    worker: Option<JoinHandle<()>>,
}

impl SmtcBridge {
    pub fn start(hwnd: HWND) -> Self {
        let snapshot = Arc::new(Mutex::new(MediaSnapshot::default()));
        let (tx, rx) = mpsc::channel::<WorkerSignal>();
        let worker_tx = tx.clone();
        let worker_snapshot = Arc::clone(&snapshot);
        let raw_hwnd = hwnd.0 as isize;

        let worker = thread::Builder::new()
            .name(String::from("limzshell-poc-smtc"))
            .spawn(move || {
                run_smtc_worker(raw_hwnd, worker_snapshot, worker_tx, rx);
            })
            .ok();

        Self {
            snapshot,
            tx,
            worker,
        }
    }

    pub fn snapshot(&self) -> MediaSnapshot {
        self.snapshot
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }

    pub fn send_action(&self, action: MediaAction) {
        let _ = self.tx.send(WorkerSignal::Action(action));
    }

    pub fn shutdown(&mut self) {
        let _ = self.tx.send(WorkerSignal::Shutdown);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

impl Drop for SmtcBridge {
    fn drop(&mut self) {
        self.shutdown();
    }
}

fn run_smtc_worker(
    raw_hwnd: isize,
    shared: Arc<Mutex<MediaSnapshot>>,
    tx: Sender<WorkerSignal>,
    rx: mpsc::Receiver<WorkerSignal>,
) {
    let _com = ComMtaGuard::init();

    let mut manager: Option<GlobalSystemMediaTransportControlsSessionManager> = None;
    for attempt in 0..3 {
        if let Ok(op) = GlobalSystemMediaTransportControlsSessionManager::RequestAsync() {
            if let Ok(mgr) = op.get() {
                manager = Some(mgr);
                break;
            }
        }
        if attempt < 2 {
            thread::sleep(Duration::from_millis(300));
        }
    }

    let Some(manager) = manager else {
        return;
    };

    let tx_cur = tx.clone();
    let cur_token = manager
        .CurrentSessionChanged(&TypedEventHandler::<
            GlobalSystemMediaTransportControlsSessionManager,
            CurrentSessionChangedEventArgs,
        >::new(move |_, _| {
            let _ = tx_cur.send(WorkerSignal::SessionChanged);
            Ok(())
        }))
        .ok();

    let tx_sessions = tx.clone();
    let sessions_token = manager
        .SessionsChanged(&TypedEventHandler::<
            GlobalSystemMediaTransportControlsSessionManager,
            SessionsChangedEventArgs,
        >::new(move |_, _| {
            let _ = tx_sessions.send(WorkerSignal::SessionChanged);
            Ok(())
        }))
        .ok();

    let mut tracked: Option<TrackedSession> = None;
    if let Some(session) = resolve_active_session(&manager) {
        let snap = read_session_snapshot(&session);
        tracked = Some(TrackedSession::attach(session, &tx));
        publish_snapshot(raw_hwnd, &shared, snap);
    }

    while let Ok(first) = rx.recv() {
        let mut rebind = false;
        let mut should_refresh = false;
        let mut pending_action: Option<MediaAction> = None;

        match first {
            WorkerSignal::Shutdown => break,
            WorkerSignal::Action(action) => {
                pending_action = Some(action);
            }
            WorkerSignal::SessionChanged => {
                rebind = true;
                should_refresh = true;
            }
            WorkerSignal::MediaOrPlaybackChanged => {
                should_refresh = true;
            }
        }

        if let Some(action) = pending_action {
            execute_media_action(&manager, action);
            should_refresh = true;
        } else {
            // Coalesce bursty SMTC property/timeline notifications into one UI refresh.
            let deadline = Duration::from_millis(SMTC_DEBOUNCE_MS);
            loop {
                match rx.recv_timeout(deadline) {
                    Ok(WorkerSignal::Shutdown) => {
                        detach_all(&manager, cur_token, sessions_token, tracked.take());
                        return;
                    }
                    Ok(WorkerSignal::Action(action)) => {
                        execute_media_action(&manager, action);
                        should_refresh = true;
                        break;
                    }
                    Ok(WorkerSignal::SessionChanged) => {
                        rebind = true;
                        should_refresh = true;
                    }
                    Ok(WorkerSignal::MediaOrPlaybackChanged) => {
                        should_refresh = true;
                    }
                    Err(RecvTimeoutError::Timeout) => break,
                    Err(RecvTimeoutError::Disconnected) => {
                        detach_all(&manager, cur_token, sessions_token, tracked.take());
                        return;
                    }
                }
            }
        }

        if should_refresh {
            let active = resolve_active_session(&manager);
            let session_changed = match (&tracked, &active) {
                (Some(t), Some(s)) => &t.session != s,
                (None, None) => false,
                _ => true,
            };

            if rebind || session_changed {
                if let Some(old) = tracked.take() {
                    old.detach();
                }
                if let Some(ref next_session) = active {
                    tracked = Some(TrackedSession::attach(next_session.clone(), &tx));
                }
            }

            let next_snap = active
                .as_ref()
                .map(read_session_snapshot)
                .unwrap_or_default();
            publish_snapshot(raw_hwnd, &shared, next_snap);
        }
    }

    detach_all(&manager, cur_token, sessions_token, tracked.take());
}

fn detach_all(
    manager: &GlobalSystemMediaTransportControlsSessionManager,
    cur_token: Option<EventRegistrationToken>,
    sessions_token: Option<EventRegistrationToken>,
    tracked: Option<TrackedSession>,
) {
    if let Some(t) = tracked {
        t.detach();
    }
    if let Some(token) = cur_token {
        let _ = manager.RemoveCurrentSessionChanged(token);
    }
    if let Some(token) = sessions_token {
        let _ = manager.RemoveSessionsChanged(token);
    }
}

fn publish_snapshot(raw_hwnd: isize, shared: &Arc<Mutex<MediaSnapshot>>, next: MediaSnapshot) {
    let mut changed = false;
    if let Ok(mut guard) = shared.lock() {
        if *guard != next {
            *guard = next;
            changed = true;
        }
    }
    if changed && raw_hwnd != 0 {
        let hwnd = HWND(raw_hwnd as *mut core::ffi::c_void);
        unsafe {
            let _ = PostMessageW(hwnd, WM_APP_MEDIA_UPDATED, WPARAM(0), LPARAM(0));
        }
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

fn read_session_snapshot(session: &GlobalSystemMediaTransportControlsSession) -> MediaSnapshot {
    let source_app = session
        .SourceAppUserModelId()
        .ok()
        .and_then(|s| format_source_app_name(&s.to_string()));

    let is_playing = session
        .GetPlaybackInfo()
        .ok()
        .and_then(|info| info.PlaybackStatus().ok())
        .is_some_and(|s| s == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing);

    let props = session
        .TryGetMediaPropertiesAsync()
        .ok()
        .and_then(|op| op.get().ok());

    let (title, artist) = if let Some(ref p) = props {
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
        (title, artist)
    } else {
        (String::new(), String::new())
    };

    let (has_timeline, start_100ns, end_100ns, pos_100ns, last_updated_100ns) = session
        .GetTimelineProperties()
        .ok()
        .and_then(|tl| {
            let start = tl.StartTime().ok()?.Duration;
            let end = tl.EndTime().ok()?.Duration;
            let pos = tl.Position().ok()?.Duration;
            let last_updated = tl
                .LastUpdatedTime()
                .ok()
                .map(|dt| dt.UniversalTime)
                .unwrap_or(0);
            Some((true, start, end, pos, last_updated))
        })
        .unwrap_or((false, 0, 0, 0, 0));

    MediaSnapshot {
        has_session: true,
        is_playing,
        title,
        artist,
        source_app,
        has_timeline,
        start_100ns,
        end_100ns,
        pos_100ns,
        last_updated_100ns,
    }
}

fn execute_media_action(
    manager: &GlobalSystemMediaTransportControlsSessionManager,
    action: MediaAction,
) {
    let Some(session) = resolve_active_session(manager) else {
        return;
    };
    match action {
        MediaAction::PlayPause => {
            let toggled = session
                .TryTogglePlayPauseAsync()
                .and_then(|op| op.get())
                .unwrap_or(false);
            if !toggled {
                let is_playing = session
                    .GetPlaybackInfo()
                    .ok()
                    .and_then(|i| i.PlaybackStatus().ok())
                    .is_some_and(|s| {
                        s == GlobalSystemMediaTransportControlsSessionPlaybackStatus::Playing
                    });
                if is_playing {
                    let _ = session.TryPauseAsync().and_then(|op| op.get());
                } else {
                    let _ = session.TryPlayAsync().and_then(|op| op.get());
                }
            }
        }
        MediaAction::Next => {
            let _ = session.TrySkipNextAsync().and_then(|op| op.get());
        }
        MediaAction::Previous => {
            let _ = session.TrySkipPreviousAsync().and_then(|op| op.get());
        }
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

#[cfg(test)]
mod tests {
    use super::*;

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
    fn compute_timeline_secs_extrapolates_and_clamps() {
        const TICKS: i64 = 10_000_000;
        const BASE: i64 = 133_000_000_000_000_000;

        let (pos, dur) =
            compute_timeline_secs(0, 180 * TICKS, 30 * TICKS, BASE, BASE + 5 * TICKS, true);
        assert!((dur - 180.0).abs() < 1e-6);
        assert!((pos - 35.0).abs() < 1e-6);

        let (paused, _) =
            compute_timeline_secs(0, 180 * TICKS, 30 * TICKS, BASE, BASE + 20 * TICKS, false);
        assert!((paused - 30.0).abs() < 1e-6);

        let (clamped, _) =
            compute_timeline_secs(0, 60 * TICKS, 55 * TICKS, BASE, BASE + 30 * TICKS, true);
        assert!((clamped - 60.0).abs() < 1e-6);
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
}

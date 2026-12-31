use super::sink::NativeEventSink;
use super::workers::{coalesce_audio_cmds, coalesce_io_cmds, AudioWorkerCmd, IoWorkerCmd};

use super::*;
use limzshell_core::events::{HardwareHudKind, WeatherIconKind};
use limzshell_core::models::FullscreenMode;

#[test]
fn native_event_sink_stores_all_phase3a_snapshots_without_hwnd() {
    let latest_dock_apps = Arc::new(Mutex::new(Vec::new()));
    let latest_weather = Arc::new(Mutex::new(WeatherSnapshot::default()));
    let latest_stats = Arc::new(Mutex::new(SystemStats::default()));
    let latest_fullscreen = Arc::new(Mutex::new(FullscreenEvent::default()));
    let latest_volume = Arc::new(Mutex::new((0u8, false)));
    let stats_paused = Arc::new(AtomicBool::new(false));

    let sink = NativeEventSink {
        top_pill_hwnd: Arc::new(AtomicIsize::new(0)),
        bottom_dock_hwnd: Arc::new(AtomicIsize::new(0)),
        win_search_hwnd: Arc::new(AtomicIsize::new(0)),
        alt_tab_hwnd: Arc::new(AtomicIsize::new(0)),
        settings_hwnd: Arc::new(AtomicIsize::new(0)),
        latest_media: Arc::new(Mutex::new(MediaState::default())),
        latest_batteries: Arc::new(Mutex::new(Vec::new())),
        latest_caffeine: Arc::new(Mutex::new(CaffeineStatus::default())),
        latest_privacy: Arc::new(Mutex::new(PrivacyIndicatorState::default())),
        latest_notifications: Arc::new(Mutex::new(NotificationsState::default())),
        pending_incoming_notification: Arc::new(Mutex::new(None)),
        latest_stash: Arc::new(Mutex::new(Vec::new())),
        latest_clipboard: Arc::new(Mutex::new(Vec::new())),
        latest_hud: Arc::new(Mutex::new(None)),
        latest_volume: Arc::clone(&latest_volume),
        latest_brightness: Arc::new(Mutex::new((true, 80))),
        latest_dock_apps: Arc::clone(&latest_dock_apps),
        latest_weather: Arc::clone(&latest_weather),
        latest_stats: Arc::clone(&latest_stats),
        latest_fullscreen: Arc::clone(&latest_fullscreen),
        latest_audio_sessions: Arc::new(Mutex::new(Vec::new())),
        latest_network: Arc::new(Mutex::new(QuickControlsState::default())),
        latest_updater: Arc::new(Mutex::new(UpdaterStatus::default())),
        stats_paused: Arc::clone(&stats_paused),
    };

    sink.emit(ShellEvent::WeatherUpdated(WeatherSnapshot {
        city: String::from("Jakarta"),
        temperature_c: Some(30),
        weather_code: Some(0),
        is_day: true,
        condition_label: String::from("Clear"),
        icon_kind: WeatherIconKind::Sun,
        is_offline: false,
    }));
    assert_eq!(latest_weather.lock().unwrap().temperature_c, Some(30));

    sink.emit(ShellEvent::HardwareHudUpdated(HardwareHudEvent {
        kind: HardwareHudKind::Volume,
        level: 68,
        muted: true,
    }));
    assert_eq!(*latest_volume.lock().unwrap(), (68, true));

    sink.emit(ShellEvent::FullscreenChanged(FullscreenEvent {
        is_fullscreen: true,
        mode: FullscreenMode::BorderlessOrVideo,
        reason: Some(String::from("FOREGROUND_MONITOR_RECT")),
        foreground_hwnd: Some(55),
        bypass_hooks: false,
    }));
    assert!(stats_paused.load(Ordering::Acquire));
    assert!(latest_fullscreen.lock().unwrap().is_fullscreen);
}

#[test]
fn coalesce_audio_cmds_keeps_latest_slider_values_and_stops_cleanly() {
    let (tx, rx) = mpsc::channel();
    tx.send(AudioWorkerCmd::SetMasterVolume(20)).unwrap();
    tx.send(AudioWorkerCmd::SetMasterVolume(45)).unwrap();
    tx.send(AudioWorkerCmd::SetAppVolume {
        session_id: String::from("chrome"),
        percent: 30,
    })
    .unwrap();
    tx.send(AudioWorkerCmd::SetAppVolume {
        session_id: String::from("chrome"),
        percent: 75,
    })
    .unwrap();
    tx.send(AudioWorkerCmd::RefreshSessions).unwrap();
    tx.send(AudioWorkerCmd::RefreshSessions).unwrap();

    let first = rx.recv().unwrap();
    let (batch, stopped) = coalesce_audio_cmds(first, &rx);
    assert!(!stopped);
    assert_eq!(
        batch,
        vec![
            AudioWorkerCmd::SetMasterVolume(45),
            AudioWorkerCmd::SetAppVolume {
                session_id: String::from("chrome"),
                percent: 75,
            },
            AudioWorkerCmd::RefreshSessions,
        ]
    );

    tx.send(AudioWorkerCmd::SetMasterVolume(90)).unwrap();
    tx.send(AudioWorkerCmd::Stop).unwrap();
    let first_stop = rx.recv().unwrap();
    let (_, stopped_now) = coalesce_audio_cmds(first_stop, &rx);
    assert!(stopped_now);
}

#[test]
fn coalesce_io_cmds_keeps_latest_preview_and_preserves_wifi_scan_flag() {
    let (tx, rx) = mpsc::channel();
    tx.send(IoWorkerCmd::CaptureDockPreview { hwnd: 101 })
        .unwrap();
    tx.send(IoWorkerCmd::CaptureDockPreview { hwnd: 202 })
        .unwrap();
    tx.send(IoWorkerCmd::RefreshWifiList {
        trigger_scan: false,
    })
    .unwrap();
    tx.send(IoWorkerCmd::RefreshWifiList { trigger_scan: true })
        .unwrap();
    tx.send(IoWorkerCmd::RefreshWifiList {
        trigger_scan: false,
    })
    .unwrap();

    let first = rx.recv().unwrap();
    let (batch, stopped) = coalesce_io_cmds(first, &rx);
    assert!(!stopped);
    assert_eq!(
        batch,
        vec![
            IoWorkerCmd::CaptureDockPreview { hwnd: 202 },
            IoWorkerCmd::RefreshWifiList { trigger_scan: true },
        ]
    );

    tx.send(IoWorkerCmd::Stop).unwrap();
    let first_stop = rx.recv().unwrap();
    let (_, stopped_now) = coalesce_io_cmds(first_stop, &rx);
    assert!(stopped_now);
}

use crate::models::{
    AudioSessionVolume, BatteryDevice, CaffeineStatus, ClipboardItem, FullscreenEvent, MediaState,
    NotificationsState, PrivacyIndicatorState, QuickControlsState, RunningApp,
    ShellCustomizationConfig, ShellNotification, StashItem, SystemStats,
};
use crate::services::updater::UpdaterStatus;

/// Hardware HUD source category for native volume/mute and brightness morphs.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HardwareHudKind {
    Volume,
    Brightness,
}

/// Hardware HUD event payload emitted by WASAPI volume or WMI brightness watchers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct HardwareHudEvent {
    pub kind: HardwareHudKind,
    pub level: u8,
    pub muted: bool,
}

/// Weather condition glyph category for native vector rendering.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum WeatherIconKind {
    #[default]
    Sun,
    Moon,
    Cloud,
    Rain,
    Snow,
    Storm,
}

/// Current weather telemetry snapshot emitted by `services::weather`.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct WeatherSnapshot {
    pub city: String,
    pub temperature_c: Option<i32>,
    pub weather_code: Option<i32>,
    pub is_day: bool,
    pub condition_label: String,
    pub icon_kind: WeatherIconKind,
    pub is_offline: bool,
}

/// Domain events emitted by `limzshell-core` background watchers to host UI shells.
#[derive(Debug, Clone, PartialEq)]
pub enum ShellEvent {
    MediaUpdated(MediaState),
    BatteryUpdated(Vec<BatteryDevice>),
    CaffeineUpdated(CaffeineStatus),
    PrivacyUpdated(PrivacyIndicatorState),
    NotificationsUpdated(NotificationsState),
    IncomingNotification(ShellNotification),
    StashUpdated(Vec<StashItem>),
    ClipboardUpdated(Vec<ClipboardItem>),
    HardwareHudUpdated(HardwareHudEvent),
    DockAppsUpdated(Vec<RunningApp>),
    WeatherUpdated(WeatherSnapshot),
    StatsUpdated(SystemStats),
    FullscreenChanged(FullscreenEvent),
    WinSearchToggle,
    AltTabStep { reverse: bool },
    AltTabCommit,
    AltTabCancel,
    AltTabCloseSelected,
    AudioSessionsUpdated(Vec<AudioSessionVolume>),
    NetworkRadioUpdated(QuickControlsState),
    SettingsUpdated(ShellCustomizationConfig),
    UpdateStatusUpdated(UpdaterStatus),
}

/// Host-provided sink receiving core domain events (Tauri IPC emitter or Win32 `PostMessageW`).
pub trait ShellEventSink: Send + Sync + 'static {
    fn emit(&self, event: ShellEvent);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::{FullscreenMode, NotificationSource};
    use std::sync::{Arc, Mutex};

    struct RecordingSink(Arc<Mutex<Vec<ShellEvent>>>);

    impl ShellEventSink for RecordingSink {
        fn emit(&self, event: ShellEvent) {
            self.0.lock().unwrap().push(event);
        }
    }

    #[test]
    fn event_sink_receives_phase1_phase2b_and_phase3a_domain_events_in_order() {
        let log = Arc::new(Mutex::new(Vec::new()));
        let sink: Arc<dyn ShellEventSink> = Arc::new(RecordingSink(Arc::clone(&log)));

        sink.emit(ShellEvent::MediaUpdated(MediaState::default()));
        sink.emit(ShellEvent::BatteryUpdated(Vec::new()));
        sink.emit(ShellEvent::CaffeineUpdated(CaffeineStatus::default()));
        sink.emit(ShellEvent::PrivacyUpdated(PrivacyIndicatorState::default()));
        sink.emit(ShellEvent::NotificationsUpdated(
            NotificationsState::default(),
        ));
        sink.emit(ShellEvent::IncomingNotification(ShellNotification {
            id: String::from("n1"),
            app_name: String::from("LimzShell"),
            title: String::from("Hello"),
            body: String::from("World"),
            timestamp_ms: 1000,
            source: NotificationSource::Internal,
            is_read: false,
        }));
        sink.emit(ShellEvent::StashUpdated(Vec::new()));
        sink.emit(ShellEvent::ClipboardUpdated(Vec::new()));
        sink.emit(ShellEvent::HardwareHudUpdated(HardwareHudEvent {
            kind: HardwareHudKind::Volume,
            level: 65,
            muted: false,
        }));
        sink.emit(ShellEvent::DockAppsUpdated(Vec::new()));
        sink.emit(ShellEvent::WeatherUpdated(WeatherSnapshot {
            city: String::from("Jakarta"),
            temperature_c: Some(30),
            weather_code: Some(0),
            is_day: true,
            condition_label: String::from("Clear"),
            icon_kind: WeatherIconKind::Sun,
            is_offline: false,
        }));
        sink.emit(ShellEvent::StatsUpdated(SystemStats::default()));
        sink.emit(ShellEvent::FullscreenChanged(FullscreenEvent {
            is_fullscreen: true,
            mode: FullscreenMode::BorderlessOrVideo,
            reason: Some(String::from("FOREGROUND_MONITOR_RECT")),
            foreground_hwnd: Some(1234),
            bypass_hooks: false,
        }));
        sink.emit(ShellEvent::WinSearchToggle);
        sink.emit(ShellEvent::AltTabStep { reverse: false });
        sink.emit(ShellEvent::AltTabCommit);
        sink.emit(ShellEvent::AltTabCancel);
        sink.emit(ShellEvent::AudioSessionsUpdated(Vec::new()));
        sink.emit(ShellEvent::NetworkRadioUpdated(
            QuickControlsState::default(),
        ));
        sink.emit(ShellEvent::SettingsUpdated(
            ShellCustomizationConfig::default(),
        ));

        let recorded = log.lock().unwrap();
        assert_eq!(recorded.len(), 20);
        assert!(matches!(recorded[0], ShellEvent::MediaUpdated(_)));
        assert!(matches!(recorded[8], ShellEvent::HardwareHudUpdated(_)));
        assert!(matches!(recorded[9], ShellEvent::DockAppsUpdated(_)));
        assert!(matches!(recorded[10], ShellEvent::WeatherUpdated(_)));
        assert!(matches!(recorded[11], ShellEvent::StatsUpdated(_)));
        assert!(matches!(recorded[12], ShellEvent::FullscreenChanged(_)));
        assert!(matches!(recorded[13], ShellEvent::WinSearchToggle));
        assert!(matches!(
            recorded[14],
            ShellEvent::AltTabStep { reverse: false }
        ));
        assert!(matches!(recorded[19], ShellEvent::SettingsUpdated(_)));
    }
}

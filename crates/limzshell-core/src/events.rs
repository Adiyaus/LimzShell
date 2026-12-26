use crate::models::{
    BatteryDevice, CaffeineStatus, ClipboardItem, MediaState, NotificationsState,
    PrivacyIndicatorState, ShellNotification, StashItem,
};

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
}

/// Host-provided sink receiving core domain events (Tauri IPC emitter or Win32 `PostMessageW`).
pub trait ShellEventSink: Send + Sync + 'static {
    fn emit(&self, event: ShellEvent);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::models::NotificationSource;
    use std::sync::{Arc, Mutex};

    struct RecordingSink(Arc<Mutex<Vec<ShellEvent>>>);

    impl ShellEventSink for RecordingSink {
        fn emit(&self, event: ShellEvent) {
            self.0.lock().unwrap().push(event);
        }
    }

    #[test]
    fn event_sink_receives_phase1_and_phase2b_domain_events_in_order() {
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

        let recorded = log.lock().unwrap();
        assert_eq!(recorded.len(), 9);
        assert!(matches!(recorded[0], ShellEvent::MediaUpdated(_)));
        assert!(matches!(recorded[4], ShellEvent::NotificationsUpdated(_)));
        assert!(matches!(recorded[5], ShellEvent::IncomingNotification(_)));
        assert!(matches!(recorded[6], ShellEvent::StashUpdated(_)));
        assert!(matches!(recorded[7], ShellEvent::ClipboardUpdated(_)));
        assert!(matches!(recorded[8], ShellEvent::HardwareHudUpdated(_)));
    }
}

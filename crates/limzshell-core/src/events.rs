use crate::models::{BatteryDevice, CaffeineStatus, MediaState, PrivacyIndicatorState};

/// Domain events emitted by `limzshell-core` background watchers to host UI shells.
#[derive(Debug, Clone, PartialEq)]
pub enum ShellEvent {
    MediaUpdated(MediaState),
    BatteryUpdated(Vec<BatteryDevice>),
    CaffeineUpdated(CaffeineStatus),
    PrivacyUpdated(PrivacyIndicatorState),
}

/// Host-provided sink receiving core domain events (Tauri IPC emitter or Win32 `PostMessageW`).
pub trait ShellEventSink: Send + Sync + 'static {
    fn emit(&self, event: ShellEvent);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    struct RecordingSink(Arc<Mutex<Vec<ShellEvent>>>);

    impl ShellEventSink for RecordingSink {
        fn emit(&self, event: ShellEvent) {
            self.0.lock().unwrap().push(event);
        }
    }

    #[test]
    fn event_sink_receives_phase1_domain_events_in_order() {
        let log = Arc::new(Mutex::new(Vec::new()));
        let sink: Arc<dyn ShellEventSink> = Arc::new(RecordingSink(Arc::clone(&log)));

        sink.emit(ShellEvent::MediaUpdated(MediaState::default()));
        sink.emit(ShellEvent::BatteryUpdated(Vec::new()));
        sink.emit(ShellEvent::CaffeineUpdated(CaffeineStatus::default()));
        sink.emit(ShellEvent::PrivacyUpdated(PrivacyIndicatorState::default()));

        let recorded = log.lock().unwrap();
        assert_eq!(recorded.len(), 4);
        assert!(matches!(recorded[0], ShellEvent::MediaUpdated(_)));
        assert!(matches!(recorded[1], ShellEvent::BatteryUpdated(_)));
        assert!(matches!(recorded[2], ShellEvent::CaffeineUpdated(_)));
        assert!(matches!(recorded[3], ShellEvent::PrivacyUpdated(_)));
    }
}

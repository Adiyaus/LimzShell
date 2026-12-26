use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use limzshell_core::events::{ShellEvent, ShellEventSink};
use limzshell_core::models::{BatteryDevice, MediaState, ShellCustomizationConfig};
use limzshell_core::services::battery::{
    collect_all_batteries, notify_power_status_changed, start_battery_watcher, BatterySharedState,
};
use limzshell_core::services::customization::load_customization_or_default;
use limzshell_core::services::media::{
    start_media_watcher, MediaAction, MediaSharedState, MediaThumbnailRgba,
};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

pub const WM_APP_CORE_EVENT: u32 = WM_APP + 1;
pub const CORE_EVENT_MEDIA: usize = 1;
pub const CORE_EVENT_BATTERY: usize = 2;
pub const CORE_EVENT_CAFFEINE: usize = 3;
pub const CORE_EVENT_PRIVACY: usize = 4;

const NATIVE_ALBUM_ART_MAX_DIM: u32 = 112;

struct NativeEventSink {
    raw_hwnd: isize,
    latest_media: Arc<Mutex<MediaState>>,
    latest_batteries: Arc<Mutex<Vec<BatteryDevice>>>,
}

impl ShellEventSink for NativeEventSink {
    fn emit(&self, event: ShellEvent) {
        let kind = match event {
            ShellEvent::MediaUpdated(state) => {
                if let Ok(mut guard) = self.latest_media.lock() {
                    *guard = state;
                }
                CORE_EVENT_MEDIA
            }
            ShellEvent::BatteryUpdated(devices) => {
                if let Ok(mut guard) = self.latest_batteries.lock() {
                    *guard = devices;
                }
                CORE_EVENT_BATTERY
            }
            ShellEvent::CaffeineUpdated(_) => CORE_EVENT_CAFFEINE,
            ShellEvent::PrivacyUpdated(_) => CORE_EVENT_PRIVACY,
        };

        if self.raw_hwnd != 0 {
            let hwnd = HWND(self.raw_hwnd as *mut core::ffi::c_void);
            unsafe {
                let _ = PostMessageW(hwnd, WM_APP_CORE_EVENT, WPARAM(kind), LPARAM(0));
            }
        }
    }
}

pub struct CoreBridge {
    media_shared: Arc<MediaSharedState>,
    battery_shared: BatterySharedState,
    sink: Arc<dyn ShellEventSink>,
    latest_media: Arc<Mutex<MediaState>>,
    latest_batteries: Arc<Mutex<Vec<BatteryDevice>>>,
    battery_paused: Arc<AtomicBool>,
}

impl CoreBridge {
    pub fn start(hwnd: HWND) -> Self {
        let media_shared = Arc::new(MediaSharedState::new_native_rgba(NATIVE_ALBUM_ART_MAX_DIM));
        let battery_shared = BatterySharedState::default();
        let latest_media = Arc::new(Mutex::new(MediaState::default()));
        let latest_batteries = Arc::new(Mutex::new(Vec::new()));
        let battery_paused = Arc::new(AtomicBool::new(false));
        let sink: Arc<dyn ShellEventSink> = Arc::new(NativeEventSink {
            raw_hwnd: hwnd.0 as isize,
            latest_media: Arc::clone(&latest_media),
            latest_batteries: Arc::clone(&latest_batteries),
        });

        start_media_watcher(Arc::clone(&media_shared), Arc::clone(&sink));

        let paused_flag = Arc::clone(&battery_paused);
        start_battery_watcher(
            battery_shared.clone(),
            Arc::clone(&sink),
            Arc::new(move || paused_flag.load(Ordering::Acquire)),
        );

        Self {
            media_shared,
            battery_shared,
            sink,
            latest_media,
            latest_batteries,
            battery_paused,
        }
    }

    pub fn load_startup_customization() -> ShellCustomizationConfig {
        load_customization_or_default(None)
    }

    pub fn media_snapshot(&self) -> MediaState {
        self.latest_media
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }

    pub fn media_thumbnail_rgba(&self) -> Option<Arc<MediaThumbnailRgba>> {
        self.media_shared.current_thumbnail_rgba()
    }

    pub fn battery_snapshot(&self) -> Vec<BatteryDevice> {
        self.latest_batteries
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }

    pub fn live_timeline_secs(&self) -> (f64, f64) {
        self.media_shared.live_timeline_secs()
    }

    pub fn send_media_action(&self, action: MediaAction) {
        self.media_shared.send_action(action);
    }

    pub fn send_media_seek(&self, position_ms: u64) {
        self.media_shared.send_seek(position_ms);
    }

    pub fn notify_power_changed(&self) {
        notify_power_status_changed();
    }

    pub fn refresh_batteries_async(&self) {
        let shared = self.battery_shared.clone();
        let sink = Arc::clone(&self.sink);
        let _ = std::thread::Builder::new()
            .name(String::from("limzshell-battery-scan"))
            .spawn(move || {
                let snapshot = collect_all_batteries();
                shared.store_snapshot(snapshot.clone());
                sink.emit(ShellEvent::BatteryUpdated(snapshot));
            });
    }

    pub fn shutdown(&mut self) {
        self.battery_paused.store(true, Ordering::Release);
        self.media_shared.shutdown();
    }
}

impl Drop for CoreBridge {
    fn drop(&mut self) {
        self.shutdown();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use limzshell_core::models::BatterySourceKind;

    #[test]
    fn native_event_sink_stores_latest_media_and_battery_snapshots_without_hwnd() {
        let latest_media = Arc::new(Mutex::new(MediaState::default()));
        let latest_batteries = Arc::new(Mutex::new(Vec::new()));
        let sink = NativeEventSink {
            raw_hwnd: 0,
            latest_media: Arc::clone(&latest_media),
            latest_batteries: Arc::clone(&latest_batteries),
        };

        let sample = MediaState {
            has_session: true,
            is_playing: true,
            title: String::from("Starlight"),
            artist: String::from("Muse"),
            source_app: Some(String::from("Web Browser")),
            ..MediaState::default()
        };
        sink.emit(ShellEvent::MediaUpdated(sample.clone()));
        assert_eq!(*latest_media.lock().unwrap(), sample);

        let devices = vec![BatteryDevice {
            id: String::from("laptop-primary"),
            name: String::from("This PC"),
            percentage: 82,
            is_charging: false,
            source: BatterySourceKind::Laptop,
            estimated_minutes_remaining: Some(150),
            connected: true,
        }];
        sink.emit(ShellEvent::BatteryUpdated(devices.clone()));
        assert_eq!(*latest_batteries.lock().unwrap(), devices);
    }
}

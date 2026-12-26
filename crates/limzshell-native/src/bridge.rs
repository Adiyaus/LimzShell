use std::sync::{Arc, Mutex};

use limzshell_core::events::{ShellEvent, ShellEventSink};
use limzshell_core::models::MediaState;
use limzshell_core::services::media::{start_media_watcher, MediaAction, MediaSharedState};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

pub const WM_APP_CORE_EVENT: u32 = WM_APP + 1;
pub const CORE_EVENT_MEDIA: usize = 1;
pub const CORE_EVENT_BATTERY: usize = 2;
pub const CORE_EVENT_CAFFEINE: usize = 3;
pub const CORE_EVENT_PRIVACY: usize = 4;

struct NativeEventSink {
    raw_hwnd: isize,
    latest_media: Arc<Mutex<MediaState>>,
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
            ShellEvent::BatteryUpdated(_) => CORE_EVENT_BATTERY,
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
    latest_media: Arc<Mutex<MediaState>>,
}

impl CoreBridge {
    pub fn start(hwnd: HWND) -> Self {
        // Phase 1 native top pill renders text + vector glyphs, so skip WIC thumbnail decoding.
        let media_shared = Arc::new(MediaSharedState::new(false));
        let latest_media = Arc::new(Mutex::new(MediaState::default()));
        let sink: Arc<dyn ShellEventSink> = Arc::new(NativeEventSink {
            raw_hwnd: hwnd.0 as isize,
            latest_media: Arc::clone(&latest_media),
        });

        start_media_watcher(Arc::clone(&media_shared), sink);

        Self {
            media_shared,
            latest_media,
        }
    }

    pub fn media_snapshot(&self) -> MediaState {
        self.latest_media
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

    pub fn shutdown(&mut self) {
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

    #[test]
    fn native_event_sink_stores_latest_media_snapshot_without_hwnd() {
        let latest = Arc::new(Mutex::new(MediaState::default()));
        let sink = NativeEventSink {
            raw_hwnd: 0,
            latest_media: Arc::clone(&latest),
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

        assert_eq!(*latest.lock().unwrap(), sample);
    }
}

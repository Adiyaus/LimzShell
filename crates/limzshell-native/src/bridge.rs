use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use limzshell_core::events::{HardwareHudEvent, ShellEvent, ShellEventSink};
use limzshell_core::models::{
    BatteryDevice, ClipboardItem, DropzoneImageFormat, DropzoneResizePreset, MediaState,
    NotificationsState, ShellCustomizationConfig, ShellNotification, StashItem,
};
use limzshell_core::os::flyout_cloak::{
    set_hardware_osd_suppression_enabled, set_toast_suppression_enabled,
    start_flyout_cloak_watcher, stop_flyout_cloak_watcher,
};
use limzshell_core::services::battery::{
    collect_all_batteries, notify_power_status_changed, start_battery_watcher, BatterySharedState,
};
use limzshell_core::services::customization::load_customization_or_default;
use limzshell_core::services::dropzone::{
    process_images_blocking, reveal_path_blocking, zip_files_blocking,
};
use limzshell_core::services::hud::{start_hud_watchers, stop_hud_watchers};
use limzshell_core::services::media::{
    start_media_watcher, MediaAction, MediaSharedState, MediaThumbnailRgba,
};
use limzshell_core::services::notifications::{
    query_notification_access_status, start_notification_watcher, stop_notification_watcher,
    NotificationAccessStatus, NotificationsSharedState,
};
use limzshell_core::services::stash::{
    copy_stash_item_to_clipboard_blocking, start_clipboard_watcher, stop_clipboard_watcher,
    ClipboardSharedState, StashSharedState,
};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

pub const WM_APP_CORE_EVENT: u32 = WM_APP + 1;
pub const CORE_EVENT_MEDIA: usize = 1;
pub const CORE_EVENT_BATTERY: usize = 2;
pub const CORE_EVENT_CAFFEINE: usize = 3;
pub const CORE_EVENT_PRIVACY: usize = 4;
pub const CORE_EVENT_NOTIFICATIONS: usize = 5;
pub const CORE_EVENT_INCOMING_NOTIFICATION: usize = 6;
pub const CORE_EVENT_STASH: usize = 7;
pub const CORE_EVENT_CLIPBOARD: usize = 8;
pub const CORE_EVENT_HARDWARE_HUD: usize = 9;
pub const CORE_EVENT_DROPZONE_FEEDBACK: usize = 10;

const NATIVE_ALBUM_ART_MAX_DIM: u32 = 112;

struct NativeEventSink {
    raw_hwnd: isize,
    latest_media: Arc<Mutex<MediaState>>,
    latest_batteries: Arc<Mutex<Vec<BatteryDevice>>>,
    latest_notifications: Arc<Mutex<NotificationsState>>,
    pending_incoming_notification: Arc<Mutex<Option<ShellNotification>>>,
    latest_stash: Arc<Mutex<Vec<StashItem>>>,
    latest_clipboard: Arc<Mutex<Vec<ClipboardItem>>>,
    latest_hud: Arc<Mutex<Option<HardwareHudEvent>>>,
}

impl NativeEventSink {
    fn post_event(&self, kind: usize) {
        if self.raw_hwnd != 0 {
            let hwnd = HWND(self.raw_hwnd as *mut core::ffi::c_void);
            unsafe {
                let _ = PostMessageW(hwnd, WM_APP_CORE_EVENT, WPARAM(kind), LPARAM(0));
            }
        }
    }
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
            ShellEvent::NotificationsUpdated(state) => {
                if let Ok(mut guard) = self.latest_notifications.lock() {
                    *guard = state;
                }
                CORE_EVENT_NOTIFICATIONS
            }
            ShellEvent::IncomingNotification(notif) => {
                if let Ok(mut guard) = self.pending_incoming_notification.lock() {
                    *guard = Some(notif);
                }
                CORE_EVENT_INCOMING_NOTIFICATION
            }
            ShellEvent::StashUpdated(items) => {
                if let Ok(mut guard) = self.latest_stash.lock() {
                    *guard = items;
                }
                CORE_EVENT_STASH
            }
            ShellEvent::ClipboardUpdated(items) => {
                if let Ok(mut guard) = self.latest_clipboard.lock() {
                    *guard = items;
                }
                CORE_EVENT_CLIPBOARD
            }
            ShellEvent::HardwareHudUpdated(hud) => {
                if let Ok(mut guard) = self.latest_hud.lock() {
                    *guard = Some(hud);
                }
                CORE_EVENT_HARDWARE_HUD
            }
        };

        self.post_event(kind);
    }
}

pub struct CoreBridge {
    raw_hwnd: isize,
    media_shared: Arc<MediaSharedState>,
    battery_shared: BatterySharedState,
    notifications_shared: Arc<NotificationsSharedState>,
    stash_shared: Arc<StashSharedState>,
    clipboard_shared: Arc<ClipboardSharedState>,
    sink: Arc<dyn ShellEventSink>,
    latest_media: Arc<Mutex<MediaState>>,
    latest_batteries: Arc<Mutex<Vec<BatteryDevice>>>,
    latest_notifications: Arc<Mutex<NotificationsState>>,
    pending_incoming_notification: Arc<Mutex<Option<ShellNotification>>>,
    latest_stash: Arc<Mutex<Vec<StashItem>>>,
    latest_clipboard: Arc<Mutex<Vec<ClipboardItem>>>,
    latest_hud: Arc<Mutex<Option<HardwareHudEvent>>>,
    dropzone_feedback: Arc<Mutex<Option<(String, String)>>>,
    battery_paused: Arc<AtomicBool>,
    notification_access: NotificationAccessStatus,
    shut_down: bool,
}

impl CoreBridge {
    pub fn start(hwnd: HWND, config: &ShellCustomizationConfig) -> Self {
        let media_shared = Arc::new(MediaSharedState::new_native_rgba(NATIVE_ALBUM_ART_MAX_DIM));
        let battery_shared = BatterySharedState::default();
        let notifications_shared = Arc::new(NotificationsSharedState::default());
        let stash_shared = Arc::new(StashSharedState::default());
        let clipboard_shared = Arc::new(ClipboardSharedState::default());

        let latest_media = Arc::new(Mutex::new(MediaState::default()));
        let latest_batteries = Arc::new(Mutex::new(Vec::new()));
        let latest_notifications = Arc::new(Mutex::new(NotificationsState::default()));
        let pending_incoming_notification = Arc::new(Mutex::new(None));
        let latest_stash = Arc::new(Mutex::new(Vec::new()));
        let latest_clipboard = Arc::new(Mutex::new(Vec::new()));
        let latest_hud = Arc::new(Mutex::new(None));
        let dropzone_feedback = Arc::new(Mutex::new(None));
        let battery_paused = Arc::new(AtomicBool::new(false));
        let notification_access = query_notification_access_status();

        let sink: Arc<dyn ShellEventSink> = Arc::new(NativeEventSink {
            raw_hwnd: hwnd.0 as isize,
            latest_media: Arc::clone(&latest_media),
            latest_batteries: Arc::clone(&latest_batteries),
            latest_notifications: Arc::clone(&latest_notifications),
            pending_incoming_notification: Arc::clone(&pending_incoming_notification),
            latest_stash: Arc::clone(&latest_stash),
            latest_clipboard: Arc::clone(&latest_clipboard),
            latest_hud: Arc::clone(&latest_hud),
        });

        set_toast_suppression_enabled(config.suppress_native_toasts);
        set_hardware_osd_suppression_enabled(config.hardware_hud_enabled);
        start_flyout_cloak_watcher();

        start_media_watcher(Arc::clone(&media_shared), Arc::clone(&sink));

        let paused_flag = Arc::clone(&battery_paused);
        start_battery_watcher(
            battery_shared.clone(),
            Arc::clone(&sink),
            Arc::new(move || paused_flag.load(Ordering::Acquire)),
        );

        start_notification_watcher(Arc::clone(&notifications_shared), Arc::clone(&sink));
        start_clipboard_watcher(Arc::clone(&clipboard_shared), Arc::clone(&sink), false);
        start_hud_watchers(Arc::clone(&sink));

        Self {
            raw_hwnd: hwnd.0 as isize,
            media_shared,
            battery_shared,
            notifications_shared,
            stash_shared,
            clipboard_shared,
            sink,
            latest_media,
            latest_batteries,
            latest_notifications,
            pending_incoming_notification,
            latest_stash,
            latest_clipboard,
            latest_hud,
            dropzone_feedback,
            battery_paused,
            notification_access,
            shut_down: false,
        }
    }

    pub fn load_startup_customization() -> ShellCustomizationConfig {
        load_customization_or_default(None)
    }

    pub fn notification_access_status(&self) -> NotificationAccessStatus {
        self.notification_access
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

    pub fn notifications_snapshot(&self) -> NotificationsState {
        self.latest_notifications
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }

    pub fn take_incoming_notification(&self) -> Option<ShellNotification> {
        self.pending_incoming_notification
            .lock()
            .ok()
            .and_then(|mut guard| guard.take())
    }

    pub fn stash_snapshot(&self) -> Vec<StashItem> {
        self.latest_stash
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }

    pub fn clipboard_snapshot(&self) -> Vec<ClipboardItem> {
        self.latest_clipboard
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }

    pub fn take_hardware_hud(&self) -> Option<HardwareHudEvent> {
        self.latest_hud
            .lock()
            .ok()
            .and_then(|mut guard| guard.take())
    }

    pub fn take_dropzone_feedback(&self) -> Option<(String, String)> {
        self.dropzone_feedback
            .lock()
            .ok()
            .and_then(|mut guard| guard.take())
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

    pub fn toggle_dnd(&self) -> NotificationsState {
        let next = !self.notifications_shared.is_dnd_enabled();
        let snap = self.notifications_shared.set_dnd(next).unwrap_or_default();
        if let Ok(mut guard) = self.latest_notifications.lock() {
            *guard = snap.clone();
        }
        snap
    }

    pub fn dismiss_notification(&self, id: &str) -> NotificationsState {
        let snap = self.notifications_shared.dismiss(id).unwrap_or_default();
        if let Ok(mut guard) = self.latest_notifications.lock() {
            *guard = snap.clone();
        }
        snap
    }

    pub fn clear_all_notifications(&self) -> NotificationsState {
        let snap = self.notifications_shared.clear_all().unwrap_or_default();
        if let Ok(mut guard) = self.latest_notifications.lock() {
            *guard = snap.clone();
        }
        snap
    }

    pub fn mark_notifications_read(&self) -> NotificationsState {
        let snap = self
            .notifications_shared
            .mark_all_read()
            .unwrap_or_default();
        if let Ok(mut guard) = self.latest_notifications.lock() {
            *guard = snap.clone();
        }
        snap
    }

    pub fn add_dropped_files_async(&self, paths: Vec<String>) {
        let stash = Arc::clone(&self.stash_shared);
        let sink = Arc::clone(&self.sink);
        let _ = std::thread::Builder::new()
            .name(String::from("limzshell-stash-drop"))
            .spawn(move || {
                let mut latest: Option<Vec<StashItem>> = None;
                for path in paths {
                    if let Ok((_, snapshot)) = stash.add_path(&path, false) {
                        latest = Some(snapshot);
                    }
                }
                if let Some(items) = latest {
                    sink.emit(ShellEvent::StashUpdated(items));
                }
            });
    }

    pub fn remove_stash_item(&self, id: &str) -> Vec<StashItem> {
        let items = self
            .stash_shared
            .remove(id)
            .map(|(_, list)| list)
            .unwrap_or_else(|_| self.stash_snapshot());
        if let Ok(mut guard) = self.latest_stash.lock() {
            *guard = items.clone();
        }
        items
    }

    pub fn copy_stash_file_async(&self, path: String) {
        let _ = std::thread::Builder::new()
            .name(String::from("limzshell-stash-copy"))
            .spawn(move || {
                let _ = copy_stash_item_to_clipboard_blocking(&path, None);
            });
    }

    pub fn copy_clipboard_item_async(&self, id: String) {
        let shared = Arc::clone(&self.clipboard_shared);
        let _ = std::thread::Builder::new()
            .name(String::from("limzshell-clip-copy"))
            .spawn(move || {
                let _ = shared.copy_item_blocking(&id);
            });
    }

    pub fn toggle_pin_clipboard_item(&self, id: &str) -> Vec<ClipboardItem> {
        let items = self
            .clipboard_shared
            .toggle_pin(id)
            .map(|(_, list)| list)
            .unwrap_or_else(|_| self.clipboard_snapshot());
        if let Ok(mut guard) = self.latest_clipboard.lock() {
            *guard = items.clone();
        }
        items
    }

    pub fn delete_clipboard_item(&self, id: &str) -> Vec<ClipboardItem> {
        let items = self
            .clipboard_shared
            .delete_item(id)
            .map(|(_, list)| list)
            .unwrap_or_else(|_| self.clipboard_snapshot());
        if let Ok(mut guard) = self.latest_clipboard.lock() {
            *guard = items.clone();
        }
        items
    }

    pub fn clear_unpinned_stash_and_clipboard(&self) -> (Vec<StashItem>, Vec<ClipboardItem>) {
        let stash_items = self.stash_shared.clear().unwrap_or_default();
        let clip_items = self.clipboard_shared.clear_unpinned().unwrap_or_default();
        if let Ok(mut guard) = self.latest_stash.lock() {
            *guard = stash_items.clone();
        }
        if let Ok(mut guard) = self.latest_clipboard.lock() {
            *guard = clip_items.clone();
        }
        (stash_items, clip_items)
    }

    pub fn dropzone_zip_async(&self, path: String) {
        let feedback = Arc::clone(&self.dropzone_feedback);
        let raw_hwnd = self.raw_hwnd;
        let _ = std::thread::Builder::new()
            .name(String::from("limzshell-dz-zip"))
            .spawn(move || {
                let msg = match zip_files_blocking(vec![path]) {
                    Ok(res) => (String::from("Archive Ready"), res.summary),
                    Err(err) => (String::from("Zip Failed"), err),
                };
                if let Ok(mut guard) = feedback.lock() {
                    *guard = Some(msg);
                }
                if raw_hwnd != 0 {
                    unsafe {
                        let _ = PostMessageW(
                            HWND(raw_hwnd as *mut core::ffi::c_void),
                            WM_APP_CORE_EVENT,
                            WPARAM(CORE_EVENT_DROPZONE_FEEDBACK),
                            LPARAM(0),
                        );
                    }
                }
            });
    }

    pub fn dropzone_convert_png_async(&self, path: String) {
        let feedback = Arc::clone(&self.dropzone_feedback);
        let raw_hwnd = self.raw_hwnd;
        let _ = std::thread::Builder::new()
            .name(String::from("limzshell-dz-img"))
            .spawn(move || {
                let msg = match process_images_blocking(
                    vec![path],
                    DropzoneImageFormat::Png,
                    DropzoneResizePreset::Original,
                ) {
                    Ok(res) => (String::from("Image Converted"), res.summary),
                    Err(err) => (String::from("Convert Failed"), err),
                };
                if let Ok(mut guard) = feedback.lock() {
                    *guard = Some(msg);
                }
                if raw_hwnd != 0 {
                    unsafe {
                        let _ = PostMessageW(
                            HWND(raw_hwnd as *mut core::ffi::c_void),
                            WM_APP_CORE_EVENT,
                            WPARAM(CORE_EVENT_DROPZONE_FEEDBACK),
                            LPARAM(0),
                        );
                    }
                }
            });
    }

    pub fn dropzone_reveal_async(&self, path: String) {
        let _ = std::thread::Builder::new()
            .name(String::from("limzshell-dz-reveal"))
            .spawn(move || {
                let _ = reveal_path_blocking(path);
            });
    }

    pub fn shutdown(&mut self) {
        if self.shut_down {
            return;
        }
        self.shut_down = true;
        self.battery_paused.store(true, Ordering::Release);
        stop_hud_watchers();
        stop_clipboard_watcher();
        stop_notification_watcher();
        stop_flyout_cloak_watcher();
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
    use limzshell_core::events::HardwareHudKind;
    use limzshell_core::models::{BatterySourceKind, NotificationSource};

    #[test]
    fn native_event_sink_stores_all_phase2b_snapshots_without_hwnd() {
        let latest_media = Arc::new(Mutex::new(MediaState::default()));
        let latest_batteries = Arc::new(Mutex::new(Vec::new()));
        let latest_notifications = Arc::new(Mutex::new(NotificationsState::default()));
        let pending_incoming_notification = Arc::new(Mutex::new(None));
        let latest_stash = Arc::new(Mutex::new(Vec::new()));
        let latest_clipboard = Arc::new(Mutex::new(Vec::new()));
        let latest_hud = Arc::new(Mutex::new(None));

        let sink = NativeEventSink {
            raw_hwnd: 0,
            latest_media: Arc::clone(&latest_media),
            latest_batteries: Arc::clone(&latest_batteries),
            latest_notifications: Arc::clone(&latest_notifications),
            pending_incoming_notification: Arc::clone(&pending_incoming_notification),
            latest_stash: Arc::clone(&latest_stash),
            latest_clipboard: Arc::clone(&latest_clipboard),
            latest_hud: Arc::clone(&latest_hud),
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

        let notif = ShellNotification {
            id: String::from("n-1"),
            app_name: String::from("Discord"),
            title: String::from("Ping"),
            body: String::from("Hello"),
            timestamp_ms: 42,
            source: NotificationSource::Windows,
            is_read: false,
        };
        sink.emit(ShellEvent::IncomingNotification(notif.clone()));
        assert_eq!(*pending_incoming_notification.lock().unwrap(), Some(notif));

        let hud = HardwareHudEvent {
            kind: HardwareHudKind::Volume,
            level: 74,
            muted: false,
        };
        sink.emit(ShellEvent::HardwareHudUpdated(hud));
        assert_eq!(*latest_hud.lock().unwrap(), Some(hud));
    }
}

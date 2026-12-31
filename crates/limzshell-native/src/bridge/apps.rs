use std::sync::atomic::Ordering;
use std::sync::Arc;

use limzshell_core::events::{HardwareHudEvent, ShellEvent, WeatherSnapshot};
use limzshell_core::models::{
    AppLaunchStat, BatteryDevice, CaffeinePreset, CaffeineStatus, ClipboardItem,
    DropzoneImageFormat, DropzoneResizePreset, FullscreenEvent, InstalledApp, MediaState,
    NotificationsState, PrivacyIndicatorState, RunningApp, ShellCustomizationConfig,
    ShellNotification, StashItem, SystemStats, WindowsPinnedApp,
};
use limzshell_core::os::caffeine::set_caffeine_preset;
use limzshell_core::services::apps::{
    activate_window_hwnd_core, close_window_hwnd_core, collect_windows_taskbar_pins_core,
    default_pinned_apps, focus_or_toggle_window_core, get_or_extract_icon_png_bytes,
    launch_app_target_blocking, load_pinned_apps_from_disk, pin_app_to_list,
    reorder_pinned_app_in_list, resolve_pinned_apps_path, save_pinned_apps_to_disk,
    unpin_app_from_list,
};
use limzshell_core::services::battery::{collect_all_batteries, notify_power_status_changed};
use limzshell_core::services::customization::load_customization_or_default;
use limzshell_core::services::dropzone::{
    process_images_blocking, reveal_path_blocking, zip_files_blocking,
};
use limzshell_core::services::media::{MediaAction, MediaThumbnailRgba};
use limzshell_core::services::notifications::NotificationAccessStatus;
use limzshell_core::services::preview::RawWindowPreviewBgra;
use limzshell_core::services::search::{
    extract_installed_app_icon_png_core, index_installed_apps_core, normalize_stat_app_key,
    record_launch_stat_in_vec, MAX_LAUNCH_STATS_ENTRIES,
};
use limzshell_core::services::stash::copy_stash_item_to_clipboard_blocking;
use limzshell_core::services::switcher::collect_switcher_windows_core;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, SW_SHOWNORMAL};

use super::sink::{
    NativeEventSink, CORE_EVENT_DROPZONE_FEEDBACK, CORE_EVENT_INSTALLED_APPS, WM_APP_CORE_EVENT,
};
use super::workers::IoWorkerCmd;
use super::CoreBridge;

impl CoreBridge {
    pub fn installed_apps_snapshot(&self) -> Vec<InstalledApp> {
        self.installed_apps
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn launch_stats_snapshot(&self) -> Vec<AppLaunchStat> {
        self.launch_stats
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn refresh_installed_apps_async(&self) {
        let apps_slot = Arc::clone(&self.installed_apps);
        let hints_slot = Arc::clone(&self.installed_icon_hints);
        let search_hwnd = Arc::clone(&self.win_search_hwnd);
        let _ = std::thread::Builder::new()
            .name(String::from("limzshell-app-index"))
            .spawn(move || {
                let (apps, hints) = index_installed_apps_core();
                if let Ok(mut g) = apps_slot.lock() {
                    *g = apps;
                }
                if let Ok(mut g) = hints_slot.lock() {
                    *g = hints;
                }
                NativeEventSink::post_to(&search_hwnd, CORE_EVENT_INSTALLED_APPS);
            });
    }

    pub fn record_app_launch_async(&self, launch_path: &str) {
        let Some(key) = normalize_stat_app_key(launch_path) else {
            return;
        };
        let now_ms = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let snapshot = if let Ok(mut guard) = self.launch_stats.lock() {
            record_launch_stat_in_vec(&mut guard, &key, now_ms, MAX_LAUNCH_STATS_ENTRIES);
            guard.clone()
        } else {
            return;
        };
        if let Some(ref tx) = self.io_tx {
            let _ = tx.send(IoWorkerCmd::SaveLaunchStats(snapshot));
        }
    }

    pub fn get_installed_app_icon_png(&self, launch_path: &str) -> Option<Vec<u8>> {
        let key = launch_path.trim().to_ascii_lowercase();
        let hint = self
            .installed_icon_hints
            .lock()
            .ok()
            .and_then(|g| g.get(&key).cloned());
        extract_installed_app_icon_png_core(launch_path, hint.as_ref(), Some(&self.icon_cache))
    }

    pub fn collect_switcher_windows(&self) -> Vec<RunningApp> {
        collect_switcher_windows_core(Some(&self.icon_cache), false)
    }

    pub fn request_alt_tab_preview_async(&self, hwnd: isize, target_hwnd: HWND) {
        if let Some(ref tx) = self.io_tx {
            let _ = tx.send(IoWorkerCmd::CaptureAltTabPreview {
                hwnd,
                target_hwnd: target_hwnd.0 as isize,
            });
        }
    }

    pub fn load_startup_customization() -> ShellCustomizationConfig {
        load_customization_or_default(None)
    }

    pub fn load_initial_pinned_apps(&self) -> Vec<WindowsPinnedApp> {
        let disk_path = resolve_pinned_apps_path();
        if let Some(ref path) = disk_path {
            if let Some(pins) = load_pinned_apps_from_disk(path) {
                if !pins.is_empty() {
                    return pins;
                }
            }
        }
        let win_pins = collect_windows_taskbar_pins_core(Some(&self.icon_cache), false);
        let initial = if !win_pins.is_empty() {
            win_pins
        } else {
            default_pinned_apps()
        };
        if let Some(ref path) = disk_path {
            let _ = save_pinned_apps_to_disk(path, &initial);
        }
        initial
    }

    pub fn reorder_pinned_apps(
        &self,
        pins: &mut Vec<WindowsPinnedApp>,
        from_idx: usize,
        to_idx: usize,
    ) -> bool {
        if !reorder_pinned_app_in_list(pins, from_idx, to_idx) {
            return false;
        }
        if let Some(path) = resolve_pinned_apps_path() {
            let _ = save_pinned_apps_to_disk(&path, pins);
        }
        true
    }

    pub fn toggle_pin_app(
        &self,
        pins: &mut Vec<WindowsPinnedApp>,
        app_key: &str,
        name: &str,
        launch_path: Option<&str>,
    ) {
        if unpin_app_from_list(pins, app_key) {
            if let Some(path) = resolve_pinned_apps_path() {
                let _ = save_pinned_apps_to_disk(&path, pins);
            }
            return;
        }
        let Some(lp) = launch_path.filter(|s| !s.trim().is_empty()) else {
            return;
        };
        let entry = WindowsPinnedApp {
            id: format!("pin-{}", app_key.to_ascii_lowercase()),
            app_key: app_key.to_ascii_lowercase(),
            name: name.to_string(),
            launch_path: lp.to_string(),
            args: None,
            icon_base64: None,
        };
        if pin_app_to_list(pins, entry) {
            if let Some(path) = resolve_pinned_apps_path() {
                let _ = save_pinned_apps_to_disk(&path, pins);
            }
        }
    }

    /// Reads raw PNG bytes directly from `BoundedIconCache` (or extracts once via Win32). Zero Base64.
    pub fn get_app_icon_png_bytes(&self, cache_key: &str, hwnd: Option<HWND>) -> Option<Vec<u8>> {
        get_or_extract_icon_png_bytes(Some(&self.icon_cache), hwnd, Some(cache_key))
    }

    pub fn notification_access_status(&self) -> NotificationAccessStatus {
        self.notification_access
            .lock()
            .map(|guard| *guard)
            .unwrap_or(NotificationAccessStatus::Unavailable)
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

    pub fn caffeine_snapshot(&self) -> CaffeineStatus {
        self.latest_caffeine
            .lock()
            .map(|guard| *guard)
            .unwrap_or_default()
    }

    pub fn toggle_caffeine(&self) -> CaffeineStatus {
        let next = if self.caffeine_snapshot().active {
            CaffeinePreset::Off
        } else {
            CaffeinePreset::Indefinite
        };
        set_caffeine_preset(Arc::clone(&self.sink), next).unwrap_or_default()
    }

    pub fn privacy_snapshot(&self) -> PrivacyIndicatorState {
        self.latest_privacy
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

    pub fn dock_apps_snapshot(&self) -> Vec<RunningApp> {
        self.latest_dock_apps
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }

    pub fn weather_snapshot(&self) -> WeatherSnapshot {
        self.latest_weather
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }

    pub fn stats_snapshot(&self) -> SystemStats {
        self.latest_stats
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }

    pub fn fullscreen_snapshot(&self) -> FullscreenEvent {
        self.latest_fullscreen
            .lock()
            .map(|guard| guard.clone())
            .unwrap_or_default()
    }

    pub fn take_ready_preview(&self) -> Option<RawWindowPreviewBgra> {
        self.latest_preview
            .lock()
            .ok()
            .and_then(|mut guard| guard.take())
    }

    pub fn request_window_preview_async(&self, hwnd: isize) {
        if let Some(ref tx) = self.io_tx {
            let _ = tx.send(IoWorkerCmd::CaptureDockPreview { hwnd });
        }
    }

    pub fn launch_app_async(&self, launch_path: String, args: Option<String>) {
        let _ = std::thread::Builder::new()
            .name(String::from("limzshell-app-launch"))
            .spawn(move || {
                let _ = launch_app_target_blocking(&launch_path, args.as_deref());
            });
    }

    pub fn launch_task_manager(&self) {
        // ShellExecuteW handles UAC elevation cleanly when invoked from an asInvoker process.
        unsafe {
            let _ = ShellExecuteW(
                HWND(std::ptr::null_mut()),
                w!("open"),
                w!("taskmgr.exe"),
                PCWSTR::null(),
                PCWSTR::null(),
                SW_SHOWNORMAL,
            );
        }
    }

    pub fn focus_or_toggle_window(&self, hwnd: isize) {
        let _ = focus_or_toggle_window_core(hwnd);
    }

    pub fn activate_window(&self, hwnd: isize) {
        let _ = activate_window_hwnd_core(hwnd);
    }

    pub fn close_window(&self, hwnd: isize) {
        let _ = close_window_hwnd_core(hwnd);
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
        let top_hwnd = Arc::clone(&self.top_pill_hwnd);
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
                let raw = top_hwnd.load(Ordering::Acquire);
                if raw != 0 {
                    unsafe {
                        let _ = PostMessageW(
                            HWND(raw as *mut core::ffi::c_void),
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
        let top_hwnd = Arc::clone(&self.top_pill_hwnd);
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
                let raw = top_hwnd.load(Ordering::Acquire);
                if raw != 0 {
                    unsafe {
                        let _ = PostMessageW(
                            HWND(raw as *mut core::ffi::c_void),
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
}

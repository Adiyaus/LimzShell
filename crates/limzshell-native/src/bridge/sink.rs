use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{Arc, Mutex};

use limzshell_core::events::{HardwareHudEvent, ShellEvent, ShellEventSink, WeatherSnapshot};
use limzshell_core::models::{
    AudioSessionVolume, BatteryDevice, CaffeineStatus, ClipboardItem, FullscreenEvent,
    FullscreenMode, MediaState, NotificationsState, PrivacyIndicatorState, QuickControlsState,
    RunningApp, ShellNotification, StashItem, SystemStats,
};
use limzshell_core::os::keyboard_hook::set_fullscreen_bypass_core;
use limzshell_core::services::updater::{UpdaterPhase, UpdaterStatus};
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
pub const CORE_EVENT_DOCK_APPS: usize = 11;
pub const CORE_EVENT_WEATHER: usize = 12;
pub const CORE_EVENT_STATS: usize = 13;
pub const CORE_EVENT_FULLSCREEN: usize = 14;
pub const CORE_EVENT_PREVIEW_READY: usize = 15;
pub const CORE_EVENT_AUDIO_SESSIONS: usize = 16;
pub const CORE_EVENT_NETWORK_RADIO: usize = 17;
pub const CORE_EVENT_WIFI_LIST: usize = 18;
pub const CORE_EVENT_BT_LIST: usize = 19;
pub const CORE_EVENT_MIC_STATUS: usize = 20;
pub const CORE_EVENT_WIN_SEARCH_TOGGLE: usize = 21;
pub const CORE_EVENT_ALT_TAB_STEP: usize = 22;
pub const CORE_EVENT_ALT_TAB_COMMIT: usize = 23;
pub const CORE_EVENT_ALT_TAB_CANCEL: usize = 24;
pub const CORE_EVENT_ALT_TAB_CLOSE_SELECTED: usize = 28;
pub const CORE_EVENT_INSTALLED_APPS: usize = 25;
pub const CORE_EVENT_UPDATER: usize = 26;
pub const CORE_EVENT_AUDIO_OUTPUTS: usize = 27;

pub(super) struct NativeEventSink {
    pub(super) top_pill_hwnd: Arc<AtomicIsize>,
    pub(super) bottom_dock_hwnd: Arc<AtomicIsize>,
    pub(super) win_search_hwnd: Arc<AtomicIsize>,
    pub(super) alt_tab_hwnd: Arc<AtomicIsize>,
    pub(super) settings_hwnd: Arc<AtomicIsize>,
    pub(super) latest_media: Arc<Mutex<MediaState>>,
    pub(super) latest_batteries: Arc<Mutex<Vec<BatteryDevice>>>,
    pub(super) latest_caffeine: Arc<Mutex<CaffeineStatus>>,
    pub(super) latest_privacy: Arc<Mutex<PrivacyIndicatorState>>,
    pub(super) latest_notifications: Arc<Mutex<NotificationsState>>,
    pub(super) pending_incoming_notification: Arc<Mutex<Option<ShellNotification>>>,
    pub(super) latest_stash: Arc<Mutex<Vec<StashItem>>>,
    pub(super) latest_clipboard: Arc<Mutex<Vec<ClipboardItem>>>,
    pub(super) latest_hud: Arc<Mutex<Option<HardwareHudEvent>>>,
    pub(super) latest_volume: Arc<Mutex<(u8, bool)>>,
    pub(super) latest_brightness: Arc<Mutex<(bool, u8)>>,
    pub(super) latest_dock_apps: Arc<Mutex<Vec<RunningApp>>>,
    pub(super) latest_weather: Arc<Mutex<WeatherSnapshot>>,
    pub(super) latest_stats: Arc<Mutex<SystemStats>>,
    pub(super) latest_fullscreen: Arc<Mutex<FullscreenEvent>>,
    pub(super) latest_audio_sessions: Arc<Mutex<Vec<AudioSessionVolume>>>,
    pub(super) latest_network: Arc<Mutex<QuickControlsState>>,
    pub(super) latest_updater: Arc<Mutex<UpdaterStatus>>,
    pub(super) stats_paused: Arc<AtomicBool>,
}

impl NativeEventSink {
    pub(super) fn post_to(target: &AtomicIsize, kind: usize) {
        Self::post_to_with_lparam(target, kind, 0);
    }

    pub(super) fn post_to_with_lparam(target: &AtomicIsize, kind: usize, lparam: isize) {
        let raw = target.load(Ordering::Acquire);
        if raw != 0 {
            let hwnd = HWND(raw as *mut core::ffi::c_void);
            unsafe {
                let _ = PostMessageW(hwnd, WM_APP_CORE_EVENT, WPARAM(kind), LPARAM(lparam));
            }
        }
    }
}

impl ShellEventSink for NativeEventSink {
    fn emit(&self, event: ShellEvent) {
        match event {
            ShellEvent::MediaUpdated(state) => {
                if let Ok(mut guard) = self.latest_media.lock() {
                    *guard = state;
                }
                Self::post_to(&self.top_pill_hwnd, CORE_EVENT_MEDIA);
                Self::post_to(&self.bottom_dock_hwnd, CORE_EVENT_MEDIA);
            }
            ShellEvent::BatteryUpdated(devices) => {
                if let Ok(mut guard) = self.latest_batteries.lock() {
                    *guard = devices;
                }
                Self::post_to(&self.top_pill_hwnd, CORE_EVENT_BATTERY);
                Self::post_to(&self.bottom_dock_hwnd, CORE_EVENT_BATTERY);
            }
            ShellEvent::CaffeineUpdated(status) => {
                if let Ok(mut guard) = self.latest_caffeine.lock() {
                    *guard = status;
                }
                Self::post_to(&self.bottom_dock_hwnd, CORE_EVENT_CAFFEINE);
            }
            ShellEvent::PrivacyUpdated(privacy) => {
                if let Ok(mut guard) = self.latest_privacy.lock() {
                    *guard = privacy;
                }
                Self::post_to(&self.bottom_dock_hwnd, CORE_EVENT_PRIVACY);
            }
            ShellEvent::NotificationsUpdated(state) => {
                if let Ok(mut guard) = self.latest_notifications.lock() {
                    *guard = state;
                }
                Self::post_to(&self.top_pill_hwnd, CORE_EVENT_NOTIFICATIONS);
                Self::post_to(&self.bottom_dock_hwnd, CORE_EVENT_NOTIFICATIONS);
            }
            ShellEvent::IncomingNotification(notif) => {
                if let Ok(mut guard) = self.pending_incoming_notification.lock() {
                    *guard = Some(notif);
                }
                Self::post_to(&self.top_pill_hwnd, CORE_EVENT_INCOMING_NOTIFICATION);
            }
            ShellEvent::StashUpdated(items) => {
                if let Ok(mut guard) = self.latest_stash.lock() {
                    *guard = items;
                }
                Self::post_to(&self.top_pill_hwnd, CORE_EVENT_STASH);
            }
            ShellEvent::ClipboardUpdated(items) => {
                if let Ok(mut guard) = self.latest_clipboard.lock() {
                    *guard = items;
                }
                Self::post_to(&self.top_pill_hwnd, CORE_EVENT_CLIPBOARD);
            }
            ShellEvent::HardwareHudUpdated(hud) => {
                match hud.kind {
                    limzshell_core::events::HardwareHudKind::Volume => {
                        if let Ok(mut guard) = self.latest_volume.lock() {
                            *guard = (hud.level, hud.muted);
                        }
                        Self::post_to(&self.bottom_dock_hwnd, CORE_EVENT_HARDWARE_HUD);
                    }
                    limzshell_core::events::HardwareHudKind::Brightness => {
                        if let Ok(mut guard) = self.latest_brightness.lock() {
                            *guard = (true, hud.level);
                        }
                        Self::post_to(&self.bottom_dock_hwnd, CORE_EVENT_HARDWARE_HUD);
                    }
                }
                if let Ok(mut guard) = self.latest_hud.lock() {
                    *guard = Some(hud);
                }
                Self::post_to(&self.top_pill_hwnd, CORE_EVENT_HARDWARE_HUD);
            }
            ShellEvent::DockAppsUpdated(apps) => {
                if let Ok(mut guard) = self.latest_dock_apps.lock() {
                    *guard = apps;
                }
                Self::post_to(&self.bottom_dock_hwnd, CORE_EVENT_DOCK_APPS);
            }
            ShellEvent::WeatherUpdated(weather) => {
                if let Ok(mut guard) = self.latest_weather.lock() {
                    *guard = weather;
                }
                Self::post_to(&self.bottom_dock_hwnd, CORE_EVENT_WEATHER);
            }
            ShellEvent::StatsUpdated(stats) => {
                if let Ok(mut guard) = self.latest_stats.lock() {
                    *guard = stats;
                }
                Self::post_to(&self.bottom_dock_hwnd, CORE_EVENT_STATS);
            }
            ShellEvent::FullscreenChanged(fs) => {
                self.stats_paused.store(fs.is_fullscreen, Ordering::Release);
                set_fullscreen_bypass_core(fs.mode == FullscreenMode::ExclusiveGame);
                if let Ok(mut guard) = self.latest_fullscreen.lock() {
                    *guard = fs;
                }
                Self::post_to(&self.top_pill_hwnd, CORE_EVENT_FULLSCREEN);
                Self::post_to(&self.bottom_dock_hwnd, CORE_EVENT_FULLSCREEN);
            }
            ShellEvent::WinSearchToggle => {
                Self::post_to(&self.win_search_hwnd, CORE_EVENT_WIN_SEARCH_TOGGLE);
            }
            ShellEvent::AltTabStep { reverse } => {
                Self::post_to_with_lparam(
                    &self.alt_tab_hwnd,
                    CORE_EVENT_ALT_TAB_STEP,
                    if reverse { 1 } else { 0 },
                );
            }
            ShellEvent::AltTabCommit => {
                Self::post_to(&self.alt_tab_hwnd, CORE_EVENT_ALT_TAB_COMMIT);
            }
            ShellEvent::AltTabCancel => {
                Self::post_to(&self.alt_tab_hwnd, CORE_EVENT_ALT_TAB_CANCEL);
            }
            ShellEvent::AltTabCloseSelected => {
                Self::post_to(&self.alt_tab_hwnd, CORE_EVENT_ALT_TAB_CLOSE_SELECTED);
            }
            ShellEvent::AudioSessionsUpdated(sessions) => {
                if let Ok(mut guard) = self.latest_audio_sessions.lock() {
                    *guard = sessions;
                }
                Self::post_to(&self.bottom_dock_hwnd, CORE_EVENT_AUDIO_SESSIONS);
            }
            ShellEvent::NetworkRadioUpdated(net) => {
                if let Ok(mut guard) = self.latest_network.lock() {
                    *guard = net;
                }
                Self::post_to(&self.bottom_dock_hwnd, CORE_EVENT_NETWORK_RADIO);
            }
            ShellEvent::SettingsUpdated(_) => {}
            ShellEvent::UpdateStatusUpdated(status) => {
                let notify_pill = matches!(status.phase, UpdaterPhase::UpdateAvailable { .. });
                if let Ok(mut guard) = self.latest_updater.lock() {
                    *guard = status;
                }
                Self::post_to(&self.settings_hwnd, CORE_EVENT_UPDATER);
                if notify_pill {
                    Self::post_to(&self.top_pill_hwnd, CORE_EVENT_UPDATER);
                }
            }
        }
    }
}

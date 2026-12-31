use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use limzshell_core::events::{HardwareHudEvent, ShellEvent, ShellEventSink, WeatherSnapshot};
use limzshell_core::models::{
    AppLaunchStat, AudioOutputDevice, AudioSessionVolume, BatteryDevice, BluetoothDeviceInfo,
    CaffeinePreset, CaffeineStatus, ClipboardItem, DropzoneImageFormat, DropzoneResizePreset,
    FullscreenEvent, FullscreenMode, InstalledApp, MediaState, MicrophoneStatus,
    NotificationsState, PrivacyIndicatorState, ProcessUsage, QuickControlsState, RunningApp,
    ShellCustomizationConfig, ShellNotification, StashItem, SystemStats, TaskbarSettings,
    WifiNetwork, WindowsPinnedApp,
};
use limzshell_core::os::autostart::{
    autostart_status_note as os_autostart_status_note,
    is_autostart_enabled as os_is_autostart_enabled,
    set_autostart_enabled as os_set_autostart_enabled, sync_autostart_path_if_enabled,
};
use limzshell_core::os::caffeine::{
    init_caffeine_subsystem, set_caffeine_preset, shutdown_caffeine,
};
use limzshell_core::os::flyout_cloak::{
    set_hardware_osd_suppression_enabled, set_toast_suppression_enabled,
    start_flyout_cloak_watcher, stop_flyout_cloak_watcher, RectBounds,
};
use limzshell_core::os::fullscreen::{start_fullscreen_watcher, stop_fullscreen_watcher};
use limzshell_core::os::keyboard_hook::{
    install_keyboard_hook_core, set_fullscreen_bypass_core, set_hook_interception_flags,
    set_switcher_active_core, uninstall_keyboard_hook_core,
};
use limzshell_core::os::privacy::{init_privacy_subsystem, shutdown_privacy_monitor};
use limzshell_core::os::taskbar::{
    apply_native_work_area_reservation, hide_windows_taskbar_core, install_core_panic_restore_hook,
    is_hide_taskbar_active, load_default_taskbar_settings, resolve_default_taskbar_settings_path,
    restore_windows_taskbar_core, save_taskbar_settings_to_disk, TaskbarHideHookGuard,
};
use limzshell_core::services::apps::{
    activate_window_hwnd_core, close_window_hwnd_core, collect_windows_taskbar_pins_core,
    default_pinned_apps, focus_or_toggle_window_core, get_or_extract_icon_png_bytes,
    launch_app_target_blocking, load_pinned_apps_from_disk, pin_app_to_list,
    reorder_pinned_app_in_list, resolve_pinned_apps_path, save_pinned_apps_to_disk,
    start_running_apps_watcher, stop_running_apps_watcher, unpin_app_from_list,
};
use limzshell_core::services::battery::{
    collect_all_batteries, notify_power_status_changed, start_battery_watcher, BatterySharedState,
};
use limzshell_core::services::controls::{
    apply_microphone_mute_core, connect_wifi_core, disconnect_wifi_core, execute_power_action_core,
    list_audio_output_devices_core, list_audio_sessions_core, list_bluetooth_devices_core,
    list_wifi_networks_core, read_microphone_status_core, read_network_and_radios_core,
    set_app_session_mute_core, set_app_session_volume_core, set_default_audio_device_core,
    toggle_bluetooth_radio_core, toggle_wifi_radio_core, PowerAction,
};
use limzshell_core::services::customization::{
    load_customization_or_default, resolve_default_customization_path, save_customization_to_path,
};
use limzshell_core::services::dropzone::{
    process_images_blocking, reveal_path_blocking, zip_files_blocking,
};
use limzshell_core::services::hud::{
    drain_latest_brightness, enter_com_mta, read_brightness, read_volume_and_mute,
    set_brightness_blocking, set_master_mute_blocking, set_master_volume_blocking,
    start_hud_watchers, stop_hud_watchers,
};
use limzshell_core::services::icon_cache::BoundedIconCache;
use limzshell_core::services::media::{
    start_media_watcher, MediaAction, MediaSharedState, MediaThumbnailRgba,
};
use limzshell_core::services::notifications::{
    query_notification_access_status, start_notification_watcher, stop_notification_watcher,
    NotificationAccessStatus, NotificationsSharedState,
};
use limzshell_core::services::preview::{capture_window_preview_pbgra, RawWindowPreviewBgra};
use limzshell_core::services::search::{
    extract_installed_app_icon_png_core, index_installed_apps_core, load_stats_from_file,
    normalize_stat_app_key, record_launch_stat_in_vec, resolve_default_launch_stats_path,
    save_stats_to_file_atomic, AppIconHint, MAX_LAUNCH_STATS_ENTRIES,
};
use limzshell_core::services::stash::{
    copy_stash_item_to_clipboard_blocking, start_clipboard_watcher, stop_clipboard_watcher,
    ClipboardSharedState, StashSharedState,
};
use limzshell_core::services::stats::{
    format_clean_app_name, normalize_app_key, rank_top_processes, SystemSharedState,
};
use limzshell_core::services::switcher::collect_switcher_windows_core;
use limzshell_core::services::updater::{
    check_latest_release_blocking, current_app_version, download_and_verify_installer_blocking,
    launch_verified_installer, UpdaterPhase, UpdaterStatus,
};
use limzshell_core::services::weather::{
    start_weather_watcher, stop_weather_watcher, trigger_weather_refresh,
};
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, SW_SHOWNORMAL, WM_APP};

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

const NATIVE_ALBUM_ART_MAX_DIM: u32 = 112;
const STATS_POLL_INTERVAL: Duration = Duration::from_secs(2);
const BRIGHTNESS_WORKER_THROTTLE: Duration = Duration::from_millis(30);

struct NativeEventSink {
    top_pill_hwnd: Arc<AtomicIsize>,
    bottom_dock_hwnd: Arc<AtomicIsize>,
    win_search_hwnd: Arc<AtomicIsize>,
    alt_tab_hwnd: Arc<AtomicIsize>,
    settings_hwnd: Arc<AtomicIsize>,
    latest_media: Arc<Mutex<MediaState>>,
    latest_batteries: Arc<Mutex<Vec<BatteryDevice>>>,
    latest_caffeine: Arc<Mutex<CaffeineStatus>>,
    latest_privacy: Arc<Mutex<PrivacyIndicatorState>>,
    latest_notifications: Arc<Mutex<NotificationsState>>,
    pending_incoming_notification: Arc<Mutex<Option<ShellNotification>>>,
    latest_stash: Arc<Mutex<Vec<StashItem>>>,
    latest_clipboard: Arc<Mutex<Vec<ClipboardItem>>>,
    latest_hud: Arc<Mutex<Option<HardwareHudEvent>>>,
    latest_volume: Arc<Mutex<(u8, bool)>>,
    latest_brightness: Arc<Mutex<(bool, u8)>>,
    latest_dock_apps: Arc<Mutex<Vec<RunningApp>>>,
    latest_weather: Arc<Mutex<WeatherSnapshot>>,
    latest_stats: Arc<Mutex<SystemStats>>,
    latest_fullscreen: Arc<Mutex<FullscreenEvent>>,
    latest_audio_sessions: Arc<Mutex<Vec<AudioSessionVolume>>>,
    latest_network: Arc<Mutex<QuickControlsState>>,
    latest_updater: Arc<Mutex<UpdaterStatus>>,
    stats_paused: Arc<AtomicBool>,
}

impl NativeEventSink {
    fn post_to(target: &AtomicIsize, kind: usize) {
        Self::post_to_with_lparam(target, kind, 0);
    }

    fn post_to_with_lparam(target: &AtomicIsize, kind: usize, lparam: isize) {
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

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum StatsWatcherCmd {
    SampleNow,
    Stop,
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum AudioWorkerCmd {
    SetMasterVolume(u8),
    SetMasterMute(bool),
    SetAppVolume { session_id: String, percent: u8 },
    SetAppMute { session_id: String, muted: bool },
    RefreshSessions,
    RefreshOutputs,
    SetDefaultOutput(String),
    Stop,
}

fn push_coalesced_audio_cmd(batch: &mut Vec<AudioWorkerCmd>, cmd: AudioWorkerCmd) -> bool {
    match cmd {
        AudioWorkerCmd::Stop => return true,
        AudioWorkerCmd::SetMasterVolume(v) => {
            batch.retain(|c| !matches!(c, AudioWorkerCmd::SetMasterVolume(_)));
            batch.push(AudioWorkerCmd::SetMasterVolume(v));
        }
        AudioWorkerCmd::SetMasterMute(m) => {
            batch.retain(|c| !matches!(c, AudioWorkerCmd::SetMasterMute(_)));
            batch.push(AudioWorkerCmd::SetMasterMute(m));
        }
        AudioWorkerCmd::SetAppVolume {
            session_id,
            percent,
        } => {
            batch.retain(|c| {
                !matches!(c, AudioWorkerCmd::SetAppVolume { session_id: s, .. } if *s == session_id)
            });
            batch.push(AudioWorkerCmd::SetAppVolume {
                session_id,
                percent,
            });
        }
        AudioWorkerCmd::SetAppMute { session_id, muted } => {
            batch.retain(|c| {
                !matches!(c, AudioWorkerCmd::SetAppMute { session_id: s, .. } if *s == session_id)
            });
            batch.push(AudioWorkerCmd::SetAppMute { session_id, muted });
        }
        AudioWorkerCmd::RefreshSessions => {
            if !batch
                .iter()
                .any(|c| matches!(c, AudioWorkerCmd::RefreshSessions))
            {
                batch.push(AudioWorkerCmd::RefreshSessions);
            }
        }
        AudioWorkerCmd::RefreshOutputs => {
            if !batch
                .iter()
                .any(|c| matches!(c, AudioWorkerCmd::RefreshOutputs))
            {
                batch.push(AudioWorkerCmd::RefreshOutputs);
            }
        }
        AudioWorkerCmd::SetDefaultOutput(id) => {
            batch.retain(|c| !matches!(c, AudioWorkerCmd::SetDefaultOutput(_)));
            batch.push(AudioWorkerCmd::SetDefaultOutput(id));
        }
    }
    false
}

fn coalesce_audio_cmds(
    first: AudioWorkerCmd,
    rx: &mpsc::Receiver<AudioWorkerCmd>,
) -> (Vec<AudioWorkerCmd>, bool) {
    let mut batch = Vec::with_capacity(4);
    if push_coalesced_audio_cmd(&mut batch, first) {
        return (batch, true);
    }
    while let Ok(next) = rx.try_recv() {
        if push_coalesced_audio_cmd(&mut batch, next) {
            return (batch, true);
        }
    }
    (batch, false)
}

#[derive(Debug, Clone, PartialEq)]
enum IoWorkerCmd {
    CaptureDockPreview { hwnd: isize },
    CaptureAltTabPreview { hwnd: isize, target_hwnd: isize },
    RefreshNetworkAndMic,
    ToggleWifi,
    ToggleBluetooth,
    ToggleMicMute,
    RefreshWifiList { trigger_scan: bool },
    ConnectWifi(String),
    DisconnectWifi,
    RefreshBtList(Vec<BatteryDevice>),
    SaveLaunchStats(Vec<AppLaunchStat>),
    Stop,
}

fn push_coalesced_io_cmd(batch: &mut Vec<IoWorkerCmd>, cmd: IoWorkerCmd) -> bool {
    match cmd {
        IoWorkerCmd::Stop => return true,
        IoWorkerCmd::CaptureDockPreview { hwnd } => {
            batch.retain(|c| !matches!(c, IoWorkerCmd::CaptureDockPreview { .. }));
            batch.push(IoWorkerCmd::CaptureDockPreview { hwnd });
        }
        IoWorkerCmd::CaptureAltTabPreview { hwnd, target_hwnd } => {
            batch.retain(|c| !matches!(c, IoWorkerCmd::CaptureAltTabPreview { .. }));
            batch.push(IoWorkerCmd::CaptureAltTabPreview { hwnd, target_hwnd });
        }
        IoWorkerCmd::RefreshNetworkAndMic => {
            if !batch
                .iter()
                .any(|c| matches!(c, IoWorkerCmd::RefreshNetworkAndMic))
            {
                batch.push(IoWorkerCmd::RefreshNetworkAndMic);
            }
        }
        IoWorkerCmd::RefreshWifiList { trigger_scan } => {
            let mut merged_scan = trigger_scan;
            batch.retain(|c| {
                if let IoWorkerCmd::RefreshWifiList { trigger_scan: prev } = c {
                    merged_scan |= *prev;
                    false
                } else {
                    true
                }
            });
            batch.push(IoWorkerCmd::RefreshWifiList {
                trigger_scan: merged_scan,
            });
        }
        IoWorkerCmd::RefreshBtList(bats) => {
            batch.retain(|c| !matches!(c, IoWorkerCmd::RefreshBtList(_)));
            batch.push(IoWorkerCmd::RefreshBtList(bats));
        }
        IoWorkerCmd::SaveLaunchStats(stats) => {
            batch.retain(|c| !matches!(c, IoWorkerCmd::SaveLaunchStats(_)));
            batch.push(IoWorkerCmd::SaveLaunchStats(stats));
        }
        other => batch.push(other),
    }
    false
}

fn coalesce_io_cmds(
    first: IoWorkerCmd,
    rx: &mpsc::Receiver<IoWorkerCmd>,
) -> (Vec<IoWorkerCmd>, bool) {
    let mut batch = Vec::with_capacity(4);
    if push_coalesced_io_cmd(&mut batch, first) {
        return (batch, true);
    }
    while let Ok(next) = rx.try_recv() {
        if push_coalesced_io_cmd(&mut batch, next) {
            return (batch, true);
        }
    }
    (batch, false)
}

fn emit_network_radio_snapshot(sink: &Arc<dyn ShellEventSink>) {
    let (wifi_conn, wifi_en, bt_en, label) = read_network_and_radios_core();
    let (vol, muted) = read_volume_and_mute();
    let (b_ok, b_val) = read_brightness();
    sink.emit(ShellEvent::NetworkRadioUpdated(QuickControlsState {
        volume_percent: vol,
        is_muted: muted,
        brightness_supported: b_ok,
        brightness_percent: b_val,
        wifi_connected: wifi_conn,
        wifi_enabled: wifi_en,
        bluetooth_enabled: bt_en,
        network_label: label,
    }));
}

pub struct CoreBridge {
    top_pill_hwnd: Arc<AtomicIsize>,
    bottom_dock_hwnd: Arc<AtomicIsize>,
    win_search_hwnd: Arc<AtomicIsize>,
    alt_tab_hwnd: Arc<AtomicIsize>,
    settings_hwnd: Arc<AtomicIsize>,
    media_shared: Arc<MediaSharedState>,
    battery_shared: BatterySharedState,
    notifications_shared: Arc<NotificationsSharedState>,
    stash_shared: Arc<StashSharedState>,
    clipboard_shared: Arc<ClipboardSharedState>,
    icon_cache: Arc<Mutex<BoundedIconCache>>,
    sink: Arc<dyn ShellEventSink>,
    latest_media: Arc<Mutex<MediaState>>,
    latest_batteries: Arc<Mutex<Vec<BatteryDevice>>>,
    latest_caffeine: Arc<Mutex<CaffeineStatus>>,
    latest_privacy: Arc<Mutex<PrivacyIndicatorState>>,
    latest_notifications: Arc<Mutex<NotificationsState>>,
    pending_incoming_notification: Arc<Mutex<Option<ShellNotification>>>,
    latest_stash: Arc<Mutex<Vec<StashItem>>>,
    latest_clipboard: Arc<Mutex<Vec<ClipboardItem>>>,
    latest_hud: Arc<Mutex<Option<HardwareHudEvent>>>,
    latest_volume: Arc<Mutex<(u8, bool)>>,
    latest_brightness: Arc<Mutex<(bool, u8)>>,
    latest_dock_apps: Arc<Mutex<Vec<RunningApp>>>,
    latest_weather: Arc<Mutex<WeatherSnapshot>>,
    latest_stats: Arc<Mutex<SystemStats>>,
    latest_fullscreen: Arc<Mutex<FullscreenEvent>>,
    latest_preview: Arc<Mutex<Option<RawWindowPreviewBgra>>>,
    latest_audio_sessions: Arc<Mutex<Vec<AudioSessionVolume>>>,
    latest_audio_outputs: Arc<Mutex<Vec<AudioOutputDevice>>>,
    latest_network: Arc<Mutex<QuickControlsState>>,
    latest_wifi_list: Arc<Mutex<Vec<WifiNetwork>>>,
    latest_bt_list: Arc<Mutex<Vec<BluetoothDeviceInfo>>>,
    latest_mic: Arc<Mutex<MicrophoneStatus>>,
    latest_updater: Arc<Mutex<UpdaterStatus>>,
    updater_busy: Arc<AtomicBool>,
    installed_apps: Arc<Mutex<Vec<InstalledApp>>>,
    installed_icon_hints: Arc<Mutex<std::collections::HashMap<String, AppIconHint>>>,
    launch_stats: Arc<Mutex<Vec<AppLaunchStat>>>,
    dropzone_feedback: Arc<Mutex<Option<(String, String)>>>,
    battery_paused: Arc<AtomicBool>,
    stats_paused: Arc<AtomicBool>,
    stats_include_processes: Arc<AtomicBool>,
    stats_cmd_tx: Option<mpsc::Sender<StatsWatcherCmd>>,
    brightness_tx: Option<mpsc::Sender<Option<u8>>>,
    audio_tx: Option<mpsc::Sender<AudioWorkerCmd>>,
    io_tx: Option<mpsc::Sender<IoWorkerCmd>>,
    notification_access: Arc<Mutex<NotificationAccessStatus>>,
    taskbar_settings: TaskbarSettings,
    intercept_win_key: bool,
    intercept_alt_tab: bool,
    _taskbar_hook: Option<TaskbarHideHookGuard>,
    shut_down: bool,
}

impl CoreBridge {
    pub fn start(
        config: &ShellCustomizationConfig,
        primary_monitor_rect: Option<RectBounds>,
        primary_scale: f32,
    ) -> Self {
        install_core_panic_restore_hook();

        let top_pill_hwnd = Arc::new(AtomicIsize::new(0));
        let bottom_dock_hwnd = Arc::new(AtomicIsize::new(0));
        let win_search_hwnd = Arc::new(AtomicIsize::new(0));
        let alt_tab_hwnd = Arc::new(AtomicIsize::new(0));
        let settings_hwnd = Arc::new(AtomicIsize::new(0));
        let media_shared = Arc::new(MediaSharedState::new_native_rgba(NATIVE_ALBUM_ART_MAX_DIM));
        let battery_shared = BatterySharedState::default();
        let notifications_shared = Arc::new(NotificationsSharedState::default());
        let stash_shared = Arc::new(StashSharedState::default());
        let clipboard_shared = Arc::new(ClipboardSharedState::default());
        let icon_cache = Arc::new(Mutex::new(BoundedIconCache::default()));

        let latest_media = Arc::new(Mutex::new(MediaState::default()));
        let latest_batteries = Arc::new(Mutex::new(Vec::new()));
        let latest_caffeine = Arc::new(Mutex::new(CaffeineStatus::default()));
        let latest_privacy = Arc::new(Mutex::new(PrivacyIndicatorState::default()));
        let latest_notifications = Arc::new(Mutex::new(NotificationsState::default()));
        let pending_incoming_notification = Arc::new(Mutex::new(None));
        let latest_stash = Arc::new(Mutex::new(Vec::new()));
        let latest_clipboard = Arc::new(Mutex::new(Vec::new()));
        let latest_hud = Arc::new(Mutex::new(None));
        let latest_volume = Arc::new(Mutex::new((50u8, false)));
        let latest_brightness = Arc::new(Mutex::new((false, 100u8)));
        let latest_dock_apps = Arc::new(Mutex::new(Vec::new()));
        let latest_weather = Arc::new(Mutex::new(WeatherSnapshot::default()));
        let latest_stats = Arc::new(Mutex::new(SystemStats::default()));
        let latest_fullscreen = Arc::new(Mutex::new(FullscreenEvent::default()));
        let latest_preview = Arc::new(Mutex::new(None));
        let latest_audio_sessions = Arc::new(Mutex::new(Vec::new()));
        let latest_audio_outputs = Arc::new(Mutex::new(Vec::new()));
        let latest_network = Arc::new(Mutex::new(QuickControlsState {
            volume_percent: 50,
            is_muted: false,
            brightness_supported: false,
            brightness_percent: None,
            wifi_connected: false,
            wifi_enabled: false,
            bluetooth_enabled: false,
            network_label: String::from("Offline"),
        }));
        let latest_wifi_list = Arc::new(Mutex::new(Vec::new()));
        let latest_bt_list = Arc::new(Mutex::new(Vec::new()));
        let latest_mic = Arc::new(Mutex::new(MicrophoneStatus::default()));
        let latest_updater = Arc::new(Mutex::new(UpdaterStatus::default()));
        let updater_busy = Arc::new(AtomicBool::new(false));
        let installed_apps = Arc::new(Mutex::new(Vec::new()));
        let installed_icon_hints = Arc::new(Mutex::new(std::collections::HashMap::new()));
        let initial_launch_stats = resolve_default_launch_stats_path()
            .map(|p| load_stats_from_file(&p))
            .unwrap_or_default();
        let launch_stats = Arc::new(Mutex::new(initial_launch_stats));
        let dropzone_feedback = Arc::new(Mutex::new(None));
        let battery_paused = Arc::new(AtomicBool::new(false));
        let stats_paused = Arc::new(AtomicBool::new(false));
        let stats_include_processes = Arc::new(AtomicBool::new(false));
        let notification_access = Arc::new(Mutex::new(NotificationAccessStatus::Unavailable));

        let sink: Arc<dyn ShellEventSink> = Arc::new(NativeEventSink {
            top_pill_hwnd: Arc::clone(&top_pill_hwnd),
            bottom_dock_hwnd: Arc::clone(&bottom_dock_hwnd),
            win_search_hwnd: Arc::clone(&win_search_hwnd),
            alt_tab_hwnd: Arc::clone(&alt_tab_hwnd),
            settings_hwnd: Arc::clone(&settings_hwnd),
            latest_media: Arc::clone(&latest_media),
            latest_batteries: Arc::clone(&latest_batteries),
            latest_caffeine: Arc::clone(&latest_caffeine),
            latest_privacy: Arc::clone(&latest_privacy),
            latest_notifications: Arc::clone(&latest_notifications),
            pending_incoming_notification: Arc::clone(&pending_incoming_notification),
            latest_stash: Arc::clone(&latest_stash),
            latest_clipboard: Arc::clone(&latest_clipboard),
            latest_hud: Arc::clone(&latest_hud),
            latest_volume: Arc::clone(&latest_volume),
            latest_brightness: Arc::clone(&latest_brightness),
            latest_dock_apps: Arc::clone(&latest_dock_apps),
            latest_weather: Arc::clone(&latest_weather),
            latest_stats: Arc::clone(&latest_stats),
            latest_fullscreen: Arc::clone(&latest_fullscreen),
            latest_audio_sessions: Arc::clone(&latest_audio_sessions),
            latest_network: Arc::clone(&latest_network),
            latest_updater: Arc::clone(&latest_updater),
            stats_paused: Arc::clone(&stats_paused),
        });

        let taskbar_settings = load_default_taskbar_settings();
        let deferred_work_area = if taskbar_settings.hide_taskbar {
            hide_windows_taskbar_core();
            primary_monitor_rect.map(|mon| {
                (
                    mon,
                    primary_scale as f64,
                    taskbar_settings.maximized_behavior,
                    config.clone(),
                )
            })
        } else {
            None
        };
        let taskbar_hook = if taskbar_settings.hide_taskbar {
            Some(TaskbarHideHookGuard::install_on_current_ui_thread())
        } else {
            None
        };

        // Hydrate blocking OS/COM/WMI/WinRT queries and work-area broadcast off the UI thread.
        {
            let h_sink = Arc::clone(&sink);
            let h_vol = Arc::clone(&latest_volume);
            let h_bright = Arc::clone(&latest_brightness);
            let h_mic = Arc::clone(&latest_mic);
            let h_outputs = Arc::clone(&latest_audio_outputs);
            let h_notif_access = Arc::clone(&notification_access);
            let h_dock_hwnd = Arc::clone(&bottom_dock_hwnd);
            let h_pill_hwnd = Arc::clone(&top_pill_hwnd);
            let _ = std::thread::Builder::new()
                .name(String::from("limzshell-init-hydrate"))
                .spawn(move || {
                    let _com = enter_com_mta();
                    if let Some((mon, scale, behavior, cfg)) = deferred_work_area {
                        if is_hide_taskbar_active() {
                            let _ = apply_native_work_area_reservation(
                                mon, scale, true, behavior, &cfg,
                            );
                        }
                    }

                    let (vol, muted) = read_volume_and_mute();
                    if let Ok(mut g) = h_vol.lock() {
                        *g = (vol, muted);
                    }
                    let (b_ok, b_val) = read_brightness();
                    if let Ok(mut g) = h_bright.lock() {
                        *g = (b_ok, b_val.unwrap_or(100));
                    }
                    NativeEventSink::post_to(&h_dock_hwnd, CORE_EVENT_HARDWARE_HUD);

                    let (wifi_conn, wifi_en, bt_en, label) = read_network_and_radios_core();
                    h_sink.emit(ShellEvent::NetworkRadioUpdated(QuickControlsState {
                        volume_percent: vol,
                        is_muted: muted,
                        brightness_supported: b_ok,
                        brightness_percent: b_val,
                        wifi_connected: wifi_conn,
                        wifi_enabled: wifi_en,
                        bluetooth_enabled: bt_en,
                        network_label: label,
                    }));

                    let mic = read_microphone_status_core();
                    if let Ok(mut g) = h_mic.lock() {
                        *g = mic;
                    }
                    NativeEventSink::post_to(&h_dock_hwnd, CORE_EVENT_MIC_STATUS);

                    if let Ok(devices) = list_audio_output_devices_core() {
                        if let Ok(mut g) = h_outputs.lock() {
                            *g = devices;
                        }
                        NativeEventSink::post_to(&h_dock_hwnd, CORE_EVENT_AUDIO_OUTPUTS);
                    }

                    let access = query_notification_access_status();
                    if let Ok(mut g) = h_notif_access.lock() {
                        *g = access;
                    }
                    NativeEventSink::post_to(&h_pill_hwnd, CORE_EVENT_NOTIFICATIONS);

                    sync_autostart_path_if_enabled();
                });
        }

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
        init_caffeine_subsystem(Arc::clone(&sink));
        init_privacy_subsystem(Arc::clone(&sink), Arc::new(|| false));
        start_running_apps_watcher(Arc::clone(&icon_cache), Arc::clone(&sink), false);
        start_weather_watcher(
            config.weather_location_mode,
            config.weather_manual_city.clone(),
            Arc::clone(&sink),
        );
        start_fullscreen_watcher(Arc::clone(&sink), Arc::new(move || primary_monitor_rect));

        // Low-overhead system stats sampler (2s interval when visible, process table ONLY when flyout open).
        let (stats_cmd_tx, stats_cmd_rx) = mpsc::channel::<StatsWatcherCmd>();
        let stats_sink = Arc::clone(&sink);
        let stats_paused_flag = Arc::clone(&stats_paused);
        let stats_procs_flag = Arc::clone(&stats_include_processes);
        let _ = std::thread::Builder::new()
            .name(String::from("limzshell-stats-watch"))
            .spawn(move || {
                let state = SystemSharedState::default();
                loop {
                    if !stats_paused_flag.load(Ordering::Acquire) {
                        let include_procs = stats_procs_flag.load(Ordering::Acquire);
                        if let Ok(sample) = state.sample_metrics(include_procs, Instant::now()) {
                            let top_processes = if include_procs {
                                let rows: Vec<ProcessUsage> = sample
                                    .process_samples
                                    .into_iter()
                                    .map(|p| {
                                        let key = normalize_app_key(&p.name);
                                        ProcessUsage {
                                            pid: p.pid,
                                            name: format_clean_app_name(&key, None, None),
                                            cpu_percent: (p.cpu_percent * 10.0).round() / 10.0,
                                            memory_mb: p.memory_bytes / (1024 * 1024),
                                        }
                                    })
                                    .collect();
                                rank_top_processes(rows, 5)
                            } else {
                                Vec::new()
                            };
                            stats_sink.emit(ShellEvent::StatsUpdated(SystemStats {
                                cpu_usage_percent: sample.cpu_usage_percent,
                                memory_used_mb: sample.memory_used_mb,
                                memory_total_mb: sample.memory_total_mb,
                                memory_usage_percent: sample.memory_usage_percent,
                                uptime_secs: sample.uptime_secs,
                                top_processes,
                                running_apps: Vec::new(),
                            }));
                        }
                    }
                    match stats_cmd_rx.recv_timeout(STATS_POLL_INTERVAL) {
                        Ok(StatsWatcherCmd::Stop) | Err(mpsc::RecvTimeoutError::Disconnected) => {
                            break;
                        }
                        Ok(StatsWatcherCmd::SampleNow) | Err(mpsc::RecvTimeoutError::Timeout) => {}
                    }
                }
            });

        // Single coalescing brightness worker avoids spawning a thread per drag pixel and resyncs on failure.
        let (brightness_tx, brightness_rx) = mpsc::channel::<Option<u8>>();
        let bright_latest = Arc::clone(&latest_brightness);
        let bright_dock_hwnd = Arc::clone(&bottom_dock_hwnd);
        let _ = std::thread::Builder::new()
            .name(String::from("limzshell-bright-worker"))
            .spawn(move || {
                while let Ok(Some(first)) = brightness_rx.recv() {
                    let Some(target) = drain_latest_brightness(first, &brightness_rx) else {
                        break;
                    };
                    if set_brightness_blocking(target).is_err() {
                        let (actual_ok, actual_val) = read_brightness();
                        if let Ok(mut guard) = bright_latest.lock() {
                            *guard = (actual_ok, actual_val.unwrap_or(100));
                        }
                        NativeEventSink::post_to(&bright_dock_hwnd, CORE_EVENT_HARDWARE_HUD);
                    }
                    std::thread::sleep(BRIGHTNESS_WORKER_THROTTLE);
                }
            });

        // Bounded coalescing audio worker (CoreAudio MTA) for volume, mute, mixer, and outputs.
        let (audio_tx, audio_rx) = mpsc::channel::<AudioWorkerCmd>();
        {
            let a_outputs = Arc::clone(&latest_audio_outputs);
            let a_vol = Arc::clone(&latest_volume);
            let a_sink = Arc::clone(&sink);
            let a_dock_hwnd = Arc::clone(&bottom_dock_hwnd);
            let _ = std::thread::Builder::new()
                .name(String::from("limzshell-audio-worker"))
                .spawn(move || {
                    let _com = enter_com_mta();
                    while let Ok(first) = audio_rx.recv() {
                        let (batch, stop) = coalesce_audio_cmds(first, &audio_rx);
                        if stop {
                            break;
                        }
                        for cmd in batch {
                            match cmd {
                                AudioWorkerCmd::SetMasterVolume(level) => {
                                    let _ = set_master_volume_blocking(level);
                                }
                                AudioWorkerCmd::SetMasterMute(muted) => {
                                    let _ = set_master_mute_blocking(muted);
                                }
                                AudioWorkerCmd::SetAppVolume {
                                    session_id,
                                    percent,
                                } => {
                                    let _ = set_app_session_volume_core(&session_id, percent);
                                }
                                AudioWorkerCmd::SetAppMute { session_id, muted } => {
                                    let _ = set_app_session_mute_core(&session_id, muted);
                                }
                                AudioWorkerCmd::RefreshSessions => {
                                    if let Ok(sessions) = list_audio_sessions_core(None, false) {
                                        a_sink.emit(ShellEvent::AudioSessionsUpdated(sessions));
                                    }
                                }
                                AudioWorkerCmd::RefreshOutputs => {
                                    if let Ok(devices) = list_audio_output_devices_core() {
                                        if let Ok(mut guard) = a_outputs.lock() {
                                            *guard = devices;
                                        }
                                        NativeEventSink::post_to(
                                            &a_dock_hwnd,
                                            CORE_EVENT_AUDIO_OUTPUTS,
                                        );
                                    }
                                }
                                AudioWorkerCmd::SetDefaultOutput(device_id) => {
                                    let _ = set_default_audio_device_core(&device_id);
                                    if let Ok(devices) = list_audio_output_devices_core() {
                                        if let Ok(mut guard) = a_outputs.lock() {
                                            *guard = devices;
                                        }
                                        NativeEventSink::post_to(
                                            &a_dock_hwnd,
                                            CORE_EVENT_AUDIO_OUTPUTS,
                                        );
                                    }
                                    let vol = read_volume_and_mute();
                                    if let Ok(mut guard) = a_vol.lock() {
                                        *guard = vol;
                                    }
                                    NativeEventSink::post_to(&a_dock_hwnd, CORE_EVENT_HARDWARE_HUD);
                                    if let Ok(sessions) = list_audio_sessions_core(None, false) {
                                        a_sink.emit(ShellEvent::AudioSessionsUpdated(sessions));
                                    }
                                }
                                AudioWorkerCmd::Stop => return,
                            }
                        }
                    }
                });
        }

        // Bounded coalescing I/O worker for previews, network/radio scans, mic toggle, and stats.
        let (io_tx, io_rx) = mpsc::channel::<IoWorkerCmd>();
        {
            let io_sink = Arc::clone(&sink);
            let io_preview = Arc::clone(&latest_preview);
            let io_dock_hwnd = Arc::clone(&bottom_dock_hwnd);
            let io_mic = Arc::clone(&latest_mic);
            let io_wifi = Arc::clone(&latest_wifi_list);
            let io_bt = Arc::clone(&latest_bt_list);
            let _ = std::thread::Builder::new()
                .name(String::from("limzshell-io-worker"))
                .spawn(move || {
                    let _com = enter_com_mta();
                    while let Ok(first) = io_rx.recv() {
                        let (batch, stop) = coalesce_io_cmds(first, &io_rx);
                        if stop {
                            break;
                        }
                        for cmd in batch {
                            match cmd {
                                IoWorkerCmd::CaptureDockPreview { hwnd } => {
                                    if let Some(frame) =
                                        capture_window_preview_pbgra(hwnd, 208, 114)
                                    {
                                        if let Ok(mut guard) = io_preview.lock() {
                                            *guard = Some(frame);
                                        }
                                        NativeEventSink::post_to(
                                            &io_dock_hwnd,
                                            CORE_EVENT_PREVIEW_READY,
                                        );
                                    }
                                }
                                IoWorkerCmd::CaptureAltTabPreview { hwnd, target_hwnd } => {
                                    if let Some(frame) =
                                        capture_window_preview_pbgra(hwnd, 200, 120)
                                    {
                                        if let Ok(mut guard) = io_preview.lock() {
                                            *guard = Some(frame);
                                        }
                                        if target_hwnd != 0 {
                                            unsafe {
                                                let _ = PostMessageW(
                                                    HWND(target_hwnd as *mut core::ffi::c_void),
                                                    WM_APP_CORE_EVENT,
                                                    WPARAM(CORE_EVENT_PREVIEW_READY),
                                                    LPARAM(0),
                                                );
                                            }
                                        }
                                    }
                                }
                                IoWorkerCmd::RefreshNetworkAndMic => {
                                    emit_network_radio_snapshot(&io_sink);
                                    let mic = read_microphone_status_core();
                                    if let Ok(mut g) = io_mic.lock() {
                                        *g = mic;
                                    }
                                    NativeEventSink::post_to(&io_dock_hwnd, CORE_EVENT_MIC_STATUS);
                                }
                                IoWorkerCmd::ToggleWifi => {
                                    let _ = toggle_wifi_radio_core();
                                    emit_network_radio_snapshot(&io_sink);
                                }
                                IoWorkerCmd::ToggleBluetooth => {
                                    let _ = toggle_bluetooth_radio_core();
                                    emit_network_radio_snapshot(&io_sink);
                                }
                                IoWorkerCmd::ToggleMicMute => {
                                    let cur = read_microphone_status_core();
                                    if cur.available {
                                        if let Ok(next) = apply_microphone_mute_core(!cur.muted) {
                                            if let Ok(mut g) = io_mic.lock() {
                                                *g = next;
                                            }
                                            NativeEventSink::post_to(
                                                &io_dock_hwnd,
                                                CORE_EVENT_MIC_STATUS,
                                            );
                                        }
                                    }
                                }
                                IoWorkerCmd::RefreshWifiList { trigger_scan } => {
                                    let nets =
                                        list_wifi_networks_core(trigger_scan).unwrap_or_default();
                                    if let Ok(mut g) = io_wifi.lock() {
                                        *g = nets;
                                    }
                                    NativeEventSink::post_to(&io_dock_hwnd, CORE_EVENT_WIFI_LIST);
                                }
                                IoWorkerCmd::ConnectWifi(ssid) => {
                                    let _ = connect_wifi_core(&ssid);
                                    let nets = list_wifi_networks_core(false).unwrap_or_default();
                                    if let Ok(mut g) = io_wifi.lock() {
                                        *g = nets;
                                    }
                                    NativeEventSink::post_to(&io_dock_hwnd, CORE_EVENT_WIFI_LIST);
                                    emit_network_radio_snapshot(&io_sink);
                                }
                                IoWorkerCmd::DisconnectWifi => {
                                    let _ = disconnect_wifi_core();
                                    let nets = list_wifi_networks_core(false).unwrap_or_default();
                                    if let Ok(mut g) = io_wifi.lock() {
                                        *g = nets;
                                    }
                                    NativeEventSink::post_to(&io_dock_hwnd, CORE_EVENT_WIFI_LIST);
                                    emit_network_radio_snapshot(&io_sink);
                                }
                                IoWorkerCmd::RefreshBtList(batteries) => {
                                    let mut bat_map = std::collections::HashMap::new();
                                    for b in batteries {
                                        bat_map.insert(b.name.to_ascii_lowercase(), b.percentage);
                                    }
                                    let devs = list_bluetooth_devices_core(&bat_map);
                                    if let Ok(mut g) = io_bt.lock() {
                                        *g = devs;
                                    }
                                    NativeEventSink::post_to(&io_dock_hwnd, CORE_EVENT_BT_LIST);
                                }
                                IoWorkerCmd::SaveLaunchStats(snapshot) => {
                                    if let Some(path) = resolve_default_launch_stats_path() {
                                        let _ = save_stats_to_file_atomic(&path, &snapshot);
                                    }
                                }
                                IoWorkerCmd::Stop => return,
                            }
                        }
                    }
                });
        }

        let intercept_win_key = taskbar_settings.enable_custom_hooks;
        let intercept_alt_tab = taskbar_settings.enable_custom_hooks;
        let _ = install_keyboard_hook_core(Arc::clone(&sink), intercept_win_key, intercept_alt_tab);

        Self {
            top_pill_hwnd,
            bottom_dock_hwnd,
            win_search_hwnd,
            alt_tab_hwnd,
            settings_hwnd,
            media_shared,
            battery_shared,
            notifications_shared,
            stash_shared,
            clipboard_shared,
            icon_cache,
            sink,
            latest_media,
            latest_batteries,
            latest_caffeine,
            latest_privacy,
            latest_notifications,
            pending_incoming_notification,
            latest_stash,
            latest_clipboard,
            latest_hud,
            latest_volume,
            latest_brightness,
            latest_dock_apps,
            latest_weather,
            latest_stats,
            latest_fullscreen,
            latest_preview,
            latest_audio_sessions,
            latest_audio_outputs,
            latest_network,
            latest_wifi_list,
            latest_bt_list,
            latest_mic,
            latest_updater,
            updater_busy,
            installed_apps,
            installed_icon_hints,
            launch_stats,
            dropzone_feedback,
            battery_paused,
            stats_paused,
            stats_include_processes,
            stats_cmd_tx: Some(stats_cmd_tx),
            brightness_tx: Some(brightness_tx),
            audio_tx: Some(audio_tx),
            io_tx: Some(io_tx),
            notification_access,
            taskbar_settings,
            intercept_win_key,
            intercept_alt_tab,
            _taskbar_hook: taskbar_hook,
            shut_down: false,
        }
    }

    pub fn sync_work_area_for_layout(
        &self,
        config: &ShellCustomizationConfig,
        monitor: RectBounds,
        scale: f32,
    ) {
        if !self.taskbar_settings.hide_taskbar {
            return;
        }
        let _ = apply_native_work_area_reservation(
            monitor,
            scale as f64,
            true,
            self.taskbar_settings.maximized_behavior,
            config,
        );
    }

    pub fn set_stats_process_detail_enabled(&self, enabled: bool) {
        let prev = self.stats_include_processes.swap(enabled, Ordering::AcqRel);
        if enabled && !prev {
            if let Some(ref tx) = self.stats_cmd_tx {
                let _ = tx.send(StatsWatcherCmd::SampleNow);
            }
        }
    }

    pub fn refresh_weather_async(&self) {
        trigger_weather_refresh();
    }

    pub fn brightness_snapshot(&self) -> (bool, u8) {
        self.latest_brightness
            .lock()
            .map(|guard| *guard)
            .unwrap_or((false, 100))
    }

    pub fn set_master_volume_async(&self, percent: u8) {
        let clamped = percent.min(100);
        if let Ok(mut guard) = self.latest_volume.lock() {
            guard.0 = clamped;
            if clamped > 0 {
                guard.1 = false;
            }
        }
        if let Some(ref tx) = self.audio_tx {
            let _ = tx.send(AudioWorkerCmd::SetMasterVolume(clamped));
        }
    }

    pub fn set_brightness_async(&self, percent: u8) {
        let clamped = percent.min(100);
        if let Ok(mut guard) = self.latest_brightness.lock() {
            if !guard.0 {
                return;
            }
            guard.1 = clamped;
        }
        if let Some(ref tx) = self.brightness_tx {
            let _ = tx.send(Some(clamped));
        }
    }

    pub fn adjust_brightness_delta_async(&self, delta: i32) {
        let (supported, level) = self.brightness_snapshot();
        if !supported {
            return;
        }
        let next = (level as i32 + delta).clamp(0, 100) as u8;
        self.set_brightness_async(next);
    }

    pub fn register_top_pill_hwnd(&self, hwnd: HWND) {
        self.top_pill_hwnd.store(hwnd.0 as isize, Ordering::Release);
    }

    pub fn register_bottom_dock_hwnd(&self, hwnd: HWND) {
        self.bottom_dock_hwnd
            .store(hwnd.0 as isize, Ordering::Release);
    }

    pub fn register_win_search_hwnd(&self, hwnd: HWND) {
        self.win_search_hwnd
            .store(hwnd.0 as isize, Ordering::Release);
    }

    pub fn register_alt_tab_hwnd(&self, hwnd: HWND) {
        self.alt_tab_hwnd.store(hwnd.0 as isize, Ordering::Release);
    }

    pub fn register_settings_hwnd(&self, hwnd: HWND) {
        self.settings_hwnd.store(hwnd.0 as isize, Ordering::Release);
    }

    pub fn is_autostart_enabled(&self) -> bool {
        os_is_autostart_enabled().unwrap_or(false)
    }

    pub fn autostart_status_note(&self) -> &'static str {
        os_autostart_status_note()
    }

    pub fn set_autostart_enabled(&self, enabled: bool) -> bool {
        os_set_autostart_enabled(enabled).unwrap_or_else(|_| self.is_autostart_enabled())
    }

    pub fn updater_status_snapshot(&self) -> UpdaterStatus {
        self.latest_updater
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn check_for_updates_async(&self) {
        if self.updater_busy.swap(true, Ordering::AcqRel) {
            return;
        }
        let sink = Arc::clone(&self.sink);
        let busy = Arc::clone(&self.updater_busy);
        sink.emit(ShellEvent::UpdateStatusUpdated(UpdaterStatus {
            current_version: current_app_version().to_string(),
            phase: UpdaterPhase::Checking,
        }));
        let _ = std::thread::Builder::new()
            .name(String::from("limzshell-updater-check"))
            .spawn(move || {
                let next_phase = match check_latest_release_blocking() {
                    Ok(Some(info)) => UpdaterPhase::UpdateAvailable {
                        latest_version: info.version,
                        installer_name: info.installer_name,
                        installer_url: info.installer_url,
                        checksums_url: info.checksums_url,
                    },
                    Ok(None) => UpdaterPhase::UpToDate,
                    Err(err) => UpdaterPhase::Error(err),
                };
                sink.emit(ShellEvent::UpdateStatusUpdated(UpdaterStatus {
                    current_version: current_app_version().to_string(),
                    phase: next_phase,
                }));
                busy.store(false, Ordering::Release);
            });
    }

    pub fn download_update_async(&self) {
        let current = self.updater_status_snapshot();
        let UpdaterPhase::UpdateAvailable {
            latest_version,
            installer_name,
            installer_url,
            checksums_url,
        } = current.phase
        else {
            return;
        };
        if self.updater_busy.swap(true, Ordering::AcqRel) {
            return;
        }
        let sink = Arc::clone(&self.sink);
        let busy = Arc::clone(&self.updater_busy);
        sink.emit(ShellEvent::UpdateStatusUpdated(UpdaterStatus {
            current_version: current_app_version().to_string(),
            phase: UpdaterPhase::Downloading {
                latest_version: latest_version.clone(),
                percent: 0,
            },
        }));
        let _ = std::thread::Builder::new()
            .name(String::from("limzshell-updater-dl"))
            .spawn(move || {
                let sink_prog = Arc::clone(&sink);
                let ver_prog = latest_version.clone();
                let res = download_and_verify_installer_blocking(
                    &installer_name,
                    &installer_url,
                    checksums_url.as_deref(),
                    move |percent| {
                        sink_prog.emit(ShellEvent::UpdateStatusUpdated(UpdaterStatus {
                            current_version: current_app_version().to_string(),
                            phase: UpdaterPhase::Downloading {
                                latest_version: ver_prog.clone(),
                                percent,
                            },
                        }));
                    },
                );
                let next_phase = match res {
                    Ok(installer_path) => UpdaterPhase::ReadyToInstall {
                        latest_version,
                        installer_path,
                    },
                    Err(err) => UpdaterPhase::Error(err),
                };
                sink.emit(ShellEvent::UpdateStatusUpdated(UpdaterStatus {
                    current_version: current_app_version().to_string(),
                    phase: next_phase,
                }));
                busy.store(false, Ordering::Release);
            });
    }

    pub fn install_downloaded_update(&self) -> Result<(), String> {
        let status = self.updater_status_snapshot();
        let UpdaterPhase::ReadyToInstall { installer_path, .. } = status.phase else {
            return Err(String::from("No verified update ready to install."));
        };
        launch_verified_installer(&installer_path)
    }

    pub fn taskbar_settings(&self) -> TaskbarSettings {
        self.taskbar_settings.clone()
    }

    pub fn hook_flags(&self) -> (bool, bool) {
        (self.intercept_win_key, self.intercept_alt_tab)
    }

    pub fn set_hook_flags(&mut self, intercept_win: bool, intercept_alt_tab: bool) {
        self.intercept_win_key = intercept_win;
        self.intercept_alt_tab = intercept_alt_tab;
        self.taskbar_settings.enable_custom_hooks = intercept_win || intercept_alt_tab;
        set_hook_interception_flags(intercept_win, intercept_alt_tab);
        save_taskbar_settings_to_disk(
            resolve_default_taskbar_settings_path().as_deref(),
            &self.taskbar_settings,
        );
    }

    pub fn set_switcher_active(&self, active: bool) {
        set_switcher_active_core(active);
    }

    pub fn save_and_apply_customization(
        &mut self,
        config: &ShellCustomizationConfig,
        hide_taskbar: bool,
        monitor: RectBounds,
        scale: f32,
    ) {
        if let Some(path) = resolve_default_customization_path() {
            let _ = save_customization_to_path(&path, config);
        }
        set_toast_suppression_enabled(config.suppress_native_toasts);
        set_hardware_osd_suppression_enabled(config.hardware_hud_enabled);

        if hide_taskbar != self.taskbar_settings.hide_taskbar {
            self.taskbar_settings.hide_taskbar = hide_taskbar;
            if hide_taskbar {
                hide_windows_taskbar_core();
                let _ = apply_native_work_area_reservation(
                    monitor,
                    scale as f64,
                    true,
                    self.taskbar_settings.maximized_behavior,
                    config,
                );
                if self._taskbar_hook.is_none() {
                    self._taskbar_hook = Some(TaskbarHideHookGuard::install_on_current_ui_thread());
                }
            } else {
                self._taskbar_hook = None;
                restore_windows_taskbar_core();
            }
        } else if hide_taskbar {
            let _ = apply_native_work_area_reservation(
                monitor,
                scale as f64,
                true,
                self.taskbar_settings.maximized_behavior,
                config,
            );
        }
        self.taskbar_settings.suppress_native_toasts = config.suppress_native_toasts;
        save_taskbar_settings_to_disk(
            resolve_default_taskbar_settings_path().as_deref(),
            &self.taskbar_settings,
        );
    }

    pub fn audio_sessions_snapshot(&self) -> Vec<AudioSessionVolume> {
        self.latest_audio_sessions
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn audio_output_devices_snapshot(&self) -> Vec<AudioOutputDevice> {
        self.latest_audio_outputs
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn refresh_audio_outputs_async(&self) {
        if let Some(ref tx) = self.audio_tx {
            let _ = tx.send(AudioWorkerCmd::RefreshOutputs);
        }
    }

    pub fn set_default_audio_output_async(&self, device_id: String) {
        if let Some(ref tx) = self.audio_tx {
            let _ = tx.send(AudioWorkerCmd::SetDefaultOutput(device_id));
        }
    }

    pub fn refresh_audio_sessions_async(&self) {
        if let Some(ref tx) = self.audio_tx {
            let _ = tx.send(AudioWorkerCmd::RefreshSessions);
        }
    }

    pub fn set_app_session_volume_async(&self, session_id: String, percent: u8) {
        let clamped = percent.min(100);
        if let Ok(mut guard) = self.latest_audio_sessions.lock() {
            if let Some(s) = guard.iter_mut().find(|s| s.session_id == session_id) {
                s.volume_percent = clamped;
                if clamped > 0 {
                    s.is_muted = false;
                }
            }
        }
        if let Some(ref tx) = self.audio_tx {
            let _ = tx.send(AudioWorkerCmd::SetAppVolume {
                session_id,
                percent: clamped,
            });
        }
    }

    pub fn set_app_session_mute_async(&self, session_id: String, muted: bool) {
        if let Ok(mut guard) = self.latest_audio_sessions.lock() {
            if let Some(s) = guard.iter_mut().find(|s| s.session_id == session_id) {
                s.is_muted = muted;
            }
        }
        if let Some(ref tx) = self.audio_tx {
            let _ = tx.send(AudioWorkerCmd::SetAppMute { session_id, muted });
        }
    }

    pub fn network_radio_snapshot(&self) -> QuickControlsState {
        self.latest_network
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn mic_status_snapshot(&self) -> MicrophoneStatus {
        self.latest_mic
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn wifi_networks_snapshot(&self) -> Vec<WifiNetwork> {
        self.latest_wifi_list
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn bluetooth_devices_snapshot(&self) -> Vec<BluetoothDeviceInfo> {
        self.latest_bt_list
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn refresh_network_and_mic_async(&self) {
        if let Some(ref tx) = self.io_tx {
            let _ = tx.send(IoWorkerCmd::RefreshNetworkAndMic);
        }
    }

    pub fn toggle_wifi_radio_async(&self) {
        if let Some(ref tx) = self.io_tx {
            let _ = tx.send(IoWorkerCmd::ToggleWifi);
        }
    }

    pub fn toggle_bluetooth_radio_async(&self) {
        if let Some(ref tx) = self.io_tx {
            let _ = tx.send(IoWorkerCmd::ToggleBluetooth);
        }
    }

    pub fn toggle_microphone_mute_async(&self) {
        if let Some(ref tx) = self.io_tx {
            let _ = tx.send(IoWorkerCmd::ToggleMicMute);
        }
    }

    pub fn refresh_wifi_list_async(&self, trigger_scan: bool) {
        if let Some(ref tx) = self.io_tx {
            let _ = tx.send(IoWorkerCmd::RefreshWifiList { trigger_scan });
        }
    }

    pub fn connect_wifi_async(&self, ssid: String) {
        if let Some(ref tx) = self.io_tx {
            let _ = tx.send(IoWorkerCmd::ConnectWifi(ssid));
        }
    }

    pub fn disconnect_wifi_async(&self) {
        if let Some(ref tx) = self.io_tx {
            let _ = tx.send(IoWorkerCmd::DisconnectWifi);
        }
    }

    pub fn refresh_bt_list_async(&self) {
        let batteries = self.battery_snapshot();
        if let Some(ref tx) = self.io_tx {
            let _ = tx.send(IoWorkerCmd::RefreshBtList(batteries));
        }
    }

    pub fn execute_power_action_async(&self, action: PowerAction) {
        let _ = std::thread::Builder::new()
            .name(String::from("limzshell-power-act"))
            .spawn(move || {
                let _ = execute_power_action_core(action);
            });
    }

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

    pub fn volume_snapshot(&self) -> (u8, bool) {
        self.latest_volume
            .lock()
            .map(|guard| *guard)
            .unwrap_or((0, false))
    }

    pub fn toggle_master_mute_async(&self) {
        let (_, muted) = self.volume_snapshot();
        let next_muted = !muted;
        if let Ok(mut guard) = self.latest_volume.lock() {
            guard.1 = next_muted;
        }
        if let Some(ref tx) = self.audio_tx {
            let _ = tx.send(AudioWorkerCmd::SetMasterMute(next_muted));
        }
    }

    pub fn adjust_master_volume_delta_async(&self, delta: i32) {
        let (level, _) = self.volume_snapshot();
        let next = (level as i32 + delta).clamp(0, 100) as u8;
        self.set_master_volume_async(next);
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

    pub fn shutdown(&mut self) {
        if self.shut_down {
            return;
        }
        self.shut_down = true;
        uninstall_keyboard_hook_core();
        self.battery_paused.store(true, Ordering::Release);
        self.stats_paused.store(true, Ordering::Release);
        if let Some(tx) = self.stats_cmd_tx.take() {
            let _ = tx.send(StatsWatcherCmd::Stop);
        }
        if let Some(tx) = self.brightness_tx.take() {
            let _ = tx.send(None);
        }
        if let Some(tx) = self.audio_tx.take() {
            let _ = tx.send(AudioWorkerCmd::Stop);
        }
        if let Some(tx) = self.io_tx.take() {
            let _ = tx.send(IoWorkerCmd::Stop);
        }
        stop_fullscreen_watcher();
        stop_weather_watcher();
        stop_running_apps_watcher();
        shutdown_privacy_monitor();
        shutdown_caffeine();
        stop_hud_watchers();
        stop_clipboard_watcher();
        stop_notification_watcher();
        stop_flyout_cloak_watcher();
        self._taskbar_hook = None;
        if self.taskbar_settings.hide_taskbar {
            restore_windows_taskbar_core();
        }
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
}

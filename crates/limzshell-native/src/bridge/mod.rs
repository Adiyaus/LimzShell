mod apps;
mod audio;
mod network;
mod sink;
#[cfg(test)]
mod tests;
mod updater;
mod workers;

pub use sink::{
    CORE_EVENT_ALT_TAB_CANCEL, CORE_EVENT_ALT_TAB_CLOSE_SELECTED, CORE_EVENT_ALT_TAB_COMMIT,
    CORE_EVENT_ALT_TAB_STEP, CORE_EVENT_AUDIO_OUTPUTS, CORE_EVENT_AUDIO_SESSIONS,
    CORE_EVENT_BATTERY, CORE_EVENT_BT_LIST, CORE_EVENT_CAFFEINE, CORE_EVENT_CLIPBOARD,
    CORE_EVENT_DOCK_APPS, CORE_EVENT_DROPZONE_FEEDBACK, CORE_EVENT_FULLSCREEN,
    CORE_EVENT_HARDWARE_HUD, CORE_EVENT_INCOMING_NOTIFICATION, CORE_EVENT_INSTALLED_APPS,
    CORE_EVENT_MEDIA, CORE_EVENT_MIC_STATUS, CORE_EVENT_NETWORK_RADIO, CORE_EVENT_NOTIFICATIONS,
    CORE_EVENT_PREVIEW_READY, CORE_EVENT_PRIVACY, CORE_EVENT_STASH, CORE_EVENT_STATS,
    CORE_EVENT_UPDATER, CORE_EVENT_WEATHER, CORE_EVENT_WIFI_LIST, CORE_EVENT_WIN_SEARCH_TOGGLE,
    WM_APP_CORE_EVENT,
};

use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
use std::sync::{mpsc, Arc, Mutex};
use std::time::{Duration, Instant};

use limzshell_core::events::{HardwareHudEvent, ShellEvent, ShellEventSink, WeatherSnapshot};
use limzshell_core::models::{
    AppLaunchStat, AudioOutputDevice, AudioSessionVolume, BatteryDevice, BluetoothDeviceInfo,
    CaffeineStatus, ClipboardItem, FullscreenEvent, InstalledApp, MediaState, MicrophoneStatus,
    NotificationsState, PrivacyIndicatorState, ProcessUsage, QuickControlsState, RunningApp,
    ShellCustomizationConfig, ShellNotification, StashItem, SystemStats, TaskbarSettings,
    WifiNetwork,
};
use limzshell_core::os::autostart::sync_autostart_path_if_enabled;
use limzshell_core::os::caffeine::{init_caffeine_subsystem, shutdown_caffeine};
use limzshell_core::os::flyout_cloak::{
    set_hardware_osd_suppression_enabled, set_toast_suppression_enabled,
    start_flyout_cloak_watcher, stop_flyout_cloak_watcher, RectBounds,
};
use limzshell_core::os::fullscreen::{start_fullscreen_watcher, stop_fullscreen_watcher};
use limzshell_core::os::keyboard_hook::{install_keyboard_hook_core, uninstall_keyboard_hook_core};
use limzshell_core::os::privacy::{init_privacy_subsystem, shutdown_privacy_monitor};
use limzshell_core::os::taskbar::{
    apply_native_work_area_reservation, hide_windows_taskbar_core, install_core_panic_restore_hook,
    is_hide_taskbar_active, load_default_taskbar_settings, restore_windows_taskbar_core,
    TaskbarHideHookGuard,
};
use limzshell_core::services::apps::{start_running_apps_watcher, stop_running_apps_watcher};
use limzshell_core::services::battery::{start_battery_watcher, BatterySharedState};
use limzshell_core::services::controls::{
    apply_microphone_mute_core, connect_wifi_core, disconnect_wifi_core,
    list_audio_output_devices_core, list_audio_sessions_core, list_bluetooth_devices_core,
    list_wifi_networks_core, read_microphone_status_core, read_network_and_radios_core,
    set_app_session_mute_core, set_app_session_volume_core, set_default_audio_device_core,
    toggle_bluetooth_radio_core, toggle_wifi_radio_core,
};
use limzshell_core::services::hud::{
    drain_latest_brightness, enter_com_mta, read_brightness, read_volume_and_mute,
    set_brightness_blocking, set_master_mute_blocking, set_master_volume_blocking,
    start_hud_watchers, stop_hud_watchers,
};
use limzshell_core::services::icon_cache::BoundedIconCache;
use limzshell_core::services::media::{start_media_watcher, MediaSharedState};
use limzshell_core::services::notifications::{
    effective_toast_suppression_enabled, start_notification_watcher, stop_notification_watcher,
    NotificationAccessStatus, NotificationsSharedState,
};
use limzshell_core::services::preview::{capture_window_preview_pbgra, RawWindowPreviewBgra};
use limzshell_core::services::search::{
    load_stats_from_file, resolve_default_launch_stats_path, save_stats_to_file_atomic, AppIconHint,
};
use limzshell_core::services::stash::{
    start_clipboard_watcher, stop_clipboard_watcher, ClipboardSharedState, StashSharedState,
};
use limzshell_core::services::stats::{
    format_clean_app_name, normalize_app_key, rank_top_processes, SystemSharedState,
};
use limzshell_core::services::updater::UpdaterStatus;
use limzshell_core::services::weather::{
    start_weather_watcher, stop_weather_watcher, trigger_weather_refresh,
};
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::PostMessageW;

use sink::NativeEventSink;
use workers::{
    coalesce_audio_cmds, coalesce_io_cmds, emit_network_radio_snapshot, AudioWorkerCmd,
    IoWorkerCmd, StatsWatcherCmd,
};

const NATIVE_ALBUM_ART_MAX_DIM: u32 = 112;
const STATS_POLL_INTERVAL: Duration = Duration::from_secs(2);
const BRIGHTNESS_WORKER_THROTTLE: Duration = Duration::from_millis(30);

pub(super) fn apply_effective_toast_suppression(
    suppress_pref: &AtomicBool,
    notification_access: &Mutex<NotificationAccessStatus>,
    apply_lock: &Mutex<()>,
) {
    // Serialize suppression updates without holding `notification_access` across Win32 calls.
    let _serial = apply_lock.lock();
    let pref = suppress_pref.load(Ordering::Acquire);
    let access = notification_access
        .lock()
        .map(|g| *g)
        .unwrap_or(NotificationAccessStatus::Unavailable);
    set_toast_suppression_enabled(effective_toast_suppression_enabled(pref, access));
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
    active_target_monitor: Arc<Mutex<Option<RectBounds>>>,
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
    suppress_native_toasts_pref: Arc<AtomicBool>,
    toast_suppression_apply_lock: Arc<Mutex<()>>,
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
        let active_target_monitor = Arc::new(Mutex::new(primary_monitor_rect));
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
        let suppress_native_toasts_pref = Arc::new(AtomicBool::new(config.suppress_native_toasts));
        let toast_suppression_apply_lock = Arc::new(Mutex::new(()));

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
            let h_dock_hwnd = Arc::clone(&bottom_dock_hwnd);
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

                    sync_autostart_path_if_enabled();
                });
        }

        apply_effective_toast_suppression(
            &suppress_native_toasts_pref,
            &notification_access,
            &toast_suppression_apply_lock,
        );
        set_hardware_osd_suppression_enabled(config.hardware_hud_enabled);
        start_flyout_cloak_watcher();

        start_media_watcher(Arc::clone(&media_shared), Arc::clone(&sink));

        let paused_flag = Arc::clone(&battery_paused);
        start_battery_watcher(
            battery_shared.clone(),
            Arc::clone(&sink),
            Arc::new(move || paused_flag.load(Ordering::Acquire)),
        );

        let w_notif_access = Arc::clone(&notification_access);
        let w_suppress_pref = Arc::clone(&suppress_native_toasts_pref);
        let w_apply_lock = Arc::clone(&toast_suppression_apply_lock);
        let w_pill_hwnd = Arc::clone(&top_pill_hwnd);
        start_notification_watcher(
            Arc::clone(&notifications_shared),
            Arc::clone(&sink),
            Arc::new(move |access| {
                if let Ok(mut g) = w_notif_access.lock() {
                    *g = access;
                }
                apply_effective_toast_suppression(&w_suppress_pref, &w_notif_access, &w_apply_lock);
                NativeEventSink::post_to(&w_pill_hwnd, CORE_EVENT_NOTIFICATIONS);
            }),
        );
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
        let fs_target_monitor = Arc::clone(&active_target_monitor);
        start_fullscreen_watcher(
            Arc::clone(&sink),
            Arc::new(move || fs_target_monitor.lock().ok().and_then(|g| *g)),
        );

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
            active_target_monitor,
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
            suppress_native_toasts_pref,
            toast_suppression_apply_lock,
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

    pub fn update_target_monitor(
        &self,
        config: &ShellCustomizationConfig,
        monitor: RectBounds,
        scale: f32,
    ) {
        if let Ok(mut guard) = self.active_target_monitor.lock() {
            *guard = Some(monitor);
        }
        self.sync_work_area_for_layout(config, monitor, scale);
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

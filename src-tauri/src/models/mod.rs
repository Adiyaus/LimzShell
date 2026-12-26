pub mod appearance;
pub mod controls;
pub mod dock;
pub mod media;
pub mod search;
pub mod stash;
pub mod system;

#[cfg(test)]
pub(crate) mod ts_export;

pub use appearance::*;
pub use controls::*;
pub use dock::*;
pub use media::*;
pub use search::*;
pub use stash::*;
pub use system::*;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ipc_models_serialize_to_expected_camel_case_keys() {
        let media = serde_json::to_value(MediaState::default()).unwrap();
        assert!(media.get("hasSession").is_some());
        assert!(media.get("thumbnailBase64").is_some());
        assert!(media.get("sourceApp").is_some());

        let pomo = serde_json::to_value(PomodoroState {
            phase: PomodoroPhase::ShortBreak,
            ..Default::default()
        })
        .unwrap();
        assert_eq!(pomo["phase"], "shortBreak");
        assert!(pomo.get("remainingSecs").is_some());
        assert!(pomo.get("completedSessions").is_some());

        let battery = serde_json::to_value(BatteryDevice {
            id: "bat-0".into(),
            name: "Laptop".into(),
            percentage: 85,
            is_charging: true,
            source: BatterySourceKind::BluetoothLe,
            estimated_minutes_remaining: Some(90),
            connected: true,
        })
        .unwrap();
        assert_eq!(battery["source"], "bluetoothLe");
        assert!(battery.get("isCharging").is_some());
        assert!(battery.get("estimatedMinutesRemaining").is_some());

        let fs = serde_json::to_value(FullscreenEvent::default()).unwrap();
        assert!(fs.get("isFullscreen").is_some());
        assert_eq!(fs.get("mode").and_then(|v| v.as_str()), Some("none"));
        assert!(fs.get("foregroundHwnd").is_some());
        assert!(fs.get("bypassHooks").is_some());

        let stash = serde_json::to_value(StashItem {
            id: "s-1".into(),
            name: "photo.png".into(),
            path: "C:\\photo.png".into(),
            extension: "png".into(),
            is_dir: false,
            size_bytes: 2048,
            mime_hint: Some("image/png".into()),
            thumbnail_base64: None,
            added_at_ms: 100,
        })
        .unwrap();
        assert!(stash.get("isDir").is_some());
        assert!(stash.get("thumbnailBase64").is_some());

        let dz_fmt = serde_json::to_value(DropzoneImageFormat::Jpeg).unwrap();
        assert_eq!(dz_fmt, "jpeg");
        let dz_resize = serde_json::to_value(DropzoneResizePreset::Max1280).unwrap();
        assert_eq!(dz_resize, "max1280");
        let dz_res = serde_json::to_value(DropzoneActionResult {
            action: "zip".into(),
            output_paths: vec!["C:\\Archive.zip".into()],
            summary: "Zipped 1 file into Archive.zip".into(),
            total_bytes: 512,
        })
        .unwrap();
        assert!(dz_res.get("outputPaths").is_some());
        assert!(dz_res.get("totalBytes").is_some());

        let app = serde_json::to_value(RunningApp {
            hwnd: 42,
            title: "Editor".into(),
            process_name: "code.exe".into(),
            executable_path: Some("C:\\code.exe".into()),
            icon_base64: None,
            is_minimized: false,
            is_focused: true,
            app_key: "code".into(),
        })
        .unwrap();
        assert!(app.get("processName").is_some());
        assert!(app.get("isFocused").is_some());
        assert!(app.get("appKey").is_some());

        let controls = serde_json::to_value(QuickControlsState::default()).unwrap();
        assert!(controls.get("volumePercent").is_some());
        assert!(controls.get("brightnessSupported").is_some());
        assert!(controls.get("bluetoothEnabled").is_some());

        let wifi = serde_json::to_value(WifiNetwork {
            ssid: "Office-5G".into(),
            signal_quality: 88,
            is_secured: true,
            security_label: "WPA2".into(),
            is_connected: true,
            has_profile: true,
        })
        .unwrap();
        assert!(wifi.get("signalQuality").is_some());
        assert!(wifi.get("isSecured").is_some());
        assert!(wifi.get("securityLabel").is_some());
        assert!(wifi.get("isConnected").is_some());
        assert!(wifi.get("hasProfile").is_some());

        let bt = serde_json::to_value(BluetoothDeviceInfo {
            id: "bt-1".into(),
            name: "Sony XM5".into(),
            device_kind: "audio".into(),
            is_connected: true,
            battery_percent: Some(85),
        })
        .unwrap();
        assert!(bt.get("deviceKind").is_some());
        assert!(bt.get("isConnected").is_some());
        assert!(bt.get("batteryPercent").is_some());

        let pin = serde_json::to_value(WindowsPinnedApp {
            id: "pin-1".into(),
            app_key: "code".into(),
            name: "Visual Studio Code".into(),
            launch_path: "C:\\Code.exe".into(),
            args: None,
            icon_base64: None,
        })
        .unwrap();
        assert!(pin.get("appKey").is_some());
        assert!(pin.get("launchPath").is_some());
        assert!(pin.get("args").is_none());
        assert!(pin.get("iconBase64").is_some());

        let preview = serde_json::to_value(WindowPreview {
            hwnd: 1234,
            title: "Editor".into(),
            is_minimized: true,
            thumbnail_base64: Some("data:image/jpeg;base64,abc".into()),
        })
        .unwrap();
        assert_eq!(preview["hwnd"], 1234);
        assert_eq!(preview["title"], "Editor");
        assert_eq!(preview["isMinimized"], true);
        assert_eq!(preview["thumbnailBase64"], "data:image/jpeg;base64,abc");

        let tb = serde_json::to_value(TaskbarSettings::default()).unwrap();
        assert_eq!(tb["hideTaskbar"], true);
        assert_eq!(tb["maximizedBehavior"], "autohide");
        assert_eq!(tb["enableCustomHooks"], true);
        assert_eq!(tb["suppressNativeToasts"], true);

        let tb_workarea = serde_json::to_value(TaskbarSettings {
            hide_taskbar: false,
            maximized_behavior: MaximizedDockBehavior::WorkArea,
            enable_custom_hooks: false,
            suppress_native_toasts: false,
        })
        .unwrap();
        assert_eq!(tb_workarea["hideTaskbar"], false);
        assert_eq!(tb_workarea["maximizedBehavior"], "workarea");
        assert_eq!(tb_workarea["enableCustomHooks"], false);
        assert_eq!(tb_workarea["suppressNativeToasts"], false);

        // Legacy config JSON without `enableCustomHooks` / `suppressNativeToasts` must default both to `true`.
        let legacy: TaskbarSettings =
            serde_json::from_str(r#"{"hideTaskbar":true,"maximizedBehavior":"float"}"#).unwrap();
        assert!(legacy.enable_custom_hooks);
        assert!(legacy.suppress_native_toasts);

        let app_item = serde_json::to_value(InstalledApp {
            id: "app-1".into(),
            name: "Visual Studio Code".into(),
            launch_path: "C:\\Code.exe".into(),
            args: None,
            icon_base64: None,
            source: "startMenu".into(),
        })
        .unwrap();
        assert_eq!(app_item["launchPath"], "C:\\Code.exe");
        assert!(app_item.get("args").is_none());

        let vis = serde_json::to_value(DockVisibilityEvent {
            auto_hidden: true,
            reason: Some("maximized".into()),
        })
        .unwrap();
        assert_eq!(vis["autoHidden"], true);
        assert_eq!(vis["reason"], "maximized");

        let emg = serde_json::to_value(EmergencyRestoreEvent {
            message: "Windows Taskbar Restored".into(),
        })
        .unwrap();
        assert_eq!(emg["message"], "Windows Taskbar Restored");

        let clip = serde_json::to_value(ClipboardItem {
            id: "clip-1".into(),
            kind: ClipboardItemKind::Image,
            preview_text: "Image 1200x800".into(),
            thumbnail_base64: Some("data:image/png;base64,abc".into()),
            timestamp: 1_765_540_000_000,
            pinned: true,
        })
        .unwrap();
        assert_eq!(clip["kind"], "image");
        assert_eq!(clip["previewText"], "Image 1200x800");
        assert_eq!(clip["thumbnailBase64"], "data:image/png;base64,abc");
        assert_eq!(clip["timestamp"], 1_765_540_000_000u64);
        assert_eq!(clip["pinned"], true);

        let app_usage = serde_json::to_value(AppResourceUsage {
            app_key: "chrome".into(),
            name: "Google Chrome".into(),
            icon_base64: Some("data:image/png;base64,abc".into()),
            memory_mb: 1420,
            cpu_percent: 4.5,
            process_count: 18,
        })
        .unwrap();
        assert_eq!(app_usage["appKey"], "chrome");
        assert_eq!(app_usage["memoryMb"], 1420);
        assert_eq!(app_usage["cpuPercent"], 4.5);
        assert_eq!(app_usage["processCount"], 18);

        let audio_dev = serde_json::to_value(AudioOutputDevice {
            id: "dev-1".into(),
            name: "Headphones (XM5)".into(),
            is_default: true,
        })
        .unwrap();
        assert_eq!(audio_dev["isDefault"], true);

        let audio_sess = serde_json::to_value(AudioSessionVolume {
            session_id: "chrome".into(),
            pid: 4242,
            app_key: "chrome".into(),
            name: "Google Chrome".into(),
            icon_base64: None,
            volume_percent: 72,
            is_muted: false,
            is_system_sounds: false,
        })
        .unwrap();
        assert_eq!(audio_sess["sessionId"], "chrome");
        assert_eq!(audio_sess["volumePercent"], 72);
        assert_eq!(audio_sess["isMuted"], false);
        assert_eq!(audio_sess["isSystemSounds"], false);

        let notif_state = serde_json::to_value(NotificationsState {
            items: vec![ShellNotification {
                id: "internal-1".into(),
                app_name: "LimzShell".into(),
                title: "Focus Complete".into(),
                body: "25m session finished".into(),
                timestamp_ms: 1_765_540_000_000,
                source: NotificationSource::Internal,
                is_read: false,
            }],
            unread_count: 1,
            dnd_enabled: false,
        })
        .unwrap();
        assert_eq!(notif_state["unreadCount"], 1);
        assert_eq!(notif_state["dndEnabled"], false);
        assert_eq!(notif_state["items"][0]["appName"], "LimzShell");
        assert_eq!(notif_state["items"][0]["timestampMs"], 1_765_540_000_000u64);
        assert_eq!(notif_state["items"][0]["source"], "internal");
        assert_eq!(notif_state["items"][0]["isRead"], false);

        let loc = serde_json::to_value(AccurateLocation {
            city: "Bandung".into(),
            latitude: -6.9175,
            longitude: 107.6191,
            source: "windows_location".into(),
        })
        .unwrap();
        assert_eq!(loc["city"], "Bandung");
        assert_eq!(loc["source"], "windows_location");

        let vol = serde_json::to_value(SystemVolumeEvent {
            level: 62,
            muted: false,
        })
        .unwrap();
        assert_eq!(vol["level"], 62);
        assert_eq!(vol["muted"], false);

        let bri = serde_json::to_value(SystemBrightnessEvent { level: 85 }).unwrap();
        assert_eq!(bri["level"], 85);

        let ctrl_open = serde_json::to_value(DockControlsOpenEvent { open: true }).unwrap();
        assert_eq!(ctrl_open["open"], true);

        let custom = serde_json::to_value(ShellCustomizationConfig::default()).unwrap();
        assert_eq!(custom["topPillSize"], "default");
        assert_eq!(custom["bottomDockSize"], "default");
        assert_eq!(custom["edgeIndicatorMode"], "always");
        assert_eq!(custom["autoHidePillInFullscreen"], true);
        assert_eq!(custom["topPillIdleAutoHide"], false);
        assert_eq!(custom["bottomDockIdleAutoHide"], false);
        assert_eq!(custom["cursorEdgePeekEnabled"], true);
        assert_eq!(custom["cursorPeekDelayMs"], 280);
        assert_eq!(custom["showIdleBattery"], true);
        assert_eq!(custom["notificationExpandEnabled"], true);
        assert_eq!(custom["notificationBannerDurationMs"], 4500);
        assert_eq!(custom["suppressNativeToasts"], true);
        assert_eq!(custom["hardwareHudEnabled"], true);
        assert_eq!(custom["pomodoroChimeEnabled"], true);
        assert_eq!(custom["pomodoroChimeVolume"], "medium");
        assert_eq!(custom["animationStyle"], "smooth");
        assert_eq!(custom["weatherLocationMode"], "auto");
        assert_eq!(custom["weatherManualCity"], "");
        assert_eq!(custom["targetMonitorId"], "primary");
        assert_eq!(custom["accentColor"], "indigo");
        assert_eq!(custom["surfaceTheme"], "obsidian");
        assert_eq!(custom["shapeProfile"], "pill");
        assert_eq!(custom["borderStyle"], "subtle");

        let mon = serde_json::to_value(MonitorInfo {
            id: r"\\.\DISPLAY2@1920,0:1920x1080".into(),
            name: "Display 2".into(),
            width: 1920,
            height: 1080,
            x: 1920,
            y: 0,
            scale_factor: 1.25,
            is_primary: false,
        })
        .unwrap();
        assert_eq!(mon["id"], r"\\.\DISPLAY2@1920,0:1920x1080");
        assert_eq!(mon["scaleFactor"], 1.25);
        assert_eq!(mon["isPrimary"], false);

        let partial: ShellCustomizationConfig = serde_json::from_str(
            r#"{"topPillSize":"large","edgeIndicatorMode":"maximize-only","cursorPeekDelayMs":999,"notificationBannerDurationMs":1234,"weatherLocationMode":"manual","weatherManualCity":"  Bandung \n  Barat  ","targetMonitorId":"  \u0000\\\\.\\DISPLAY2@1920,0:1920x1080\r\n  "}"#,
        )
        .unwrap();
        let sanitized = partial.sanitized();
        assert_eq!(sanitized.top_pill_size, ShellSizePreset::Large);
        assert_eq!(sanitized.bottom_dock_size, ShellSizePreset::Default);
        assert!(!sanitized.top_pill_idle_auto_hide);
        assert!(!sanitized.bottom_dock_idle_auto_hide);
        assert_eq!(
            sanitized.edge_indicator_mode,
            EdgeIndicatorMode::MaximizeOnly
        );
        assert_eq!(sanitized.cursor_peek_delay_ms, 280);
        assert_eq!(sanitized.notification_banner_duration_ms, 4500);
        assert_eq!(sanitized.weather_location_mode, WeatherLocationMode::Manual);
        assert_eq!(sanitized.weather_manual_city, "Bandung Barat");
        assert_eq!(
            sanitized.target_monitor_id,
            r"\\.\DISPLAY2@1920,0:1920x1080"
        );
        // Legacy JSON omitting accentColor and v1.6.0 theme/shape/border fields must default cleanly.
        assert_eq!(sanitized.accent_color, AccentColorPreset::Indigo);
        assert_eq!(sanitized.surface_theme, SurfaceThemePreset::Obsidian);
        assert_eq!(sanitized.shape_profile, ShellShapeProfile::Pill);
        assert_eq!(sanitized.border_style, ShellBorderStyle::Subtle);

        for (raw, expected) in [
            ("\"indigo\"", AccentColorPreset::Indigo),
            ("\"emerald\"", AccentColorPreset::Emerald),
            ("\"amber\"", AccentColorPreset::Amber),
            ("\"rose\"", AccentColorPreset::Rose),
            ("\"ice\"", AccentColorPreset::Ice),
        ] {
            let parsed: AccentColorPreset = serde_json::from_str(raw).unwrap();
            assert_eq!(parsed, expected);
            assert_eq!(serde_json::to_string(&parsed).unwrap(), raw);
        }
    }

    #[test]
    fn surface_theme_shape_and_border_enums_roundtrip_and_backward_compat_v151() {
        assert_eq!(SurfaceThemePreset::default(), SurfaceThemePreset::Obsidian);
        assert_eq!(ShellShapeProfile::default(), ShellShapeProfile::Pill);
        assert_eq!(ShellBorderStyle::default(), ShellBorderStyle::Subtle);

        for (raw, expected) in [
            ("\"obsidian\"", SurfaceThemePreset::Obsidian),
            ("\"liquid-glass\"", SurfaceThemePreset::LiquidGlass),
            ("\"daylight-glass\"", SurfaceThemePreset::DaylightGlass),
            ("\"cyber-hud\"", SurfaceThemePreset::CyberHud),
            ("\"warm-studio\"", SurfaceThemePreset::WarmStudio),
        ] {
            let parsed: SurfaceThemePreset = serde_json::from_str(raw).unwrap();
            assert_eq!(parsed, expected);
            assert_eq!(serde_json::to_string(&parsed).unwrap(), raw);
        }

        for (raw, expected) in [
            ("\"pill\"", ShellShapeProfile::Pill),
            ("\"squircle\"", ShellShapeProfile::Squircle),
            ("\"sharp\"", ShellShapeProfile::Sharp),
        ] {
            let parsed: ShellShapeProfile = serde_json::from_str(raw).unwrap();
            assert_eq!(parsed, expected);
            assert_eq!(serde_json::to_string(&parsed).unwrap(), raw);
        }

        for (raw, expected) in [
            ("\"subtle\"", ShellBorderStyle::Subtle),
            ("\"crisp\"", ShellBorderStyle::Crisp),
        ] {
            let parsed: ShellBorderStyle = serde_json::from_str(raw).unwrap();
            assert_eq!(parsed, expected);
            assert_eq!(serde_json::to_string(&parsed).unwrap(), raw);
        }

        assert!(serde_json::from_str::<SurfaceThemePreset>("\"unknown-theme\"").is_err());
        assert!(serde_json::from_str::<ShellShapeProfile>("\"hexagon\"").is_err());
        assert!(serde_json::from_str::<ShellBorderStyle>("\"thick\"").is_err());

        // Exact v1.5.1 config JSON without surfaceTheme/shapeProfile/borderStyle.
        let v151_json = r#"{
            "topPillSize": "compact",
            "bottomDockSize": "large",
            "edgeIndicatorMode": "always",
            "autoHidePillInFullscreen": true,
            "topPillIdleAutoHide": false,
            "bottomDockIdleAutoHide": false,
            "cursorEdgePeekEnabled": true,
            "cursorPeekDelayMs": 280,
            "showIdleBattery": true,
            "notificationExpandEnabled": true,
            "notificationBannerDurationMs": 4500,
            "suppressNativeToasts": true,
            "hardwareHudEnabled": true,
            "pomodoroChimeEnabled": true,
            "pomodoroChimeVolume": "medium",
            "animationStyle": "smooth",
            "weatherLocationMode": "auto",
            "weatherManualCity": "",
            "targetMonitorId": "primary",
            "accentColor": "emerald"
        }"#;
        let loaded_v151: ShellCustomizationConfig = serde_json::from_str(v151_json).unwrap();
        assert_eq!(loaded_v151.accent_color, AccentColorPreset::Emerald);
        assert_eq!(loaded_v151.surface_theme, SurfaceThemePreset::Obsidian);
        assert_eq!(loaded_v151.shape_profile, ShellShapeProfile::Pill);
        assert_eq!(loaded_v151.border_style, ShellBorderStyle::Subtle);

        // Full roundtrip with non-default Sprint A appearance fields.
        let custom = ShellCustomizationConfig {
            surface_theme: SurfaceThemePreset::DaylightGlass,
            shape_profile: ShellShapeProfile::Squircle,
            border_style: ShellBorderStyle::Crisp,
            accent_color: AccentColorPreset::Ice,
            ..ShellCustomizationConfig::default()
        };
        let serialized = serde_json::to_string(&custom).unwrap();
        let roundtripped: ShellCustomizationConfig = serde_json::from_str(&serialized).unwrap();
        assert_eq!(roundtripped, custom);
    }

    #[test]
    fn layout_mode_enums_roundtrip_and_backward_compat_v15x() {
        assert_eq!(TopPillLayoutMode::default(), TopPillLayoutMode::Floating);
        assert_eq!(
            BottomDockLayoutMode::default(),
            BottomDockLayoutMode::Floating
        );

        for (raw, expected) in [
            ("\"floating\"", TopPillLayoutMode::Floating),
            ("\"notch\"", TopPillLayoutMode::Notch),
        ] {
            let parsed: TopPillLayoutMode = serde_json::from_str(raw).unwrap();
            assert_eq!(parsed, expected);
            assert_eq!(serde_json::to_string(&parsed).unwrap(), raw);
        }

        for (raw, expected) in [
            ("\"floating\"", BottomDockLayoutMode::Floating),
            ("\"attached-island\"", BottomDockLayoutMode::AttachedIsland),
            ("\"full-width-bar\"", BottomDockLayoutMode::FullWidthBar),
        ] {
            let parsed: BottomDockLayoutMode = serde_json::from_str(raw).unwrap();
            assert_eq!(parsed, expected);
            assert_eq!(serde_json::to_string(&parsed).unwrap(), raw);
        }

        assert!(serde_json::from_str::<TopPillLayoutMode>("\"docked\"").is_err());
        assert!(serde_json::from_str::<BottomDockLayoutMode>("\"stretched\"").is_err());

        // Legacy v1.5.x JSON without topPillLayoutMode / bottomDockLayoutMode defaults to Floating.
        let legacy_json =
            r#"{"topPillSize":"default","bottomDockSize":"default","accentColor":"indigo"}"#;
        let loaded: ShellCustomizationConfig = serde_json::from_str(legacy_json).unwrap();
        assert_eq!(loaded.top_pill_layout_mode, TopPillLayoutMode::Floating);
        assert_eq!(
            loaded.bottom_dock_layout_mode,
            BottomDockLayoutMode::Floating
        );

        // Full roundtrip with Notch + FullWidthBar.
        let custom = ShellCustomizationConfig {
            top_pill_layout_mode: TopPillLayoutMode::Notch,
            bottom_dock_layout_mode: BottomDockLayoutMode::FullWidthBar,
            ..ShellCustomizationConfig::default()
        };
        let value = serde_json::to_value(&custom).unwrap();
        assert_eq!(value["topPillLayoutMode"], "notch");
        assert_eq!(value["bottomDockLayoutMode"], "full-width-bar");
        let roundtripped: ShellCustomizationConfig = serde_json::from_value(value).unwrap();
        assert_eq!(roundtripped, custom);
    }

    #[test]
    fn sanitize_target_monitor_id_handles_empty_control_chars_and_length_cap() {
        assert_eq!(sanitize_target_monitor_id(""), "primary");
        assert_eq!(sanitize_target_monitor_id("   \n\t  "), "primary");
        assert_eq!(sanitize_target_monitor_id("PRIMARY"), "primary");
        assert_eq!(
            sanitize_target_monitor_id("  \u{0000}\\\\.\\DISPLAY1@0,0:1920x1080\r\n "),
            r"\\.\DISPLAY1@0,0:1920x1080"
        );
        let overlong = "a".repeat(200);
        assert_eq!(sanitize_target_monitor_id(&overlong).len(), 128);
    }

    #[test]
    fn microphone_and_privacy_models_serialize_to_camel_case() {
        let mic = serde_json::to_value(MicrophoneStatus {
            available: true,
            muted: true,
            device_name: Some("USB Mic".into()),
        })
        .unwrap();
        assert_eq!(mic["available"], true);
        assert_eq!(mic["muted"], true);
        assert_eq!(mic["deviceName"], "USB Mic");

        let privacy = serde_json::to_value(PrivacyIndicatorState {
            mic_active: true,
            camera_active: false,
            mic_apps: vec!["Discord".into()],
            camera_apps: vec![],
            mic_muted: true,
        })
        .unwrap();
        assert_eq!(privacy["micActive"], true);
        assert_eq!(privacy["cameraActive"], false);
        assert_eq!(privacy["micApps"][0], "Discord");
        assert_eq!(privacy["cameraApps"].as_array().unwrap().len(), 0);
        assert_eq!(privacy["micMuted"], true);
    }

    #[test]
    fn sanitize_shell_scale_percent_clamps_and_snaps_to_step_5() {
        assert_eq!(sanitize_shell_scale_percent(0), 75);
        assert_eq!(sanitize_shell_scale_percent(74), 75);
        assert_eq!(sanitize_shell_scale_percent(75), 75);
        assert_eq!(sanitize_shell_scale_percent(77), 75);
        assert_eq!(sanitize_shell_scale_percent(78), 80);
        assert_eq!(sanitize_shell_scale_percent(97), 95);
        assert_eq!(sanitize_shell_scale_percent(98), 100);
        assert_eq!(sanitize_shell_scale_percent(100), 100);
        assert_eq!(sanitize_shell_scale_percent(102), 100);
        assert_eq!(sanitize_shell_scale_percent(103), 105);
        assert_eq!(sanitize_shell_scale_percent(113), 115);
        assert_eq!(sanitize_shell_scale_percent(115), 115);
        assert_eq!(sanitize_shell_scale_percent(250), 115);
    }

    #[test]
    fn shell_customization_scale_fields_backward_compat_v160_and_sanitize() {
        let v160_json = r#"{
            "topPillSize": "default",
            "bottomDockSize": "compact",
            "surfaceTheme": "obsidian",
            "shapeProfile": "pill",
            "borderStyle": "subtle",
            "topPillLayoutMode": "floating",
            "bottomDockLayoutMode": "floating"
        }"#;
        let loaded: ShellCustomizationConfig = serde_json::from_str(v160_json).unwrap();
        assert_eq!(loaded.top_pill_scale_percent, 100);
        assert_eq!(loaded.bottom_dock_scale_percent, 100);

        let dirty: ShellCustomizationConfig =
            serde_json::from_str(r#"{"topPillScalePercent":62,"bottomDockScalePercent":113}"#)
                .unwrap();
        let clean = dirty.sanitized();
        assert_eq!(clean.top_pill_scale_percent, 75);
        assert_eq!(clean.bottom_dock_scale_percent, 115);

        let serialized = serde_json::to_value(&clean).unwrap();
        assert_eq!(serialized["topPillScalePercent"], 75);
        assert_eq!(serialized["bottomDockScalePercent"], 115);
    }
}

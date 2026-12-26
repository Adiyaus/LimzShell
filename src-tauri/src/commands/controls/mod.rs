use std::mem::size_of;

use tauri::AppHandle;
use windows::core::{w, PCWSTR};
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_LWIN,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

pub use limzshell_core::services::hud::{
    clamp_percent, enter_com_mta, should_uninitialize_com, ComMtaGuard,
};

pub(super) fn ensure_com_mta() {
    unsafe {
        let _ = windows::Win32::System::Com::CoInitializeEx(
            None,
            windows::Win32::System::Com::COINIT_MULTITHREADED,
        );
    }
}

use crate::models::QuickControlsState;
use crate::os::tauri_event_sink;
use crate::os::wic::to_wide_null;

pub mod audio;
pub mod brightness;
pub mod connectivity;

pub use audio::*;
pub use brightness::*;
pub use connectivity::*;

pub const SYSTEM_VOLUME_CHANGED_EVENT: &str = "system-volume-changed";
pub const SYSTEM_BRIGHTNESS_CHANGED_EVENT: &str = "system-brightness-changed";
pub const MIC_STATUS_CHANGED_EVENT: &str = "mic-status-changed";

pub fn is_allowed_settings_uri(uri: &str) -> bool {
    matches!(
        uri.trim(),
        "ms-settings:network-wifi"
            | "ms-settings:bluetooth"
            | "ms-settings:sound"
            | "ms-settings:display"
            | "ms-settings:notifications"
    )
}

/// Starts zero-polling event-driven WASAPI volume (`IAudioEndpointVolumeCallback`)
/// and WMI display brightness (`WmiMonitorBrightnessEvent`) watchers.
pub fn start_controls_watchers(app: &AppHandle) {
    limzshell_core::services::hud::start_hud_watchers(tauri_event_sink(app));
}

/// Signals event-driven volume and brightness threads to stop on shutdown.
pub fn stop_controls_watchers() {
    limzshell_core::services::hud::stop_hud_watchers();
}

/// Returns current master volume, mute, hardware brightness, Wi-Fi, and Bluetooth status.
#[tauri::command]
pub async fn get_quick_controls_state() -> Result<QuickControlsState, String> {
    tokio::task::spawn_blocking(|| {
        let (volume_percent, is_muted) = limzshell_core::services::hud::read_volume_and_mute();
        let (brightness_supported, brightness_percent) =
            limzshell_core::services::hud::read_brightness();
        let (wifi_connected, wifi_enabled, bluetooth_enabled, network_label) =
            connectivity::read_network_and_radios();

        QuickControlsState {
            volume_percent,
            is_muted,
            brightness_supported,
            brightness_percent,
            wifi_connected,
            wifi_enabled,
            bluetooth_enabled,
            network_label,
        }
    })
    .await
    .map_err(|e| format!("Quick controls query failed: {e}"))
}

/// Opens an allowlisted Windows Settings page (`ms-settings:*`).
#[tauri::command]
pub async fn open_windows_settings(uri: String) -> Result<(), String> {
    if !is_allowed_settings_uri(&uri) {
        return Err(format!("Disallowed settings URI: {uri}"));
    }
    let wide = to_wide_null(uri.trim());
    let instance = unsafe {
        ShellExecuteW(
            HWND::default(),
            w!("open"),
            PCWSTR(wide.as_ptr()),
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
    };
    if (instance.0 as isize) <= 32 {
        return Err(format!("Failed to open Windows Settings '{uri}'"));
    }
    Ok(())
}

/// Opens Windows Quick Settings (`Win+A`) or Notification Center (`Win+N`) safely.
#[tauri::command]
pub async fn trigger_quick_settings(kind: Option<String>) -> Result<(), String> {
    let key_vk = match kind.as_deref() {
        Some("notifications") => VIRTUAL_KEY(0x4E), // 'N'
        _ => VIRTUAL_KEY(0x41),                     // 'A'
    };

    tokio::task::spawn_blocking(move || {
        let make_key = |vk: VIRTUAL_KEY, flags| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT {
                    wVk: vk,
                    wScan: 0,
                    dwFlags: flags,
                    time: 0,
                    dwExtraInfo: 0,
                },
            },
        };
        let inputs = [
            make_key(VK_LWIN, Default::default()),
            make_key(key_vk, Default::default()),
            make_key(key_vk, KEYEVENTF_KEYUP),
            make_key(VK_LWIN, KEYEVENTF_KEYUP),
        ];
        let sent = unsafe { SendInput(&inputs, size_of::<INPUT>() as i32) };
        if sent == inputs.len() as u32 {
            Ok(())
        } else {
            Err(String::from("Windows blocked SendInput for Quick Settings"))
        }
    })
    .await
    .map_err(|e| format!("Quick settings shortcut failed: {e}"))?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn is_allowed_settings_uri_restricts_to_known_windows_settings_pages() {
        assert!(is_allowed_settings_uri("ms-settings:network-wifi"));
        assert!(is_allowed_settings_uri("ms-settings:bluetooth"));
        assert!(!is_allowed_settings_uri("https://example.com"));
        assert!(!is_allowed_settings_uri("cmd.exe"));
    }
}

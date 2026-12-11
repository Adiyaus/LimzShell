use std::mem::size_of;

use windows::Devices::Radios::{Radio, RadioKind, RadioState};
use windows::Networking::Connectivity::{NetworkConnectivityLevel, NetworkInformation};
use windows::Win32::Devices::Display::{
    DestroyPhysicalMonitors, GetMonitorBrightness, GetNumberOfPhysicalMonitorsFromHMONITOR,
    GetPhysicalMonitorsFromHMONITOR, SetMonitorBrightness, PHYSICAL_MONITOR,
};
use windows::Win32::Foundation::{HWND, POINT};
use windows::Win32::Graphics::Gdi::{MonitorFromPoint, MONITOR_DEFAULTTOPRIMARY};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{eMultimedia, eRender, IMMDeviceEnumerator, MMDeviceEnumerator};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoSetProxyBlanket, CLSCTX_ALL, CLSCTX_INPROC_SERVER,
    COINIT_MULTITHREADED, EOAC_NONE, RPC_C_AUTHN_LEVEL_CALL, RPC_C_IMP_LEVEL_IMPERSONATE,
};
use windows::Win32::System::Wmi::{
    IWbemClassObject, IWbemLocator, IWbemServices, WbemLocator, WBEM_FLAG_FORWARD_ONLY,
    WBEM_FLAG_RETURN_IMMEDIATELY,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_LWIN,
};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{w, BSTR, PCWSTR, VARIANT};

use crate::models::QuickControlsState;
use crate::os::wic::to_wide_null;

const RPC_C_AUTHN_WINNT: u32 = 10;
const RPC_C_AUTHZ_NONE: u32 = 0;

struct PhysicalMonitorsGuard(Vec<PHYSICAL_MONITOR>);

impl Drop for PhysicalMonitorsGuard {
    fn drop(&mut self) {
        if !self.0.is_empty() {
            unsafe {
                let _ = DestroyPhysicalMonitors(&self.0);
            }
        }
    }
}

pub fn clamp_percent(value: u8) -> u8 {
    value.min(100)
}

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

fn ensure_com_mta() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }
}

fn with_endpoint_volume<R>(
    f: impl FnOnce(&IAudioEndpointVolume) -> Result<R, String>,
) -> Result<R, String> {
    ensure_com_mta();
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                .map_err(|e| format!("MMDeviceEnumerator failed: {e}"))?;
        let device = enumerator
            .GetDefaultAudioEndpoint(eRender, eMultimedia)
            .map_err(|e| format!("GetDefaultAudioEndpoint failed: {e}"))?;
        let volume: IAudioEndpointVolume = device
            .Activate(CLSCTX_ALL, None)
            .map_err(|e| format!("Activate IAudioEndpointVolume failed: {e}"))?;
        f(&volume)
    }
}

fn read_volume_and_mute() -> (u8, bool) {
    with_endpoint_volume(|vol| unsafe {
        let scalar = vol
            .GetMasterVolumeLevelScalar()
            .map_err(|e| format!("GetMasterVolumeLevelScalar failed: {e}"))?;
        let muted = vol
            .GetMute()
            .map_err(|e| format!("GetMute failed: {e}"))?
            .as_bool();
        let pct = (scalar.clamp(0.0, 1.0) * 100.0).round() as u8;
        Ok((pct, muted))
    })
    .unwrap_or((0, false))
}

fn connect_wmi_root_wmi() -> Option<IWbemServices> {
    ensure_com_mta();
    unsafe {
        let locator: IWbemLocator =
            CoCreateInstance(&WbemLocator, None, CLSCTX_INPROC_SERVER).ok()?;
        let services = locator
            .ConnectServer(
                &BSTR::from("root\\WMI"),
                &BSTR::new(),
                &BSTR::new(),
                &BSTR::new(),
                0,
                &BSTR::new(),
                None,
            )
            .ok()?;
        let _ = CoSetProxyBlanket(
            &services,
            RPC_C_AUTHN_WINNT,
            RPC_C_AUTHZ_NONE,
            PCWSTR::null(),
            RPC_C_AUTHN_LEVEL_CALL,
            RPC_C_IMP_LEVEL_IMPERSONATE,
            None,
            EOAC_NONE,
        );
        Some(services)
    }
}

fn variant_to_u8(val: &VARIANT) -> Option<u8> {
    u32::try_from(val)
        .ok()
        .map(|v| v.min(100) as u8)
        .or_else(|| i32::try_from(val).ok().map(|v| v.clamp(0, 100) as u8))
}

fn read_wmi_brightness() -> Option<u8> {
    let services = connect_wmi_root_wmi()?;
    unsafe {
        let enumerator = services
            .ExecQuery(
                &BSTR::from("WQL"),
                &BSTR::from("SELECT CurrentBrightness FROM WmiMonitorBrightness"),
                WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
                None,
            )
            .ok()?;
        let mut objects: [Option<IWbemClassObject>; 1] = [None];
        let mut returned = 0u32;
        let hr = enumerator.Next(1000, &mut objects, &mut returned);
        if hr.is_err() || returned == 0 {
            return None;
        }
        let obj = objects[0].as_ref()?;
        let mut val = VARIANT::new();
        obj.Get(w!("CurrentBrightness"), 0, &mut val, None, None)
            .ok()?;
        variant_to_u8(&val).map(clamp_percent)
    }
}

fn set_wmi_brightness(percent: u8) -> Result<(), String> {
    let services = connect_wmi_root_wmi().ok_or_else(|| String::from("WMI unavailable"))?;
    let pct = clamp_percent(percent);
    unsafe {
        let enumerator = services
            .ExecQuery(
                &BSTR::from("WQL"),
                &BSTR::from("SELECT * FROM WmiMonitorBrightnessMethods"),
                WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
                None,
            )
            .map_err(|e| format!("WmiMonitorBrightnessMethods query failed: {e}"))?;

        let mut objects: [Option<IWbemClassObject>; 1] = [None];
        let mut returned = 0u32;
        let hr = enumerator.Next(1000, &mut objects, &mut returned);
        if hr.is_err() || returned == 0 {
            return Err(String::from("No WMI brightness display instances"));
        }
        let instance = objects[0]
            .as_ref()
            .ok_or_else(|| String::from("Missing WMI brightness instance"))?;

        let mut relpath_val = VARIANT::new();
        instance
            .Get(w!("__RELPATH"), 0, &mut relpath_val, None, None)
            .map_err(|e| format!("Failed to read WMI __RELPATH: {e}"))?;
        let relpath = BSTR::try_from(&relpath_val)
            .map_err(|e| format!("Invalid WMI __RELPATH BSTR: {e}"))?;

        let mut class_obj: Option<IWbemClassObject> = None;
        services
            .GetObject(
                &BSTR::from("WmiMonitorBrightnessMethods"),
                Default::default(),
                None,
                Some(&mut class_obj),
                None,
            )
            .map_err(|e| format!("GetObject WmiMonitorBrightnessMethods failed: {e}"))?;
        let class_obj = class_obj.ok_or_else(|| String::from("WMI class object missing"))?;

        let mut in_sig: Option<IWbemClassObject> = None;
        class_obj
            .GetMethod(w!("WmiSetBrightness"), 0, &mut in_sig, std::ptr::null_mut())
            .map_err(|e| format!("GetMethod WmiSetBrightness failed: {e}"))?;
        let in_sig = in_sig.ok_or_else(|| String::from("WmiSetBrightness signature missing"))?;

        let in_params = in_sig
            .SpawnInstance(0)
            .map_err(|e| format!("SpawnInstance failed: {e}"))?;
        let timeout_var = VARIANT::from(1u32);
        let brightness_var = VARIANT::from(pct);
        in_params
            .Put(w!("Timeout"), 0, &timeout_var, 0)
            .map_err(|e| format!("Put Timeout failed: {e}"))?;
        in_params
            .Put(w!("Brightness"), 0, &brightness_var, 0)
            .map_err(|e| format!("Put Brightness failed: {e}"))?;

        services
            .ExecMethod(
                &relpath,
                &BSTR::from("WmiSetBrightness"),
                Default::default(),
                None,
                &in_params,
                None,
                None,
            )
            .map_err(|e| format!("WmiSetBrightness failed: {e}"))?;
        Ok(())
    }
}

fn with_primary_physical_monitors<R>(
    f: impl FnOnce(&[PHYSICAL_MONITOR]) -> Result<R, String>,
) -> Result<R, String> {
    unsafe {
        let hmon = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        if hmon.is_invalid() {
            return Err(String::from("Primary HMONITOR unavailable"));
        }
        let mut count = 0u32;
        GetNumberOfPhysicalMonitorsFromHMONITOR(hmon, &mut count)
            .map_err(|e| format!("GetNumberOfPhysicalMonitorsFromHMONITOR failed: {e}"))?;
        if count == 0 {
            return Err(String::from("No physical monitors"));
        }
        let mut monitors = vec![PHYSICAL_MONITOR::default(); count as usize];
        GetPhysicalMonitorsFromHMONITOR(hmon, &mut monitors)
            .map_err(|e| format!("GetPhysicalMonitorsFromHMONITOR failed: {e}"))?;
        let guard = PhysicalMonitorsGuard(monitors);
        f(&guard.0)
    }
}

fn read_dxva2_brightness() -> Option<u8> {
    with_primary_physical_monitors(|monitors| unsafe {
        let handle = monitors[0].hPhysicalMonitor;
        let (mut min_b, mut cur_b, mut max_b) = (0u32, 0u32, 0u32);
        if GetMonitorBrightness(handle, &mut min_b, &mut cur_b, &mut max_b) == 0
            || max_b <= min_b
        {
            return Err(String::from("DDC/CI brightness unsupported"));
        }
        let pct = (((cur_b.saturating_sub(min_b)) as f64 / (max_b - min_b) as f64) * 100.0)
            .round()
            .clamp(0.0, 100.0) as u8;
        Ok(pct)
    })
    .ok()
}

fn set_dxva2_brightness(percent: u8) -> Result<(), String> {
    let pct = clamp_percent(percent);
    with_primary_physical_monitors(|monitors| unsafe {
        let handle = monitors[0].hPhysicalMonitor;
        let (mut min_b, mut cur_b, mut max_b) = (0u32, 0u32, 0u32);
        if GetMonitorBrightness(handle, &mut min_b, &mut cur_b, &mut max_b) == 0
            || max_b <= min_b
        {
            return Err(String::from("DDC/CI brightness unsupported"));
        }
        let raw = min_b + (((max_b - min_b) as f64 * (pct as f64 / 100.0)).round() as u32);
        if SetMonitorBrightness(handle, raw.clamp(min_b, max_b)) == 0 {
            return Err(String::from("SetMonitorBrightness failed"));
        }
        Ok(())
    })
}

fn read_brightness() -> (bool, Option<u8>) {
    if let Some(pct) = read_wmi_brightness().or_else(read_dxva2_brightness) {
        (true, Some(pct))
    } else {
        (false, None)
    }
}

fn read_network_and_radios() -> (bool, bool, bool, String) {
    ensure_com_mta();

    let mut wifi_connected = false;
    let mut network_label = String::from("Offline");

    if let Ok(profile) = NetworkInformation::GetInternetConnectionProfile() {
        let level = profile
            .GetNetworkConnectivityLevel()
            .unwrap_or(NetworkConnectivityLevel::None);
        let online = level != NetworkConnectivityLevel::None;
        let is_wlan = profile.IsWlanConnectionProfile().unwrap_or(false);
        if online {
            if is_wlan {
                wifi_connected = true;
                network_label = profile
                    .WlanConnectionProfileDetails()
                    .and_then(|d| d.GetConnectedSsid())
                    .map(|s| s.to_string())
                    .ok()
                    .filter(|s| !s.trim().is_empty())
                    .unwrap_or_else(|| String::from("Wi-Fi"));
            } else {
                network_label = String::from("Ethernet");
            }
        }
    }

    let mut wifi_enabled = wifi_connected;
    let mut bluetooth_enabled = false;
    if let Ok(op) = Radio::GetRadiosAsync() {
        if let Ok(radios) = op.get() {
            let count = radios.Size().unwrap_or(0);
            for i in 0..count {
                if let Ok(radio) = radios.GetAt(i) {
                    let kind = radio.Kind().ok();
                    let state = radio.State().ok();
                    if kind == Some(RadioKind::WiFi) {
                        wifi_enabled = state == Some(RadioState::On);
                    } else if kind == Some(RadioKind::Bluetooth) {
                        bluetooth_enabled = state == Some(RadioState::On);
                    }
                }
            }
        }
    }

    (wifi_connected, wifi_enabled, bluetooth_enabled, network_label)
}

/// Returns current master volume, mute, hardware brightness, Wi-Fi, and Bluetooth status.
#[tauri::command]
pub async fn get_quick_controls_state() -> Result<QuickControlsState, String> {
    tokio::task::spawn_blocking(|| {
        let (volume_percent, is_muted) = read_volume_and_mute();
        let (brightness_supported, brightness_percent) = read_brightness();
        let (wifi_connected, wifi_enabled, bluetooth_enabled, network_label) =
            read_network_and_radios();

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

/// Sets Windows master render endpoint volume (`0..=100`).
#[tauri::command]
pub async fn set_master_volume(percent: u8) -> Result<u8, String> {
    let clamped = clamp_percent(percent);
    tokio::task::spawn_blocking(move || {
        with_endpoint_volume(|vol| unsafe {
            let scalar = clamped as f32 / 100.0;
            vol.SetMasterVolumeLevelScalar(scalar, std::ptr::null())
                .map_err(|e| format!("SetMasterVolumeLevelScalar failed: {e}"))?;
            Ok(clamped)
        })
    })
    .await
    .map_err(|e| format!("Volume update task failed: {e}"))?
}

/// Sets Windows master render endpoint mute state.
#[tauri::command]
pub async fn set_master_mute(muted: bool) -> Result<bool, String> {
    tokio::task::spawn_blocking(move || {
        with_endpoint_volume(|vol| unsafe {
            vol.SetMute(muted, std::ptr::null())
                .map_err(|e| format!("SetMute failed: {e}"))?;
            Ok(muted)
        })
    })
    .await
    .map_err(|e| format!("Mute update task failed: {e}"))?
}

/// Adjusts screen brightness via WMI (`WmiMonitorBrightnessMethods`) or DXVA2 DDC/CI fallback.
#[tauri::command]
pub async fn set_brightness(percent: u8) -> Result<u8, String> {
    let clamped = clamp_percent(percent);
    tokio::task::spawn_blocking(move || {
        set_wmi_brightness(clamped)
            .or_else(|_| set_dxva2_brightness(clamped))
            .map(|_| clamped)
    })
    .await
    .map_err(|e| format!("Brightness update task failed: {e}"))?
}

/// Attempts to toggle the Bluetooth radio via WinRT `Radio::SetStateAsync`; returns new enabled state.
#[tauri::command]
pub async fn toggle_bluetooth_radio() -> Result<bool, String> {
    tokio::task::spawn_blocking(|| {
        ensure_com_mta();
        let radios = Radio::GetRadiosAsync()
            .and_then(|op| op.get())
            .map_err(|e| format!("GetRadiosAsync failed: {e}"))?;
        let count = radios.Size().unwrap_or(0);
        for i in 0..count {
            let Ok(radio) = radios.GetAt(i) else {
                continue;
            };
            if radio.Kind().ok() == Some(RadioKind::Bluetooth) {
                let is_on = radio.State().ok() == Some(RadioState::On);
                let target = if is_on {
                    RadioState::Off
                } else {
                    RadioState::On
                };
                let access = radio
                    .SetStateAsync(target)
                    .and_then(|op| op.get())
                    .map_err(|e| format!("Bluetooth SetStateAsync failed: {e}"))?;
                if access == windows::Devices::Radios::RadioAccessStatus::Allowed {
                    return Ok(!is_on);
                }
                return Err(String::from("Bluetooth radio toggle requires user permission"));
            }
        }
        Err(String::from("No Bluetooth radio adapter found"))
    })
    .await
    .map_err(|e| format!("Bluetooth toggle task failed: {e}"))?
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
    fn clamp_percent_bounds_values_to_0_100() {
        assert_eq!(clamp_percent(0), 0);
        assert_eq!(clamp_percent(64), 64);
        assert_eq!(clamp_percent(200), 100);
    }

    #[test]
    fn is_allowed_settings_uri_restricts_to_known_windows_settings_pages() {
        assert!(is_allowed_settings_uri("ms-settings:network-wifi"));
        assert!(is_allowed_settings_uri("ms-settings:bluetooth"));
        assert!(!is_allowed_settings_uri("https://example.com"));
        assert!(!is_allowed_settings_uri("cmd.exe"));
    }
}

use std::collections::HashMap;
use std::mem::size_of;
use std::os::windows::process::CommandExt;
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, SyncSender};
use std::time::Duration;

use tauri::{AppHandle, Emitter};
use windows::Devices::Bluetooth::{
    BluetoothConnectionStatus, BluetoothDevice, BluetoothLEDevice, BluetoothMajorClass,
};
use windows::Devices::Enumeration::DeviceInformation;
use windows::Devices::Radios::{Radio, RadioAccessStatus, RadioKind, RadioState};
use windows::Networking::Connectivity::{NetworkConnectivityLevel, NetworkInformation};
use windows::Win32::Devices::Display::{
    DestroyPhysicalMonitors, GetMonitorBrightness, GetNumberOfPhysicalMonitorsFromHMONITOR,
    GetPhysicalMonitorsFromHMONITOR, SetMonitorBrightness, PHYSICAL_MONITOR,
};
use windows::Win32::Foundation::{HANDLE, HWND, POINT, S_OK};
use windows::Win32::Graphics::Gdi::{MonitorFromPoint, MONITOR_DEFAULTTOPRIMARY};
use windows::Win32::Media::Audio::Endpoints::{
    IAudioEndpointVolume, IAudioEndpointVolumeCallback, IAudioEndpointVolumeCallback_Impl,
};
use windows::Win32::Media::Audio::{
    eCommunications, eConsole, eMultimedia, eRender, AudioSessionStateActive,
    AudioSessionStateExpired, EDataFlow, ERole, IAudioSessionControl2, IAudioSessionEnumerator,
    IAudioSessionManager2, IMMDeviceEnumerator, IMMNotificationClient, IMMNotificationClient_Impl,
    ISimpleAudioVolume, MMDeviceEnumerator, AUDIO_VOLUME_NOTIFICATION_DATA, DEVICE_STATE,
    DEVICE_STATE_ACTIVE,
};
use windows::Win32::NetworkManagement::WiFi::{
    wlan_connection_mode_profile, WlanCloseHandle, WlanConnect, WlanDisconnect,
    WlanEnumInterfaces, WlanFreeMemory, WlanGetAvailableNetworkList, WlanOpenHandle, WlanScan,
    DOT11_AUTH_ALGORITHM, DOT11_AUTH_ALGO_80211_OPEN, DOT11_AUTH_ALGO_80211_SHARED_KEY,
    DOT11_AUTH_ALGO_OWE, DOT11_AUTH_ALGO_RSNA, DOT11_AUTH_ALGO_RSNA_PSK, DOT11_AUTH_ALGO_WPA,
    DOT11_AUTH_ALGO_WPA3, DOT11_AUTH_ALGO_WPA3_ENT, DOT11_AUTH_ALGO_WPA3_SAE,
    DOT11_AUTH_ALGO_WPA_NONE, DOT11_AUTH_ALGO_WPA_PSK, DOT11_BSS_TYPE, DOT11_SSID,
    WLAN_AVAILABLE_NETWORK_CONNECTED, WLAN_AVAILABLE_NETWORK_HAS_PROFILE,
    WLAN_AVAILABLE_NETWORK_LIST, WLAN_CONNECTION_PARAMETERS, WLAN_INTERFACE_INFO_LIST,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoSetProxyBlanket, CoTaskMemFree, CLSCTX_ALL,
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, EOAC_NONE, RPC_C_AUTHN_LEVEL_CALL,
    RPC_C_IMP_LEVEL_IMPERSONATE, STGM_READ,
};
use windows::Win32::System::Threading::CREATE_NO_WINDOW;
use windows::Win32::System::Wmi::{
    IWbemClassObject, IWbemLocator, IWbemServices, WbemLocator, WBEM_FLAG_FORWARD_ONLY,
    WBEM_FLAG_RETURN_IMMEDIATELY,
};
use windows::Win32::UI::Input::KeyboardAndMouse::{
    SendInput, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBDINPUT, KEYEVENTF_KEYUP, VIRTUAL_KEY, VK_LWIN,
};
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, PROPERTYKEY};
use windows::Win32::UI::Shell::ShellExecuteW;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{
    implement, w, BSTR, GUID, HRESULT, IUnknown, IUnknown_Vtbl, Interface, PCWSTR, PWSTR, VARIANT,
};

use crate::commands::battery::{bt_battery_lookup_by_name, clean_bluetooth_device_name};
use crate::commands::system::{
    format_clean_app_name, normalize_app_key, resolve_app_icon_for_exe, resolve_process_exe_path,
};
use crate::models::{
    AudioOutputDevice, AudioSessionVolume, BluetoothDeviceInfo, QuickControlsState,
    SystemBrightnessEvent, SystemVolumeEvent, WifiNetwork,
};
use crate::os::wic::to_wide_null;

pub const SYSTEM_VOLUME_CHANGED_EVENT: &str = "system-volume-changed";
pub const SYSTEM_BRIGHTNESS_CHANGED_EVENT: &str = "system-brightness-changed";
static CONTROLS_WATCHERS_STOP: AtomicBool = AtomicBool::new(false);

const RPC_C_AUTHN_WINNT: u32 = 10;
const RPC_C_AUTHZ_NONE: u32 = 0;
const PKEY_DEVICE_FRIENDLY_NAME: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0),
    pid: 14,
};
const CLSID_POLICY_CONFIG_CLIENT: GUID =
    GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

#[repr(transparent)]
#[derive(Clone, PartialEq, Eq)]
struct IPolicyConfig(IUnknown);

#[repr(C)]
#[allow(non_snake_case)]
struct IPolicyConfigVtbl {
    base__: IUnknown_Vtbl,
    GetMixFormat: *const std::ffi::c_void,
    GetDeviceFormat: *const std::ffi::c_void,
    ResetDeviceFormat: *const std::ffi::c_void,
    SetDeviceFormat: *const std::ffi::c_void,
    GetProcessingPeriod: *const std::ffi::c_void,
    SetProcessingPeriod: *const std::ffi::c_void,
    GetShareMode: *const std::ffi::c_void,
    SetShareMode: *const std::ffi::c_void,
    GetPropertyValue: *const std::ffi::c_void,
    SetPropertyValue: *const std::ffi::c_void,
    SetDefaultEndpoint:
        unsafe extern "system" fn(*mut std::ffi::c_void, PCWSTR, ERole) -> HRESULT,
    SetEndpointVisibility: *const std::ffi::c_void,
}

unsafe impl Interface for IPolicyConfig {
    type Vtable = IPolicyConfigVtbl;
    const IID: GUID = GUID::from_u128(0xf8679f50_850a_41cf_9c72_430f290290c8);
}

impl std::ops::Deref for IPolicyConfig {
    type Target = IUnknown;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl IPolicyConfig {
    #[allow(non_snake_case)]
    unsafe fn SetDefaultEndpoint(&self, psz_device_name: PCWSTR, role: ERole) -> HRESULT {
        (Interface::vtable(self).SetDefaultEndpoint)(
            Interface::as_raw(self),
            psz_device_name,
            role,
        )
    }
}

struct CoTaskMemGuard(PWSTR);

impl Drop for CoTaskMemGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                CoTaskMemFree(Some(self.0 .0.cast()));
            }
        }
    }
}

fn take_cotask_pwstr(pwstr: PWSTR) -> String {
    let guard = CoTaskMemGuard(pwstr);
    if guard.0.is_null() {
        return String::new();
    }
    unsafe { guard.0.to_string().unwrap_or_default() }
}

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

struct WlanHandleGuard(HANDLE);

impl Drop for WlanHandleGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = WlanCloseHandle(self.0, None);
            }
        }
    }
}

struct WlanMemGuard(*const std::ffi::c_void);

impl Drop for WlanMemGuard {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe {
                WlanFreeMemory(self.0);
            }
        }
    }
}

#[derive(Debug, Clone)]
pub struct WifiNetworkCandidate {
    pub network: WifiNetwork,
    pub profile_name: String,
}

pub fn deduplicate_and_sort_wifi_networks(
    candidates: Vec<WifiNetworkCandidate>,
) -> Vec<WifiNetwork> {
    let mut by_ssid: HashMap<String, WifiNetwork> = HashMap::new();

    for cand in candidates {
        let net = cand.network;
        let ssid = net.ssid.trim().to_string();
        if ssid.is_empty() {
            continue;
        }
        let normalized = WifiNetwork {
            ssid: ssid.clone(),
            ..net
        };

        by_ssid
            .entry(ssid)
            .and_modify(|existing| {
                let replace = (normalized.is_connected && !existing.is_connected)
                    || (normalized.is_connected == existing.is_connected
                        && normalized.has_profile
                        && !existing.has_profile)
                    || (normalized.is_connected == existing.is_connected
                        && normalized.has_profile == existing.has_profile
                        && normalized.signal_quality > existing.signal_quality);
                if replace {
                    *existing = normalized.clone();
                } else {
                    existing.is_connected = existing.is_connected || normalized.is_connected;
                    existing.has_profile = existing.has_profile || normalized.has_profile;
                    existing.signal_quality = existing.signal_quality.max(normalized.signal_quality);
                }
            })
            .or_insert(normalized);
    }

    let mut list: Vec<WifiNetwork> = by_ssid.into_values().collect();
    list.sort_by(|a, b| {
        b.is_connected
            .cmp(&a.is_connected)
            .then_with(|| b.has_profile.cmp(&a.has_profile))
            .then_with(|| b.signal_quality.cmp(&a.signal_quality))
            .then_with(|| a.ssid.to_ascii_lowercase().cmp(&b.ssid.to_ascii_lowercase()))
    });
    list
}

pub fn merge_and_sort_bluetooth_devices(
    raw: Vec<BluetoothDeviceInfo>,
    battery_by_name: &HashMap<String, u8>,
) -> Vec<BluetoothDeviceInfo> {
    let mut by_name: HashMap<String, BluetoothDeviceInfo> = HashMap::new();

    for mut item in raw {
        item.name = clean_bluetooth_device_name(&item.name);
        let key = item.name.to_ascii_lowercase();
        if item.is_connected && item.battery_percent.is_none() {
            item.battery_percent = battery_by_name.get(&key).copied();
        } else if !item.is_connected {
            item.battery_percent = None;
        }

        by_name
            .entry(key)
            .and_modify(|existing| {
                if item.is_connected && !existing.is_connected {
                    existing.is_connected = true;
                    existing.id = item.id.clone();
                }
                if existing.device_kind == "device" && item.device_kind != "device" {
                    existing.device_kind = item.device_kind.clone();
                }
                if existing.is_connected {
                    existing.battery_percent = existing.battery_percent.or(item.battery_percent);
                } else {
                    existing.battery_percent = None;
                }
            })
            .or_insert(item);
    }

    let mut list: Vec<BluetoothDeviceInfo> = by_name.into_values().collect();
    list.sort_by(|a, b| {
        b.is_connected
            .cmp(&a.is_connected)
            .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
            .then_with(|| a.id.cmp(&b.id))
    });
    list
}

pub fn clamp_percent(value: u8) -> u8 {
    value.min(100)
}

pub fn scalar_to_percent(scalar: f32) -> u8 {
    if !scalar.is_finite() {
        return 0;
    }
    (scalar.clamp(0.0, 1.0) * 100.0).round() as u8
}

pub fn percent_to_scalar(percent: u8) -> f32 {
    clamp_percent(percent) as f32 / 100.0
}

#[derive(Debug, Clone)]
pub struct RawAudioSessionEntry {
    pub app_key: String,
    pub pid: u32,
    pub name: String,
    pub icon_base64: Option<String>,
    pub volume_percent: u8,
    pub is_muted: bool,
    pub is_system_sounds: bool,
    pub is_active: bool,
}

pub fn deduplicate_and_sort_audio_sessions(
    raw: Vec<RawAudioSessionEntry>,
) -> Vec<AudioSessionVolume> {
    struct Acc {
        entry: RawAudioSessionEntry,
    }

    let mut by_key: HashMap<String, Acc> = HashMap::new();
    for item in raw {
        let key = item.app_key.trim().to_ascii_lowercase();
        if key.is_empty() {
            continue;
        }
        by_key
            .entry(key)
            .and_modify(|existing| {
                let replace = item.is_active && !existing.entry.is_active;
                let keep_icon = existing.entry.icon_base64.clone().or(item.icon_base64.clone());
                if replace {
                    existing.entry = item.clone();
                }
                existing.entry.icon_base64 = keep_icon;
                existing.entry.is_active = existing.entry.is_active || item.is_active;
            })
            .or_insert(Acc { entry: item });
    }

    let mut list: Vec<(bool, bool, AudioSessionVolume)> = by_key
        .into_iter()
        .map(|(key, acc)| {
            let e = acc.entry;
            (
                e.is_system_sounds,
                e.is_active,
                AudioSessionVolume {
                    session_id: key.clone(),
                    pid: e.pid,
                    app_key: key,
                    name: e.name,
                    icon_base64: e.icon_base64,
                    volume_percent: clamp_percent(e.volume_percent),
                    is_muted: e.is_muted,
                    is_system_sounds: e.is_system_sounds,
                },
            )
        })
        .collect();

    list.sort_by(|a, b| {
        a.0.cmp(&b.0)
            .then_with(|| b.1.cmp(&a.1))
            .then_with(|| {
                a.2.name
                    .to_ascii_lowercase()
                    .cmp(&b.2.name.to_ascii_lowercase())
            })
    });
    list.into_iter().map(|(_, _, item)| item).collect()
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
    u16::try_from(val)
        .ok()
        .map(|v| clamp_percent(v.min(100) as u8))
        .or_else(|| u32::try_from(val).ok().map(|v| v.min(100) as u8))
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

#[derive(Debug, Clone, Copy)]
enum AudioWatchSignal {
    Volume { level: u8, muted: bool },
    DefaultDeviceChanged,
}

#[implement(IAudioEndpointVolumeCallback)]
struct EndpointVolumeCallback {
    tx: SyncSender<AudioWatchSignal>,
}

impl IAudioEndpointVolumeCallback_Impl for EndpointVolumeCallback_Impl {
    fn OnNotify(&self, pnotify: *mut AUDIO_VOLUME_NOTIFICATION_DATA) -> windows::core::Result<()> {
        if !pnotify.is_null() {
            crate::os::flyout_cloak::record_hardware_osd_trigger();
            let data = unsafe { &*pnotify };
            let level = scalar_to_percent(data.fMasterVolume);
            let muted = data.bMuted.as_bool();
            let _ = self.tx.try_send(AudioWatchSignal::Volume { level, muted });
        }
        Ok(())
    }
}

#[implement(IMMNotificationClient)]
struct AudioDeviceNotificationClient {
    tx: SyncSender<AudioWatchSignal>,
}

impl IMMNotificationClient_Impl for AudioDeviceNotificationClient_Impl {
    fn OnDeviceStateChanged(
        &self,
        _pwstrdeviceid: &PCWSTR,
        _dwnewstate: DEVICE_STATE,
    ) -> windows::core::Result<()> {
        Ok(())
    }

    fn OnDeviceAdded(&self, _pwstrdeviceid: &PCWSTR) -> windows::core::Result<()> {
        Ok(())
    }

    fn OnDeviceRemoved(&self, _pwstrdeviceid: &PCWSTR) -> windows::core::Result<()> {
        Ok(())
    }

    fn OnDefaultDeviceChanged(
        &self,
        flow: EDataFlow,
        role: ERole,
        _pwstrdefaultdeviceid: &PCWSTR,
    ) -> windows::core::Result<()> {
        if flow == eRender && (role == eMultimedia || role == eConsole) {
            let _ = self.tx.try_send(AudioWatchSignal::DefaultDeviceChanged);
        }
        Ok(())
    }

    fn OnPropertyValueChanged(
        &self,
        _pwstrdeviceid: &PCWSTR,
        _key: &PROPERTYKEY,
    ) -> windows::core::Result<()> {
        Ok(())
    }
}

struct BoundEndpointVolume {
    endpoint: IAudioEndpointVolume,
    callback: IAudioEndpointVolumeCallback,
}

impl Drop for BoundEndpointVolume {
    fn drop(&mut self) {
        unsafe {
            let _ = self.endpoint.UnregisterControlChangeNotify(&self.callback);
        }
    }
}

struct DeviceNotificationGuard {
    enumerator: IMMDeviceEnumerator,
    client: IMMNotificationClient,
}

impl Drop for DeviceNotificationGuard {
    fn drop(&mut self) {
        unsafe {
            let _ = self
                .enumerator
                .UnregisterEndpointNotificationCallback(&self.client);
        }
    }
}

fn bind_default_endpoint_volume(
    enumerator: &IMMDeviceEnumerator,
    tx: &SyncSender<AudioWatchSignal>,
) -> Option<(BoundEndpointVolume, (u8, bool))> {
    unsafe {
        let device = enumerator
            .GetDefaultAudioEndpoint(eRender, eMultimedia)
            .ok()?;
        let endpoint: IAudioEndpointVolume = device.Activate(CLSCTX_ALL, None).ok()?;
        let callback: IAudioEndpointVolumeCallback =
            EndpointVolumeCallback { tx: tx.clone() }.into();
        endpoint.RegisterControlChangeNotify(&callback).ok()?;
        let scalar = endpoint.GetMasterVolumeLevelScalar().unwrap_or(0.0);
        let muted = endpoint.GetMute().map(|b| b.as_bool()).unwrap_or(false);
        Some((
            BoundEndpointVolume { endpoint, callback },
            (scalar_to_percent(scalar), muted),
        ))
    }
}

fn run_audio_volume_watcher(app: AppHandle) {
    ensure_com_mta();
    let Ok(enumerator): windows::core::Result<IMMDeviceEnumerator> =
        (unsafe { CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL) })
    else {
        return;
    };

    let (tx, rx) = mpsc::sync_channel::<AudioWatchSignal>(64);
    let client: IMMNotificationClient = AudioDeviceNotificationClient { tx: tx.clone() }.into();
    if unsafe { enumerator.RegisterEndpointNotificationCallback(&client) }.is_err() {
        return;
    }
    let _dev_guard = DeviceNotificationGuard {
        enumerator: enumerator.clone(),
        client,
    };

    let mut bound = bind_default_endpoint_volume(&enumerator, &tx);
    let mut last_state: Option<(u8, bool)> = bound.as_ref().map(|(_, s)| *s);

    while !CONTROLS_WATCHERS_STOP.load(Ordering::Acquire) {
        match rx.recv_timeout(Duration::from_millis(1500)) {
            Ok(AudioWatchSignal::Volume { level, muted }) => {
                crate::os::flyout_cloak::record_hardware_osd_trigger();
                last_state = Some((level, muted));
                let _ = app.emit(
                    SYSTEM_VOLUME_CHANGED_EVENT,
                    &SystemVolumeEvent { level, muted },
                );
            }
            Ok(AudioWatchSignal::DefaultDeviceChanged) => {
                // Coalesce burst role callbacks (eConsole/eMultimedia/eCommunications) and rebind to the new endpoint.
                std::thread::sleep(Duration::from_millis(60));
                while matches!(rx.try_recv(), Ok(AudioWatchSignal::DefaultDeviceChanged)) {}
                drop(bound.take());
                bound = bind_default_endpoint_volume(&enumerator, &tx);
                if let Some((_, next_state @ (level, muted))) = &bound {
                    if last_state != Some(*next_state) {
                        last_state = Some(*next_state);
                        let _ = app.emit(
                            SYSTEM_VOLUME_CHANGED_EVENT,
                            &SystemVolumeEvent {
                                level: *level,
                                muted: *muted,
                            },
                        );
                    }
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
}

fn run_brightness_watcher(app: AppHandle) {
    if read_wmi_brightness().is_none() {
        return;
    }
    ensure_com_mta();
    let Some(services) = connect_wmi_root_wmi() else {
        return;
    };

    let enumerator = unsafe {
        services.ExecNotificationQuery(
            &BSTR::from("WQL"),
            &BSTR::from("SELECT * FROM WmiMonitorBrightnessEvent"),
            WBEM_FLAG_FORWARD_ONLY | WBEM_FLAG_RETURN_IMMEDIATELY,
            None,
        )
    };
    let Ok(enumerator) = enumerator else {
        return;
    };
    unsafe {
        let _ = CoSetProxyBlanket(
            &enumerator,
            RPC_C_AUTHN_WINNT,
            RPC_C_AUTHZ_NONE,
            PCWSTR::null(),
            RPC_C_AUTHN_LEVEL_CALL,
            RPC_C_IMP_LEVEL_IMPERSONATE,
            None,
            EOAC_NONE,
        );
    }

    while !CONTROLS_WATCHERS_STOP.load(Ordering::Acquire) {
        let mut objects: [Option<IWbemClassObject>; 1] = [None];
        let mut returned = 0u32;
        let hr = unsafe { enumerator.Next(3000, &mut objects, &mut returned) };
        if hr.is_err() {
            break;
        }
        if returned == 0 {
            continue;
        }
        if let Some(obj) = objects[0].as_ref() {
            let mut val = VARIANT::new();
            let got = unsafe { obj.Get(w!("Brightness"), 0, &mut val, None, None) };
            if got.is_ok() {
                if let Some(level) = variant_to_u8(&val) {
                    crate::os::flyout_cloak::record_hardware_osd_trigger();
                    let _ = app.emit(
                        SYSTEM_BRIGHTNESS_CHANGED_EVENT,
                        &SystemBrightnessEvent { level },
                    );
                }
            }
        }
    }
}

/// Starts zero-polling event-driven WASAPI volume (`IAudioEndpointVolumeCallback`)
/// and WMI display brightness (`WmiMonitorBrightnessEvent`) watchers.
pub fn start_controls_watchers(app: &AppHandle) {
    CONTROLS_WATCHERS_STOP.store(false, Ordering::Release);

    let audio_app = app.clone();
    let _ = std::thread::Builder::new()
        .name(String::from("limzshell-audio-events"))
        .spawn(move || run_audio_volume_watcher(audio_app));

    let brightness_app = app.clone();
    let _ = std::thread::Builder::new()
        .name(String::from("limzshell-brightness-events"))
        .spawn(move || run_brightness_watcher(brightness_app));
}

/// Signals event-driven volume and brightness threads to stop on shutdown.
pub fn stop_controls_watchers() {
    CONTROLS_WATCHERS_STOP.store(true, Ordering::Release);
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

    if !wifi_connected && wifi_enabled {
        if let Ok(nets) = scan_wlan_networks_internal(false) {
            if let Some(connected) = nets.into_iter().find(|n| n.is_connected) {
                wifi_connected = true;
                network_label = connected.ssid;
            }
        }
    }

    (wifi_connected, wifi_enabled, bluetooth_enabled, network_label)
}

fn toggle_radio_by_kind(target_kind: RadioKind, label: &str) -> Result<bool, String> {
    ensure_com_mta();
    let radios = Radio::GetRadiosAsync()
        .and_then(|op| op.get())
        .map_err(|e| format!("GetRadiosAsync failed: {e}"))?;
    let count = radios.Size().unwrap_or(0);
    for i in 0..count {
        let Ok(radio) = radios.GetAt(i) else {
            continue;
        };
        if radio.Kind().ok() == Some(target_kind) {
            let is_on = radio.State().ok() == Some(RadioState::On);
            let target = if is_on {
                RadioState::Off
            } else {
                RadioState::On
            };
            let access = radio
                .SetStateAsync(target)
                .and_then(|op| op.get())
                .map_err(|e| format!("{label} SetStateAsync failed: {e}"))?;
            if access == RadioAccessStatus::Allowed {
                return Ok(!is_on);
            }
            return Err(format!("{label} radio toggle requires user permission"));
        }
    }
    Err(format!("No {label} radio adapter found"))
}

fn open_wlan_handle() -> Result<WlanHandleGuard, String> {
    let mut negotiated = 0u32;
    let mut handle = HANDLE::default();
    let code = unsafe { WlanOpenHandle(2, None, &mut negotiated, &mut handle) };
    if code != 0 || handle.is_invalid() {
        return Err(format!("WlanOpenHandle failed (code {code})"));
    }
    Ok(WlanHandleGuard(handle))
}

fn read_wide_slice_trimmed(slice: &[u16]) -> String {
    let len = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
    String::from_utf16_lossy(&slice[..len]).trim().to_string()
}

fn read_ssid_string(ssid: &DOT11_SSID) -> String {
    let len = (ssid.uSSIDLength as usize).min(ssid.ucSSID.len());
    String::from_utf8_lossy(&ssid.ucSSID[..len]).to_string()
}

fn map_auth_algo_label(is_secured: bool, algo: DOT11_AUTH_ALGORITHM) -> &'static str {
    if !is_secured {
        return "Open";
    }
    match algo {
        DOT11_AUTH_ALGO_80211_OPEN => "Open",
        DOT11_AUTH_ALGO_80211_SHARED_KEY => "WEP",
        DOT11_AUTH_ALGO_WPA | DOT11_AUTH_ALGO_WPA_PSK | DOT11_AUTH_ALGO_WPA_NONE => "WPA",
        DOT11_AUTH_ALGO_RSNA | DOT11_AUTH_ALGO_RSNA_PSK => "WPA2",
        DOT11_AUTH_ALGO_WPA3 | DOT11_AUTH_ALGO_WPA3_SAE | DOT11_AUTH_ALGO_WPA3_ENT => "WPA3",
        DOT11_AUTH_ALGO_OWE => "OWE",
        _ => "Secured",
    }
}

struct WlanMatchedProfile {
    iface_guid: GUID,
    profile_name: String,
    ssid: DOT11_SSID,
    bss_type: DOT11_BSS_TYPE,
}

fn scan_wlan_candidates(
    handle: HANDLE,
    trigger_scan: bool,
) -> Result<(Vec<GUID>, Vec<WifiNetworkCandidate>, Vec<WlanMatchedProfile>), String> {
    let mut iface_list_ptr: *mut WLAN_INTERFACE_INFO_LIST = std::ptr::null_mut();
    let enum_code = unsafe { WlanEnumInterfaces(handle, None, &mut iface_list_ptr) };
    if enum_code != 0 || iface_list_ptr.is_null() {
        return Err(format!("WlanEnumInterfaces failed (code {enum_code})"));
    }
    let _iface_guard = WlanMemGuard(iface_list_ptr.cast());

    let iface_count = unsafe { (*iface_list_ptr).dwNumberOfItems as usize };
    if iface_count == 0 {
        return Ok((Vec::new(), Vec::new(), Vec::new()));
    }
    let ifaces = unsafe {
        std::slice::from_raw_parts((*iface_list_ptr).InterfaceInfo.as_ptr(), iface_count)
    };
    let iface_guids: Vec<GUID> = ifaces.iter().map(|i| i.InterfaceGuid).collect();

    if trigger_scan {
        for guid in &iface_guids {
            unsafe {
                let _ = WlanScan(handle, guid, None, None, None);
            }
        }
        std::thread::sleep(Duration::from_millis(160));
    }

    let mut candidates = Vec::new();
    let mut profiles = Vec::new();

    for guid in &iface_guids {
        let mut net_list_ptr: *mut WLAN_AVAILABLE_NETWORK_LIST = std::ptr::null_mut();
        let net_code = unsafe { WlanGetAvailableNetworkList(handle, guid, 0, None, &mut net_list_ptr) };
        if net_code != 0 || net_list_ptr.is_null() {
            continue;
        }
        let _net_guard = WlanMemGuard(net_list_ptr.cast());

        let count = unsafe { (*net_list_ptr).dwNumberOfItems as usize };
        if count == 0 {
            continue;
        }
        let networks = unsafe {
            std::slice::from_raw_parts((*net_list_ptr).Network.as_ptr(), count)
        };

        for net in networks {
            let ssid = read_ssid_string(&net.dot11Ssid);
            if ssid.trim().is_empty() {
                continue;
            }
            let profile_name = read_wide_slice_trimmed(&net.strProfileName);
            let is_connected = (net.dwFlags & WLAN_AVAILABLE_NETWORK_CONNECTED) != 0;
            let has_profile =
                (net.dwFlags & WLAN_AVAILABLE_NETWORK_HAS_PROFILE) != 0 || !profile_name.is_empty();
            let is_secured = net.bSecurityEnabled.as_bool();
            let security_label = map_auth_algo_label(is_secured, net.dot11DefaultAuthAlgorithm);

            if !profile_name.is_empty() {
                profiles.push(WlanMatchedProfile {
                    iface_guid: *guid,
                    profile_name: profile_name.clone(),
                    ssid: net.dot11Ssid,
                    bss_type: net.dot11BssType,
                });
            }

            candidates.push(WifiNetworkCandidate {
                network: WifiNetwork {
                    ssid,
                    signal_quality: net.wlanSignalQuality.min(100) as u8,
                    is_secured,
                    security_label: security_label.to_string(),
                    is_connected,
                    has_profile,
                },
                profile_name,
            });
        }
    }

    Ok((iface_guids, candidates, profiles))
}

fn scan_wlan_networks_internal(trigger_scan: bool) -> Result<Vec<WifiNetwork>, String> {
    let handle = open_wlan_handle()?;
    let (_guids, candidates, _profiles) = scan_wlan_candidates(handle.0, trigger_scan)?;
    Ok(deduplicate_and_sort_wifi_networks(candidates))
}

fn infer_bt_kind_from_name(name: &str) -> &'static str {
    let lower = name.to_ascii_lowercase();
    if lower.contains("buds")
        || lower.contains("pods")
        || lower.contains("head")
        || lower.contains("wh-")
        || lower.contains("wf-")
        || lower.contains("speaker")
        || lower.contains("sound")
        || lower.contains("audio")
    {
        return "audio";
    }
    if lower.contains("mouse")
        || lower.contains("keyboard")
        || lower.contains("keychron")
        || lower.contains("controller")
        || lower.contains("xbox")
        || lower.contains("dualsense")
    {
        return "peripheral";
    }
    if lower.contains("phone") || lower.contains("iphone") || lower.contains("galaxy") {
        return "phone";
    }
    "device"
}

fn map_bt_major_class(dev: &BluetoothDevice, fallback_name: &str) -> String {
    if let Ok(cod) = dev.ClassOfDevice() {
        if let Ok(major) = cod.MajorClass() {
            return match major {
                BluetoothMajorClass::AudioVideo => String::from("audio"),
                BluetoothMajorClass::Peripheral => String::from("peripheral"),
                BluetoothMajorClass::Phone => String::from("phone"),
                BluetoothMajorClass::Computer => String::from("computer"),
                BluetoothMajorClass::Wearable => String::from("wearable"),
                _ => String::from(infer_bt_kind_from_name(fallback_name)),
            };
        }
    }
    String::from(infer_bt_kind_from_name(fallback_name))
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

/// Enumerates active Windows audio output devices (`eRender`) and marks the current default endpoint.
#[tauri::command]
pub async fn list_audio_output_devices() -> Result<Vec<AudioOutputDevice>, String> {
    tokio::task::spawn_blocking(|| {
        ensure_com_mta();
        unsafe {
            let enumerator: IMMDeviceEnumerator =
                CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                    .map_err(|e| format!("MMDeviceEnumerator failed: {e}"))?;

            let default_id = enumerator
                .GetDefaultAudioEndpoint(eRender, eMultimedia)
                .ok()
                .and_then(|d| d.GetId().ok())
                .map(take_cotask_pwstr)
                .unwrap_or_default();

            let collection = enumerator
                .EnumAudioEndpoints(eRender, DEVICE_STATE_ACTIVE)
                .map_err(|e| format!("EnumAudioEndpoints failed: {e}"))?;
            let count = collection
                .GetCount()
                .map_err(|e| format!("GetCount failed: {e}"))?;

            let mut devices = Vec::with_capacity(count as usize);
            for i in 0..count {
                let Ok(device) = collection.Item(i) else {
                    continue;
                };
                let Ok(raw_id) = device.GetId() else {
                    continue;
                };
                let id = take_cotask_pwstr(raw_id);
                if id.is_empty() {
                    continue;
                }

                let name = device
                    .OpenPropertyStore(STGM_READ)
                    .ok()
                    .and_then(|store: IPropertyStore| store.GetValue(&PKEY_DEVICE_FRIENDLY_NAME).ok())
                    .map(|pv| pv.to_string())
                    .map(|s| s.trim().to_string())
                    .filter(|s| !s.is_empty())
                    .unwrap_or_else(|| String::from("Audio Output"));

                devices.push(AudioOutputDevice {
                    is_default: id == default_id,
                    id,
                    name,
                });
            }

            devices.sort_by(|a, b| {
                b.is_default
                    .cmp(&a.is_default)
                    .then_with(|| a.name.to_ascii_lowercase().cmp(&b.name.to_ascii_lowercase()))
            });
            Ok(devices)
        }
    })
    .await
    .map_err(|e| format!("Audio output devices query failed: {e}"))?
}

/// Switches the default Windows audio output endpoint across console, multimedia, and call roles.
#[tauri::command]
pub async fn set_default_audio_device(device_id: String) -> Result<(), String> {
    let trimmed = device_id.trim().to_string();
    if trimmed.is_empty() {
        return Err(String::from("Audio device ID is empty"));
    }

    tokio::task::spawn_blocking(move || {
        ensure_com_mta();
        let wide_id = to_wide_null(&trimmed);
        unsafe {
            let policy: IPolicyConfig =
                CoCreateInstance(&CLSID_POLICY_CONFIG_CLIENT, None, CLSCTX_ALL)
                    .map_err(|e| format!("IPolicyConfig unavailable: {e}"))?;

            for role in [eConsole, eMultimedia, eCommunications] {
                let hr = policy.SetDefaultEndpoint(PCWSTR(wide_id.as_ptr()), role);
                if hr.is_err() {
                    return Err(format!("SetDefaultEndpoint failed: 0x{:08X}", hr.0 as u32));
                }
            }
            Ok(())
        }
    })
    .await
    .map_err(|e| format!("Switch default audio device failed: {e}"))?
}

fn read_audio_session_display_name(ctrl2: &IAudioSessionControl2) -> Option<String> {
    unsafe {
        let raw = ctrl2.GetDisplayName().ok()?;
        let s = take_cotask_pwstr(raw);
        let trimmed = s.trim();
        if trimmed.is_empty() || trimmed.starts_with('@') {
            None
        } else {
            Some(trimmed.to_string())
        }
    }
}

fn with_default_session_enumerator<R>(
    f: impl FnOnce(&IAudioSessionEnumerator) -> Result<R, String>,
) -> Result<R, String> {
    ensure_com_mta();
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                .map_err(|e| format!("MMDeviceEnumerator failed: {e}"))?;
        let device = enumerator
            .GetDefaultAudioEndpoint(eRender, eMultimedia)
            .map_err(|e| format!("GetDefaultAudioEndpoint failed: {e}"))?;
        let mgr: IAudioSessionManager2 = device
            .Activate(CLSCTX_ALL, None)
            .map_err(|e| format!("Activate IAudioSessionManager2 failed: {e}"))?;
        let sessions = mgr
            .GetSessionEnumerator()
            .map_err(|e| format!("GetSessionEnumerator failed: {e}"))?;
        f(&sessions)
    }
}

fn resolve_audio_session_app_key(
    ctrl2: &IAudioSessionControl2,
    pid: u32,
    is_system_sounds: bool,
    exe_path: Option<&str>,
) -> String {
    if is_system_sounds {
        return String::from("system-sounds");
    }
    if let Some(key) = exe_path.map(normalize_app_key).filter(|k| !k.is_empty()) {
        return key;
    }
    let fallback_id = unsafe {
        ctrl2
            .GetSessionIdentifier()
            .ok()
            .map(take_cotask_pwstr)
            .unwrap_or_default()
    };
    if !fallback_id.is_empty() {
        let key = normalize_app_key(&fallback_id);
        if !key.is_empty() {
            return key;
        }
    }
    format!("pid-{pid}")
}

/// Lists per-app audio sessions on the default render endpoint (`IAudioSessionManager2`).
#[tauri::command]
pub async fn list_audio_sessions(app: AppHandle) -> Result<Vec<AudioSessionVolume>, String> {
    tokio::task::spawn_blocking(move || {
        let current_pid = std::process::id();
        with_default_session_enumerator(|sessions| unsafe {
            let count = sessions
                .GetCount()
                .map_err(|e| format!("IAudioSessionEnumerator::GetCount failed: {e}"))?;
            let mut entries = Vec::with_capacity(count as usize);

            for i in 0..count {
                let Ok(ctrl) = sessions.GetSession(i) else {
                    continue;
                };
                if matches!(ctrl.GetState(), Ok(state) if state == AudioSessionStateExpired) {
                    continue;
                }
                let is_active =
                    matches!(ctrl.GetState(), Ok(state) if state == AudioSessionStateActive);

                let Ok(ctrl2) = ctrl.cast::<IAudioSessionControl2>() else {
                    continue;
                };
                let Ok(simple_vol) = ctrl.cast::<ISimpleAudioVolume>() else {
                    continue;
                };

                let is_system_sounds = ctrl2.IsSystemSoundsSession() == S_OK;
                let pid = ctrl2.GetProcessId().unwrap_or(0);
                if !is_system_sounds && (pid == 0 || pid == current_pid) {
                    continue;
                }

                let scalar = simple_vol.GetMasterVolume().unwrap_or(1.0);
                let is_muted = simple_vol.GetMute().map(|b| b.as_bool()).unwrap_or(false);

                if is_system_sounds {
                    entries.push(RawAudioSessionEntry {
                        app_key: String::from("system-sounds"),
                        pid: 0,
                        name: String::from("System Sounds"),
                        icon_base64: None,
                        volume_percent: scalar_to_percent(scalar),
                        is_muted,
                        is_system_sounds: true,
                        is_active,
                    });
                    continue;
                }

                let exe_path = resolve_process_exe_path(pid);
                let display_name = read_audio_session_display_name(&ctrl2);
                let app_key =
                    resolve_audio_session_app_key(&ctrl2, pid, false, exe_path.as_deref());

                let name = display_name.unwrap_or_else(|| {
                    format_clean_app_name(&app_key, exe_path.as_deref(), None)
                });
                let icon_base64 = exe_path
                    .as_deref()
                    .and_then(|p| resolve_app_icon_for_exe(&app, p));

                entries.push(RawAudioSessionEntry {
                    app_key,
                    pid,
                    name,
                    icon_base64,
                    volume_percent: scalar_to_percent(scalar),
                    is_muted,
                    is_system_sounds: false,
                    is_active,
                });
            }

            Ok(deduplicate_and_sort_audio_sessions(entries))
        })
    })
    .await
    .map_err(|e| format!("Audio session mixer query failed: {e}"))?
}

fn update_matching_audio_sessions(
    session_id: &str,
    mut apply: impl FnMut(&ISimpleAudioVolume) -> Result<(), String>,
) -> Result<(), String> {
    let target_key = session_id.trim().to_ascii_lowercase();
    if target_key.is_empty() {
        return Err(String::from("Audio session key is empty"));
    }

    with_default_session_enumerator(|sessions| unsafe {
        let count = sessions
            .GetCount()
            .map_err(|e| format!("IAudioSessionEnumerator::GetCount failed: {e}"))?;
        let mut matched = false;

        for i in 0..count {
            let Ok(ctrl) = sessions.GetSession(i) else {
                continue;
            };
            if matches!(ctrl.GetState(), Ok(state) if state == AudioSessionStateExpired) {
                continue;
            }
            let Ok(ctrl2) = ctrl.cast::<IAudioSessionControl2>() else {
                continue;
            };
            let is_system = ctrl2.IsSystemSoundsSession() == S_OK;
            let pid = ctrl2.GetProcessId().unwrap_or(0);
            let exe_path = if is_system {
                None
            } else {
                resolve_process_exe_path(pid)
            };
            let key = resolve_audio_session_app_key(&ctrl2, pid, is_system, exe_path.as_deref());

            if key == target_key {
                if let Ok(simple_vol) = ctrl.cast::<ISimpleAudioVolume>() {
                    apply(&simple_vol)?;
                    matched = true;
                }
            }
        }

        if matched {
            Ok(())
        } else {
            Err(format!("No active audio session matched '{target_key}'"))
        }
    })
}

/// Sets volume (`0..=100`) on all active Core Audio sessions belonging to `session_id` (`app_key`).
#[tauri::command]
pub async fn set_app_session_volume(session_id: String, percent: u8) -> Result<u8, String> {
    let clamped = clamp_percent(percent);
    tokio::task::spawn_blocking(move || {
        let scalar = percent_to_scalar(clamped);
        update_matching_audio_sessions(&session_id, |vol| unsafe {
            vol.SetMasterVolume(scalar, std::ptr::null())
                .map_err(|e| format!("ISimpleAudioVolume::SetMasterVolume failed: {e}"))
        })?;
        Ok(clamped)
    })
    .await
    .map_err(|e| format!("App volume update failed: {e}"))?
}

/// Sets mute state on all active Core Audio sessions belonging to `session_id` (`app_key`).
#[tauri::command]
pub async fn set_app_session_mute(session_id: String, muted: bool) -> Result<bool, String> {
    tokio::task::spawn_blocking(move || {
        update_matching_audio_sessions(&session_id, |vol| unsafe {
            vol.SetMute(muted, std::ptr::null())
                .map_err(|e| format!("ISimpleAudioVolume::SetMute failed: {e}"))
        })?;
        Ok(muted)
    })
    .await
    .map_err(|e| format!("App mute update failed: {e}"))?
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

/// Attempts to toggle the Wi-Fi radio via WinRT `Radio::SetStateAsync`; returns new enabled state.
#[tauri::command]
pub async fn toggle_wifi_radio() -> Result<bool, String> {
    tokio::task::spawn_blocking(|| toggle_radio_by_kind(RadioKind::WiFi, "Wi-Fi"))
        .await
        .map_err(|e| format!("Wi-Fi toggle task failed: {e}"))?
}

/// Scans and lists available Wi-Fi networks using Win32 Native Wi-Fi API (`WlanGetAvailableNetworkList`).
#[tauri::command]
pub async fn list_wifi_networks(trigger_scan: Option<bool>) -> Result<Vec<WifiNetwork>, String> {
    let do_scan = trigger_scan.unwrap_or(false);
    tokio::task::spawn_blocking(move || scan_wlan_networks_internal(do_scan))
        .await
        .map_err(|e| format!("Wi-Fi scan task failed: {e}"))?
}

/// Connects to a saved Wi-Fi profile matching `ssid` via `WlanConnect` (with silent `netsh` fallback).
#[tauri::command]
pub async fn connect_wifi(ssid: String) -> Result<(), String> {
    let trimmed = ssid.trim().to_string();
    if trimmed.is_empty() {
        return Err(String::from("Wi-Fi SSID cannot be empty"));
    }

    tokio::task::spawn_blocking(move || {
        let handle = open_wlan_handle()?;
        let (_guids, candidates, profiles) = scan_wlan_candidates(handle.0, false)?;

        let matched_profile = profiles
            .into_iter()
            .find(|p| read_ssid_string(&p.ssid).trim() == trimmed);

        if let Some(mut profile) = matched_profile {
            let profile_wide = to_wide_null(&profile.profile_name);
            let params = WLAN_CONNECTION_PARAMETERS {
                wlanConnectionMode: wlan_connection_mode_profile,
                strProfile: PCWSTR(profile_wide.as_ptr()),
                pDot11Ssid: &mut profile.ssid,
                pDesiredBssidList: std::ptr::null_mut(),
                dot11BssType: profile.bss_type,
                dwFlags: 0,
            };
            let code = unsafe { WlanConnect(handle.0, &profile.iface_guid, &params, None) };
            if code == 0 {
                return Ok(());
            }
        }

        let profile_arg = candidates
            .into_iter()
            .find(|c| c.network.ssid.trim() == trimmed && !c.profile_name.trim().is_empty())
            .map(|c| c.profile_name)
            .unwrap_or_else(|| trimmed.clone());

        let output = Command::new("netsh")
            .args(["wlan", "connect", &format!("name={profile_arg}")])
            .creation_flags(CREATE_NO_WINDOW.0)
            .output()
            .map_err(|e| format!("Failed to invoke netsh wlan connect: {e}"))?;

        if output.status.success() {
            Ok(())
        } else {
            Err(format!(
                "No saved profile for '{trimmed}'. Open More Settings to enter password."
            ))
        }
    })
    .await
    .map_err(|e| format!("Wi-Fi connect task failed: {e}"))?
}

/// Disconnects active WLAN interfaces via Win32 `WlanDisconnect`.
#[tauri::command]
pub async fn disconnect_wifi() -> Result<(), String> {
    tokio::task::spawn_blocking(|| {
        let handle = open_wlan_handle()?;
        let (guids, _cands, _profiles) = scan_wlan_candidates(handle.0, false)?;
        if guids.is_empty() {
            return Err(String::from("No Wi-Fi adapter available"));
        }
        let mut any_ok = false;
        for guid in guids {
            let code = unsafe { WlanDisconnect(handle.0, &guid, None) };
            if code == 0 {
                any_ok = true;
            }
        }
        if any_ok {
            Ok(())
        } else {
            Err(String::from("Failed to disconnect Wi-Fi interface"))
        }
    })
    .await
    .map_err(|e| format!("Wi-Fi disconnect task failed: {e}"))?
}

/// Attempts to toggle the Bluetooth radio via WinRT `Radio::SetStateAsync`; returns new enabled state.
#[tauri::command]
pub async fn toggle_bluetooth_radio() -> Result<bool, String> {
    tokio::task::spawn_blocking(|| toggle_radio_by_kind(RadioKind::Bluetooth, "Bluetooth"))
        .await
        .map_err(|e| format!("Bluetooth toggle task failed: {e}"))?
}

/// Lists paired Bluetooth Classic and BLE devices with live connection status and battery info.
#[tauri::command]
pub async fn list_bluetooth_devices(app: AppHandle) -> Result<Vec<BluetoothDeviceInfo>, String> {
    tokio::task::spawn_blocking(move || {
        ensure_com_mta();
        let battery_map = bt_battery_lookup_by_name(&app);
        let mut raw = Vec::new();

        if let Ok(selector) = BluetoothDevice::GetDeviceSelectorFromPairingState(true) {
            if let Ok(list) =
                DeviceInformation::FindAllAsyncAqsFilter(&selector).and_then(|op| op.get())
            {
                let count = list.Size().unwrap_or(0);
                for i in 0..count {
                    let Ok(info) = list.GetAt(i) else { continue };
                    let Ok(id) = info.Id() else { continue };
                    let fallback_name = info
                        .Name()
                        .ok()
                        .map(|n| n.to_string())
                        .unwrap_or_else(|| String::from("Bluetooth Device"));
                    if let Ok(dev) = BluetoothDevice::FromIdAsync(&id).and_then(|op| op.get()) {
                        let is_connected = dev.ConnectionStatus().ok()
                            == Some(BluetoothConnectionStatus::Connected);
                        let name = dev
                            .Name()
                            .ok()
                            .map(|n| n.to_string())
                            .filter(|s| !s.trim().is_empty())
                            .unwrap_or(fallback_name);
                        let device_kind = map_bt_major_class(&dev, &name);
                        let _ = dev.Close();
                        raw.push(BluetoothDeviceInfo {
                            id: id.to_string(),
                            name,
                            device_kind,
                            is_connected,
                            battery_percent: None,
                        });
                    }
                }
            }
        }

        if let Ok(selector) = BluetoothLEDevice::GetDeviceSelectorFromPairingState(true) {
            if let Ok(list) =
                DeviceInformation::FindAllAsyncAqsFilter(&selector).and_then(|op| op.get())
            {
                let count = list.Size().unwrap_or(0);
                for i in 0..count {
                    let Ok(info) = list.GetAt(i) else { continue };
                    let Ok(id) = info.Id() else { continue };
                    let fallback_name = info
                        .Name()
                        .ok()
                        .map(|n| n.to_string())
                        .unwrap_or_else(|| String::from("BLE Device"));
                    if let Ok(dev) = BluetoothLEDevice::FromIdAsync(&id).and_then(|op| op.get()) {
                        let is_connected = dev.ConnectionStatus().ok()
                            == Some(BluetoothConnectionStatus::Connected);
                        let name = dev
                            .Name()
                            .ok()
                            .map(|n| n.to_string())
                            .filter(|s| !s.trim().is_empty())
                            .unwrap_or(fallback_name);
                        let device_kind = String::from(infer_bt_kind_from_name(&name));
                        let _ = dev.Close();
                        raw.push(BluetoothDeviceInfo {
                            id: id.to_string(),
                            name,
                            device_kind,
                            is_connected,
                            battery_percent: None,
                        });
                    }
                }
            }
        }

        merge_and_sort_bluetooth_devices(raw, &battery_map)
    })
    .await
    .map_err(|e| format!("Bluetooth devices query failed: {e}"))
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

    #[test]
    fn deduplicate_and_sort_wifi_networks_prefers_connected_and_stronger_signals() {
        let raw = vec![
            WifiNetworkCandidate {
                network: WifiNetwork {
                    ssid: "CafeWiFi".into(),
                    signal_quality: 45,
                    is_secured: false,
                    security_label: "Open".into(),
                    is_connected: false,
                    has_profile: false,
                },
                profile_name: String::new(),
            },
            WifiNetworkCandidate {
                network: WifiNetwork {
                    ssid: "".into(),
                    signal_quality: 90,
                    is_secured: true,
                    security_label: "WPA2".into(),
                    is_connected: false,
                    has_profile: false,
                },
                profile_name: String::new(),
            },
            WifiNetworkCandidate {
                network: WifiNetwork {
                    ssid: "Home-5G".into(),
                    signal_quality: 60,
                    is_secured: true,
                    security_label: "WPA2".into(),
                    is_connected: false,
                    has_profile: true,
                },
                profile_name: "Home-5G".into(),
            },
            WifiNetworkCandidate {
                network: WifiNetwork {
                    ssid: "Home-5G".into(),
                    signal_quality: 92,
                    is_secured: true,
                    security_label: "WPA3".into(),
                    is_connected: true,
                    has_profile: true,
                },
                profile_name: "Home-5G".into(),
            },
            WifiNetworkCandidate {
                network: WifiNetwork {
                    ssid: "Office".into(),
                    signal_quality: 82,
                    is_secured: true,
                    security_label: "WPA2".into(),
                    is_connected: false,
                    has_profile: true,
                },
                profile_name: "Office".into(),
            },
        ];

        let result = deduplicate_and_sort_wifi_networks(raw);
        assert_eq!(result.len(), 3);
        assert_eq!(result[0].ssid, "Home-5G");
        assert!(result[0].is_connected);
        assert_eq!(result[0].signal_quality, 92);
        assert_eq!(result[1].ssid, "Office");
        assert_eq!(result[2].ssid, "CafeWiFi");
    }

    #[test]
    fn merge_and_sort_bluetooth_devices_attaches_battery_only_when_connected() {
        let mut bat_map = std::collections::HashMap::new();
        bat_map.insert(String::from("sony xm5"), 85u8);
        bat_map.insert(String::from("mx master 3s"), 70u8);

        let raw = vec![
            BluetoothDeviceInfo {
                id: "bt-1".into(),
                name: "Sony XM5 Hands-Free".into(),
                device_kind: "device".into(),
                is_connected: false,
                battery_percent: None,
            },
            BluetoothDeviceInfo {
                id: "bt-2".into(),
                name: "Sony XM5".into(),
                device_kind: "audio".into(),
                is_connected: true,
                battery_percent: None,
            },
            BluetoothDeviceInfo {
                id: "bt-3".into(),
                name: "MX Master 3S".into(),
                device_kind: "peripheral".into(),
                is_connected: false,
                battery_percent: None,
            },
        ];

        let sorted = merge_and_sort_bluetooth_devices(raw, &bat_map);
        assert_eq!(sorted.len(), 2);
        assert_eq!(sorted[0].name, "Sony XM5");
        assert!(sorted[0].is_connected);
        assert_eq!(sorted[0].device_kind, "audio");
        assert_eq!(sorted[0].battery_percent, Some(85));

        assert_eq!(sorted[1].name, "MX Master 3S");
        assert!(!sorted[1].is_connected);
        assert_eq!(sorted[1].battery_percent, None);
    }

    #[test]
    fn scalar_volume_conversions_clamp_and_round_safely() {
        assert_eq!(scalar_to_percent(0.0), 0);
        assert_eq!(scalar_to_percent(0.725), 73);
        assert_eq!(scalar_to_percent(1.4), 100);
        assert_eq!(scalar_to_percent(-0.2), 0);
        assert_eq!(percent_to_scalar(0), 0.0);
        assert_eq!(percent_to_scalar(50), 0.5);
        assert_eq!(percent_to_scalar(200), 1.0);
    }

    #[test]
    fn deduplicate_and_sort_audio_sessions_groups_by_app_and_puts_system_sounds_last() {
        let raw = vec![
            RawAudioSessionEntry {
                app_key: "system-sounds".into(),
                pid: 0,
                name: "System Sounds".into(),
                icon_base64: None,
                volume_percent: 90,
                is_muted: false,
                is_system_sounds: true,
                is_active: false,
            },
            RawAudioSessionEntry {
                app_key: "chrome".into(),
                pid: 100,
                name: "Google Chrome".into(),
                icon_base64: Some("icon-a".into()),
                volume_percent: 60,
                is_muted: false,
                is_system_sounds: false,
                is_active: false,
            },
            RawAudioSessionEntry {
                app_key: "chrome".into(),
                pid: 101,
                name: "Google Chrome".into(),
                icon_base64: None,
                volume_percent: 80,
                is_muted: false,
                is_system_sounds: false,
                is_active: true,
            },
            RawAudioSessionEntry {
                app_key: "spotify".into(),
                pid: 200,
                name: "Spotify".into(),
                icon_base64: None,
                volume_percent: 55,
                is_muted: true,
                is_system_sounds: false,
                is_active: true,
            },
        ];

        let sessions = deduplicate_and_sort_audio_sessions(raw);
        assert_eq!(sessions.len(), 3);
        assert_eq!(sessions[0].app_key, "chrome");
        assert_eq!(sessions[0].volume_percent, 80);
        assert_eq!(sessions[0].icon_base64.as_deref(), Some("icon-a"));
        assert_eq!(sessions[1].app_key, "spotify");
        assert!(sessions[1].is_muted);
        assert_eq!(sessions[2].app_key, "system-sounds");
        assert!(sessions[2].is_system_sounds);
    }
}

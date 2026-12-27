use std::collections::HashMap;
use std::sync::Mutex;

use windows::core::{IUnknown, IUnknown_Vtbl, Interface, GUID, HRESULT, PCWSTR, PWSTR};
use windows::Win32::Foundation::{ERROR_NOT_FOUND, S_OK};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{
    eCapture, eCommunications, eConsole, eMultimedia, eRender, AudioSessionStateActive,
    AudioSessionStateExpired, ERole, IAudioSessionControl2, IAudioSessionEnumerator,
    IAudioSessionManager2, IMMDevice, IMMDeviceEnumerator, ISimpleAudioVolume, MMDeviceEnumerator,
    DEVICE_STATE_ACTIVE,
};
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_ALL, STGM_READ};
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, PROPERTYKEY};

use crate::models::{AudioOutputDevice, AudioOutputKind, AudioSessionVolume, MicrophoneStatus};
use crate::os::wic::to_wide_null;
use crate::services::apps::{get_or_extract_icon_data_uri, resolve_process_exe_path};
use crate::services::hud::{percent_to_scalar, scalar_to_percent};
use crate::services::icon_cache::BoundedIconCache;
use crate::services::stats::{format_clean_app_name, normalize_app_key};

use super::{clamp_percent, enter_com_mta};

const PKEY_DEVICE_FRIENDLY_NAME: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0),
    pid: 14,
};
const PKEY_AUDIO_ENDPOINT_FORM_FACTOR: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0x1da5d803_d492_4edd_8c23_e0c0ffee7f0e),
    pid: 0,
};
const CLSID_POLICY_CONFIG_CLIENT: GUID = GUID::from_u128(0x870af99c_171d_4f9e_af0d_e63df40c2bc9);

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
    SetDefaultEndpoint: unsafe extern "system" fn(*mut std::ffi::c_void, PCWSTR, ERole) -> HRESULT,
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
        (Interface::vtable(self).SetDefaultEndpoint)(Interface::as_raw(self), psz_device_name, role)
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
                let keep_icon = existing
                    .entry
                    .icon_base64
                    .clone()
                    .or(item.icon_base64.clone());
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
        a.0.cmp(&b.0).then_with(|| b.1.cmp(&a.1)).then_with(|| {
            a.2.name
                .to_ascii_lowercase()
                .cmp(&b.2.name.to_ascii_lowercase())
        })
    });
    list.into_iter().map(|(_, _, item)| item).collect()
}

pub fn is_audio_endpoint_not_found(hr: HRESULT) -> bool {
    hr == ERROR_NOT_FOUND.to_hresult()
}

pub fn should_sync_secondary_capture_device(
    primary_id: Option<&str>,
    secondary_id: Option<&str>,
) -> bool {
    match secondary_id {
        Some(sec) if !sec.is_empty() => primary_id != Some(sec),
        _ => false,
    }
}

fn read_device_friendly_name(device: &IMMDevice) -> Option<String> {
    unsafe {
        device
            .OpenPropertyStore(STGM_READ)
            .ok()
            .and_then(|store: IPropertyStore| store.GetValue(&PKEY_DEVICE_FRIENDLY_NAME).ok())
            .map(|pv| pv.to_string())
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty())
    }
}

fn read_device_form_factor(device: &IMMDevice) -> Option<u32> {
    unsafe {
        device
            .OpenPropertyStore(STGM_READ)
            .ok()
            .and_then(|store: IPropertyStore| store.GetValue(&PKEY_AUDIO_ENDPOINT_FORM_FACTOR).ok())
            .and_then(|pv| u32::try_from(&pv).ok())
    }
}

pub fn classify_audio_output_kind(form_factor: Option<u32>, name: &str) -> AudioOutputKind {
    let lower = name.to_ascii_lowercase();
    let is_bluetooth = lower.contains("bluetooth")
        || lower.contains("hands-free")
        || lower.contains("airpods")
        || lower.contains("buds")
        || lower.contains("tws");
    if is_bluetooth {
        return AudioOutputKind::Bluetooth;
    }

    match form_factor {
        Some(3) => AudioOutputKind::Headphones,
        Some(5 | 6) => AudioOutputKind::Headset,
        Some(9) => AudioOutputKind::Display,
        Some(1) => {
            if lower.contains("headset") {
                AudioOutputKind::Headset
            } else if lower.contains("headphone") || lower.contains("earphone") {
                AudioOutputKind::Headphones
            } else if lower.contains("hdmi") || lower.contains("displayport") {
                AudioOutputKind::Display
            } else {
                AudioOutputKind::Speakers
            }
        }
        _ => {
            if lower.contains("headset") {
                AudioOutputKind::Headset
            } else if lower.contains("headphone")
                || lower.contains("earphone")
                || lower.contains("earbud")
            {
                AudioOutputKind::Headphones
            } else if lower.contains("hdmi")
                || lower.contains("displayport")
                || lower.contains("monitor")
                || lower.contains("nvidia high definition")
                || lower.contains("amd high definition")
                || lower.contains("intel(r) display")
            {
                AudioOutputKind::Display
            } else if lower.contains("speaker")
                || lower.contains("realtek")
                || lower.contains("high definition audio")
            {
                AudioOutputKind::Speakers
            } else {
                AudioOutputKind::Other
            }
        }
    }
}

pub fn format_audio_output_label(name: &str) -> String {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return String::from("Audio Output");
    }
    let cleaned = trimmed
        .replace("(R)", "")
        .replace("(TM)", "")
        .replace(" Audio Device", "")
        .replace(" Audio)", ")")
        .replace(" Stereo)", ")");
    let collapsed: String = cleaned.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.is_empty() {
        String::from("Audio Output")
    } else {
        collapsed
    }
}

fn read_device_id(device: &IMMDevice) -> Option<String> {
    unsafe {
        device
            .GetId()
            .ok()
            .map(take_cotask_pwstr)
            .filter(|s| !s.is_empty())
    }
}

pub fn list_audio_output_devices_core() -> Result<Vec<AudioOutputDevice>, String> {
    let _com = enter_com_mta();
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
            let name =
                read_device_friendly_name(&device).unwrap_or_else(|| String::from("Audio Output"));
            let form_factor = read_device_form_factor(&device);
            let kind = classify_audio_output_kind(form_factor, &name);
            devices.push(AudioOutputDevice {
                is_default: id == default_id,
                id,
                name,
                kind,
            });
        }

        devices.sort_by(|a, b| {
            b.is_default.cmp(&a.is_default).then_with(|| {
                a.name
                    .to_ascii_lowercase()
                    .cmp(&b.name.to_ascii_lowercase())
            })
        });
        Ok(devices)
    }
}

pub fn set_default_audio_device_core(device_id: &str) -> Result<(), String> {
    let trimmed = device_id.trim();
    if trimmed.is_empty() {
        return Err(String::from("Audio device ID is empty"));
    }
    let _com = enter_com_mta();
    let wide_id = to_wide_null(trimmed);
    unsafe {
        let policy: IPolicyConfig = CoCreateInstance(&CLSID_POLICY_CONFIG_CLIENT, None, CLSCTX_ALL)
            .map_err(|e| format!("IPolicyConfig unavailable: {e}"))?;
        for role in [eConsole, eMultimedia, eCommunications] {
            let hr = policy.SetDefaultEndpoint(PCWSTR(wide_id.as_ptr()), role);
            if hr.is_err() {
                return Err(format!("SetDefaultEndpoint failed: 0x{:08X}", hr.0 as u32));
            }
        }
        Ok(())
    }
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
) -> Result<Option<R>, String> {
    let _com = enter_com_mta();
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                .map_err(|e| format!("MMDeviceEnumerator failed: {e}"))?;
        let device = match enumerator.GetDefaultAudioEndpoint(eRender, eMultimedia) {
            Ok(d) => d,
            Err(err) if is_audio_endpoint_not_found(err.code()) => return Ok(None),
            Err(err) => return Err(format!("GetDefaultAudioEndpoint failed: {err}")),
        };
        let mgr: IAudioSessionManager2 = device
            .Activate(CLSCTX_ALL, None)
            .map_err(|e| format!("Activate IAudioSessionManager2 failed: {e}"))?;
        let sessions = mgr
            .GetSessionEnumerator()
            .map_err(|e| format!("GetSessionEnumerator failed: {e}"))?;
        f(&sessions).map(Some)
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

/// Enumerates per-app WASAPI audio sessions on the default render endpoint.
pub fn list_audio_sessions_core(
    icon_cache: Option<&Mutex<BoundedIconCache>>,
    encode_base64: bool,
) -> Result<Vec<AudioSessionVolume>, String> {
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
            let app_key = resolve_audio_session_app_key(&ctrl2, pid, false, exe_path.as_deref());
            let name = display_name
                .unwrap_or_else(|| format_clean_app_name(&app_key, exe_path.as_deref(), None));
            let icon_base64 = if encode_base64 {
                exe_path
                    .as_deref()
                    .and_then(|p| get_or_extract_icon_data_uri(icon_cache, None, Some(p)))
            } else {
                None
            };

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
    .map(|opt| opt.unwrap_or_default())
}

fn update_matching_audio_sessions(
    session_id: &str,
    mut apply: impl FnMut(&ISimpleAudioVolume) -> Result<(), String>,
) -> Result<(), String> {
    let target_key = session_id.trim().to_ascii_lowercase();
    if target_key.is_empty() {
        return Err(String::from("Audio session key is empty"));
    }

    let result = with_default_session_enumerator(|sessions| unsafe {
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
    })?;

    match result {
        Some(()) => Ok(()),
        None => Err(String::from("No active audio output device")),
    }
}

pub fn set_app_session_volume_core(session_id: &str, percent: u8) -> Result<u8, String> {
    let clamped = clamp_percent(percent);
    let scalar = percent_to_scalar(clamped);
    update_matching_audio_sessions(session_id, |vol| unsafe {
        vol.SetMasterVolume(scalar, std::ptr::null())
            .map_err(|e| format!("ISimpleAudioVolume::SetMasterVolume failed: {e}"))
    })?;
    Ok(clamped)
}

pub fn set_app_session_mute_core(session_id: &str, muted: bool) -> Result<bool, String> {
    update_matching_audio_sessions(session_id, |vol| unsafe {
        vol.SetMute(muted, std::ptr::null())
            .map_err(|e| format!("ISimpleAudioVolume::SetMute failed: {e}"))
    })?;
    Ok(muted)
}

pub fn read_microphone_status_core() -> MicrophoneStatus {
    let _com = enter_com_mta();
    unsafe {
        let Ok(enumerator): windows::core::Result<IMMDeviceEnumerator> =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
        else {
            return MicrophoneStatus::default();
        };
        let device = enumerator
            .GetDefaultAudioEndpoint(eCapture, eConsole)
            .or_else(|_| enumerator.GetDefaultAudioEndpoint(eCapture, eCommunications));
        let Ok(device) = device else {
            return MicrophoneStatus::default();
        };
        let Ok(vol): windows::core::Result<IAudioEndpointVolume> =
            device.Activate(CLSCTX_ALL, None)
        else {
            return MicrophoneStatus::default();
        };
        let muted = vol.GetMute().map(|b| b.as_bool()).unwrap_or(false);
        let device_name = read_device_friendly_name(&device);
        MicrophoneStatus {
            available: true,
            muted,
            device_name,
        }
    }
}

pub fn apply_microphone_mute_core(muted: bool) -> Result<MicrophoneStatus, String> {
    let _com = enter_com_mta();
    unsafe {
        let enumerator: IMMDeviceEnumerator =
            CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)
                .map_err(|e| format!("MMDeviceEnumerator failed: {e}"))?;
        let console_dev = enumerator.GetDefaultAudioEndpoint(eCapture, eConsole).ok();
        let comm_dev = enumerator
            .GetDefaultAudioEndpoint(eCapture, eCommunications)
            .ok();

        if console_dev.is_none() && comm_dev.is_none() {
            return Ok(MicrophoneStatus::default());
        }

        let primary_id = console_dev.as_ref().and_then(read_device_id);
        let secondary_id = comm_dev.as_ref().and_then(read_device_id);
        let mut device_name: Option<String> = None;

        if let Some(ref dev) = console_dev {
            let vol: IAudioEndpointVolume = dev
                .Activate(CLSCTX_ALL, None)
                .map_err(|e| format!("Activate capture endpoint volume failed: {e}"))?;
            vol.SetMute(muted, std::ptr::null())
                .map_err(|e| format!("SetMute on microphone failed: {e}"))?;
            device_name = read_device_friendly_name(dev);
        }

        if should_sync_secondary_capture_device(primary_id.as_deref(), secondary_id.as_deref()) {
            if let Some(ref dev) = comm_dev {
                if let Ok(vol) = dev.Activate::<IAudioEndpointVolume>(CLSCTX_ALL, None) {
                    let _ = vol.SetMute(muted, std::ptr::null());
                    if device_name.is_none() {
                        device_name = read_device_friendly_name(dev);
                    }
                }
            }
        }

        Ok(MicrophoneStatus {
            available: true,
            muted,
            device_name,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn deduplicate_and_sort_audio_sessions_prefers_active_and_puts_system_last() {
        let sessions = deduplicate_and_sort_audio_sessions(vec![
            RawAudioSessionEntry {
                app_key: "system-sounds".into(),
                pid: 0,
                name: "System Sounds".into(),
                icon_base64: None,
                volume_percent: 80,
                is_muted: false,
                is_system_sounds: true,
                is_active: true,
            },
            RawAudioSessionEntry {
                app_key: "chrome".into(),
                pid: 10,
                name: "Chrome".into(),
                icon_base64: None,
                volume_percent: 40,
                is_muted: false,
                is_system_sounds: false,
                is_active: false,
            },
            RawAudioSessionEntry {
                app_key: "chrome".into(),
                pid: 11,
                name: "Chrome".into(),
                icon_base64: None,
                volume_percent: 75,
                is_muted: true,
                is_system_sounds: false,
                is_active: true,
            },
        ]);
        assert_eq!(sessions.len(), 2);
        assert_eq!(sessions[0].app_key, "chrome");
        assert_eq!(sessions[0].volume_percent, 75);
        assert!(sessions[0].is_muted);
        assert_eq!(sessions[1].app_key, "system-sounds");
    }

    #[test]
    fn classify_audio_output_kind_uses_form_factor_and_name_heuristics() {
        assert_eq!(
            classify_audio_output_kind(Some(1), "Speakers (Realtek(R) Audio)"),
            AudioOutputKind::Speakers
        );
        assert_eq!(
            classify_audio_output_kind(Some(3), "Headphones (High Definition Audio Device)"),
            AudioOutputKind::Headphones
        );
        assert_eq!(
            classify_audio_output_kind(Some(3), "Headphones (Baseus Bowie D05 Stereo)"),
            AudioOutputKind::Headphones
        );
        assert_eq!(
            classify_audio_output_kind(Some(3), "AirPods Pro Bluetooth Hands-Free"),
            AudioOutputKind::Bluetooth
        );
        assert_eq!(
            classify_audio_output_kind(Some(5), "HyperX Cloud Headset"),
            AudioOutputKind::Headset
        );
        assert_eq!(
            classify_audio_output_kind(Some(9), "LG ULTRAGEAR (NVIDIA High Definition Audio)"),
            AudioOutputKind::Display
        );
        assert_eq!(
            classify_audio_output_kind(None, "Sony WH-1000XM5 Bluetooth"),
            AudioOutputKind::Bluetooth
        );
        assert_eq!(
            classify_audio_output_kind(None, "DELL U2723QE (HDMI)"),
            AudioOutputKind::Display
        );
        assert_eq!(
            classify_audio_output_kind(None, "Virtual Cable Input"),
            AudioOutputKind::Other
        );
    }

    #[test]
    fn format_audio_output_label_cleans_driver_noise_and_preserves_identity() {
        assert_eq!(
            format_audio_output_label("Speakers (Realtek(R) Audio)"),
            "Speakers (Realtek)"
        );
        assert_eq!(
            format_audio_output_label("Headphones (Baseus Bowie D05 Stereo)"),
            "Headphones (Baseus Bowie D05)"
        );
        assert_eq!(
            format_audio_output_label("  Speakers (High Definition Audio Device)  "),
            "Speakers (High Definition)"
        );
        assert_eq!(format_audio_output_label("   "), "Audio Output");
    }
}

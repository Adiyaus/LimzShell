use std::collections::HashMap;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{self, SyncSender};
use std::time::Duration;

use tauri::{AppHandle, Emitter};
use windows::core::{implement, IUnknown, IUnknown_Vtbl, Interface, GUID, HRESULT, PCWSTR, PWSTR};
use windows::Win32::Foundation::{ERROR_NOT_FOUND, S_OK};
use windows::Win32::Media::Audio::Endpoints::{
    IAudioEndpointVolume, IAudioEndpointVolumeCallback, IAudioEndpointVolumeCallback_Impl,
};
use windows::Win32::Media::Audio::{
    eCapture, eCommunications, eConsole, eMultimedia, eRender, AudioSessionStateActive,
    AudioSessionStateExpired, EDataFlow, ERole, IAudioSessionControl2, IAudioSessionEnumerator,
    IAudioSessionManager2, IMMDevice, IMMDeviceEnumerator, IMMNotificationClient,
    IMMNotificationClient_Impl, ISimpleAudioVolume, MMDeviceEnumerator,
    AUDIO_VOLUME_NOTIFICATION_DATA, DEVICE_STATE, DEVICE_STATE_ACTIVE,
};
use windows::Win32::System::Com::{CoCreateInstance, CoTaskMemFree, CLSCTX_ALL, STGM_READ};
use windows::Win32::UI::Shell::PropertiesSystem::{IPropertyStore, PROPERTYKEY};

use crate::commands::system::{
    format_clean_app_name, normalize_app_key, resolve_app_icon_for_exe, resolve_process_exe_path,
};
use crate::models::{AudioOutputDevice, AudioSessionVolume, MicrophoneStatus, SystemVolumeEvent};
use crate::os::wic::to_wide_null;

use super::{
    clamp_percent, enter_com_mta, CONTROLS_WATCHERS_STOP, MIC_STATUS_CHANGED_EVENT,
    SYSTEM_VOLUME_CHANGED_EVENT,
};

const PKEY_DEVICE_FRIENDLY_NAME: PROPERTYKEY = PROPERTYKEY {
    fmtid: GUID::from_u128(0xa45c254e_df1c_4efd_8020_67d146a850e0),
    pid: 14,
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

fn read_device_id(device: &IMMDevice) -> Option<String> {
    unsafe {
        device
            .GetId()
            .ok()
            .map(take_cotask_pwstr)
            .filter(|s| !s.is_empty())
    }
}

fn with_endpoint_volume<R>(
    f: impl FnOnce(&IAudioEndpointVolume) -> Result<R, String>,
) -> Result<R, String> {
    let _com = enter_com_mta();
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

pub(super) fn read_volume_and_mute() -> (u8, bool) {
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

pub(super) fn run_audio_volume_watcher(app: AppHandle) {
    let _com = enter_com_mta();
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

                let name = device
                    .OpenPropertyStore(STGM_READ)
                    .ok()
                    .and_then(|store: IPropertyStore| {
                        store.GetValue(&PKEY_DEVICE_FRIENDLY_NAME).ok()
                    })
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
                b.is_default.cmp(&a.is_default).then_with(|| {
                    a.name
                        .to_ascii_lowercase()
                        .cmp(&b.name.to_ascii_lowercase())
                })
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
        let _com = enter_com_mta();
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

                let name = display_name
                    .unwrap_or_else(|| format_clean_app_name(&app_key, exe_path.as_deref(), None));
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
        .map(|opt| opt.unwrap_or_default())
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

/// Reads the default capture endpoint (`eConsole`, fallback `eCommunications`) mute state and name.
pub(crate) fn read_microphone_status() -> MicrophoneStatus {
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

fn apply_microphone_mute(muted: bool) -> Result<MicrophoneStatus, String> {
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

/// Returns current default microphone availability, mute state, and friendly name.
#[tauri::command]
pub async fn get_microphone_status() -> Result<MicrophoneStatus, String> {
    tokio::task::spawn_blocking(read_microphone_status)
        .await
        .map_err(|e| format!("Microphone status query failed: {e}"))
}

/// Sets global microphone mute state on default capture endpoints and emits `mic-status-changed`.
#[tauri::command]
pub async fn set_microphone_mute(app: AppHandle, muted: bool) -> Result<MicrophoneStatus, String> {
    let status = tokio::task::spawn_blocking(move || apply_microphone_mute(muted))
        .await
        .map_err(|e| format!("Microphone mute update failed: {e}"))??;
    if status.available {
        let _ = app.emit(MIC_STATUS_CHANGED_EVENT, &status);
        crate::os::privacy::notify_privacy_refresh();
    }
    Ok(status)
}

/// Toggles global microphone mute state on default capture endpoints and emits `mic-status-changed`.
#[tauri::command]
pub async fn toggle_microphone_mute(app: AppHandle) -> Result<MicrophoneStatus, String> {
    let status = tokio::task::spawn_blocking(|| {
        let current = read_microphone_status();
        if !current.available {
            return Ok(current);
        }
        apply_microphone_mute(!current.muted)
    })
    .await
    .map_err(|e| format!("Microphone mute toggle failed: {e}"))??;
    if status.available {
        let _ = app.emit(MIC_STATUS_CHANGED_EVENT, &status);
        crate::os::privacy::notify_privacy_refresh();
    }
    Ok(status)
}

#[cfg(test)]
mod tests {
    use super::*;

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

    #[test]
    fn is_audio_endpoint_not_found_detects_win32_not_found_hresult() {
        use windows::Win32::Foundation::{ERROR_NOT_FOUND, E_FAIL, S_OK};
        assert!(is_audio_endpoint_not_found(ERROR_NOT_FOUND.to_hresult()));
        assert!(!is_audio_endpoint_not_found(S_OK));
        assert!(!is_audio_endpoint_not_found(E_FAIL));
    }

    #[test]
    fn should_sync_secondary_capture_device_only_when_distinct_non_empty() {
        assert!(!should_sync_secondary_capture_device(
            Some("dev-1"),
            Some("dev-1")
        ));
        assert!(!should_sync_secondary_capture_device(Some("dev-1"), None));
        assert!(!should_sync_secondary_capture_device(
            Some("dev-1"),
            Some("")
        ));
        assert!(should_sync_secondary_capture_device(
            Some("dev-1"),
            Some("dev-2")
        ));
        assert!(should_sync_secondary_capture_device(None, Some("dev-2")));
    }
}

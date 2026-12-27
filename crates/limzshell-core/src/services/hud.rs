use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, SyncSender};
use std::sync::Arc;
use std::time::Duration;

use windows::core::{implement, w, BSTR, HRESULT, PCWSTR, VARIANT};
use windows::Win32::Devices::Display::{
    DestroyPhysicalMonitors, GetMonitorBrightness, GetNumberOfPhysicalMonitorsFromHMONITOR,
    GetPhysicalMonitorsFromHMONITOR, SetMonitorBrightness, PHYSICAL_MONITOR,
};
use windows::Win32::Foundation::{BOOL, LPARAM, POINT, RECT, S_FALSE, S_OK};
use windows::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, MonitorFromPoint, HDC, HMONITOR, MONITOR_DEFAULTTOPRIMARY,
};
use windows::Win32::Media::Audio::Endpoints::{
    IAudioEndpointVolume, IAudioEndpointVolumeCallback, IAudioEndpointVolumeCallback_Impl,
};
use windows::Win32::Media::Audio::{
    eConsole, eMultimedia, eRender, EDataFlow, ERole, IMMDeviceEnumerator, IMMNotificationClient,
    IMMNotificationClient_Impl, MMDeviceEnumerator, AUDIO_VOLUME_NOTIFICATION_DATA, DEVICE_STATE,
};
use windows::Win32::System::Com::{
    CoCreateInstance, CoInitializeEx, CoSetProxyBlanket, CoUninitialize, CLSCTX_ALL,
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, EOAC_NONE, RPC_C_AUTHN_LEVEL_CALL,
    RPC_C_IMP_LEVEL_IMPERSONATE,
};
use windows::Win32::System::Wmi::{
    IWbemClassObject, IWbemLocator, IWbemServices, WbemLocator, WBEM_FLAG_FORWARD_ONLY,
    WBEM_FLAG_RETURN_IMMEDIATELY,
};
use windows::Win32::UI::Shell::PropertiesSystem::PROPERTYKEY;

use crate::events::{HardwareHudEvent, HardwareHudKind, ShellEvent, ShellEventSink};

const RPC_C_AUTHN_WINNT: u32 = 10;
const RPC_C_AUTHZ_NONE: u32 = 0;

static HUD_WATCHERS_STOP: AtomicBool = AtomicBool::new(false);

pub fn clamp_percent(value: u8) -> u8 {
    value.min(100)
}

/// Drains queued brightness targets keeping only the latest clamped value, or `None` on shutdown.
pub fn drain_latest_brightness(initial: u8, rx: &mpsc::Receiver<Option<u8>>) -> Option<u8> {
    let mut latest = clamp_percent(initial);
    while let Ok(msg) = rx.try_recv() {
        latest = clamp_percent(msg?);
    }
    Some(latest)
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

pub fn format_hud_label(event: HardwareHudEvent) -> String {
    match event.kind {
        HardwareHudKind::Volume if event.muted => String::from("Muted"),
        HardwareHudKind::Volume | HardwareHudKind::Brightness => {
            format!("{}%", clamp_percent(event.level))
        }
    }
}

pub fn should_uninitialize_com(hr: HRESULT) -> bool {
    hr == S_OK || hr == S_FALSE
}

/// RAII guard for COM MTA initialization.
pub struct ComMtaGuard(bool);

impl Drop for ComMtaGuard {
    fn drop(&mut self) {
        if self.0 {
            unsafe {
                CoUninitialize();
            }
        }
    }
}

pub fn enter_com_mta() -> ComMtaGuard {
    let hr = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
    ComMtaGuard(should_uninitialize_com(hr))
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

pub fn read_volume_and_mute() -> (u8, bool) {
    with_endpoint_volume(|vol| unsafe {
        let scalar = vol
            .GetMasterVolumeLevelScalar()
            .map_err(|e| format!("GetMasterVolumeLevelScalar failed: {e}"))?;
        let muted = vol
            .GetMute()
            .map_err(|e| format!("GetMute failed: {e}"))?
            .as_bool();
        Ok((scalar_to_percent(scalar), muted))
    })
    .unwrap_or((0, false))
}

pub fn set_master_volume_blocking(percent: u8) -> Result<u8, String> {
    let clamped = clamp_percent(percent);
    with_endpoint_volume(|vol| unsafe {
        let scalar = percent_to_scalar(clamped);
        vol.SetMasterVolumeLevelScalar(scalar, std::ptr::null())
            .map_err(|e| format!("SetMasterVolumeLevelScalar failed: {e}"))?;
        Ok(clamped)
    })
}

pub fn set_master_mute_blocking(muted: bool) -> Result<bool, String> {
    with_endpoint_volume(|vol| unsafe {
        vol.SetMute(muted, std::ptr::null())
            .map_err(|e| format!("SetMute failed: {e}"))?;
        Ok(muted)
    })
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

fn run_audio_volume_watcher(sink: Arc<dyn ShellEventSink>) {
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

    while !HUD_WATCHERS_STOP.load(Ordering::Acquire) {
        match rx.recv_timeout(Duration::from_millis(1500)) {
            Ok(AudioWatchSignal::Volume { level, muted }) => {
                crate::os::flyout_cloak::record_hardware_osd_trigger();
                last_state = Some((level, muted));
                sink.emit(ShellEvent::HardwareHudUpdated(HardwareHudEvent {
                    kind: HardwareHudKind::Volume,
                    level,
                    muted,
                }));
            }
            Ok(AudioWatchSignal::DefaultDeviceChanged) => {
                // Coalesce burst role callbacks (eConsole/eMultimedia/eCommunications) before rebinding.
                std::thread::sleep(Duration::from_millis(60));
                while matches!(rx.try_recv(), Ok(AudioWatchSignal::DefaultDeviceChanged)) {}
                drop(bound.take());
                bound = bind_default_endpoint_volume(&enumerator, &tx);
                if let Some((_, next_state @ (level, muted))) = &bound {
                    if last_state != Some(*next_state) {
                        last_state = Some(*next_state);
                        sink.emit(ShellEvent::HardwareHudUpdated(HardwareHudEvent {
                            kind: HardwareHudKind::Volume,
                            level: *level,
                            muted: *muted,
                        }));
                    }
                }
            }
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => break,
        }
    }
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

fn connect_wmi_root_wmi() -> Option<IWbemServices> {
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

const VT_UI1_RAW: u16 = 17;

fn variant_to_u8(val: &VARIANT) -> Option<u8> {
    // windows-core 0.58 omits TryFrom<&VARIANT> for u8, so read VT_UI1 directly first.
    let raw_ui1 = unsafe {
        let inner = &val.as_raw().Anonymous.Anonymous;
        if inner.vt == VT_UI1_RAW {
            Some(clamp_percent(inner.Anonymous.bVal))
        } else {
            None
        }
    };
    raw_ui1
        .or_else(|| {
            u16::try_from(val)
                .ok()
                .map(|v| clamp_percent(v.min(100) as u8))
        })
        .or_else(|| u32::try_from(val).ok().map(|v| v.min(100) as u8))
        .or_else(|| i32::try_from(val).ok().map(|v| v.clamp(0, 100) as u8))
}

fn read_wmi_brightness() -> Option<u8> {
    let _com = enter_com_mta();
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

fn exec_wmi_set_brightness_instance(
    services: &IWbemServices,
    in_sig: &IWbemClassObject,
    relpath: &BSTR,
    pct: u8,
) -> Result<(), String> {
    unsafe {
        // WMI COM Automation expects VT_I4 for Timeout; fall back to compatible integer variants if needed.
        let attempts = [
            (VARIANT::from(0i32), VARIANT::from(pct)),
            (VARIANT::from(0i32), VARIANT::from(i32::from(pct))),
            (VARIANT::from(0u32), VARIANT::from(pct)),
        ];
        let mut last_err = String::from("WmiSetBrightness failed");
        for (timeout_var, brightness_var) in attempts {
            let in_params = in_sig
                .SpawnInstance(0)
                .map_err(|e| format!("SpawnInstance failed: {e}"))?;
            if let Err(e) = in_params.Put(w!("Timeout"), 0, &timeout_var, 0) {
                last_err = format!("Put Timeout failed: {e}");
                continue;
            }
            if let Err(e) = in_params.Put(w!("Brightness"), 0, &brightness_var, 0) {
                last_err = format!("Put Brightness failed: {e}");
                continue;
            }
            match services.ExecMethod(
                relpath,
                &BSTR::from("WmiSetBrightness"),
                Default::default(),
                None,
                &in_params,
                None,
                None,
            ) {
                Ok(()) => return Ok(()),
                Err(e) => last_err = format!("WmiSetBrightness failed: {e}"),
            }
        }
        Err(last_err)
    }
}

pub fn set_wmi_brightness(percent: u8) -> Result<(), String> {
    let _com = enter_com_mta();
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

        let mut succeeded = 0usize;
        let mut last_err = String::from("No WMI brightness display instances");

        loop {
            let mut objects: [Option<IWbemClassObject>; 1] = [None];
            let mut returned = 0u32;
            let hr = enumerator.Next(1000, &mut objects, &mut returned);
            if hr.is_err() || returned == 0 {
                break;
            }
            let Some(instance) = objects[0].as_ref() else {
                continue;
            };
            let mut relpath_val = VARIANT::new();
            if let Err(e) = instance.Get(w!("__RELPATH"), 0, &mut relpath_val, None, None) {
                last_err = format!("Failed to read WMI __RELPATH: {e}");
                continue;
            }
            let Ok(relpath) = BSTR::try_from(&relpath_val) else {
                last_err = String::from("Invalid WMI __RELPATH BSTR");
                continue;
            };
            match exec_wmi_set_brightness_instance(&services, &in_sig, &relpath, pct) {
                Ok(()) => succeeded += 1,
                Err(err) => last_err = err,
            }
        }

        if succeeded > 0 {
            Ok(())
        } else {
            Err(last_err)
        }
    }
}

unsafe extern "system" fn enum_display_monitors_proc(
    hmon: HMONITOR,
    _hdc: HDC,
    _rect: *mut RECT,
    data: LPARAM,
) -> BOOL {
    if !hmon.is_invalid() && data.0 != 0 {
        let out = &mut *(data.0 as *mut Vec<HMONITOR>);
        out.push(hmon);
    }
    BOOL(1)
}

fn enumerate_active_hmonitors() -> Vec<HMONITOR> {
    let mut monitors = Vec::new();
    unsafe {
        let _ = EnumDisplayMonitors(
            HDC::default(),
            None,
            Some(enum_display_monitors_proc),
            LPARAM((&mut monitors as *mut Vec<HMONITOR>) as isize),
        );
    }
    if monitors.is_empty() {
        let primary = unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) };
        if !primary.is_invalid() {
            monitors.push(primary);
        }
    }
    monitors
}

fn with_physical_monitors_for_hmon<R>(
    hmon: HMONITOR,
    f: impl FnOnce(&[PHYSICAL_MONITOR]) -> Result<R, String>,
) -> Result<R, String> {
    unsafe {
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
    for hmon in enumerate_active_hmonitors() {
        let found = with_physical_monitors_for_hmon(hmon, |monitors| unsafe {
            for mon in monitors {
                let (mut min_b, mut cur_b, mut max_b) = (0u32, 0u32, 0u32);
                if GetMonitorBrightness(mon.hPhysicalMonitor, &mut min_b, &mut cur_b, &mut max_b)
                    != 0
                    && max_b > min_b
                {
                    let pct = (((cur_b.saturating_sub(min_b)) as f64 / (max_b - min_b) as f64)
                        * 100.0)
                        .round()
                        .clamp(0.0, 100.0) as u8;
                    return Ok(pct);
                }
            }
            Err(String::from("DDC/CI brightness unsupported"))
        });
        if let Ok(pct) = found {
            return Some(pct);
        }
    }
    None
}

pub fn set_dxva2_brightness(percent: u8) -> Result<(), String> {
    let pct = clamp_percent(percent);
    let mut succeeded = 0usize;
    let mut last_err = String::from("DDC/CI brightness unsupported");

    for hmon in enumerate_active_hmonitors() {
        let _ = with_physical_monitors_for_hmon(hmon, |monitors| unsafe {
            for mon in monitors {
                let handle = mon.hPhysicalMonitor;
                let (mut min_b, mut cur_b, mut max_b) = (0u32, 0u32, 0u32);
                if GetMonitorBrightness(handle, &mut min_b, &mut cur_b, &mut max_b) == 0
                    || max_b <= min_b
                {
                    continue;
                }
                let raw = min_b + (((max_b - min_b) as f64 * (pct as f64 / 100.0)).round() as u32);
                if SetMonitorBrightness(handle, raw.clamp(min_b, max_b)) != 0 {
                    succeeded += 1;
                } else {
                    last_err = String::from("SetMonitorBrightness failed");
                }
            }
            Ok(())
        });
    }

    if succeeded > 0 {
        Ok(())
    } else {
        Err(last_err)
    }
}

pub fn read_brightness() -> (bool, Option<u8>) {
    if let Some(pct) = read_wmi_brightness().or_else(read_dxva2_brightness) {
        (true, Some(pct))
    } else {
        (false, None)
    }
}

pub fn set_brightness_blocking(percent: u8) -> Result<u8, String> {
    let clamped = clamp_percent(percent);
    let wmi_res = set_wmi_brightness(clamped);
    let dxva_res = set_dxva2_brightness(clamped);
    if wmi_res.is_ok() || dxva_res.is_ok() {
        Ok(clamped)
    } else {
        Err(format!(
            "WMI: {}; DDC/CI: {}",
            wmi_res.err().unwrap_or_default(),
            dxva_res.err().unwrap_or_default()
        ))
    }
}

fn run_brightness_watcher(sink: Arc<dyn ShellEventSink>) {
    if read_wmi_brightness().is_none() {
        return;
    }
    let _com = enter_com_mta();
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

    while !HUD_WATCHERS_STOP.load(Ordering::Acquire) {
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
                    sink.emit(ShellEvent::HardwareHudUpdated(HardwareHudEvent {
                        kind: HardwareHudKind::Brightness,
                        level,
                        muted: false,
                    }));
                }
            }
        }
    }
}

/// Starts event-driven WASAPI volume (`IAudioEndpointVolumeCallback`) and WMI display brightness watchers.
pub fn start_hud_watchers(sink: Arc<dyn ShellEventSink>) {
    HUD_WATCHERS_STOP.store(false, Ordering::Release);

    let audio_sink = Arc::clone(&sink);
    let _ = std::thread::Builder::new()
        .name(String::from("limzshell-audio-events"))
        .spawn(move || run_audio_volume_watcher(audio_sink));

    let brightness_sink = sink;
    let _ = std::thread::Builder::new()
        .name(String::from("limzshell-brightness-events"))
        .spawn(move || run_brightness_watcher(brightness_sink));
}

/// Signals event-driven volume and brightness watchers to exit cleanly.
pub fn stop_hud_watchers() {
    HUD_WATCHERS_STOP.store(true, Ordering::Release);
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Foundation::RPC_E_CHANGED_MODE;

    #[test]
    fn hud_percent_scalar_and_label_formatting_handle_edge_cases() {
        assert_eq!(clamp_percent(0), 0);
        assert_eq!(clamp_percent(145), 100);
        assert_eq!(scalar_to_percent(f32::NAN), 0);
        assert_eq!(scalar_to_percent(-0.2), 0);
        assert_eq!(scalar_to_percent(0.684), 68);
        assert_eq!(scalar_to_percent(1.5), 100);
        assert!((percent_to_scalar(50) - 0.5).abs() < 1e-6);

        assert_eq!(
            format_hud_label(HardwareHudEvent {
                kind: HardwareHudKind::Volume,
                level: 68,
                muted: false,
            }),
            "68%"
        );
        assert_eq!(
            format_hud_label(HardwareHudEvent {
                kind: HardwareHudKind::Volume,
                level: 68,
                muted: true,
            }),
            "Muted"
        );
        assert_eq!(
            format_hud_label(HardwareHudEvent {
                kind: HardwareHudKind::Brightness,
                level: 110,
                muted: false,
            }),
            "100%"
        );
    }

    #[test]
    fn should_uninitialize_com_only_for_s_ok_and_s_false() {
        assert!(should_uninitialize_com(S_OK));
        assert!(should_uninitialize_com(S_FALSE));
        assert!(!should_uninitialize_com(RPC_E_CHANGED_MODE));
    }

    #[test]
    fn variant_to_u8_handles_vt_ui1_and_numeric_fallbacks_with_clamping() {
        assert_eq!(variant_to_u8(&VARIANT::from(42u8)), Some(42));
        assert_eq!(variant_to_u8(&VARIANT::from(150u8)), Some(100));
        assert_eq!(variant_to_u8(&VARIANT::from(75u16)), Some(75));
        assert_eq!(variant_to_u8(&VARIANT::from(88u32)), Some(88));
        assert_eq!(variant_to_u8(&VARIANT::from(-5i32)), Some(0));
        assert_eq!(variant_to_u8(&VARIANT::from(120i32)), Some(100));
    }

    #[test]
    fn drain_latest_brightness_coalesces_burst_and_stops_on_shutdown() {
        let (tx, rx) = mpsc::channel();
        tx.send(Some(30)).unwrap();
        tx.send(Some(65)).unwrap();
        tx.send(Some(140)).unwrap();
        assert_eq!(drain_latest_brightness(10, &rx), Some(100));

        let (tx2, rx2) = mpsc::channel();
        tx2.send(Some(50)).unwrap();
        tx2.send(None).unwrap();
        assert_eq!(drain_latest_brightness(25, &rx2), None);
    }
}

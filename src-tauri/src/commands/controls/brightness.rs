use std::sync::atomic::Ordering;

use tauri::{AppHandle, Emitter};
use windows::Win32::Devices::Display::{
    DestroyPhysicalMonitors, GetMonitorBrightness, GetNumberOfPhysicalMonitorsFromHMONITOR,
    GetPhysicalMonitorsFromHMONITOR, SetMonitorBrightness, PHYSICAL_MONITOR,
};
use windows::Win32::Foundation::POINT;
use windows::Win32::Graphics::Gdi::{MonitorFromPoint, MONITOR_DEFAULTTOPRIMARY};
use windows::Win32::System::Com::{
    CoCreateInstance, CoSetProxyBlanket, CLSCTX_INPROC_SERVER, EOAC_NONE, RPC_C_AUTHN_LEVEL_CALL,
    RPC_C_IMP_LEVEL_IMPERSONATE,
};
use windows::Win32::System::Wmi::{
    IWbemClassObject, IWbemLocator, IWbemServices, WbemLocator, WBEM_FLAG_FORWARD_ONLY,
    WBEM_FLAG_RETURN_IMMEDIATELY,
};
use windows::core::{w, BSTR, PCWSTR, VARIANT};

use crate::models::SystemBrightnessEvent;

use super::{
    clamp_percent, ensure_com_mta, CONTROLS_WATCHERS_STOP, SYSTEM_BRIGHTNESS_CHANGED_EVENT,
};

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

pub(super) fn read_brightness() -> (bool, Option<u8>) {
    if let Some(pct) = read_wmi_brightness().or_else(read_dxva2_brightness) {
        (true, Some(pct))
    } else {
        (false, None)
    }
}

pub(super) fn run_brightness_watcher(app: AppHandle) {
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

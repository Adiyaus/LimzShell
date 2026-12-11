use std::collections::HashSet;
use std::mem::size_of;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Mutex;
use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager};
use windows::Devices::Bluetooth::GenericAttributeProfile::{
    GattCharacteristicUuids, GattCommunicationStatus, GattServiceUuids,
};
use windows::Devices::Bluetooth::{BluetoothConnectionStatus, BluetoothLEDevice};
use windows::Devices::Enumeration::DeviceInformation;
use windows::Storage::Streams::DataReader;
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInfo, SetupDiGetClassDevsW,
    SetupDiGetDeviceInstanceIdW, SetupDiGetDevicePropertyW, DIGCF_ALLCLASSES, DIGCF_PRESENT,
    HDEVINFO, SP_DEVINFO_DATA,
};
use windows::Win32::Devices::Properties::{
    DEVPKEY_Device_DeviceDesc, DEVPKEY_Device_FriendlyName, DEVPROPKEY, DEVPROPTYPE,
    DEVPROP_TYPE_BYTE, DEVPROP_TYPE_STRING,
};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};
use windows::core::GUID;

use crate::models::{BatteryDevice, BatterySourceKind};

pub const BATTERY_UPDATED_EVENT: &str = "battery-updated";
const BATTERY_POLL_INTERVAL_SECS: u64 = 12;

/// Win32 PnP DEVPKEY_Bluetooth_Battery: `{104EA319-6EE2-4701-BD47-8DDBF425BBE5}`, pid 2.
const DEVPKEY_BLUETOOTH_BATTERY: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(0x104ea319_6ee2_4701_bd47_8ddbf425bbe5),
    pid: 2,
};

#[derive(Default)]
pub struct BatterySharedState {
    ready: AtomicBool,
    devices: Mutex<Vec<BatteryDevice>>,
}

struct DevInfoSetGuard(HDEVINFO);

impl Drop for DevInfoSetGuard {
    fn drop(&mut self) {
        if !self.0.is_invalid() {
            unsafe {
                let _ = SetupDiDestroyDeviceInfoList(self.0);
            }
        }
    }
}

pub fn battery_from_power_status(
    ac_line_status: u8,
    battery_flag: u8,
    battery_life_percent: u8,
    battery_life_time_secs: u32,
) -> Option<BatteryDevice> {
    // 128 = No system battery (desktop), 255 = Unknown status
    if (battery_flag & 128) != 0 || battery_life_percent == 255 {
        return None;
    }
    let percentage = battery_life_percent.min(100);
    let is_charging = ac_line_status == 1 || (battery_flag & 8) != 0;
    let estimated_minutes_remaining =
        if !is_charging && battery_life_time_secs != u32::MAX && battery_life_time_secs > 0 {
            Some(battery_life_time_secs / 60)
        } else {
            None
        };

    Some(BatteryDevice {
        id: String::from("laptop-primary"),
        name: String::from("This PC"),
        percentage,
        is_charging,
        source: BatterySourceKind::Laptop,
        estimated_minutes_remaining,
        connected: true,
    })
}

pub fn clean_bluetooth_device_name(raw: &str) -> String {
    let mut name = raw.trim().to_string();
    for suffix in [
        " Hands-Free AG Audio",
        " Hands-Free HF Audio",
        " Hands-Free",
        " Avrcp Transport",
        " Stereo",
    ] {
        if let Some(stripped) = name.strip_suffix(suffix) {
            name = stripped.trim().to_string();
            break;
        }
    }
    if name.is_empty() {
        String::from("Bluetooth Device")
    } else {
        name
    }
}

pub fn merge_battery_devices(
    laptop: Option<BatteryDevice>,
    pnp: Vec<BatteryDevice>,
    gatt: Vec<BatteryDevice>,
) -> Vec<BatteryDevice> {
    let mut merged = Vec::new();
    if let Some(bat) = laptop {
        merged.push(bat);
    }

    let mut seen_names: HashSet<String> = HashSet::new();
    let mut peripherals = Vec::new();

    for mut device in pnp.into_iter().chain(gatt.into_iter()) {
        device.name = clean_bluetooth_device_name(&device.name);
        let norm = device.name.to_ascii_lowercase();
        if seen_names.insert(norm) {
            peripherals.push(device);
        }
    }

    peripherals.sort_by(|a, b| {
        a.name
            .to_ascii_lowercase()
            .cmp(&b.name.to_ascii_lowercase())
            .then_with(|| a.id.cmp(&b.id))
    });

    merged.extend(peripherals);
    merged
}

fn query_laptop_battery() -> Option<BatteryDevice> {
    let mut status = SYSTEM_POWER_STATUS::default();
    let ok = unsafe { GetSystemPowerStatus(&mut status).is_ok() };
    if !ok {
        return None;
    }
    battery_from_power_status(
        status.ACLineStatus,
        status.BatteryFlag,
        status.BatteryLifePercent,
        status.BatteryLifeTime,
    )
}

fn read_devnode_string_property(
    dev_info: HDEVINFO,
    dev_data: &SP_DEVINFO_DATA,
    key: &DEVPROPKEY,
) -> Option<String> {
    let mut prop_type = DEVPROPTYPE::default();
    let mut buf = vec![0u8; 512];
    let mut required = 0u32;
    let res = unsafe {
        SetupDiGetDevicePropertyW(
            dev_info,
            dev_data,
            key,
            &mut prop_type,
            Some(&mut buf),
            Some(&mut required),
            0,
        )
    };
    if res.is_err() || prop_type != DEVPROP_TYPE_STRING {
        return None;
    }
    let byte_len = (required as usize).min(buf.len());
    let u16_len = byte_len / 2;
    if u16_len == 0 {
        return None;
    }
    let wide: Vec<u16> = buf[..u16_len * 2]
        .chunks_exact(2)
        .map(|c| u16::from_le_bytes([c[0], c[1]]))
        .take_while(|&ch| ch != 0)
        .collect();
    let text = String::from_utf16_lossy(&wide).trim().to_string();
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

fn read_devnode_instance_id(dev_info: HDEVINFO, dev_data: &SP_DEVINFO_DATA) -> String {
    let mut buf = [0u16; 260];
    let mut req = 0u32;
    let ok = unsafe {
        SetupDiGetDeviceInstanceIdW(dev_info, dev_data, Some(&mut buf), Some(&mut req)).is_ok()
    };
    if !ok {
        return String::new();
    }
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len])
}

fn query_pnp_bluetooth_batteries() -> Vec<BatteryDevice> {
    let mut devices = Vec::new();
    let Ok(dev_info) = (unsafe {
        SetupDiGetClassDevsW(None, None, None, DIGCF_ALLCLASSES | DIGCF_PRESENT)
    }) else {
        return devices;
    };
    if dev_info.is_invalid() {
        return devices;
    }
    let _guard = DevInfoSetGuard(dev_info);

    let mut index = 0u32;
    loop {
        let mut dev_data = SP_DEVINFO_DATA {
            cbSize: size_of::<SP_DEVINFO_DATA>() as u32,
            ..Default::default()
        };
        let has_next = unsafe { SetupDiEnumDeviceInfo(dev_info, index, &mut dev_data).is_ok() };
        if !has_next {
            break;
        }
        index += 1;

        let mut prop_type = DEVPROPTYPE::default();
        let mut val_buf = [0u8; 8];
        let mut req_size = 0u32;
        let has_battery = unsafe {
            SetupDiGetDevicePropertyW(
                dev_info,
                &dev_data,
                &DEVPKEY_BLUETOOTH_BATTERY,
                &mut prop_type,
                Some(&mut val_buf),
                Some(&mut req_size),
                0,
            )
            .is_ok()
        };
        if !has_battery || prop_type != DEVPROP_TYPE_BYTE || req_size < 1 {
            continue;
        }
        let pct = val_buf[0];
        if pct > 100 {
            continue;
        }

        let instance_id = read_devnode_instance_id(dev_info, &dev_data);
        let raw_name = read_devnode_string_property(dev_info, &dev_data, &DEVPKEY_Device_FriendlyName)
            .or_else(|| read_devnode_string_property(dev_info, &dev_data, &DEVPKEY_Device_DeviceDesc))
            .unwrap_or_else(|| String::from("Bluetooth Device"));
        let name = clean_bluetooth_device_name(&raw_name);
        let source = if instance_id.to_ascii_uppercase().contains("BTHLE") {
            BatterySourceKind::BluetoothLe
        } else {
            BatterySourceKind::BluetoothClassic
        };
        let id = if instance_id.is_empty() {
            format!("pnp-{}", name.to_ascii_lowercase())
        } else {
            format!("pnp-{instance_id}")
        };

        devices.push(BatteryDevice {
            id,
            name,
            percentage: pct,
            is_charging: false,
            source,
            estimated_minutes_remaining: None,
            connected: true,
        });
    }

    devices
}

fn query_ble_gatt_batteries() -> Vec<BatteryDevice> {
    let mut devices = Vec::new();
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }

    let Ok(selector) = BluetoothLEDevice::GetDeviceSelectorFromConnectionStatus(
        BluetoothConnectionStatus::Connected,
    ) else {
        return devices;
    };
    let Ok(op) = DeviceInformation::FindAllAsyncAqsFilter(&selector) else {
        return devices;
    };
    let Ok(info_list) = op.get() else {
        return devices;
    };
    let Ok(count) = info_list.Size() else {
        return devices;
    };
    let Ok(battery_svc_uuid) = GattServiceUuids::Battery() else {
        return devices;
    };
    let Ok(battery_char_uuid) = GattCharacteristicUuids::BatteryLevel() else {
        return devices;
    };

    for idx in 0..count {
        let Ok(info) = info_list.GetAt(idx) else {
            continue;
        };
        let Ok(dev_id) = info.Id() else {
            continue;
        };
        let raw_name = info
            .Name()
            .ok()
            .map(|n| n.to_string())
            .unwrap_or_else(|| String::from("BLE Device"));

        let Ok(ble_op) = BluetoothLEDevice::FromIdAsync(&dev_id) else {
            continue;
        };
        let Ok(ble_dev) = ble_op.get() else {
            continue;
        };

        let Ok(svc_op) = ble_dev.GetGattServicesForUuidAsync(battery_svc_uuid) else {
            let _ = ble_dev.Close();
            continue;
        };
        let Ok(svc_res) = svc_op.get() else {
            let _ = ble_dev.Close();
            continue;
        };
        if svc_res.Status().ok() != Some(GattCommunicationStatus::Success) {
            let _ = ble_dev.Close();
            continue;
        }
        let Ok(services) = svc_res.Services() else {
            let _ = ble_dev.Close();
            continue;
        };
        if services.Size().unwrap_or(0) == 0 {
            let _ = ble_dev.Close();
            continue;
        }

        if let Ok(service) = services.GetAt(0) {
            if let Ok(char_op) = service.GetCharacteristicsForUuidAsync(battery_char_uuid) {
                if let Ok(char_res) = char_op.get() {
                    if char_res.Status().ok() == Some(GattCommunicationStatus::Success) {
                        if let Ok(chars) = char_res.Characteristics() {
                            if let Ok(ch) = chars.GetAt(0) {
                                if let Ok(read_op) = ch.ReadValueAsync() {
                                    if let Ok(read_res) = read_op.get() {
                                        if read_res.Status().ok()
                                            == Some(GattCommunicationStatus::Success)
                                        {
                                            if let Ok(buf) = read_res.Value() {
                                                if let Ok(reader) = DataReader::FromBuffer(&buf) {
                                                    if let Ok(pct) = reader.ReadByte() {
                                                        devices.push(BatteryDevice {
                                                            id: format!("ble-{}", dev_id),
                                                            name: clean_bluetooth_device_name(
                                                                &raw_name,
                                                            ),
                                                            percentage: pct.min(100),
                                                            is_charging: false,
                                                            source: BatterySourceKind::BluetoothLe,
                                                            estimated_minutes_remaining: None,
                                                            connected: true,
                                                        });
                                                    }
                                                    let _ = reader.Close();
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
            let _ = service.Close();
        }
        let _ = ble_dev.Close();
    }

    devices
}

fn collect_all_batteries() -> Vec<BatteryDevice> {
    let laptop = query_laptop_battery();
    let pnp = query_pnp_bluetooth_batteries();
    let gatt = query_ble_gatt_batteries();
    merge_battery_devices(laptop, pnp, gatt)
}

/// Starts a lightweight 12-second battery monitor emitting `battery-updated` only on changes.
pub fn start_battery_watcher(app: &AppHandle) {
    let app_handle = app.clone();
    let _ = std::thread::Builder::new()
        .name(String::from("limzshell-battery"))
        .spawn(move || {
            loop {
                let snapshot = collect_all_batteries();
                let mut changed = false;

                if let Some(state) = app_handle.try_state::<BatterySharedState>() {
                    if let Ok(mut guard) = state.devices.lock() {
                        if !state.ready.load(Ordering::Acquire) || *guard != snapshot {
                            *guard = snapshot.clone();
                            changed = true;
                        }
                    }
                    state.ready.store(true, Ordering::Release);
                }

                if changed {
                    let _ = app_handle.emit(BATTERY_UPDATED_EVENT, &snapshot);
                }

                std::thread::sleep(Duration::from_secs(BATTERY_POLL_INTERVAL_SECS));
            }
        });
}

/// Queries laptop power status and connected Bluetooth peripheral batteries.
#[tauri::command]
pub async fn get_battery_devices(app: AppHandle) -> Result<Vec<BatteryDevice>, String> {
    if let Some(state) = app.try_state::<BatterySharedState>() {
        if state.ready.load(Ordering::Acquire) {
            if let Ok(guard) = state.devices.lock() {
                return Ok(guard.clone());
            }
        }
    }

    let snapshot = tokio::task::spawn_blocking(collect_all_batteries)
        .await
        .map_err(|e| format!("Battery query failed: {e}"))?;

    if let Some(state) = app.try_state::<BatterySharedState>() {
        if let Ok(mut guard) = state.devices.lock() {
            *guard = snapshot.clone();
        }
        state.ready.store(true, Ordering::Release);
    }

    Ok(snapshot)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn battery_from_power_status_handles_desktop_charging_and_eta() {
        assert!(battery_from_power_status(1, 128, 100, u32::MAX).is_none());
        assert!(battery_from_power_status(0, 0, 255, u32::MAX).is_none());

        let charging = battery_from_power_status(1, 8, 72, u32::MAX).unwrap();
        assert_eq!(charging.percentage, 72);
        assert!(charging.is_charging);
        assert_eq!(charging.estimated_minutes_remaining, None);

        let discharging = battery_from_power_status(0, 0, 45, 5400).unwrap();
        assert_eq!(discharging.percentage, 45);
        assert!(!discharging.is_charging);
        assert_eq!(discharging.estimated_minutes_remaining, Some(90));
    }

    #[test]
    fn clean_bluetooth_device_name_strips_audio_profile_suffixes() {
        assert_eq!(
            clean_bluetooth_device_name("Sony WH-1000XM5 Hands-Free AG Audio"),
            "Sony WH-1000XM5"
        );
        assert_eq!(
            clean_bluetooth_device_name("MX Master 3S"),
            "MX Master 3S"
        );
        assert_eq!(clean_bluetooth_device_name("   "), "Bluetooth Device");
    }

    #[test]
    fn merge_battery_devices_deduplicates_peripherals_and_keeps_laptop_first() {
        let laptop = battery_from_power_status(0, 0, 80, 3600);
        let pnp = vec![BatteryDevice {
            id: "pnp-1".into(),
            name: "AirPods Pro Hands-Free".into(),
            percentage: 90,
            is_charging: false,
            source: BatterySourceKind::BluetoothClassic,
            estimated_minutes_remaining: None,
            connected: true,
        }];
        let gatt = vec![
            BatteryDevice {
                id: "ble-1".into(),
                name: "AirPods Pro".into(),
                percentage: 88,
                is_charging: false,
                source: BatterySourceKind::BluetoothLe,
                estimated_minutes_remaining: None,
                connected: true,
            },
            BatteryDevice {
                id: "ble-2".into(),
                name: "Keychron K3".into(),
                percentage: 65,
                is_charging: false,
                source: BatterySourceKind::BluetoothLe,
                estimated_minutes_remaining: None,
                connected: true,
            },
        ];

        let merged = merge_battery_devices(laptop, pnp, gatt);
        assert_eq!(merged.len(), 3);
        assert_eq!(merged[0].source, BatterySourceKind::Laptop);
        assert_eq!(merged[1].name, "AirPods Pro");
        assert_eq!(merged[1].percentage, 90);
        assert_eq!(merged[2].name, "Keychron K3");
    }
}

use std::collections::{HashMap, HashSet};
use std::mem::size_of;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, SyncSender};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use tauri::{AppHandle, Emitter, Manager};
use windows::core::GUID;
use windows::Devices::Bluetooth::GenericAttributeProfile::{
    GattCharacteristicUuids, GattCommunicationStatus, GattServiceUuids,
};
use windows::Devices::Bluetooth::{BluetoothConnectionStatus, BluetoothDevice, BluetoothLEDevice};
use windows::Devices::Enumeration::DeviceInformation;
use windows::Storage::Streams::DataReader;
use windows::Win32::Devices::DeviceAndDriverInstallation::{
    SetupDiDestroyDeviceInfoList, SetupDiEnumDeviceInfo, SetupDiGetClassDevsW,
    SetupDiGetDeviceInstanceIdW, SetupDiGetDevicePropertyW, DIGCF_ALLCLASSES, DIGCF_PRESENT,
    HDEVINFO, SP_DEVINFO_DATA,
};
use windows::Win32::Devices::Properties::{
    DEVPKEY_Device_DeviceDesc, DEVPKEY_Device_FriendlyName, DEVPROPKEY, DEVPROPTYPE, DEVPROP_TRUE,
    DEVPROP_TYPE_BOOLEAN, DEVPROP_TYPE_BYTE, DEVPROP_TYPE_STRING,
};
use windows::Win32::System::Com::{CoInitializeEx, COINIT_MULTITHREADED};
use windows::Win32::System::Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS};

use crate::models::{BatteryDevice, BatterySourceKind};

pub const BATTERY_UPDATED_EVENT: &str = "battery-updated";
const BATTERY_POLL_INTERVAL_SECS: u64 = 15;
static POWER_EVENT_TX: OnceLock<SyncSender<()>> = OnceLock::new();

/// Win32 PnP DEVPKEY_Bluetooth_Battery: `{104EA319-6EE2-4701-BD47-8DDBF425BBE5}`, pid 2.
const DEVPKEY_BLUETOOTH_BATTERY: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(0x104ea319_6ee2_4701_bd47_8ddbf425bbe5),
    pid: 2,
};

/// Win32 PnP DEVPKEY_Aep_IsConnected: `{83DA6326-97A6-4088-9453-A1923F573B29}`, pid 15.
const DEVPKEY_AEP_IS_CONNECTED: DEVPROPKEY = DEVPROPKEY {
    fmtid: GUID::from_u128(0x83da6326_97a6_4088_9453_a1923f573b29),
    pid: 15,
};

#[derive(Default)]
struct BtWinrtConnectionMap {
    by_addr: HashMap<String, bool>,
    by_name: HashMap<String, bool>,
}

impl BtWinrtConnectionMap {
    fn record(&mut self, addr: u64, name: &str, is_connected: bool) {
        if addr != 0 {
            let hex = format!("{addr:012X}");
            self.by_addr
                .entry(hex)
                .and_modify(|prev| *prev = *prev || is_connected)
                .or_insert(is_connected);
        }
        let clean = clean_bluetooth_device_name(name).to_ascii_lowercase();
        if !clean.is_empty() && clean != "bluetooth device" {
            self.by_name
                .entry(clean)
                .and_modify(|prev| *prev = *prev || is_connected)
                .or_insert(is_connected);
        }
    }

    fn lookup(&self, addr: Option<&str>, clean_name: &str) -> Option<bool> {
        if let Some(a) = addr {
            if let Some(&state) = self.by_addr.get(a) {
                return Some(state);
            }
        }
        self.by_name.get(&clean_name.to_ascii_lowercase()).copied()
    }
}

pub fn extract_bt_address_from_instance_id(instance_id: &str) -> Option<String> {
    let upper = instance_id.to_ascii_uppercase();
    if !upper.contains("BTH") {
        return None;
    }

    // Strip {...} GUID segments so Bluetooth SIG base UUID tails are never mistaken for MACs.
    let mut cleaned = String::with_capacity(upper.len());
    let mut depth = 0usize;
    for ch in upper.chars() {
        match ch {
            '{' => depth += 1,
            '}' => depth = depth.saturating_sub(1),
            _ if depth == 0 => cleaned.push(ch),
            _ => {}
        }
    }

    cleaned
        .split(['\\', '/', '_', '&', '#'])
        .find(|tok| {
            tok.len() == 12 && tok.chars().all(|c| c.is_ascii_hexdigit()) && *tok != "000000000000"
        })
        .map(str::to_string)
}

pub fn is_pnp_bt_device_connected(aep_connected: Option<bool>, winrt_state: Option<bool>) -> bool {
    if aep_connected == Some(false) || winrt_state == Some(false) {
        return false;
    }
    aep_connected == Some(true) || winrt_state == Some(true)
}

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

    for mut device in pnp.into_iter().chain(gatt) {
        if !device.connected {
            continue;
        }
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
        .as_chunks::<2>()
        .0
        .iter()
        .map(|&c| u16::from_le_bytes(c))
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

fn read_devnode_bool_property(
    dev_info: HDEVINFO,
    dev_data: &SP_DEVINFO_DATA,
    key: &DEVPROPKEY,
) -> Option<bool> {
    let mut prop_type = DEVPROPTYPE::default();
    let mut val_buf = [0u8; 4];
    let mut required = 0u32;
    let res = unsafe {
        SetupDiGetDevicePropertyW(
            dev_info,
            dev_data,
            key,
            &mut prop_type,
            Some(&mut val_buf),
            Some(&mut required),
            0,
        )
    };
    if res.is_err() || prop_type != DEVPROP_TYPE_BOOLEAN || required < 1 {
        return None;
    }
    Some(val_buf[0] == DEVPROP_TRUE.0)
}

fn query_winrt_bt_connection_map() -> BtWinrtConnectionMap {
    let mut map = BtWinrtConnectionMap::default();
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
    }

    if let Ok(selector) = BluetoothDevice::GetDeviceSelectorFromPairingState(true) {
        if let Ok(list) =
            DeviceInformation::FindAllAsyncAqsFilter(&selector).and_then(|op| op.get())
        {
            let count = list.Size().unwrap_or(0);
            for i in 0..count {
                let Ok(info) = list.GetAt(i) else { continue };
                let Ok(id) = info.Id() else { continue };
                let fallback_name = info.Name().ok().map(|s| s.to_string()).unwrap_or_default();
                if let Ok(dev) = BluetoothDevice::FromIdAsync(&id).and_then(|op| op.get()) {
                    let connected =
                        dev.ConnectionStatus().ok() == Some(BluetoothConnectionStatus::Connected);
                    let addr = dev.BluetoothAddress().unwrap_or(0);
                    let name = dev
                        .Name()
                        .ok()
                        .map(|s| s.to_string())
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or(fallback_name);
                    map.record(addr, &name, connected);
                    let _ = dev.Close();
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
                let fallback_name = info.Name().ok().map(|s| s.to_string()).unwrap_or_default();
                if let Ok(dev) = BluetoothLEDevice::FromIdAsync(&id).and_then(|op| op.get()) {
                    let connected =
                        dev.ConnectionStatus().ok() == Some(BluetoothConnectionStatus::Connected);
                    let addr = dev.BluetoothAddress().unwrap_or(0);
                    let name = dev
                        .Name()
                        .ok()
                        .map(|s| s.to_string())
                        .filter(|s| !s.trim().is_empty())
                        .unwrap_or(fallback_name);
                    map.record(addr, &name, connected);
                    let _ = dev.Close();
                }
            }
        }
    }

    map
}

fn query_pnp_bluetooth_batteries(bt_conn_map: &BtWinrtConnectionMap) -> Vec<BatteryDevice> {
    let mut devices = Vec::new();
    let Ok(dev_info) =
        (unsafe { SetupDiGetClassDevsW(None, None, None, DIGCF_ALLCLASSES | DIGCF_PRESENT) })
    else {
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
        let raw_name =
            read_devnode_string_property(dev_info, &dev_data, &DEVPKEY_Device_FriendlyName)
                .or_else(|| {
                    read_devnode_string_property(dev_info, &dev_data, &DEVPKEY_Device_DeviceDesc)
                })
                .unwrap_or_else(|| String::from("Bluetooth Device"));
        let name = clean_bluetooth_device_name(&raw_name);

        let aep_connected =
            read_devnode_bool_property(dev_info, &dev_data, &DEVPKEY_AEP_IS_CONNECTED);
        let bt_addr = extract_bt_address_from_instance_id(&instance_id);
        let winrt_connected = bt_conn_map.lookup(bt_addr.as_deref(), &name);
        if !is_pnp_bt_device_connected(aep_connected, winrt_connected) {
            continue;
        }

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

        if ble_dev.ConnectionStatus().ok() != Some(BluetoothConnectionStatus::Connected) {
            let _ = ble_dev.Close();
            continue;
        }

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
    let bt_conn_map = query_winrt_bt_connection_map();
    let pnp = query_pnp_bluetooth_batteries(&bt_conn_map);
    let gatt = query_ble_gatt_batteries();
    merge_battery_devices(laptop, pnp, gatt)
}

/// Returns cached (or freshly collected) Bluetooth device battery percentages keyed by cleaned lowercase name.
pub(crate) fn bt_battery_lookup_by_name(app: &AppHandle) -> HashMap<String, u8> {
    let devices = if let Some(state) = app.try_state::<BatterySharedState>() {
        if state.ready.load(Ordering::Acquire) {
            state
                .devices
                .lock()
                .map(|g| g.clone())
                .unwrap_or_else(|_| collect_all_batteries())
        } else {
            collect_all_batteries()
        }
    } else {
        collect_all_batteries()
    };

    devices
        .into_iter()
        .filter(|d| d.source != BatterySourceKind::Laptop && d.connected)
        .map(|d| {
            (
                clean_bluetooth_device_name(&d.name).to_ascii_lowercase(),
                d.percentage,
            )
        })
        .collect()
}

pub fn replace_laptop_battery(
    devices: &mut Vec<BatteryDevice>,
    next_laptop: Option<BatteryDevice>,
) -> bool {
    let current = devices
        .iter()
        .find(|d| d.source == BatterySourceKind::Laptop)
        .cloned();
    if current == next_laptop {
        return false;
    }
    devices.retain(|d| d.source != BatterySourceKind::Laptop);
    if let Some(laptop) = next_laptop {
        devices.insert(0, laptop);
    }
    true
}

/// Non-blocking wakeup invoked from Win32 `WM_POWERBROADCAST` subclass handler.
pub fn notify_power_status_changed() {
    if let Some(tx) = POWER_EVENT_TX.get() {
        let _ = tx.try_send(());
    }
}

/// Starts a lightweight 15-second battery monitor emitting `battery-updated` only on changes,
/// plus an instant `WM_POWERBROADCAST` listener thread for <50ms AC plug/unplug updates.
pub fn start_battery_watcher(app: &AppHandle) {
    let (tx, rx) = mpsc::sync_channel::<()>(8);
    let _ = POWER_EVENT_TX.set(tx);

    let power_app = app.clone();
    let _ = std::thread::Builder::new()
        .name(String::from("limzshell-power-events"))
        .spawn(move || {
            while rx.recv().is_ok() {
                while rx.try_recv().is_ok() {}
                let laptop = query_laptop_battery();
                let mut updated_snapshot: Option<Vec<BatteryDevice>> = None;

                if let Some(state) = power_app.try_state::<BatterySharedState>() {
                    if let Ok(mut guard) = state.devices.lock() {
                        if replace_laptop_battery(&mut guard, laptop) {
                            updated_snapshot = Some(guard.clone());
                        }
                    }
                    state.ready.store(true, Ordering::Release);
                }

                if let Some(snapshot) = updated_snapshot {
                    let _ = power_app.emit(BATTERY_UPDATED_EVENT, &snapshot);
                }
            }
        });

    let app_handle = app.clone();
    let _ = std::thread::Builder::new()
        .name(String::from("limzshell-battery"))
        .spawn(move || {
            let mut was_paused = false;

            loop {
                if crate::os::window_pos::are_all_overlays_hidden_and_idle(&app_handle) {
                    was_paused = true;
                    std::thread::sleep(Duration::from_secs(2));
                    continue;
                }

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

                if changed || was_paused {
                    was_paused = false;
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
        assert_eq!(clean_bluetooth_device_name("MX Master 3S"), "MX Master 3S");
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

    #[test]
    fn extract_bt_address_from_instance_id_parses_bth_and_ble_formats() {
        assert_eq!(
            extract_bt_address_from_instance_id("BTHENUM\\DEV_A4B1C2D3E4F5\\7&1234&0&A4B1C2D3E4F5"),
            Some(String::from("A4B1C2D3E4F5"))
        );
        assert_eq!(
            extract_bt_address_from_instance_id(
                "BTHENUM\\{0000111E-0000-1000-8000-00805F9B34FB}_LOCALMFG&000F\\7&1B2C&0&112233445566_C00000000"
            ),
            Some(String::from("112233445566"))
        );
        assert_eq!(
            extract_bt_address_from_instance_id(
                "BTHLEDEVICE\\{0000180F-0000-1000-8000-00805F9B34FB}_DEV_VID&02046D_PID&B023_AABBCCDDEEFF\\8&1234"
            ),
            Some(String::from("AABBCCDDEEFF"))
        );
        assert_eq!(
            extract_bt_address_from_instance_id("USB\\VID_046D&PID_C52B\\5&123456"),
            None
        );
    }

    #[test]
    fn is_pnp_bt_device_connected_rejects_paired_or_stale_devices() {
        // Explicitly disconnected via DEVPKEY_Aep_IsConnected or WinRT must fail
        assert!(!is_pnp_bt_device_connected(Some(false), Some(true)));
        assert!(!is_pnp_bt_device_connected(Some(true), Some(false)));
        assert!(!is_pnp_bt_device_connected(Some(false), None));
        // Unknown on both sides fails closed so paired-but-disconnected nodes are excluded
        assert!(!is_pnp_bt_device_connected(None, None));
        // Positively connected via DEVPKEY_Aep_IsConnected or WinRT passes
        assert!(is_pnp_bt_device_connected(Some(true), None));
        assert!(is_pnp_bt_device_connected(None, Some(true)));
        assert!(is_pnp_bt_device_connected(Some(true), Some(true)));
    }

    #[test]
    fn replace_laptop_battery_updates_charging_status_without_disturbing_peripherals() {
        let bt = BatteryDevice {
            id: "ble-1".into(),
            name: "Sony XM5".into(),
            percentage: 80,
            is_charging: false,
            source: BatterySourceKind::BluetoothLe,
            estimated_minutes_remaining: None,
            connected: true,
        };
        let initial_laptop = battery_from_power_status(0, 0, 64, 7200).unwrap();
        let mut devices = vec![initial_laptop.clone(), bt.clone()];

        assert!(!replace_laptop_battery(&mut devices, Some(initial_laptop)));

        let plugged_in = battery_from_power_status(1, 8, 64, u32::MAX).unwrap();
        assert!(replace_laptop_battery(
            &mut devices,
            Some(plugged_in.clone())
        ));
        assert_eq!(devices.len(), 2);
        assert_eq!(devices[0], plugged_in);
        assert_eq!(devices[1], bt);
    }
}

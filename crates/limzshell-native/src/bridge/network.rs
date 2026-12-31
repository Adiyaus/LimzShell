use limzshell_core::models::{
    BluetoothDeviceInfo, MicrophoneStatus, QuickControlsState, WifiNetwork,
};
use limzshell_core::services::controls::{execute_power_action_core, PowerAction};

use super::workers::IoWorkerCmd;
use super::CoreBridge;

impl CoreBridge {
    pub fn network_radio_snapshot(&self) -> QuickControlsState {
        self.latest_network
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn mic_status_snapshot(&self) -> MicrophoneStatus {
        self.latest_mic
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn wifi_networks_snapshot(&self) -> Vec<WifiNetwork> {
        self.latest_wifi_list
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn bluetooth_devices_snapshot(&self) -> Vec<BluetoothDeviceInfo> {
        self.latest_bt_list
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn refresh_network_and_mic_async(&self) {
        if let Some(ref tx) = self.io_tx {
            let _ = tx.send(IoWorkerCmd::RefreshNetworkAndMic);
        }
    }

    pub fn toggle_wifi_radio_async(&self) {
        if let Some(ref tx) = self.io_tx {
            let _ = tx.send(IoWorkerCmd::ToggleWifi);
        }
    }

    pub fn toggle_bluetooth_radio_async(&self) {
        if let Some(ref tx) = self.io_tx {
            let _ = tx.send(IoWorkerCmd::ToggleBluetooth);
        }
    }

    pub fn toggle_microphone_mute_async(&self) {
        if let Some(ref tx) = self.io_tx {
            let _ = tx.send(IoWorkerCmd::ToggleMicMute);
        }
    }

    pub fn refresh_wifi_list_async(&self, trigger_scan: bool) {
        if let Some(ref tx) = self.io_tx {
            let _ = tx.send(IoWorkerCmd::RefreshWifiList { trigger_scan });
        }
    }

    pub fn connect_wifi_async(&self, ssid: String) {
        if let Some(ref tx) = self.io_tx {
            let _ = tx.send(IoWorkerCmd::ConnectWifi(ssid));
        }
    }

    pub fn disconnect_wifi_async(&self) {
        if let Some(ref tx) = self.io_tx {
            let _ = tx.send(IoWorkerCmd::DisconnectWifi);
        }
    }

    pub fn refresh_bt_list_async(&self) {
        let batteries = self.battery_snapshot();
        if let Some(ref tx) = self.io_tx {
            let _ = tx.send(IoWorkerCmd::RefreshBtList(batteries));
        }
    }

    pub fn execute_power_action_async(&self, action: PowerAction) {
        let _ = std::thread::Builder::new()
            .name(String::from("limzshell-power-act"))
            .spawn(move || {
                let _ = execute_power_action_core(action);
            });
    }
}

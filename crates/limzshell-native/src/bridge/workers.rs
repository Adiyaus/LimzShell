use std::sync::{mpsc, Arc};

use limzshell_core::events::{ShellEvent, ShellEventSink};
use limzshell_core::models::{AppLaunchStat, BatteryDevice, QuickControlsState};
use limzshell_core::services::controls::read_network_and_radios_core;
use limzshell_core::services::hud::{read_brightness, read_volume_and_mute};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum StatsWatcherCmd {
    SampleNow,
    Stop,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum AudioWorkerCmd {
    SetMasterVolume(u8),
    SetMasterMute(bool),
    SetAppVolume { session_id: String, percent: u8 },
    SetAppMute { session_id: String, muted: bool },
    RefreshSessions,
    RefreshOutputs,
    SetDefaultOutput(String),
    Stop,
}

fn push_coalesced_audio_cmd(batch: &mut Vec<AudioWorkerCmd>, cmd: AudioWorkerCmd) -> bool {
    match cmd {
        AudioWorkerCmd::Stop => return true,
        AudioWorkerCmd::SetMasterVolume(v) => {
            batch.retain(|c| !matches!(c, AudioWorkerCmd::SetMasterVolume(_)));
            batch.push(AudioWorkerCmd::SetMasterVolume(v));
        }
        AudioWorkerCmd::SetMasterMute(m) => {
            batch.retain(|c| !matches!(c, AudioWorkerCmd::SetMasterMute(_)));
            batch.push(AudioWorkerCmd::SetMasterMute(m));
        }
        AudioWorkerCmd::SetAppVolume {
            session_id,
            percent,
        } => {
            batch.retain(|c| {
                !matches!(c, AudioWorkerCmd::SetAppVolume { session_id: s, .. } if *s == session_id)
            });
            batch.push(AudioWorkerCmd::SetAppVolume {
                session_id,
                percent,
            });
        }
        AudioWorkerCmd::SetAppMute { session_id, muted } => {
            batch.retain(|c| {
                !matches!(c, AudioWorkerCmd::SetAppMute { session_id: s, .. } if *s == session_id)
            });
            batch.push(AudioWorkerCmd::SetAppMute { session_id, muted });
        }
        AudioWorkerCmd::RefreshSessions => {
            if !batch
                .iter()
                .any(|c| matches!(c, AudioWorkerCmd::RefreshSessions))
            {
                batch.push(AudioWorkerCmd::RefreshSessions);
            }
        }
        AudioWorkerCmd::RefreshOutputs => {
            if !batch
                .iter()
                .any(|c| matches!(c, AudioWorkerCmd::RefreshOutputs))
            {
                batch.push(AudioWorkerCmd::RefreshOutputs);
            }
        }
        AudioWorkerCmd::SetDefaultOutput(id) => {
            batch.retain(|c| !matches!(c, AudioWorkerCmd::SetDefaultOutput(_)));
            batch.push(AudioWorkerCmd::SetDefaultOutput(id));
        }
    }
    false
}

pub(super) fn coalesce_audio_cmds(
    first: AudioWorkerCmd,
    rx: &mpsc::Receiver<AudioWorkerCmd>,
) -> (Vec<AudioWorkerCmd>, bool) {
    let mut batch = Vec::with_capacity(4);
    if push_coalesced_audio_cmd(&mut batch, first) {
        return (batch, true);
    }
    while let Ok(next) = rx.try_recv() {
        if push_coalesced_audio_cmd(&mut batch, next) {
            return (batch, true);
        }
    }
    (batch, false)
}

#[derive(Debug, Clone, PartialEq)]
pub(super) enum IoWorkerCmd {
    CaptureDockPreview { hwnd: isize },
    CaptureAltTabPreview { hwnd: isize, target_hwnd: isize },
    RefreshNetworkAndMic,
    ToggleWifi,
    ToggleBluetooth,
    ToggleMicMute,
    RefreshWifiList { trigger_scan: bool },
    ConnectWifi(String),
    DisconnectWifi,
    RefreshBtList(Vec<BatteryDevice>),
    SaveLaunchStats(Vec<AppLaunchStat>),
    Stop,
}

fn push_coalesced_io_cmd(batch: &mut Vec<IoWorkerCmd>, cmd: IoWorkerCmd) -> bool {
    match cmd {
        IoWorkerCmd::Stop => return true,
        IoWorkerCmd::CaptureDockPreview { hwnd } => {
            batch.retain(|c| !matches!(c, IoWorkerCmd::CaptureDockPreview { .. }));
            batch.push(IoWorkerCmd::CaptureDockPreview { hwnd });
        }
        IoWorkerCmd::CaptureAltTabPreview { hwnd, target_hwnd } => {
            batch.retain(|c| !matches!(c, IoWorkerCmd::CaptureAltTabPreview { .. }));
            batch.push(IoWorkerCmd::CaptureAltTabPreview { hwnd, target_hwnd });
        }
        IoWorkerCmd::RefreshNetworkAndMic => {
            if !batch
                .iter()
                .any(|c| matches!(c, IoWorkerCmd::RefreshNetworkAndMic))
            {
                batch.push(IoWorkerCmd::RefreshNetworkAndMic);
            }
        }
        IoWorkerCmd::RefreshWifiList { trigger_scan } => {
            let mut merged_scan = trigger_scan;
            batch.retain(|c| {
                if let IoWorkerCmd::RefreshWifiList { trigger_scan: prev } = c {
                    merged_scan |= *prev;
                    false
                } else {
                    true
                }
            });
            batch.push(IoWorkerCmd::RefreshWifiList {
                trigger_scan: merged_scan,
            });
        }
        IoWorkerCmd::RefreshBtList(bats) => {
            batch.retain(|c| !matches!(c, IoWorkerCmd::RefreshBtList(_)));
            batch.push(IoWorkerCmd::RefreshBtList(bats));
        }
        IoWorkerCmd::SaveLaunchStats(stats) => {
            batch.retain(|c| !matches!(c, IoWorkerCmd::SaveLaunchStats(_)));
            batch.push(IoWorkerCmd::SaveLaunchStats(stats));
        }
        other => batch.push(other),
    }
    false
}

pub(super) fn coalesce_io_cmds(
    first: IoWorkerCmd,
    rx: &mpsc::Receiver<IoWorkerCmd>,
) -> (Vec<IoWorkerCmd>, bool) {
    let mut batch = Vec::with_capacity(4);
    if push_coalesced_io_cmd(&mut batch, first) {
        return (batch, true);
    }
    while let Ok(next) = rx.try_recv() {
        if push_coalesced_io_cmd(&mut batch, next) {
            return (batch, true);
        }
    }
    (batch, false)
}

pub(super) fn emit_network_radio_snapshot(sink: &Arc<dyn ShellEventSink>) {
    let (wifi_conn, wifi_en, bt_en, label) = read_network_and_radios_core();
    let (vol, muted) = read_volume_and_mute();
    let (b_ok, b_val) = read_brightness();
    sink.emit(ShellEvent::NetworkRadioUpdated(QuickControlsState {
        volume_percent: vol,
        is_muted: muted,
        brightness_supported: b_ok,
        brightness_percent: b_val,
        wifi_connected: wifi_conn,
        wifi_enabled: wifi_en,
        bluetooth_enabled: bt_en,
        network_label: label,
    }));
}

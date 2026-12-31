use limzshell_core::models::{AudioOutputDevice, AudioSessionVolume};

use super::workers::AudioWorkerCmd;
use super::CoreBridge;

impl CoreBridge {
    pub fn brightness_snapshot(&self) -> (bool, u8) {
        self.latest_brightness
            .lock()
            .map(|guard| *guard)
            .unwrap_or((false, 100))
    }

    pub fn set_master_volume_async(&self, percent: u8) {
        let clamped = percent.min(100);
        if let Ok(mut guard) = self.latest_volume.lock() {
            guard.0 = clamped;
            if clamped > 0 {
                guard.1 = false;
            }
        }
        if let Some(ref tx) = self.audio_tx {
            let _ = tx.send(AudioWorkerCmd::SetMasterVolume(clamped));
        }
    }

    pub fn set_brightness_async(&self, percent: u8) {
        let clamped = percent.min(100);
        if let Ok(mut guard) = self.latest_brightness.lock() {
            if !guard.0 {
                return;
            }
            guard.1 = clamped;
        }
        if let Some(ref tx) = self.brightness_tx {
            let _ = tx.send(Some(clamped));
        }
    }

    pub fn adjust_brightness_delta_async(&self, delta: i32) {
        let (supported, level) = self.brightness_snapshot();
        if !supported {
            return;
        }
        let next = (level as i32 + delta).clamp(0, 100) as u8;
        self.set_brightness_async(next);
    }

    pub fn audio_sessions_snapshot(&self) -> Vec<AudioSessionVolume> {
        self.latest_audio_sessions
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn audio_output_devices_snapshot(&self) -> Vec<AudioOutputDevice> {
        self.latest_audio_outputs
            .lock()
            .map(|g| g.clone())
            .unwrap_or_default()
    }

    pub fn refresh_audio_outputs_async(&self) {
        if let Some(ref tx) = self.audio_tx {
            let _ = tx.send(AudioWorkerCmd::RefreshOutputs);
        }
    }

    pub fn set_default_audio_output_async(&self, device_id: String) {
        if let Some(ref tx) = self.audio_tx {
            let _ = tx.send(AudioWorkerCmd::SetDefaultOutput(device_id));
        }
    }

    pub fn refresh_audio_sessions_async(&self) {
        if let Some(ref tx) = self.audio_tx {
            let _ = tx.send(AudioWorkerCmd::RefreshSessions);
        }
    }

    pub fn set_app_session_volume_async(&self, session_id: String, percent: u8) {
        let clamped = percent.min(100);
        if let Ok(mut guard) = self.latest_audio_sessions.lock() {
            if let Some(s) = guard.iter_mut().find(|s| s.session_id == session_id) {
                s.volume_percent = clamped;
                if clamped > 0 {
                    s.is_muted = false;
                }
            }
        }
        if let Some(ref tx) = self.audio_tx {
            let _ = tx.send(AudioWorkerCmd::SetAppVolume {
                session_id,
                percent: clamped,
            });
        }
    }

    pub fn set_app_session_mute_async(&self, session_id: String, muted: bool) {
        if let Ok(mut guard) = self.latest_audio_sessions.lock() {
            if let Some(s) = guard.iter_mut().find(|s| s.session_id == session_id) {
                s.is_muted = muted;
            }
        }
        if let Some(ref tx) = self.audio_tx {
            let _ = tx.send(AudioWorkerCmd::SetAppMute { session_id, muted });
        }
    }

    pub fn volume_snapshot(&self) -> (u8, bool) {
        self.latest_volume
            .lock()
            .map(|guard| *guard)
            .unwrap_or((0, false))
    }

    pub fn toggle_master_mute_async(&self) {
        let (_, muted) = self.volume_snapshot();
        let next_muted = !muted;
        if let Ok(mut guard) = self.latest_volume.lock() {
            guard.1 = next_muted;
        }
        if let Some(ref tx) = self.audio_tx {
            let _ = tx.send(AudioWorkerCmd::SetMasterMute(next_muted));
        }
    }

    pub fn adjust_master_volume_delta_async(&self, delta: i32) {
        let (level, _) = self.volume_snapshot();
        let next = (level as i32 + delta).clamp(0, 100) as u8;
        self.set_master_volume_async(next);
    }
}

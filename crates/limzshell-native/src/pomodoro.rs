use std::f32::consts::TAU;
use std::sync::{Mutex, OnceLock};

use limzshell_core::models::{PomodoroChimeVolume, PomodoroPhase};
use windows::core::PCWSTR;
use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT, SND_PURGE};

pub const FOCUS_PRESET_MINUTES: u32 = 25;
pub const SHORT_BREAK_MINUTES: u32 = 5;
pub const LONG_BREAK_MINUTES: u32 = 15;

const CHIME_SAMPLE_RATE: u32 = 22_050;
const CHIME_DURATION_SECS: f32 = 0.95;

// Keep the active in-memory WAV pinned while SND_ASYNC reads it; purge before replacing.
static ACTIVE_CHIME_WAV: OnceLock<Mutex<Option<Vec<u8>>>> = OnceLock::new();

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PomodoroCompletion {
    pub finished_phase: PomodoroPhase,
    pub next_phase: PomodoroPhase,
    pub next_minutes: u32,
    pub completed_sessions: u32,
    pub action_label: &'static str,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct PomodoroEngine {
    pub phase: PomodoroPhase,
    pub is_running: bool,
    pub remaining_secs: u64,
    pub total_secs: u64,
    pub completed_sessions: u32,
}

impl Default for PomodoroEngine {
    fn default() -> Self {
        let total = (FOCUS_PRESET_MINUTES as u64) * 60;
        Self {
            phase: PomodoroPhase::Idle,
            is_running: false,
            remaining_secs: total,
            total_secs: total,
            completed_sessions: 0,
        }
    }
}

impl PomodoroEngine {
    pub fn select_preset(&mut self, phase: PomodoroPhase, minutes: u32) {
        let mins = minutes.clamp(1, 180) as u64;
        self.phase = phase;
        self.is_running = false;
        self.total_secs = mins * 60;
        self.remaining_secs = self.total_secs;
    }

    pub fn toggle_run(&mut self) {
        if self.phase == PomodoroPhase::Idle {
            self.phase = PomodoroPhase::Focus;
        }
        if self.remaining_secs == 0 {
            self.remaining_secs = self.total_secs.max(60);
        }
        self.is_running = !self.is_running;
    }

    pub fn reset(&mut self) {
        self.phase = PomodoroPhase::Idle;
        self.is_running = false;
        self.remaining_secs = self.total_secs;
    }

    pub fn skip(&mut self) -> PomodoroCompletion {
        let current = if self.phase == PomodoroPhase::Idle {
            PomodoroPhase::Focus
        } else {
            self.phase
        };
        let completion = self.finish_phase(current);
        self.select_preset(completion.next_phase, completion.next_minutes);
        completion
    }

    pub fn tick_one_sec(&mut self) -> Option<PomodoroCompletion> {
        if !self.is_running {
            return None;
        }
        if self.remaining_secs > 1 {
            self.remaining_secs -= 1;
            return None;
        }
        self.remaining_secs = 0;
        self.is_running = false;
        let finished = if self.phase == PomodoroPhase::Idle {
            PomodoroPhase::Focus
        } else {
            self.phase
        };
        Some(self.finish_phase(finished))
    }

    pub fn start_next_from_alert(&mut self, finished_phase: PomodoroPhase) {
        let (next_phase, next_mins, _) =
            resolve_next_pomodoro_session(finished_phase, self.completed_sessions);
        self.select_preset(next_phase, next_mins);
        self.is_running = true;
    }

    pub fn progress_ratio(&self) -> f32 {
        if self.total_secs == 0 {
            return 0.0;
        }
        let remaining = self.remaining_secs.min(self.total_secs);
        ((self.total_secs - remaining) as f32 / self.total_secs as f32).clamp(0.0, 1.0)
    }

    pub fn is_active_in_idle(&self) -> bool {
        self.is_running || self.is_paused_mid_session()
    }

    pub fn is_paused_mid_session(&self) -> bool {
        self.phase != PomodoroPhase::Idle
            && !self.is_running
            && self.remaining_secs < self.total_secs
    }

    pub fn cycle_dots_filled(&self) -> u32 {
        if self.completed_sessions > 0
            && self.completed_sessions.is_multiple_of(4)
            && self.phase == PomodoroPhase::LongBreak
        {
            4
        } else {
            self.completed_sessions % 4
        }
    }

    pub fn phase_label(&self) -> &'static str {
        match self.phase {
            PomodoroPhase::Idle | PomodoroPhase::Focus => "Focus",
            PomodoroPhase::ShortBreak => "Short Break",
            PomodoroPhase::LongBreak => "Long Break",
        }
    }

    pub fn is_break(&self) -> bool {
        matches!(
            self.phase,
            PomodoroPhase::ShortBreak | PomodoroPhase::LongBreak
        )
    }

    fn finish_phase(&mut self, finished_phase: PomodoroPhase) -> PomodoroCompletion {
        if finished_phase == PomodoroPhase::Focus {
            self.completed_sessions = self.completed_sessions.saturating_add(1);
        }
        let (next_phase, next_minutes, action_label) =
            resolve_next_pomodoro_session(finished_phase, self.completed_sessions);
        PomodoroCompletion {
            finished_phase,
            next_phase,
            next_minutes,
            completed_sessions: self.completed_sessions,
            action_label,
        }
    }
}

pub fn resolve_next_pomodoro_session(
    finished_phase: PomodoroPhase,
    completed_sessions: u32,
) -> (PomodoroPhase, u32, &'static str) {
    if finished_phase == PomodoroPhase::Focus {
        if completed_sessions > 0 && completed_sessions.is_multiple_of(4) {
            (PomodoroPhase::LongBreak, LONG_BREAK_MINUTES, "Start Break")
        } else {
            (
                PomodoroPhase::ShortBreak,
                SHORT_BREAK_MINUTES,
                "Start Break",
            )
        }
    } else {
        (PomodoroPhase::Focus, FOCUS_PRESET_MINUTES, "Start Focus")
    }
}

pub fn format_duration_secs(total_secs: u64) -> String {
    let mins = total_secs / 60;
    let secs = total_secs % 60;
    format!("{mins:02}:{secs:02}")
}

/// Synthesizes a short 16-bit mono PCM WAV bell chord (C5 -> E5 -> G5) in memory.
pub fn build_chime_wav_bytes(volume: PomodoroChimeVolume) -> Vec<u8> {
    let gain = match volume {
        PomodoroChimeVolume::Low => 0.18_f32,
        PomodoroChimeVolume::Medium => 0.36_f32,
        PomodoroChimeVolume::High => 0.62_f32,
    };
    let num_samples = (CHIME_SAMPLE_RATE as f32 * CHIME_DURATION_SECS) as usize;
    let data_bytes = (num_samples * 2) as u32;
    let riff_size = 36 + data_bytes;

    let mut wav = Vec::with_capacity(44 + data_bytes as usize);
    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&riff_size.to_le_bytes());
    wav.extend_from_slice(b"WAVE");
    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16u32.to_le_bytes());
    wav.extend_from_slice(&1u16.to_le_bytes()); // PCM
    wav.extend_from_slice(&1u16.to_le_bytes()); // mono
    wav.extend_from_slice(&CHIME_SAMPLE_RATE.to_le_bytes());
    wav.extend_from_slice(&(CHIME_SAMPLE_RATE * 2).to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes());
    wav.extend_from_slice(&16u16.to_le_bytes());
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&data_bytes.to_le_bytes());

    let notes: [(f32, f32, f32); 3] = [
        (523.25, 0.00, 0.50),
        (659.25, 0.12, 0.55),
        (783.99, 0.24, 0.68),
    ];

    for i in 0..num_samples {
        let t = i as f32 / CHIME_SAMPLE_RATE as f32;
        let mut mixed = 0.0_f32;
        for (freq, start, dur) in notes {
            let local = t - start;
            if local >= 0.0 && local <= dur {
                let attack = (local / 0.015).min(1.0);
                let decay = (-local * 5.2).exp();
                let env = attack * decay;
                let fundamental = (TAU * freq * local).sin();
                let overtone = (TAU * freq * 2.0 * local).sin() * 0.20;
                mixed += (fundamental + overtone) * env * 0.42;
            }
        }
        let sample = (mixed * gain).clamp(-0.98, 0.98);
        let pcm = (sample * i16::MAX as f32) as i16;
        wav.extend_from_slice(&pcm.to_le_bytes());
    }

    wav
}

pub fn play_completion_chime(enabled: bool, volume: PomodoroChimeVolume) {
    if !enabled {
        return;
    }
    let storage = ACTIVE_CHIME_WAV.get_or_init(|| Mutex::new(None));
    let Ok(mut guard) = storage.lock() else {
        return;
    };
    unsafe {
        let _ = PlaySoundW(PCWSTR::null(), None, SND_PURGE);
    }
    *guard = Some(build_chime_wav_bytes(volume));
    if let Some(ref wav) = *guard {
        let ptr = wav.as_ptr() as *const u16;
        unsafe {
            let _ = PlaySoundW(PCWSTR(ptr), None, SND_MEMORY | SND_ASYNC | SND_NODEFAULT);
        }
    }
}

pub fn stop_completion_chime() {
    let storage = ACTIVE_CHIME_WAV.get_or_init(|| Mutex::new(None));
    if let Ok(mut guard) = storage.lock() {
        unsafe {
            let _ = PlaySoundW(PCWSTR::null(), None, SND_PURGE);
        }
        *guard = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn peak_pcm_i16(wav: &[u8]) -> i16 {
        assert!(wav.len() > 44);
        wav[44..]
            .as_chunks::<2>()
            .0
            .iter()
            .map(|c| i16::from_le_bytes([c[0], c[1]]).saturating_abs())
            .max()
            .unwrap_or(0)
    }

    #[test]
    fn pomodoro_presets_toggle_reset_and_tick_completion_flow() {
        let mut engine = PomodoroEngine::default();
        assert_eq!(engine.phase, PomodoroPhase::Idle);
        assert_eq!(engine.remaining_secs, 25 * 60);
        assert!(!engine.is_running);

        engine.toggle_run();
        assert_eq!(engine.phase, PomodoroPhase::Focus);
        assert!(engine.is_running);
        assert!(engine.is_active_in_idle());
        assert!(!engine.is_paused_mid_session());

        engine.remaining_secs = 2;
        engine.toggle_run();
        assert!(engine.is_active_in_idle());
        assert!(engine.is_paused_mid_session());
        engine.toggle_run();

        assert!(engine.tick_one_sec().is_none());
        assert_eq!(engine.remaining_secs, 1);

        let done = engine.tick_one_sec().expect("completion on zero");
        assert_eq!(done.finished_phase, PomodoroPhase::Focus);
        assert_eq!(done.next_phase, PomodoroPhase::ShortBreak);
        assert_eq!(done.next_minutes, SHORT_BREAK_MINUTES);
        assert_eq!(done.completed_sessions, 1);
        assert_eq!(engine.cycle_dots_filled(), 1);
        assert_eq!(done.action_label, "Start Break");
        assert!(!engine.is_running);

        engine.start_next_from_alert(done.finished_phase);
        assert_eq!(engine.phase, PomodoroPhase::ShortBreak);
        assert_eq!(engine.total_secs, (SHORT_BREAK_MINUTES as u64) * 60);
        assert!(engine.is_running);

        engine.reset();
        assert!(!engine.is_running);
        assert_eq!(engine.remaining_secs, engine.total_secs);
    }

    #[test]
    fn fourth_focus_session_schedules_long_break_and_formats_duration() {
        let mut engine = PomodoroEngine::default();
        engine.select_preset(PomodoroPhase::Focus, FOCUS_PRESET_MINUTES);
        engine.completed_sessions = 3;
        engine.toggle_run();
        engine.remaining_secs = 1;

        let done = engine.tick_one_sec().expect("4th completion");
        assert_eq!(done.completed_sessions, 4);
        assert_eq!(done.next_phase, PomodoroPhase::LongBreak);
        assert_eq!(done.next_minutes, LONG_BREAK_MINUTES);
        assert_eq!(done.action_label, "Start Break");

        assert_eq!(format_duration_secs(0), "00:00");
        assert_eq!(format_duration_secs(1500), "25:00");
        assert_eq!(format_duration_secs(65), "01:05");
    }

    #[test]
    fn chime_wav_builder_produces_valid_pcm_with_monotonic_volume_scaling() {
        let low = build_chime_wav_bytes(PomodoroChimeVolume::Low);
        let med = build_chime_wav_bytes(PomodoroChimeVolume::Medium);
        let high = build_chime_wav_bytes(PomodoroChimeVolume::High);

        for wav in [&low, &med, &high] {
            assert_eq!(&wav[0..4], b"RIFF");
            assert_eq!(&wav[8..12], b"WAVE");
            assert_eq!(&wav[12..16], b"fmt ");
            assert_eq!(&wav[36..40], b"data");
            let data_len = u32::from_le_bytes([wav[40], wav[41], wav[42], wav[43]]) as usize;
            assert_eq!(wav.len(), 44 + data_len);
        }

        let p_low = peak_pcm_i16(&low);
        let p_med = peak_pcm_i16(&med);
        let p_high = peak_pcm_i16(&high);
        assert!(p_low > 500, "low chime too quiet: {p_low}");
        assert!(
            p_low < p_med && p_med < p_high,
            "expected low < med < high, got {p_low}, {p_med}, {p_high}"
        );
    }

    #[test]
    fn reset_returns_to_idle_and_hides_idle_pill_badge() {
        let mut engine = PomodoroEngine::default();
        assert_eq!(engine.phase, PomodoroPhase::Idle);
        assert!(!engine.is_active_in_idle());

        // Start -> active in idle
        engine.toggle_run();
        assert_eq!(engine.phase, PomodoroPhase::Focus);
        assert!(engine.is_running);
        assert!(engine.is_active_in_idle());

        // Tick & pause mid-session -> still active in idle
        assert!(engine.tick_one_sec().is_none());
        engine.toggle_run();
        assert!(!engine.is_running);
        assert!(engine.is_paused_mid_session());
        assert!(engine.is_active_in_idle());

        // Reset/cancel -> back to Idle and hidden from idle pill
        engine.reset();
        assert_eq!(engine.phase, PomodoroPhase::Idle);
        assert!(!engine.is_running);
        assert_eq!(engine.remaining_secs, engine.total_secs);
        assert!(!engine.is_paused_mid_session());
        assert!(!engine.is_active_in_idle());
    }

    #[test]
    fn selecting_preset_without_starting_does_not_show_idle_pill_badge() {
        let mut engine = PomodoroEngine::default();
        engine.select_preset(PomodoroPhase::ShortBreak, SHORT_BREAK_MINUTES);
        assert_eq!(engine.phase, PomodoroPhase::ShortBreak);
        assert!(!engine.is_running);
        assert!(!engine.is_paused_mid_session());
        assert!(!engine.is_active_in_idle());
    }
}

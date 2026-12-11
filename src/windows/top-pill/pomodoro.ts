import type { PomodoroPhase } from "../../types/ipc.ts";

export interface PomodoroPreset {
  phase: Exclude<PomodoroPhase, "idle">;
  label: string;
  shortLabel: string;
  minutes: number;
}

export const POMODORO_PRESETS = {
  focus: {
    phase: "focus",
    label: "Focus",
    shortLabel: "25m",
    minutes: 25,
  },
  shortBreak: {
    phase: "shortBreak",
    label: "Short Break",
    shortLabel: "5m",
    minutes: 5,
  },
  longBreak: {
    phase: "longBreak",
    label: "Long Break",
    shortLabel: "15m",
    minutes: 15,
  },
} as const satisfies Record<Exclude<PomodoroPhase, "idle">, PomodoroPreset>;

const MIN_CUSTOM_MINUTES = 1;
const MAX_CUSTOM_MINUTES = 180;

export function formatDurationSecs(totalSecs: number): string {
  if (!Number.isFinite(totalSecs) || totalSecs <= 0) {
    return "00:00";
  }
  const whole = Math.floor(totalSecs);
  const mins = Math.floor(whole / 60);
  const secs = whole % 60;
  return `${String(mins).padStart(2, "0")}:${String(secs).padStart(2, "0")}`;
}

export function clampCustomMinutes(raw: number | string): number | null {
  const trimmed = typeof raw === "string" ? raw.trim() : String(raw);
  if (!trimmed) {
    return null;
  }
  const parsed = Number(trimmed);
  if (!Number.isFinite(parsed)) {
    return null;
  }
  return Math.min(MAX_CUSTOM_MINUTES, Math.max(MIN_CUSTOM_MINUTES, Math.round(parsed)));
}

export function computeProgressRatio(remainingSecs: number, totalSecs: number): number {
  if (!Number.isFinite(totalSecs) || totalSecs <= 0) {
    return 0;
  }
  const clampedRemaining = Math.min(totalSecs, Math.max(0, remainingSecs));
  return (totalSecs - clampedRemaining) / totalSecs;
}

export function computeRemainingFromEnd(endAtMs: number, nowMs: number): number {
  const diffMs = endAtMs - nowMs;
  if (!Number.isFinite(diffMs) || diffMs <= 0) {
    return 0;
  }
  return Math.ceil(diffMs / 1000);
}

let sharedAudioContext: AudioContext | null = null;

function getAudioContext(): AudioContext | null {
  if (typeof window === "undefined") {
    return null;
  }
  const AudioCtx =
    window.AudioContext ??
    (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
  if (!AudioCtx) {
    return null;
  }
  if (!sharedAudioContext || sharedAudioContext.state === "closed") {
    sharedAudioContext = new AudioCtx();
  }
  return sharedAudioContext;
}

/**
 * Unlocks Web Audio on user interaction (start/click) so completion chimes never get blocked.
 */
export function warmUpAudioContext(): void {
  const ctx = getAudioContext();
  if (ctx && ctx.state === "suspended") {
    void ctx.resume().catch(() => {});
  }
}

/**
 * Plays a gentle 3-note harmonic bell chime purely via Web Audio API.
 */
export function playCompletionChime(): void {
  const ctx = getAudioContext();
  if (!ctx) {
    return;
  }
  const scheduleNotes = () => {
    const now = ctx.currentTime;
    const notes = [
      { freq: 523.25, delay: 0.0, duration: 0.55, peak: 0.08 },
      { freq: 659.25, delay: 0.14, duration: 0.65, peak: 0.07 },
      { freq: 783.99, delay: 0.28, duration: 0.9, peak: 0.06 },
    ];

    for (const note of notes) {
      const osc = ctx.createOscillator();
      const gain = ctx.createGain();

      osc.type = "sine";
      osc.frequency.setValueAtTime(note.freq, now + note.delay);

      gain.gain.setValueAtTime(0.0001, now + note.delay);
      gain.gain.linearRampToValueAtTime(note.peak, now + note.delay + 0.02);
      gain.gain.exponentialRampToValueAtTime(0.0001, now + note.delay + note.duration);

      osc.connect(gain);
      gain.connect(ctx.destination);

      osc.start(now + note.delay);
      osc.stop(now + note.delay + note.duration + 0.02);
    }
  };

  if (ctx.state === "suspended") {
    void ctx
      .resume()
      .then(scheduleNotes)
      .catch(() => {});
  } else {
    scheduleNotes();
  }
}

import type { PomodoroChimeVolume, PomodoroPhase } from "../../types/ipc.ts";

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

export function resolveNextPomodoroSession(
  finishedPhase: Exclude<PomodoroPhase, "idle">,
  completedSessions: number,
): {
  nextPhase: Exclude<PomodoroPhase, "idle">;
  minutes: number;
  actionLabel: "Start Break" | "Start Focus";
} {
  if (finishedPhase === "focus") {
    const useLongBreak = completedSessions > 0 && completedSessions % 4 === 0;
    const nextPhase = useLongBreak ? "longBreak" : "shortBreak";
    return {
      nextPhase,
      minutes: POMODORO_PRESETS[nextPhase].minutes,
      actionLabel: "Start Break",
    };
  }
  return {
    nextPhase: "focus",
    minutes: POMODORO_PRESETS.focus.minutes,
    actionLabel: "Start Focus",
  };
}

const CHIME_MAX_CYCLES = 3;
const CHIME_CYCLE_INTERVAL_MS = 2900;

let sharedAudioContext: AudioContext | null = null;
let activeChimeTimers: number[] = [];
let activeChimeStops: Array<() => void> = [];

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

export function getPomodoroChimeGainMultiplier(
  volume: PomodoroChimeVolume = "medium",
): number {
  switch (volume) {
    case "low":
      return 0.45;
    case "high":
      return 1.85;
    case "medium":
    default:
      return 1.0;
  }
}

function playSingleChimeCycle(
  ctx: AudioContext,
  volume: PomodoroChimeVolume = "medium",
): void {
  const now = ctx.currentTime;
  const gainMul = getPomodoroChimeGainMultiplier(volume);
  // Warm 3-note harmonic chord (C5 -> E5 -> G5) with soft attack/decay envelope.
  const notes = [
    { freq: 523.25, delay: 0.0, duration: 0.72, peak: 0.08 * gainMul },
    { freq: 659.25, delay: 0.14, duration: 0.82, peak: 0.072 * gainMul },
    { freq: 783.99, delay: 0.28, duration: 1.1, peak: 0.064 * gainMul },
  ];

  for (const note of notes) {
    const osc = ctx.createOscillator();
    const harmonic = ctx.createOscillator();
    const gain = ctx.createGain();
    const harmonicGain = ctx.createGain();

    osc.type = "sine";
    osc.frequency.setValueAtTime(note.freq, now + note.delay);

    harmonic.type = "triangle";
    harmonic.frequency.setValueAtTime(note.freq * 2, now + note.delay);

    gain.gain.setValueAtTime(0.0001, now + note.delay);
    gain.gain.linearRampToValueAtTime(note.peak, now + note.delay + 0.025);
    gain.gain.exponentialRampToValueAtTime(0.0001, now + note.delay + note.duration);

    harmonicGain.gain.setValueAtTime(0.0001, now + note.delay);
    harmonicGain.gain.linearRampToValueAtTime(note.peak * 0.22, now + note.delay + 0.02);
    harmonicGain.gain.exponentialRampToValueAtTime(0.0001, now + note.delay + note.duration * 0.7);

    osc.connect(gain);
    harmonic.connect(harmonicGain);
    harmonicGain.connect(gain);
    gain.connect(ctx.destination);

    osc.start(now + note.delay);
    harmonic.start(now + note.delay);
    osc.stop(now + note.delay + note.duration + 0.03);
    harmonic.stop(now + note.delay + note.duration + 0.03);

    const stopNode = () => {
      try {
        const t = ctx.currentTime;
        gain.gain.cancelScheduledValues(t);
        gain.gain.setTargetAtTime(0.0001, t, 0.015);
        osc.stop(t + 0.04);
        harmonic.stop(t + 0.04);
      } catch {
        // Ignore already-stopped nodes
      }
    };
    activeChimeStops.push(stopNode);
    osc.onended = () => {
      activeChimeStops = activeChimeStops.filter((fn) => fn !== stopNode);
    };
  }
}

/**
 * Immediately stops any active Pomodoro harmonic chime cycle and cancels queued repeats.
 */
export function stopCompletionChime(): void {
  if (typeof window !== "undefined") {
    for (const id of activeChimeTimers) {
      window.clearTimeout(id);
    }
  }
  activeChimeTimers = [];
  for (const stopFn of activeChimeStops) {
    stopFn();
  }
  activeChimeStops = [];
}

/**
 * Plays a gentle 3-note harmonic bell chime purely via Web Audio API.
 */
export function playCompletionChime(
  volume: PomodoroChimeVolume = "medium",
): void {
  const ctx = getAudioContext();
  if (!ctx) {
    return;
  }
  if (ctx.state === "suspended") {
    void ctx
      .resume()
      .then(() => playSingleChimeCycle(ctx, volume))
      .catch(() => {});
  } else {
    playSingleChimeCycle(ctx, volume);
  }
}

/**
 * Plays up to 3 gentle harmonic chime cycles (~8.5s total) then stops automatically,
 * or stops immediately when `stopCompletionChime()` is called.
 */
export function startCompletionChimeLoop(
  volume: PomodoroChimeVolume = "medium",
): void {
  stopCompletionChime();
  const ctx = getAudioContext();
  if (!ctx || typeof window === "undefined") {
    return;
  }

  const scheduleAll = () => {
    for (let cycle = 0; cycle < CHIME_MAX_CYCLES; cycle += 1) {
      if (cycle === 0) {
        playSingleChimeCycle(ctx, volume);
      } else {
        const timerId = window.setTimeout(() => {
          activeChimeTimers = activeChimeTimers.filter((id) => id !== timerId);
          playSingleChimeCycle(ctx, volume);
        }, cycle * CHIME_CYCLE_INTERVAL_MS);
        activeChimeTimers.push(timerId);
      }
    }
  };

  if (ctx.state === "suspended") {
    void ctx
      .resume()
      .then(scheduleAll)
      .catch(() => {});
  } else {
    scheduleAll();
  }
}

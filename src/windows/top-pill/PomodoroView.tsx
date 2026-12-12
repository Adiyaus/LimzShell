import { useState, type FormEvent } from "react";
import { Pause, Play, RotateCcw } from "lucide-react";
import type { PomodoroPhase, PomodoroState } from "@/types/ipc";
import {
  POMODORO_PRESETS,
  clampCustomMinutes,
  computeProgressRatio,
  formatDurationSecs,
} from "./pomodoro";

interface PomodoroViewProps {
  pomodoro: PomodoroState;
  onSelectPreset: (phase: Exclude<PomodoroPhase, "idle">, minutes: number) => void;
  onToggleRun: () => void;
  onReset: () => void;
  onCustomInputFocusChange: (focused: boolean) => void;
}

const PHASE_ACCENT: Record<PomodoroPhase, { bar: string; badge: string; label: string }> = {
  idle: {
    bar: "bg-sky-400",
    badge: "text-white/60",
    label: "Ready",
  },
  focus: {
    bar: "bg-rose-400",
    badge: "text-rose-300",
    label: "Focus",
  },
  shortBreak: {
    bar: "bg-emerald-400",
    badge: "text-emerald-300",
    label: "Short Break",
  },
  longBreak: {
    bar: "bg-sky-400",
    badge: "text-sky-300",
    label: "Long Break",
  },
};

export function PomodoroView({
  pomodoro,
  onSelectPreset,
  onToggleRun,
  onReset,
  onCustomInputFocusChange,
}: PomodoroViewProps) {
  const [customInput, setCustomInput] = useState("");
  const accent = PHASE_ACCENT[pomodoro.phase];
  const progressPct = Math.round(
    computeProgressRatio(pomodoro.remainingSecs, pomodoro.totalSecs) * 1000,
  ) / 10;

  const applyCustomMinutes = (event: FormEvent) => {
    event.preventDefault();
    const mins = clampCustomMinutes(customInput);
    if (mins === null) {
      return;
    }
    const targetPhase = pomodoro.phase === "idle" ? "focus" : pomodoro.phase;
    onSelectPreset(targetPhase, mins);
    setCustomInput("");
  };

  return (
    <div className="flex flex-col gap-2.5">
      <div className="flex items-baseline justify-between">
        <div>
          <span className={`text-[10px] font-semibold uppercase tracking-wider ${accent.badge}`}>
            {accent.label}
          </span>
          <div className="text-2xl font-semibold tracking-tight text-white tabular-nums">
            {formatDurationSecs(pomodoro.remainingSecs)}
          </div>
        </div>

        <div className="flex items-center gap-1.5">
          <button
            type="button"
            onClick={onToggleRun}
            aria-label={pomodoro.isRunning ? "Pause timer" : "Start timer"}
            className="flex h-8 items-center gap-1.5 rounded-full bg-white px-3 text-xs font-semibold text-slate-950 transition hover:bg-white/90 active:scale-95"
          >
            {pomodoro.isRunning ? (
              <>
                <Pause className="h-3.5 w-3.5 fill-current" />
                <span>Pause</span>
              </>
            ) : (
              <>
                <Play className="h-3.5 w-3.5 fill-current" />
                <span>Start</span>
              </>
            )}
          </button>

          <button
            type="button"
            onClick={onReset}
            aria-label="Reset timer"
            className="oled-interactive flex h-8 w-8 cursor-pointer items-center justify-center rounded-full text-white/75 transition-transform hover:text-white active:scale-95"
          >
            <RotateCcw className="h-3.5 w-3.5" />
          </button>
        </div>
      </div>

      <div className="h-1 w-full overflow-hidden rounded-full bg-[#18181b]">
        <div
          className={`h-full w-full origin-left rounded-full transition-transform duration-300 ease-out ${accent.bar}`}
          style={{
            transform: `scaleX(${Math.min(1, Math.max(0, progressPct / 100))})`,
            willChange: "transform",
          }}
        />
      </div>

      <div className="flex items-center justify-between gap-1.5">
        <div className="flex items-center gap-1">
          {Object.values(POMODORO_PRESETS).map((preset) => {
            const isSelected =
              pomodoro.phase === preset.phase &&
              pomodoro.totalSecs === preset.minutes * 60;
            return (
              <button
                key={preset.phase}
                type="button"
                onClick={() => onSelectPreset(preset.phase, preset.minutes)}
                className={`cursor-pointer rounded-lg border px-2 py-1 text-[10px] font-medium transition-colors ${
                  isSelected
                    ? "border-white/25 bg-[#1f1f26] text-white"
                    : "border-white/10 bg-[#111114] text-white/65 hover:bg-[#1a1a20] hover:text-white"
                }`}
              >
                {preset.shortLabel} {preset.phase === "focus" ? "Focus" : preset.phase === "shortBreak" ? "Break" : "Long"}
              </button>
            );
          })}
        </div>

        <form onSubmit={applyCustomMinutes} className="flex items-center gap-1">
          <input
            type="number"
            min={1}
            max={180}
            inputMode="numeric"
            placeholder="min"
            value={customInput}
            onChange={(e) => setCustomInput(e.target.value)}
            onFocus={() => onCustomInputFocusChange(true)}
            onBlur={() => onCustomInputFocusChange(false)}
            aria-label="Custom minutes"
            className="h-6 w-12 rounded-lg border border-white/12 bg-[#111114] px-1.5 text-center text-[11px] text-white placeholder:text-white/35 focus:border-white/30 focus:outline-none tabular-nums"
          />
          <button
            type="submit"
            className="oled-interactive h-6 cursor-pointer rounded-lg px-2 text-[10px] font-medium text-white/85"
          >
            Set
          </button>
        </form>
      </div>
    </div>
  );
}

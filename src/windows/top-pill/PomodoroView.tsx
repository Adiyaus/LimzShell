import { motion } from "framer-motion";
import { Coffee, Minus, Pause, Play, Plus, RotateCcw, Target, Timer } from "lucide-react";
import type { PomodoroPhase, PomodoroState } from "@/types/ipc";
import {
  POMODORO_PRESETS,
  computeProgressRatio,
  formatDurationSecs,
} from "./pomodoro";

interface PomodoroViewProps {
  pomodoro: PomodoroState;
  onSelectPreset: (phase: Exclude<PomodoroPhase, "idle">, minutes: number) => void;
  onToggleRun: () => void;
  onReset: () => void;
}

const MICRO_SPRING = {
  type: "spring",
  stiffness: 520,
  damping: 26,
  mass: 0.6,
} as const;

const PHASE_SUBTITLES: Record<PomodoroPhase, string> = {
  idle: "Focus time",
  focus: "Focus time",
  shortBreak: "Short break",
  longBreak: "Long break",
};

export function PomodoroView({
  pomodoro,
  onSelectPreset,
  onToggleRun,
  onReset,
}: PomodoroViewProps) {
  const isBreak = pomodoro.phase === "shortBreak" || pomodoro.phase === "longBreak";
  const ringColor = isBreak ? "#22C55E" : "#FF4D5A";
  const ringGlow = isBreak
    ? "drop-shadow(0 0 12px rgba(34,197,94,0.42))"
    : "drop-shadow(0 0 12px rgba(255,77,90,0.45))";

  const elapsedRatio = computeProgressRatio(pomodoro.remainingSecs, pomodoro.totalSecs);
  const remainingRatio =
    pomodoro.totalSecs > 0 ? Math.min(1, Math.max(0, 1 - elapsedRatio)) : 1;

  const radius = 34;
  const circumference = 2 * Math.PI * radius;
  const strokeDashoffset = circumference * (1 - remainingRatio);
  const activeMinutes = Math.max(1, Math.round(pomodoro.totalSecs / 60));
  const activePhase: Exclude<PomodoroPhase, "idle"> =
    pomodoro.phase === "idle" ? "focus" : pomodoro.phase;

  const handleCyclePhase = () => {
    if (pomodoro.phase === "idle" || pomodoro.phase === "focus") {
      onSelectPreset("shortBreak", POMODORO_PRESETS.shortBreak.minutes);
    } else if (pomodoro.phase === "shortBreak") {
      onSelectPreset("longBreak", POMODORO_PRESETS.longBreak.minutes);
    } else {
      onSelectPreset("focus", POMODORO_PRESETS.focus.minutes);
    }
  };

  const handleAdjustMinutes = (delta: -1 | 1) => {
    const step = activeMinutes <= 10 && delta < 0 ? 1 : activeMinutes < 10 && delta > 0 ? 1 : 5;
    const nextMins = Math.min(180, Math.max(1, activeMinutes + delta * step));
    onSelectPreset(activePhase, nextMins);
  };

  return (
    <div className="flex items-center justify-between gap-3 px-0.5 py-0.5">
      {/* Left: Large Circular Progress Ring */}
      <div className="relative flex h-[84px] w-[84px] shrink-0 items-center justify-center">
        <svg
          width={84}
          height={84}
          viewBox="0 0 84 84"
          className="-rotate-90 overflow-visible"
          aria-hidden="true"
        >
          <circle
            cx="42"
            cy="42"
            r={radius}
            fill="none"
            stroke="rgba(255,255,255,0.08)"
            strokeWidth="5.5"
          />
          <circle
            cx="42"
            cy="42"
            r={radius}
            fill="none"
            stroke={ringColor}
            strokeWidth="5.5"
            strokeLinecap="round"
            strokeDasharray={circumference}
            strokeDashoffset={strokeDashoffset}
            style={{
              filter: ringGlow,
              transition: "stroke-dashoffset 0.35s cubic-bezier(0.22, 1, 0.36, 1), stroke 0.25s ease",
            }}
          />
        </svg>
        <div className="pointer-events-none absolute inset-0 flex items-center justify-center">
          <Timer className="h-6 w-6 text-white" strokeWidth={2.1} />
        </div>
      </div>

      {/* Right: Center-aligned Countdown (+ right-offset Reset), Status & 3 Action Capsules */}
      <div className="flex min-w-0 flex-1 flex-col items-center justify-center gap-1.5 text-center">
        <div className="relative inline-flex items-center justify-center">
          <span className="text-[33px] leading-none font-bold tracking-tight text-white tabular-nums">
            {formatDurationSecs(pomodoro.remainingSecs)}
          </span>
          <motion.button
            type="button"
            onClick={onReset}
            whileHover={{ scale: 1.04 }}
            whileTap={{ scale: 0.94 }}
            transition={MICRO_SPRING}
            aria-label="Reset timer"
            title="Reset timer"
            className="absolute inset-y-0 left-full my-auto ml-2.5 flex h-7 w-7 cursor-pointer items-center justify-center rounded-full border border-white/10 bg-[#1A1A1E] text-white/75 transition-colors hover:border-white/20 hover:bg-[#232329] hover:text-white"
          >
            <RotateCcw className="h-3.5 w-3.5" />
          </motion.button>
        </div>

        <div className="flex items-center justify-center gap-2">
          <button
            type="button"
            onClick={handleCyclePhase}
            title="Click to cycle Focus / Short break / Long break"
            className="cursor-pointer text-center text-[11.5px] font-medium text-white/55 transition-colors hover:text-white/85"
          >
            {PHASE_SUBTITLES[pomodoro.phase]}
          </button>

          <div className="flex items-center gap-1 rounded-full border border-white/8 bg-[#121215] px-1 py-0.5">
            <motion.button
              type="button"
              onClick={() => handleAdjustMinutes(-1)}
              whileHover={{ scale: 1.04 }}
              whileTap={{ scale: 0.94 }}
              transition={MICRO_SPRING}
              aria-label="Decrease minutes"
              className="flex h-4 w-4 cursor-pointer items-center justify-center rounded-full text-white/55 hover:bg-white/10 hover:text-white"
            >
              <Minus className="h-2.5 w-2.5" />
            </motion.button>
            <span className="min-w-[24px] text-center text-[10px] font-medium text-white/65 tabular-nums">
              {activeMinutes}m
            </span>
            <motion.button
              type="button"
              onClick={() => handleAdjustMinutes(1)}
              whileHover={{ scale: 1.04 }}
              whileTap={{ scale: 0.94 }}
              transition={MICRO_SPRING}
              aria-label="Increase minutes"
              className="flex h-4 w-4 cursor-pointer items-center justify-center rounded-full text-white/55 hover:bg-white/10 hover:text-white"
            >
              <Plus className="h-2.5 w-2.5" />
            </motion.button>
          </div>
        </div>

        <div className="mt-1 grid w-full max-w-[244px] grid-cols-[1fr_auto_1fr] items-center gap-1.5">
          <motion.button
            type="button"
            onClick={() => onSelectPreset("shortBreak", POMODORO_PRESETS.shortBreak.minutes)}
            whileHover={{ scale: 1.04 }}
            whileTap={{ scale: 0.94 }}
            transition={MICRO_SPRING}
            className={`flex h-8 w-full cursor-pointer items-center justify-center gap-1 rounded-full border px-2 text-[10.5px] font-medium whitespace-nowrap transition-colors ${
              isBreak
                ? "border-[#22C55E]/40 bg-[#122619] text-emerald-300"
                : "border-white/10 bg-[#1A1A1E] text-white/80 hover:border-white/20 hover:bg-[#232329] hover:text-white"
            }`}
          >
            <Coffee className="h-3 w-3 shrink-0" />
            <span>Short Break</span>
          </motion.button>

          <motion.button
            type="button"
            onClick={onToggleRun}
            whileHover={{ scale: 1.04 }}
            whileTap={{ scale: 0.94 }}
            transition={MICRO_SPRING}
            aria-label={pomodoro.isRunning ? "Pause timer" : "Start timer"}
            className="flex h-8 min-w-[46px] cursor-pointer items-center justify-center rounded-full bg-[#FF4D5A] px-3.5 text-white shadow-[0_4px_14px_rgba(255,77,90,0.36)] transition-shadow hover:shadow-[0_4px_18px_rgba(255,77,90,0.58)]"
          >
            {pomodoro.isRunning ? (
              <Pause className="h-3.5 w-3.5 fill-current" />
            ) : (
              <Play className="ml-0.5 h-3.5 w-3.5 fill-current" />
            )}
          </motion.button>

          <motion.button
            type="button"
            onClick={() => onSelectPreset("focus", POMODORO_PRESETS.focus.minutes)}
            whileHover={{ scale: 1.04 }}
            whileTap={{ scale: 0.94 }}
            transition={MICRO_SPRING}
            className={`flex h-8 w-full cursor-pointer items-center justify-center gap-1 rounded-full border px-2 text-[10.5px] font-medium whitespace-nowrap transition-colors ${
              pomodoro.phase === "focus"
                ? "border-[#FF4D5A]/45 bg-[#291317] text-rose-200"
                : "border-white/10 bg-[#1A1A1E] text-white/80 hover:border-white/20 hover:bg-[#232329] hover:text-white"
            }`}
          >
            <Target className="h-3 w-3 shrink-0" />
            <span>Focus Time</span>
          </motion.button>
        </div>
      </div>
    </div>
  );
}

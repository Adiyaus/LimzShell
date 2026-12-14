import { motion } from "framer-motion";
import {
  IconCoffee,
  IconMinus,
  IconPause,
  IconPlay,
  IconPlus,
  IconReset,
  IconTarget,
  IconTimer,
} from "@/components/icons/ShellIcons";
import type { PomodoroPhase, PomodoroState } from "@/types/ipc";
import {
  POMODORO_PRESETS,
  computeProgressRatio,
  formatDurationSecs,
} from "../pomodoro";

interface PomodoroViewProps {
  pomodoro: PomodoroState;
  onSelectPreset: (phase: Exclude<PomodoroPhase, "idle">, minutes: number) => void;
  onToggleRun: () => void;
  onReset: () => void;
}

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
  const ringColor = isBreak ? "#FBBF24" : "#34D399";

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
    <div className="flex items-center justify-between gap-3 pt-0.5">
      <div className="relative flex h-[82px] w-[82px] shrink-0 items-center justify-center">
        <svg
          width={82}
          height={82}
          viewBox="0 0 82 82"
          className="-rotate-90"
          aria-hidden="true"
        >
          <circle
            cx="41"
            cy="41"
            r={radius}
            fill="none"
            stroke="rgba(255,255,255,0.08)"
            strokeWidth="4.5"
          />
          <circle
            cx="41"
            cy="41"
            r={radius}
            fill="none"
            stroke={ringColor}
            strokeWidth="4.5"
            strokeLinecap="round"
            strokeDasharray={circumference}
            strokeDashoffset={strokeDashoffset}
            style={{
              transition:
                "stroke-dashoffset 280ms cubic-bezier(0.22, 1, 0.36, 1), stroke 180ms ease",
            }}
          />
        </svg>
        <div className="pointer-events-none absolute inset-0 flex items-center justify-center">
          <IconTimer
            active={pomodoro.isRunning}
            glowColor={isBreak ? "rgba(251, 191, 36, 0.45)" : "rgba(52, 211, 153, 0.45)"}
            className={`h-5 w-5 ${
              pomodoro.isRunning
                ? isBreak
                  ? "text-[#FBBF24]"
                  : "text-[#34D399]"
                : "text-[#949BA8]"
            }`}
          />
        </div>
      </div>

      <div className="flex min-w-0 flex-1 flex-col items-center justify-center gap-1.5 text-center">
        <div className="relative inline-flex items-center justify-center">
          <span className="text-[32px] leading-none font-semibold tracking-[-0.025em] text-[#F8FAFC] tabular-nums">
            {formatDurationSecs(pomodoro.remainingSecs)}
          </span>
          <motion.button
            type="button"
            whileTap={{ scale: 0.95 }}
            onClick={onReset}
            aria-label="Reset timer"
            title="Reset timer"
            className="ui-transition absolute inset-y-0 left-full my-auto ml-2 flex h-7 w-7 items-center justify-center rounded-[10px] text-[#949BA8] hover:bg-white/[0.06] hover:text-[#F8FAFC]"
          >
            <IconReset className="h-[16px] w-[16px]" />
          </motion.button>
        </div>

        <div className="flex items-center justify-center gap-2">
          <button
            type="button"
            onClick={handleCyclePhase}
            title="Cycle Focus, Short break, and Long break"
            className="ui-transition text-[13px] font-medium text-[#949BA8] hover:text-[#F8FAFC]"
          >
            {PHASE_SUBTITLES[pomodoro.phase]}
          </button>

          <span className="h-3.5 w-px bg-white/[0.09]" aria-hidden="true" />

          <div className="flex items-center gap-1">
            <motion.button
              type="button"
              whileTap={{ scale: 0.95 }}
              onClick={() => handleAdjustMinutes(-1)}
              aria-label="Decrease minutes"
              title="Decrease minutes"
              className="ui-transition flex h-6 w-6 items-center justify-center rounded-[8px] text-[#949BA8] hover:bg-white/[0.06] hover:text-[#F8FAFC]"
            >
              <IconMinus className="h-3.5 w-3.5" />
            </motion.button>
            <span className="min-w-[30px] text-center text-[12.5px] font-medium text-[#CBD5E1] tabular-nums">
              {activeMinutes}m
            </span>
            <motion.button
              type="button"
              whileTap={{ scale: 0.95 }}
              onClick={() => handleAdjustMinutes(1)}
              aria-label="Increase minutes"
              title="Increase minutes"
              className="ui-transition flex h-6 w-6 items-center justify-center rounded-[8px] text-[#949BA8] hover:bg-white/[0.06] hover:text-[#F8FAFC]"
            >
              <IconPlus className="h-3.5 w-3.5" />
            </motion.button>
          </div>
        </div>

        <div className="mt-0.5 grid w-full max-w-[292px] grid-cols-[1fr_auto_1fr] items-center gap-1.5">
          <motion.button
            type="button"
            whileTap={{ scale: 0.95 }}
            onClick={() => onSelectPreset("shortBreak", POMODORO_PRESETS.shortBreak.minutes)}
            className={`ui-transition relative flex h-8.5 w-full items-center justify-center gap-1.5 rounded-[10px] px-2 text-[12.5px] font-medium whitespace-nowrap ${
              isBreak
                ? "text-[#F8FAFC]"
                : "text-[#949BA8] hover:bg-white/[0.06] hover:text-[#F8FAFC]"
            }`}
          >
            {isBreak && (
              <motion.span
                layoutId="pomodoro-preset-active"
                transition={{ type: "spring", stiffness: 420, damping: 32 }}
                className="surface-selected pointer-events-none absolute inset-0 rounded-[10px]"
              />
            )}
            <IconCoffee
              active={isBreak}
              glowColor="rgba(251, 191, 36, 0.45)"
              className={`relative z-10 h-4 w-4 shrink-0 ${isBreak ? "text-[#FBBF24]" : ""}`}
            />
            <span className="relative z-10">Short Break</span>
          </motion.button>

          <motion.button
            type="button"
            whileTap={{ scale: 0.95 }}
            onClick={onToggleRun}
            aria-label={pomodoro.isRunning ? "Pause timer" : "Start timer"}
            title={pomodoro.isRunning ? "Pause timer" : "Start timer"}
            className={`ui-transition flex h-8.5 min-w-[54px] items-center justify-center rounded-[12px] px-3.5 font-semibold text-[#040507] hover:brightness-105 ${
              isBreak ? "bg-[#FBBF24]" : "bg-[#34D399]"
            }`}
          >
            {pomodoro.isRunning ? (
              <IconPause className="h-[17px] w-[17px]" />
            ) : (
              <IconPlay className="ml-0.5 h-[17px] w-[17px]" />
            )}
          </motion.button>

          <motion.button
            type="button"
            whileTap={{ scale: 0.95 }}
            onClick={() => onSelectPreset("focus", POMODORO_PRESETS.focus.minutes)}
            className={`ui-transition relative flex h-8.5 w-full items-center justify-center gap-1.5 rounded-[10px] px-2 text-[12.5px] font-medium whitespace-nowrap ${
              pomodoro.phase === "focus"
                ? "text-[#F8FAFC]"
                : "text-[#949BA8] hover:bg-white/[0.06] hover:text-[#F8FAFC]"
            }`}
          >
            {pomodoro.phase === "focus" && (
              <motion.span
                layoutId="pomodoro-preset-active"
                transition={{ type: "spring", stiffness: 420, damping: 32 }}
                className="surface-selected pointer-events-none absolute inset-0 rounded-[10px]"
              />
            )}
            <IconTarget
              active={pomodoro.phase === "focus"}
              glowColor="rgba(52, 211, 153, 0.45)"
              className={`relative z-10 h-4 w-4 shrink-0 ${
                pomodoro.phase === "focus" ? "text-[#34D399]" : ""
              }`}
            />
            <span className="relative z-10">Focus Time</span>
          </motion.button>
        </div>
      </div>
    </div>
  );
}

import type { RefObject } from "react";
import { motion, type Transition } from "framer-motion";
import {
  IconBatteryWarning,
  IconBell,
  IconBluetooth,
  IconCheckCircle,
  IconCoffee,
  IconMic,
  IconMicOff,
  IconPlay,
  IconReset,
  IconSun,
  IconTimer,
  IconUploadCloud,
  IconVolumeHigh,
  IconVolumeLow,
  IconVolumeMid,
  IconVolumeMute,
  IconX,
} from "@/components/icons/ShellIcons";
import type { ShellNotification } from "@/types/ipc";
import { resolveNextPomodoroSession } from "../pomodoro";
import type {
  HardwareHudState,
  PillToastPayload,
  PomodoroAlertState,
} from "../topPillStateMachine";

function HardwareHudIcon({
  kind,
  level,
  muted,
}: {
  kind: "volume" | "brightness" | "mic";
  level: number;
  muted: boolean;
}) {
  if (kind === "mic") {
    return muted ? (
      <IconMicOff
        active
        glowColor="var(--semantic-crimson-border)"
        className="h-5 w-5 shrink-0 text-[var(--semantic-crimson)]"
      />
    ) : (
      <IconMic
        active
        className="h-5 w-5 shrink-0 text-[var(--accent-primary)]"
      />
    );
  }
  if (kind === "brightness") {
    return (
      <IconSun
        active
        glowColor="var(--semantic-amber-border)"
        className="h-5 w-5 shrink-0 text-[var(--semantic-amber)]"
      />
    );
  }
  if (muted || level === 0) {
    return (
      <IconVolumeMute
        active
        glowColor="var(--semantic-crimson-border)"
        className="h-5 w-5 shrink-0 text-[var(--semantic-crimson)]"
      />
    );
  }
  if (level <= 33) {
    return <IconVolumeLow active className="h-5 w-5 shrink-0 text-[var(--shell-text-primary)]" />;
  }
  if (level <= 66) {
    return <IconVolumeMid active className="h-5 w-5 shrink-0 text-[var(--shell-text-primary)]" />;
  }
  return <IconVolumeHigh active className="h-5 w-5 shrink-0 text-[var(--shell-text-primary)]" />;
}

export function TopPillDragDropContent({
  dragHoverCount,
}: {
  dragHoverCount: number;
}) {
  return (
    <>
      <IconUploadCloud active className="h-5 w-5 shrink-0 text-[var(--accent-primary)]" />
      <div className="text-left">
        <p className="text-[14px] font-semibold tracking-[-0.015em] text-[var(--shell-text-primary)]">
          Drop to File Stash
        </p>
        <p className="text-[12.5px] text-[var(--shell-text-body)] tabular-nums">
          {dragHoverCount > 1
            ? `${dragHoverCount} items ready to stage`
            : "Originals remain in source folder"}
        </p>
      </div>
    </>
  );
}

export function TopPillPomodoroAlertContent({
  alert,
  onStartNext,
  onDismiss,
}: {
  alert: PomodoroAlertState;
  onStartNext: () => void;
  onDismiss: () => void;
}) {
  const nextSession = resolveNextPomodoroSession(
    alert.finishedPhase,
    alert.completedSessions,
  );
  const isBreakFinished =
    alert.finishedPhase === "shortBreak" || alert.finishedPhase === "longBreak";

  return (
    <>
      <div className="flex min-w-0 items-center gap-2.5">
        {isBreakFinished ? (
          <IconCheckCircle
            active
            glowColor="var(--semantic-emerald-border)"
            className="h-5 w-5 shrink-0 text-[var(--semantic-emerald)]"
          />
        ) : (
          <IconCoffee
            active
            glowColor="var(--semantic-amber-border)"
            className="h-5 w-5 shrink-0 text-[var(--semantic-amber)]"
          />
        )}
        <div className="min-w-0">
          <p className="truncate text-[14px] font-semibold tracking-[-0.015em] text-[var(--shell-text-primary)]">
            {isBreakFinished ? "Break Finished" : "Focus Complete"}
          </p>
          <p className="truncate text-[13px] text-[var(--shell-text-secondary)] tabular-nums">
            {isBreakFinished
              ? "Ready for 25m focus"
              : `#${alert.completedSessions} · ${nextSession.minutes}m break`}
          </p>
        </div>
      </div>

      <div className="flex shrink-0 items-center gap-1.5">
        <motion.button
          type="button"
          whileTap={{ scale: 0.95 }}
          onClick={onStartNext}
          className={`ui-transition flex h-8 items-center gap-1.5 rounded-[var(--shell-radius-control)] px-3 text-[13px] font-semibold text-[var(--shell-on-accent)] hover:brightness-105 ${
            isBreakFinished ? "bg-[var(--semantic-emerald)]" : "bg-[var(--semantic-amber)]"
          }`}
        >
          <IconPlay className="h-3.5 w-3.5" />
          <span>{nextSession.actionLabel}</span>
        </motion.button>

        <motion.button
          type="button"
          whileTap={{ scale: 0.95 }}
          onClick={onDismiss}
          className="ui-transition h-8 rounded-[var(--shell-radius-control)] px-2.5 text-[13px] font-medium text-[var(--shell-text-secondary)] hover:bg-[var(--shell-hover-bg)] hover:text-[var(--shell-text-primary)]"
        >
          Dismiss
        </motion.button>
      </div>
    </>
  );
}

export function TopPillIncomingNotificationContent({
  notification,
  onDismiss,
}: {
  notification: ShellNotification;
  onDismiss: (id: string) => void;
}) {
  return (
    <>
      <div className="flex min-w-0 flex-1 items-start gap-3">
        <IconBell
          active={notification.source === "internal"}
          className={`mt-1 h-5 w-5 shrink-0 ${
            notification.source === "internal"
              ? "text-[var(--accent-primary)]"
              : "text-[var(--shell-text-primary)]"
          }`}
        />
        <div className="min-w-0 flex-1">
          <div className="flex items-center gap-1.5">
            <span className="truncate text-[12px] font-medium text-[var(--shell-text-secondary)]">
              {notification.appName}
            </span>
            <span className="text-[11.5px] text-[var(--shell-text-secondary)]">· now</span>
          </div>
          {notification.title && (
            <p className="truncate text-[14px] font-semibold tracking-[-0.015em] text-[var(--shell-text-primary)]">
              {notification.title}
            </p>
          )}
          {notification.body && (
            <p className="mt-0.5 line-clamp-2 text-[13px] leading-snug text-[var(--shell-text-body)]">
              {notification.body}
            </p>
          )}
        </div>
      </div>

      <motion.button
        type="button"
        whileTap={{ scale: 0.95 }}
        onClick={(e) => {
          e.stopPropagation();
          onDismiss(notification.id);
        }}
        aria-label="Dismiss incoming notification"
        title="Dismiss"
        className="ui-transition mt-0.5 flex h-7 w-7 shrink-0 items-center justify-center rounded-[var(--shell-radius-sm)] text-[var(--shell-text-secondary)] hover:bg-[var(--shell-hover-bg)] hover:text-[var(--shell-text-primary)]"
      >
        <IconX className="h-3.5 w-3.5" />
      </motion.button>
    </>
  );
}

export function TopPillHardwareHudContent({
  hud,
  progressBarTransition,
}: {
  hud: HardwareHudState;
  progressBarTransition: Transition;
}) {
  if (hud.kind === "mic") {
    return (
      <div className="flex w-full items-center justify-between gap-3">
        <div className="flex items-center gap-2.5">
          <HardwareHudIcon kind="mic" level={hud.level} muted={hud.muted} />
          <span className="text-[14px] font-semibold tracking-[-0.015em] text-[var(--shell-text-primary)]">
            {hud.muted ? "Mic Muted" : "Mic Live"}
          </span>
        </div>
        <span
          className={`text-[12.5px] font-semibold tracking-[-0.01em] ${
            hud.muted ? "text-[var(--semantic-crimson)]" : "text-[var(--semantic-emerald)]"
          }`}
        >
          {hud.muted ? "Off" : "On"}
        </span>
      </div>
    );
  }

  return (
    <>
      <HardwareHudIcon kind={hud.kind} level={hud.level} muted={hud.muted} />
      <div className="recessed-well h-[8px] flex-1 overflow-hidden rounded-full">
        <motion.div
          animate={{
            scaleX: hud.muted ? 0 : Math.min(1, Math.max(0, hud.level / 100)),
          }}
          transition={progressBarTransition}
          className={`h-full w-full origin-left rounded-full ${
            hud.kind === "brightness"
              ? "bg-[var(--shell-text-primary)]"
              : hud.muted
                ? "bg-[var(--semantic-crimson)]"
                : "bg-[var(--accent-primary)]"
          }`}
          style={{ willChange: "transform" }}
        />
      </div>
      <span className="w-[42px] shrink-0 text-right text-[13.5px] font-semibold tracking-[-0.015em] text-[var(--shell-text-primary)] tabular-nums">
        {hud.muted ? "Mute" : `${hud.level}%`}
      </span>
    </>
  );
}

export function TopPillSystemToastStrip({
  toastRef,
  systemToast,
  contentTransition,
}: {
  toastRef: RefObject<HTMLDivElement | null>;
  systemToast: PillToastPayload;
  contentTransition: Transition;
}) {
  return (
    <motion.div
      key={`toast-${systemToast.kind}-${systemToast.title}`}
      ref={toastRef}
      initial={{ opacity: 0, scale: 0.96, y: 4 }}
      animate={{ opacity: 1, scale: 1, y: 0 }}
      exit={{ opacity: 0, scale: 0.97, y: 2 }}
      transition={contentTransition}
      className="mt-2 flex w-full items-center justify-between gap-2.5 border-t border-[var(--shell-divider)] pt-2 pb-0.5"
    >
      <div className="flex min-w-0 items-center gap-2.5">
        {systemToast.kind === "low-battery" ? (
          <IconBatteryWarning active className="h-5 w-5 shrink-0 text-[var(--semantic-crimson)]" />
        ) : systemToast.kind === "emergency-restore" ? (
          <IconReset className="h-5 w-5 shrink-0 text-[var(--semantic-emerald)]" />
        ) : systemToast.kind === "pomodoro" ? (
          <IconTimer
            active
            glowColor="var(--semantic-emerald-border)"
            className="h-5 w-5 shrink-0 text-[var(--semantic-emerald)]"
          />
        ) : (
          <IconBluetooth active className="h-5 w-5 shrink-0 text-[var(--accent-primary)]" />
        )}
        <div className="min-w-0">
          <p className="truncate text-[14px] font-medium tracking-[-0.015em] text-[var(--shell-text-primary)]">
            {systemToast.title}
          </p>
          <p className="truncate text-[13px] text-[var(--shell-text-secondary)]">{systemToast.subtitle}</p>
        </div>
      </div>
      <span
        className={`shrink-0 text-[13px] font-semibold tabular-nums ${
          systemToast.kind === "low-battery"
            ? "text-[var(--semantic-crimson)]"
            : "text-[var(--semantic-emerald)]"
        }`}
      >
        {systemToast.badgeText ?? `${systemToast.percentage ?? 0}%`}
      </span>
    </motion.div>
  );
}

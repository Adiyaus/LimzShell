import { useCallback, useEffect, useRef, type Dispatch } from "react";
import { invoke } from "@tauri-apps/api/core";
import { useShellStore } from "@/stores/useShellStore";
import type { PomodoroPhase, StartPomodoroEvent } from "@/types/ipc";
import {
  computeRemainingFromEnd,
  resolveNextPomodoroSession,
  startCompletionChimeLoop,
  stopCompletionChime,
  warmUpAudioContext,
} from "../pomodoro";
import type { PillTabId } from "../topPillHelpers";
import type {
  PillToastPayload,
  PomodoroAlertState,
  TopPillMachineAction,
} from "../topPillStateMachine";

interface UsePomodoroTimerParams {
  pomodoroAlert: PomodoroAlertState | null;
  pomodoroChimeEnabled: boolean;
  dispatch: Dispatch<TopPillMachineAction>;
  selectTab: (nextTab: PillTabId, forcedDirection?: -1 | 1) => void;
  showLiveToast: (payload: PillToastPayload) => void;
}

export function usePomodoroTimer({
  pomodoroAlert,
  pomodoroChimeEnabled,
  dispatch,
  selectTab,
  showLiveToast,
}: UsePomodoroTimerParams) {
  const pomodoro = useShellStore((s) => s.pomodoro);
  const setPomodoro = useShellStore((s) => s.setPomodoro);
  const setPomodoroPreset = useShellStore((s) => s.setPomodoroPreset);
  const endAtMsRef = useRef<number | null>(null);

  useEffect(() => {
    if (!pomodoroChimeEnabled) {
      stopCompletionChime();
    }
  }, [pomodoroChimeEnabled]);

  useEffect(() => {
    return () => {
      stopCompletionChime();
    };
  }, []);

  // Countdown accuracy relies on target wall-clock timestamp rather than interval tick count.
  useEffect(() => {
    if (!pomodoro.isRunning) {
      endAtMsRef.current = null;
      return;
    }

    if (endAtMsRef.current === null) {
      const initialRemaining = useShellStore.getState().pomodoro.remainingSecs;
      endAtMsRef.current = Date.now() + initialRemaining * 1000;
    }

    const timer = window.setInterval(() => {
      const targetEnd = endAtMsRef.current;
      if (targetEnd === null) return;
      const nextRemaining = computeRemainingFromEnd(targetEnd, Date.now());

      if (nextRemaining <= 0) {
        endAtMsRef.current = null;
        const currentPomo = useShellStore.getState().pomodoro;
        const finishedPhase: Exclude<PomodoroPhase, "idle"> =
          currentPomo.phase === "idle" ? "focus" : currentPomo.phase;
        const nextCompleted =
          finishedPhase === "focus"
            ? currentPomo.completedSessions + 1
            : currentPomo.completedSessions;

        setPomodoro((prev) => ({
          ...prev,
          isRunning: false,
          remainingSecs: 0,
          completedSessions: nextCompleted,
        }));

        const { pomodoroChimeEnabled: chimeEnabled, pomodoroChimeVolume } =
          useShellStore.getState().customization;
        if (chimeEnabled) {
          startCompletionChimeLoop(pomodoroChimeVolume);
        }
        dispatch({
          type: "TRIGGER_POMODORO_ALERT",
          alert: {
            finishedPhase,
            completedSessions: nextCompleted,
            triggeredAtMs: Date.now(),
          },
        });

        void invoke("push_shell_notification", {
          appName: "Pomodoro",
          title:
            finishedPhase === "focus" ? "Focus Session Complete" : "Break Finished",
          body:
            finishedPhase === "focus"
              ? "Time for a break."
              : "Ready for the next focus session.",
          suppressBanner: true,
        }).catch(() => {});
      } else {
        setPomodoro((prev) =>
          prev.remainingSecs === nextRemaining
            ? prev
            : { ...prev, remainingSecs: nextRemaining },
        );
      }
    }, 250);

    return () => window.clearInterval(timer);
  }, [dispatch, pomodoro.isRunning, setPomodoro]);

  const handleStartPomodoroFromEvent = useCallback(
    (payload: StartPomodoroEvent) => {
      warmUpAudioContext();
      stopCompletionChime();
      dispatch({ type: "RESOLVE_POMODORO_ALERT" });
      const clampedMins = Math.min(180, Math.max(1, Math.round(payload.minutes || 25)));
      const totalSecs = clampedMins * 60;
      const shouldRun = payload.autoStart !== false;
      endAtMsRef.current = shouldRun ? Date.now() + totalSecs * 1000 : null;
      setPomodoro((prev) => ({
        ...prev,
        phase: "focus",
        isRunning: shouldRun,
        remainingSecs: totalSecs,
        totalSecs,
      }));
      selectTab("pomodoro");
      showLiveToast({
        kind: "pomodoro",
        title: "Focus Timer Started",
        subtitle: "Triggered via Search Launcher",
        badgeText: `${clampedMins}m`,
      });
    },
    [dispatch, selectTab, setPomodoro, showLiveToast],
  );

  const handleSelectPreset = useCallback(
    (phase: Exclude<PomodoroPhase, "idle">, minutes: number) => {
      stopCompletionChime();
      dispatch({ type: "RESOLVE_POMODORO_ALERT" });
      endAtMsRef.current = null;
      setPomodoroPreset(phase, minutes);
    },
    [dispatch, setPomodoroPreset],
  );

  const handleTogglePomodoro = useCallback(() => {
    warmUpAudioContext();
    stopCompletionChime();
    dispatch({ type: "RESOLVE_POMODORO_ALERT" });
    setPomodoro((prev) => {
      const nextPhase = prev.phase === "idle" ? "focus" : prev.phase;
      const resetWhenFinished = prev.remainingSecs <= 0 ? prev.totalSecs : prev.remainingSecs;
      const nextRunning = !prev.isRunning;
      endAtMsRef.current = nextRunning
        ? Date.now() + resetWhenFinished * 1000
        : null;
      return {
        ...prev,
        phase: nextPhase,
        remainingSecs: resetWhenFinished,
        isRunning: nextRunning,
      };
    });
  }, [dispatch, setPomodoro]);

  const handleResetPomodoro = useCallback(() => {
    stopCompletionChime();
    dispatch({ type: "RESOLVE_POMODORO_ALERT" });
    endAtMsRef.current = null;
    setPomodoro((prev) => {
      const alreadyAtStart = !prev.isRunning && prev.remainingSecs === prev.totalSecs;
      return {
        ...prev,
        phase: alreadyAtStart ? "idle" : prev.phase,
        isRunning: false,
        remainingSecs: prev.totalSecs,
      };
    });
  }, [dispatch, setPomodoro]);

  const handlePomodoroAlertStartNext = useCallback(() => {
    if (!pomodoroAlert) return;
    stopCompletionChime();
    warmUpAudioContext();
    const { nextPhase, minutes } = resolveNextPomodoroSession(
      pomodoroAlert.finishedPhase,
      pomodoroAlert.completedSessions,
    );
    const totalSecs = minutes * 60;
    endAtMsRef.current = Date.now() + totalSecs * 1000;
    setPomodoro((prev) => ({
      ...prev,
      phase: nextPhase,
      isRunning: true,
      remainingSecs: totalSecs,
      totalSecs,
    }));
    dispatch({ type: "RESOLVE_POMODORO_ALERT" });
  }, [dispatch, pomodoroAlert, setPomodoro]);

  const handlePomodoroAlertDismiss = useCallback(() => {
    stopCompletionChime();
    endAtMsRef.current = null;
    setPomodoro((prev) => ({
      ...prev,
      phase: "idle",
      isRunning: false,
      remainingSecs: 25 * 60,
      totalSecs: 25 * 60,
    }));
    dispatch({ type: "RESOLVE_POMODORO_ALERT" });
  }, [dispatch, setPomodoro]);

  return {
    handleStartPomodoroFromEvent,
    handleSelectPreset,
    handleTogglePomodoro,
    handleResetPomodoro,
    handlePomodoroAlertStartNext,
    handlePomodoroAlertDismiss,
  };
}

import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { AnimatePresence, motion } from "framer-motion";
import {
  Battery,
  BatteryWarning,
  Bluetooth,
  Clock,
  Disc3,
  FolderArchive,
  Music2,
  RotateCcw,
  Timer,
  UploadCloud,
} from "lucide-react";
import { GLASS_SPRING_TRANSITION, GlassSurface } from "@/components/glass/GlassSurface";
import { useShellStore } from "@/stores/useShellStore";
import {
  SHELL_EVENTS,
  type BatteryDevice,
  type EmergencyRestoreEvent,
  type FullscreenEvent,
  type MediaState,
  type PomodoroPhase,
  type StartPomodoroEvent,
  type StashItem,
} from "@/types/ipc";
import { BatteryView } from "./BatteryView";
import { MediaView } from "./MediaView";
import { PomodoroView } from "./PomodoroView";
import { StashView } from "./StashView";
import {
  computeProgressRatio,
  computeRemainingFromEnd,
  formatDurationSecs,
  playCompletionChime,
  warmUpAudioContext,
} from "./pomodoro";
import {
  createEmergencyRestoreToast,
  detectBatteryToastEvent,
  type PillToastPayload,
} from "./topPillHelpers";

const WINDOW_PAD_X = 20;
const WINDOW_PAD_Y = 20;
const EXPANDED_PILL_WIDTH = 368;
const EXPANDED_MIN_HEIGHT = 196;
const DROP_ZONE_WIDTH = 296;
const DROP_ZONE_HEIGHT = 86;
const HOVER_CLOSE_DEBOUNCE_MS = 220;
const COLLAPSE_RESIZE_SETTLE_MS = 260;
const TOAST_DURATION_MS = 3500;

function formatClock(date: Date): string {
  return date.toLocaleTimeString([], {
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
    hour12: false,
  });
}

function formatDate(date: Date): string {
  return date.toLocaleDateString([], {
    weekday: "short",
    day: "2-digit",
    month: "short",
  });
}

function AudioVisualizer() {
  return (
    <span className="flex h-3 items-end gap-0.5" aria-hidden="true">
      {[0, 0.16, 0.32].map((delay, idx) => (
        <motion.span
          key={idx}
          className="h-3 w-0.5 origin-bottom rounded-full bg-emerald-400"
          style={{ willChange: "transform" }}
          animate={{ scaleY: [0.3, 1, 0.45, 0.85, 0.3] }}
          transition={{
            duration: 1.1,
            repeat: Number.POSITIVE_INFINITY,
            ease: "easeInOut",
            delay,
          }}
        />
      ))}
    </span>
  );
}

function MiniProgressRing({
  ratio,
  phase,
}: {
  ratio: number;
  phase: PomodoroPhase;
}) {
  const radius = 5.5;
  const circumference = 2 * Math.PI * radius;
  const offset = circumference * (1 - Math.min(1, Math.max(0, ratio)));
  const strokeClass =
    phase === "focus"
      ? "stroke-rose-400"
      : phase === "shortBreak"
        ? "stroke-emerald-400"
        : "stroke-sky-400";

  return (
    <svg className="h-3.5 w-3.5 -rotate-90" viewBox="0 0 16 16" aria-hidden="true">
      <circle
        cx="8"
        cy="8"
        r={radius}
        fill="none"
        stroke="rgba(255,255,255,0.16)"
        strokeWidth="2"
      />
      <circle
        cx="8"
        cy="8"
        r={radius}
        fill="none"
        strokeWidth="2"
        strokeLinecap="round"
        strokeDasharray={circumference}
        strokeDashoffset={offset}
        className={strokeClass}
      />
    </svg>
  );
}

export function TopPillApp() {
  const [now, setNow] = useState<Date>(() => new Date());
  const [isCustomInputFocused, setIsCustomInputFocused] = useState(false);
  const [isDragHovering, setIsDragHovering] = useState(false);
  const [dragHoverCount, setDragHoverCount] = useState(0);
  const [activeToast, setActiveToast] = useState<PillToastPayload | null>(null);

  const {
    isFullscreenHidden,
    isPillExpanded,
    activePillTab,
    media,
    pomodoro,
    stashItems,
    batteryDevices,
    setFullscreenHidden,
    setPillExpanded,
    setActivePillTab,
    setMedia,
    setStashItems,
    setBatteryDevices,
    setPomodoro,
    setPomodoroPreset,
  } = useShellStore();

  const pillRef = useRef<HTMLDivElement | null>(null);
  const closeTimerRef = useRef<number | null>(null);
  const shrinkTimerRef = useRef<number | null>(null);
  const toastTimerRef = useRef<number | null>(null);
  const endAtMsRef = useRef<number | null>(null);
  const openedAtRef = useRef<number>(0);
  const isDraggingOutRef = useRef(false);
  const prevBatteryRef = useRef<BatteryDevice[]>([]);
  const hadBatterySnapshotRef = useRef(false);

  const syncWindowBounds = useCallback((width: number, height: number) => {
    void invoke("set_top_pill_bounds", {
      width: Math.ceil(width) + WINDOW_PAD_X,
      height: Math.ceil(height) + WINDOW_PAD_Y,
    }).catch(() => {});
  }, []);

  const showLiveToast = useCallback((payload: PillToastPayload) => {
    setActiveToast(payload);
    if (toastTimerRef.current !== null) {
      window.clearTimeout(toastTimerRef.current);
    }
    toastTimerRef.current = window.setTimeout(() => {
      toastTimerRef.current = null;
      setActiveToast(null);
    }, TOAST_DURATION_MS);
  }, []);

  const applyBatterySnapshot = useCallback(
    (devices: BatteryDevice[]) => {
      const toast = detectBatteryToastEvent(
        prevBatteryRef.current,
        devices,
        hadBatterySnapshotRef.current,
      );
      prevBatteryRef.current = devices;
      hadBatterySnapshotRef.current = true;
      setBatteryDevices(devices);
      if (toast) {
        showLiveToast(toast);
      }
    },
    [setBatteryDevices, showLiveToast],
  );

  // Clock tick (1s)
  useEffect(() => {
    const timer = window.setInterval(() => {
      setNow(new Date());
    }, 1000);
    return () => window.clearInterval(timer);
  }, []);

  // Backend IPC hydration & event listeners (media, fullscreen, stash, battery)
  useEffect(() => {
    let active = true;
    const unlisteners: Array<() => void> = [];

    void invoke<MediaState>("get_current_media")
      .then((initial) => {
        if (active) setMedia(initial);
      })
      .catch(() => {});

    void invoke<FullscreenEvent>("get_fullscreen_state")
      .then((initial) => {
        if (active) setFullscreenHidden(initial.isFullscreen);
      })
      .catch(() => {});

    void invoke<StashItem[]>("get_stash_items")
      .then((initial) => {
        if (active) setStashItems(initial);
      })
      .catch(() => {});

    void invoke<BatteryDevice[]>("get_battery_devices")
      .then((initial) => {
        if (active) applyBatterySnapshot(initial);
      })
      .catch(() => {});

    const register = <T,>(eventName: string, handler: (payload: T) => void) => {
      void listen<T>(eventName, (event) => {
        if (active) handler(event.payload);
      })
        .then((unlisten) => {
          if (active) unlisteners.push(unlisten);
          else unlisten();
        })
        .catch(() => {});
    };

    register<MediaState>(SHELL_EVENTS.MEDIA_CHANGED, setMedia);
    register<StashItem[]>(SHELL_EVENTS.STASH_UPDATED, setStashItems);
    register<BatteryDevice[]>(SHELL_EVENTS.BATTERY_UPDATED, applyBatterySnapshot);
    register<EmergencyRestoreEvent>(SHELL_EVENTS.EMERGENCY_RESTORE_TRIGGERED, (payload) => {
      setPillExpanded(false);
      showLiveToast(createEmergencyRestoreToast(payload.message));
    });
    register<StartPomodoroEvent>(SHELL_EVENTS.START_POMODORO, (payload) => {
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
      setActivePillTab("pomodoro");
      showLiveToast({
        kind: "pomodoro",
        title: "Focus Timer Started",
        subtitle: "Triggered via Search Launcher",
        badgeText: `${clampedMins}m`,
      });
    });
    register<FullscreenEvent>(SHELL_EVENTS.FULLSCREEN_CHANGED, (payload) => {
      const hidden = payload.isFullscreen;
      setFullscreenHidden(hidden);
      if (hidden) {
        setPillExpanded(false);
        setIsCustomInputFocused(false);
        setIsDragHovering(false);
      }
    });

    // Native OS drag-in listener from Explorer onto Top Pill
    void getCurrentWebview()
      .onDragDropEvent((event) => {
        if (!active || useShellStore.getState().isFullscreenHidden) return;
        const payload = event.payload;
        if (payload.type === "enter") {
          setIsDragHovering(true);
          setDragHoverCount(payload.paths.length);
        } else if (payload.type === "over") {
          setIsDragHovering(true);
        } else if (payload.type === "leave") {
          setIsDragHovering(false);
          setDragHoverCount(0);
        } else if (payload.type === "drop") {
          setIsDragHovering(false);
          setDragHoverCount(0);
          const droppedPaths = payload.paths;
          if (droppedPaths.length > 0) {
            void Promise.allSettled(
              droppedPaths.map((path) => invoke<StashItem>("add_stash_item", { path })),
            ).then(() => invoke<StashItem[]>("get_stash_items"))
              .then((fresh) => {
                if (!active) return;
                setStashItems(fresh);
                setActivePillTab("stash");
                setPillExpanded(true);
              })
              .catch(() => {});
          }
        }
      })
      .then((unlisten) => {
        if (active) unlisteners.push(unlisten);
        else unlisten();
      })
      .catch(() => {});

    return () => {
      active = false;
      for (const unlisten of unlisteners) {
        unlisten();
      }
    };
  }, [
    applyBatterySnapshot,
    setActivePillTab,
    setFullscreenHidden,
    setMedia,
    setPillExpanded,
    setPomodoro,
    setStashItems,
    showLiveToast,
  ]);

  // Pomodoro accurate countdown loop driven by target end timestamp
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
        setPomodoro((prev) => ({
          ...prev,
          isRunning: false,
          remainingSecs: 0,
          completedSessions:
            prev.phase === "focus"
              ? prev.completedSessions + 1
              : prev.completedSessions,
        }));
        playCompletionChime();
      } else {
        setPomodoro((prev) =>
          prev.remainingSecs === nextRemaining
            ? prev
            : { ...prev, remainingSecs: nextRemaining },
        );
      }
    }, 250);

    return () => window.clearInterval(timer);
  }, [pomodoro.isRunning, setPomodoro]);

  // Dynamic OS window sizing synchronized with capsule, drag drop-zone, toast & expansion
  useEffect(() => {
    if (shrinkTimerRef.current !== null) {
      window.clearTimeout(shrinkTimerRef.current);
      shrinkTimerRef.current = null;
    }

    if (isFullscreenHidden) {
      return;
    }

    const el = pillRef.current;
    if (!el) return;

    if (isDragHovering) {
      syncWindowBounds(DROP_ZONE_WIDTH, DROP_ZONE_HEIGHT);
    } else if (isPillExpanded) {
      syncWindowBounds(
        Math.max(EXPANDED_PILL_WIDTH, el.offsetWidth),
        Math.max(EXPANDED_MIN_HEIGHT, el.offsetHeight),
      );
    }

    const observer = new ResizeObserver((entries) => {
      const entry = entries[0];
      if (!entry) return;
      const targetW = Math.max(el.offsetWidth, entry.contentRect.width);
      const targetH = Math.max(el.offsetHeight, entry.contentRect.height);

      if (isDragHovering) {
        syncWindowBounds(
          Math.max(DROP_ZONE_WIDTH, targetW),
          Math.max(DROP_ZONE_HEIGHT, targetH),
        );
      } else if (isPillExpanded) {
        syncWindowBounds(
          Math.max(EXPANDED_PILL_WIDTH, targetW),
          Math.max(EXPANDED_MIN_HEIGHT, targetH),
        );
      } else if (shrinkTimerRef.current === null) {
        syncWindowBounds(targetW, targetH);
      }
    });

    observer.observe(el);

    if (!isPillExpanded && !isDragHovering) {
      shrinkTimerRef.current = window.setTimeout(() => {
        shrinkTimerRef.current = null;
        const currentEl = pillRef.current;
        if (!currentEl) return;
        syncWindowBounds(currentEl.offsetWidth, currentEl.offsetHeight);
      }, COLLAPSE_RESIZE_SETTLE_MS);
    }

    return () => {
      observer.disconnect();
      if (shrinkTimerRef.current !== null) {
        window.clearTimeout(shrinkTimerRef.current);
        shrinkTimerRef.current = null;
      }
    };
  }, [
    isFullscreenHidden,
    isPillExpanded,
    isDragHovering,
    activeToast,
    activePillTab,
    media.hasSession,
    media.isPlaying,
    pomodoro.phase,
    stashItems.length,
    batteryDevices.length,
    syncWindowBounds,
  ]);

  useEffect(() => {
    return () => {
      if (closeTimerRef.current !== null) {
        window.clearTimeout(closeTimerRef.current);
      }
      if (toastTimerRef.current !== null) {
        window.clearTimeout(toastTimerRef.current);
      }
    };
  }, []);

  const clearPendingClose = () => {
    if (closeTimerRef.current !== null) {
      window.clearTimeout(closeTimerRef.current);
      closeTimerRef.current = null;
    }
  };

  const handleMouseEnter = () => {
    clearPendingClose();
    if (isFullscreenHidden || isPillExpanded || isDragHovering) return;
    openedAtRef.current = Date.now();
    if (!media.hasSession && pomodoro.phase !== "idle") {
      setActivePillTab("pomodoro");
    }
    setPillExpanded(true);
  };

  const handleMouseLeave = () => {
    clearPendingClose();
    if (isCustomInputFocused || isDraggingOutRef.current || isDragHovering) return;
    closeTimerRef.current = window.setTimeout(() => {
      closeTimerRef.current = null;
      if (!isDraggingOutRef.current) {
        setPillExpanded(false);
      }
    }, HOVER_CLOSE_DEBOUNCE_MS);
  };

  const handleCustomInputFocusChange = (focused: boolean) => {
    setIsCustomInputFocused(focused);
    if (focused) {
      clearPendingClose();
    }
  };

  const handleHeaderClick = () => {
    if (isFullscreenHidden || isDragHovering) return;
    if (!isPillExpanded) {
      openedAtRef.current = Date.now();
      setPillExpanded(true);
    } else if (Date.now() - openedAtRef.current > 280) {
      setPillExpanded(false);
    }
  };

  const sendMediaAction = (command: "media_play_pause" | "media_next" | "media_previous") => {
    void invoke<boolean>(command)
      .then(() => invoke<MediaState>("get_current_media"))
      .then((fresh) => setMedia(fresh))
      .catch(() => {});
  };

  const handleSelectPreset = (
    phase: Exclude<PomodoroPhase, "idle">,
    minutes: number,
  ) => {
    endAtMsRef.current = null;
    setPomodoroPreset(phase, minutes);
  };

  const handleTogglePomodoro = () => {
    warmUpAudioContext();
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
  };

  const handleResetPomodoro = () => {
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
  };

  const handleOpenStashItem = (path: string) => {
    void invoke("open_stash_item", { path }).catch(() => {});
  };

  const handleCopyStashItem = async (path: string, mode: "file" | "path") => {
    await invoke("copy_stash_item_to_clipboard", { path, mode });
  };

  const handleRemoveStashItem = (id: string) => {
    void invoke<boolean>("remove_stash_item", { id }).catch(() => {});
  };

  const handleClearStash = () => {
    void invoke("clear_stash").catch(() => {});
  };

  const handleStartDragOut = useCallback((path: string) => {
    isDraggingOutRef.current = true;
    clearPendingClose();
    void invoke<string>("start_stash_drag", { paths: [path] })
      .catch(() => {})
      .finally(() => {
        isDraggingOutRef.current = false;
      });
  }, []);

  const handleRefreshBatteries = () => {
    void invoke<BatteryDevice[]>("get_battery_devices")
      .then((devices) => applyBatterySnapshot(devices))
      .catch(() => {});
  };

  const showIdleMedia = media.hasSession && media.isPlaying;
  const showIdlePomodoro = pomodoro.phase !== "idle";
  const pomodoroRatio = computeProgressRatio(
    pomodoro.remainingSecs,
    pomodoro.totalSecs,
  );
  const laptopBat = batteryDevices.find((d) => d.source === "laptop");
  const isLowBattery = Boolean(laptopBat && !laptopBat.isCharging && laptopBat.percentage <= 20);

  return (
    <div
      className={`flex h-full w-full items-start justify-center bg-transparent px-2.5 pt-1 pb-4 ${
        isFullscreenHidden ? "pointer-events-none" : ""
      }`}
    >
      <AnimatePresence>
        {!isFullscreenHidden && (
          <GlassSurface
            ref={pillRef}
            layout
            initial={{ opacity: 0, y: -28, scale: 0.94 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: -28, scale: 0.94 }}
            transition={GLASS_SPRING_TRANSITION}
            onMouseEnter={handleMouseEnter}
            onMouseLeave={handleMouseLeave}
            style={{
              width: isDragHovering
                ? DROP_ZONE_WIDTH
                : isPillExpanded
                  ? EXPANDED_PILL_WIDTH
                  : "auto",
              transformOrigin: "top center",
            }}
            className={`px-3.5 py-1.5 ${
              isDragHovering
                ? "rounded-2xl border-emerald-400/60 bg-[#06130e] shadow-[0_0_24px_rgba(52,211,153,0.22)]"
                : isPillExpanded || activeToast
                  ? "rounded-2xl"
                  : "rounded-full"
            }`}
          >
            {isDragHovering ? (
              <motion.div
                initial={{ opacity: 0.6, scale: 0.96 }}
                animate={{ opacity: 1, scale: 1 }}
                transition={GLASS_SPRING_TRANSITION}
                style={{ willChange: "transform, opacity" }}
                className="flex items-center justify-center gap-2.5 rounded-xl border border-dashed border-emerald-300/50 bg-[#0b1f16] px-4 py-3 text-emerald-100"
              >
                <UploadCloud className="h-5 w-5 animate-bounce text-emerald-300" />
                <div className="text-left">
                  <p className="text-xs font-semibold">Drop to File Stash</p>
                  <p className="text-[10px] text-emerald-200/80">
                    {dragHoverCount > 1
                      ? `${dragHoverCount} items ready to stage`
                      : "Keep original file in place"}
                  </p>
                </div>
              </motion.div>
            ) : (
              <>
                {/* Idle Header Row */}
                <div
                  onClick={handleHeaderClick}
                  className="flex cursor-pointer items-center justify-between gap-2.5 whitespace-nowrap"
                >
                  {/* Left: Mini Album Art + Visualizer when playing */}
                  {showIdleMedia ? (
                    <div className="flex items-center gap-1.5 pr-1">
                      <div className="h-5 w-5 shrink-0 overflow-hidden rounded-full border border-white/15 bg-[#18181b]">
                        {media.thumbnailBase64 ? (
                          <img
                            src={media.thumbnailBase64}
                            alt={media.title || "Track art"}
                            className="h-full w-full object-cover"
                            draggable={false}
                          />
                        ) : (
                          <div className="flex h-full w-full items-center justify-center text-emerald-300">
                            <Disc3 className="h-3 w-3" />
                          </div>
                        )}
                      </div>
                      <AudioVisualizer />
                      <span className="ml-1 h-3 w-px bg-white/15" />
                    </div>
                  ) : (
                    <span
                      className={`h-2 w-2 shrink-0 rounded-full ${
                        isLowBattery
                          ? "bg-rose-400 shadow-[0_0_8px_rgba(251,113,133,0.85)]"
                          : "bg-emerald-400 shadow-[0_0_8px_rgba(52,211,153,0.75)]"
                      }`}
                    />
                  )}

                  {/* Center: Clock & Date */}
                  <div className="flex items-center gap-2">
                    <div className="flex items-center gap-1.5 text-xs font-medium tracking-wide text-white/95 tabular-nums">
                      <Clock className="h-3.5 w-3.5 text-white/65" />
                      <span>{formatClock(now)}</span>
                    </div>
                    <span className="text-[11px] text-white/60">
                      {formatDate(now)}
                    </span>
                  </div>

                  {/* Right: Compact Pomodoro or Stash/Battery indicators */}
                  {(showIdlePomodoro || stashItems.length > 0 || isLowBattery) && (
                    <div className="flex items-center gap-1.5 pl-0.5">
                      <span className="mr-0.5 h-3 w-px bg-white/15" />
                      {showIdlePomodoro && (
                        <>
                          <MiniProgressRing ratio={pomodoroRatio} phase={pomodoro.phase} />
                          <span
                            className={`text-[11px] font-medium tabular-nums ${
                              pomodoro.isRunning ? "text-white/95" : "text-white/60"
                            }`}
                          >
                            {formatDurationSecs(pomodoro.remainingSecs)}
                          </span>
                        </>
                      )}
                      {stashItems.length > 0 && !isPillExpanded && (
                        <span className="flex items-center gap-0.5 rounded-full border border-sky-400/25 bg-[#0e1a26] px-1.5 py-0.5 text-[10px] font-medium text-sky-200 tabular-nums">
                          <FolderArchive className="h-2.5 w-2.5" />
                          {stashItems.length}
                        </span>
                      )}
                      {isLowBattery && laptopBat && !isPillExpanded && (
                        <span className="flex items-center gap-0.5 rounded-full border border-rose-400/25 bg-[#221015] px-1.5 py-0.5 text-[10px] font-medium text-rose-200 tabular-nums">
                          {laptopBat.percentage}%
                        </span>
                      )}
                    </div>
                  )}
                </div>

                {/* Live Toast Morphing (Bluetooth Connected / Low Battery) */}
                <AnimatePresence initial={false}>
                  {activeToast && !isPillExpanded && (
                    <motion.div
                      initial={{ opacity: 0, y: -6, scale: 0.98 }}
                      animate={{ opacity: 1, y: 0, scale: 1 }}
                      exit={{ opacity: 0, y: -6, scale: 0.98 }}
                      transition={GLASS_SPRING_TRANSITION}
                      style={{ transformOrigin: "top center", willChange: "transform, opacity" }}
                    >
                      <div className="mt-1.5 flex items-center justify-between gap-2 border-t border-white/10 pt-1.5">
                        <div className="flex min-w-0 items-center gap-2">
                          <span
                            className={`flex h-6 w-6 shrink-0 items-center justify-center rounded-full ${
                              activeToast.kind === "low-battery"
                                ? "bg-[#221015] text-rose-300"
                                : activeToast.kind === "emergency-restore"
                                  ? "bg-[#0d2117] text-emerald-300"
                                  : activeToast.kind === "pomodoro"
                                    ? "bg-[#241117] text-rose-300"
                                    : "bg-[#0e1a26] text-sky-300"
                            }`}
                          >
                            {activeToast.kind === "low-battery" ? (
                              <BatteryWarning className="h-3.5 w-3.5" />
                            ) : activeToast.kind === "emergency-restore" ? (
                              <RotateCcw className="h-3.5 w-3.5" />
                            ) : activeToast.kind === "pomodoro" ? (
                              <Timer className="h-3.5 w-3.5" />
                            ) : (
                              <Bluetooth className="h-3.5 w-3.5" />
                            )}
                          </span>
                          <div className="min-w-0">
                            <p className="truncate text-[11px] font-medium text-white/95">
                              {activeToast.title}
                            </p>
                            <p className="truncate text-[10px] text-white/60">
                              {activeToast.subtitle}
                            </p>
                          </div>
                        </div>
                        <span
                          className={`shrink-0 text-[11px] font-semibold tabular-nums ${
                            activeToast.kind === "low-battery"
                              ? "text-rose-300"
                              : "text-emerald-300"
                          }`}
                        >
                          {activeToast.badgeText ?? `${activeToast.percentage ?? 0}%`}
                        </span>
                      </div>
                    </motion.div>
                  )}
                </AnimatePresence>

                {/* Expanded Panel */}
                <AnimatePresence initial={false}>
                  {isPillExpanded && (
                    <motion.div
                      initial={{ opacity: 0, y: -6, scale: 0.98 }}
                      animate={{ opacity: 1, y: 0, scale: 1 }}
                      exit={{ opacity: 0, y: -6, scale: 0.98 }}
                      transition={GLASS_SPRING_TRANSITION}
                      style={{ transformOrigin: "top center", willChange: "transform, opacity" }}
                      onClick={(e) => e.stopPropagation()}
                    >
                      <div className="mt-2 border-t border-white/10 pt-2.5">
                        <div className="mb-2.5 grid grid-cols-4 gap-1 rounded-xl border border-white/10 bg-[#111114] p-0.5">
                          <button
                            type="button"
                            onClick={() => setActivePillTab("media")}
                            className={`flex cursor-pointer items-center justify-center gap-1 rounded-lg py-1 text-[11px] font-medium transition-colors ${
                              activePillTab === "media"
                                ? "border border-white/12 bg-[#1e1e25] text-white"
                                : "text-white/55 hover:text-white/85"
                            }`}
                          >
                            <Music2 className="h-3 w-3" />
                            <span>Media</span>
                          </button>

                          <button
                            type="button"
                            onClick={() => setActivePillTab("pomodoro")}
                            className={`flex cursor-pointer items-center justify-center gap-1 rounded-lg py-1 text-[11px] font-medium transition-colors ${
                              activePillTab === "pomodoro"
                                ? "border border-white/12 bg-[#1e1e25] text-white"
                                : "text-white/55 hover:text-white/85"
                            }`}
                          >
                            <Timer className="h-3 w-3" />
                            <span>Focus</span>
                          </button>

                          <button
                            type="button"
                            onClick={() => setActivePillTab("stash")}
                            className={`flex cursor-pointer items-center justify-center gap-1 rounded-lg py-1 text-[11px] font-medium transition-colors ${
                              activePillTab === "stash"
                                ? "border border-white/12 bg-[#1e1e25] text-white"
                                : "text-white/55 hover:text-white/85"
                            }`}
                          >
                            <FolderArchive className="h-3 w-3" />
                            <span>Stash</span>
                            {stashItems.length > 0 && (
                              <span className="rounded-full bg-[#102030] px-1 text-[9px] text-sky-200 tabular-nums">
                                {stashItems.length}
                              </span>
                            )}
                          </button>

                          <button
                            type="button"
                            onClick={() => setActivePillTab("battery")}
                            className={`flex cursor-pointer items-center justify-center gap-1 rounded-lg py-1 text-[11px] font-medium transition-colors ${
                              activePillTab === "battery"
                                ? "border border-white/12 bg-[#1e1e25] text-white"
                                : "text-white/55 hover:text-white/85"
                            }`}
                          >
                            <Battery className="h-3 w-3" />
                            <span>Power</span>
                          </button>
                        </div>

                        {activePillTab === "media" && (
                          <MediaView
                            media={media}
                            onPlayPause={() => sendMediaAction("media_play_pause")}
                            onNext={() => sendMediaAction("media_next")}
                            onPrevious={() => sendMediaAction("media_previous")}
                          />
                        )}
                        {activePillTab === "pomodoro" && (
                          <PomodoroView
                            pomodoro={pomodoro}
                            onSelectPreset={handleSelectPreset}
                            onToggleRun={handleTogglePomodoro}
                            onReset={handleResetPomodoro}
                            onCustomInputFocusChange={handleCustomInputFocusChange}
                          />
                        )}
                        {activePillTab === "stash" && (
                          <StashView
                            items={stashItems}
                            onOpenItem={handleOpenStashItem}
                            onCopyItem={handleCopyStashItem}
                            onRemoveItem={handleRemoveStashItem}
                            onClearAll={handleClearStash}
                            onStartDragOut={handleStartDragOut}
                          />
                        )}
                        {activePillTab === "battery" && (
                          <BatteryView
                            devices={batteryDevices}
                            onRefresh={handleRefreshBatteries}
                          />
                        )}
                      </div>
                    </motion.div>
                  )}
                </AnimatePresence>
              </>
            )}
          </GlassSurface>
        )}
      </AnimatePresence>
    </div>
  );
}

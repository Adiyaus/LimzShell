import { useCallback, useEffect, useLayoutEffect, useRef, useState, type WheelEvent } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { AnimatePresence, motion, type Transition } from "framer-motion";
import {
  BatteryWarning,
  Bluetooth,
  ChevronLeft,
  ChevronRight,
  Disc3,
  FolderArchive,
  RotateCcw,
  Timer,
  UploadCloud,
  Zap,
} from "lucide-react";
import { useShellStore } from "@/stores/useShellStore";
import {
  SHELL_EVENTS,
  type BatteryDevice,
  type ClipboardItem,
  type DockRect,
  type EdgePeekEvent,
  type EmergencyRestoreEvent,
  type FullscreenEvent,
  type FullscreenMode,
  type MediaState,
  type NotificationsState,
  type PomodoroPhase,
  type StartPomodoroEvent,
  type StashItem,
} from "@/types/ipc";
import { BatteryView } from "./BatteryView";
import { MediaView } from "./MediaView";
import { PomodoroView } from "./PomodoroView";
import { StashView, type StashSubTab } from "./StashView";
import {
  computeProgressRatio,
  computeRemainingFromEnd,
  formatDurationSecs,
  playCompletionChime,
  warmUpAudioContext,
} from "./pomodoro";
import {
  DEFAULT_IDLE_PILL_WIDTH,
  PILL_TAB_TITLES,
  PILL_TABS,
  computeActivePillInteractiveRect,
  computeCarouselDirection,
  computeIdlePillWidth,
  computeTopPillVisibility,
  createEmergencyRestoreToast,
  detectBatteryToastEvent,
  formatExpandedHeaderDate,
  formatHeaderTime,
  getIdleBatteryTone,
  resolveIdleOpenTab,
  shouldUpdateClockSnapshot,
  stepPillTab,
  type PillTabId,
  type PillToastPayload,
} from "./topPillHelpers";

const EXPANDED_PILL_WIDTH = 438;
const EXPANDED_MIN_HEIGHT = 186;
const DROP_ZONE_WIDTH = 316;
const DROP_ZONE_HEIGHT = 92;
const TOAST_PILL_WIDTH = 324;
const HOVER_CLOSE_DEBOUNCE_MS = 220;
const TOAST_DURATION_MS = 3500;
const WHEEL_STEP_COOLDOWN_MS = 240;

const DYNAMIC_ISLAND_SPRING: Transition = {
  type: "spring",
  stiffness: 360,
  damping: 28,
  mass: 0.85,
};

const MICRO_BUTTON_SPRING: Transition = {
  type: "spring",
  stiffness: 520,
  damping: 26,
  mass: 0.6,
};

const EDGE_INDICATOR_SPRING: Transition = {
  type: "spring",
  stiffness: 420,
  damping: 32,
  mass: 0.7,
};

const CAROUSEL_VARIANTS = {
  enter: (direction: number) => ({
    x: direction >= 0 ? 32 : -32,
    opacity: 0,
    scale: 0.96,
  }),
  center: {
    x: 0,
    opacity: 1,
    scale: 1,
  },
  exit: (direction: number) => ({
    x: direction >= 0 ? -32 : 32,
    opacity: 0,
    scale: 0.96,
  }),
};

function formatIdleDate(date: Date): string {
  return date.toLocaleDateString("en-GB", {
    weekday: "short",
    day: "2-digit",
    month: "short",
  });
}

function AudioVisualizerBars({ active }: { active: boolean }) {
  const heights = [0.45, 0.95, 0.65, 0.85];
  return (
    <span className="flex h-3.5 items-end gap-[2.5px]" aria-hidden="true">
      {heights.map((base, idx) =>
        active ? (
          <motion.span
            key={idx}
            className="h-3.5 w-[2.5px] origin-bottom rounded-full bg-[#22C55E]"
            style={{ willChange: "transform" }}
            animate={{ scaleY: [0.3, base, 0.42, 1, 0.3] }}
            transition={{
              duration: 1.05,
              repeat: Number.POSITIVE_INFINITY,
              ease: "easeInOut",
              delay: idx * 0.14,
            }}
          />
        ) : (
          <span
            key={idx}
            className="h-3.5 w-[2.5px] origin-bottom rounded-full bg-white/25"
            style={{ transform: `scaleY(${0.3 + idx * 0.08})` }}
          />
        ),
      )}
    </span>
  );
}

function IdleBatteryGlyph({
  percentage,
  isCharging,
}: {
  percentage: number;
  isCharging: boolean;
}) {
  const clamped = Math.min(100, Math.max(0, Math.round(percentage)));
  const tone = getIdleBatteryTone(clamped, isCharging);
  const fillWidth = Math.max(1.2, (clamped / 100) * 10.5);
  const fillColor =
    tone === "charging"
      ? "#34D399"
      : tone === "low"
        ? "#FB7185"
        : "rgba(244, 244, 245, 0.88)";
  const textColor =
    tone === "charging"
      ? "text-emerald-300"
      : tone === "low"
        ? "text-rose-300"
        : "text-zinc-200/90";

  return (
    <span
      className={`inline-flex items-center gap-1 ${textColor}`}
      title={`Battery ${clamped}%${isCharging ? " (Charging)" : ""}`}
    >
      <svg
        className="h-[10px] w-[16px] shrink-0"
        viewBox="0 0 18 11"
        fill="none"
        aria-hidden="true"
      >
        <rect
          x="0.75"
          y="1.25"
          width="14"
          height="8.5"
          rx="2.1"
          stroke="currentColor"
          strokeOpacity="0.55"
          strokeWidth="1.2"
        />
        <rect
          x="2.5"
          y="3"
          width={fillWidth}
          height="5"
          rx="1"
          fill={fillColor}
        />
        <path
          d="M15.6 3.7C16.35 3.7 16.85 4.2 16.85 5.5C16.85 6.8 16.35 7.3 15.6 7.3V3.7Z"
          fill="currentColor"
          fillOpacity="0.55"
        />
      </svg>
      {isCharging && (
        <Zap className="-ml-0.5 h-2.5 w-2.5 shrink-0 fill-emerald-300 text-emerald-300" aria-hidden="true" />
      )}
      <span className="text-[11px] leading-none font-semibold tabular-nums">
        {clamped}%
      </span>
    </span>
  );
}

function MiniBatteryRing({
  percentage,
  isCharging,
}: {
  percentage: number;
  isCharging: boolean;
}) {
  const clamped = Math.min(100, Math.max(0, percentage));
  const radius = 6.5;
  const circumference = 2 * Math.PI * radius;
  const offset = circumference * (1 - clamped / 100);
  const strokeColor = isCharging
    ? "#22C55E"
    : clamped <= 20
      ? "#FF4D5A"
      : clamped <= 45
        ? "#F59E0B"
        : "#22C55E";

  return (
    <span
      className="relative flex h-4 w-4 shrink-0 items-center justify-center"
      title={`Battery ${clamped}%${isCharging ? " (Charging)" : ""}`}
    >
      <svg className="h-4 w-4 -rotate-90" viewBox="0 0 18 18" aria-hidden="true">
        <circle
          cx="9"
          cy="9"
          r={radius}
          fill="none"
          stroke="rgba(255,255,255,0.14)"
          strokeWidth="2"
        />
        <circle
          cx="9"
          cy="9"
          r={radius}
          fill="none"
          stroke={strokeColor}
          strokeWidth="2"
          strokeLinecap="round"
          strokeDasharray={circumference}
          strokeDashoffset={offset}
          style={{
            filter: `drop-shadow(0 0 5px ${strokeColor}88)`,
            transition: "stroke-dashoffset 0.35s ease",
          }}
        />
      </svg>
      {isCharging ? (
        <Zap
          className="absolute h-2 w-2 fill-[#22C55E] text-[#22C55E]"
          aria-hidden="true"
        />
      ) : (
        <span
          className="absolute h-1 w-1 rounded-full"
          style={{ backgroundColor: strokeColor }}
          aria-hidden="true"
        />
      )}
    </span>
  );
}

function MiniProgressRing({
  ratio,
  phase,
  glowing = false,
}: {
  ratio: number;
  phase: PomodoroPhase;
  glowing?: boolean;
}) {
  const radius = 5.5;
  const circumference = 2 * Math.PI * radius;
  const offset = circumference * (1 - Math.min(1, Math.max(0, ratio)));
  const isBreak = phase === "shortBreak" || phase === "longBreak";
  const accentColor = isBreak ? "#22C55E" : "#FF4D5A";

  return (
    <span className="relative flex h-3.5 w-3.5 shrink-0 items-center justify-center">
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
          stroke={accentColor}
          strokeWidth="2"
          strokeLinecap="round"
          strokeDasharray={circumference}
          strokeDashoffset={offset}
          style={
            glowing
              ? { filter: `drop-shadow(0 0 5px ${accentColor}aa)` }
              : undefined
          }
        />
      </svg>
      {glowing && (
        <span
          className="absolute h-1.5 w-1.5 rounded-full"
          style={{
            backgroundColor: accentColor,
            boxShadow: `0 0 6px ${accentColor}`,
          }}
          aria-hidden="true"
        />
      )}
    </span>
  );
}

export function TopPillApp() {
  const [now, setNow] = useState<Date>(() => new Date());
  const [isDragHovering, setIsDragHovering] = useState(false);
  const [dragHoverCount, setDragHoverCount] = useState(0);
  const [activeToast, setActiveToast] = useState<PillToastPayload | null>(null);
  const [slideDirection, setSlideDirection] = useState<-1 | 1>(1);
  const [stashSubTab, setStashSubTab] = useState<StashSubTab>("files");
  const [idleWidth, setIdleWidth] = useState<number>(DEFAULT_IDLE_PILL_WIDTH);

  const {
    isFullscreenHidden,
    fullscreenMode,
    isEdgePeeking,
    isPillExpanded,
    activePillTab,
    media,
    pomodoro,
    stashItems,
    clipboardItems,
    batteryDevices,
    setFullscreenHidden,
    setFullscreenMode,
    setEdgePeeking,
    setPillExpanded,
    setActivePillTab,
    setMedia,
    setStashItems,
    setClipboardItems,
    setBatteryDevices,
    setPomodoro,
    setPomodoroPreset,
  } = useShellStore();

  const { isPillVisible, showEdgeIndicator } = computeTopPillVisibility({
    fullscreenHidden: isFullscreenHidden,
    fullscreenMode,
    edgePeeking: isEdgePeeking,
  });

  const laptopBat = batteryDevices.find((d) => d.source === "laptop");
  const isLowBattery = Boolean(laptopBat && !laptopBat.isCharging && laptopBat.percentage <= 20);
  const batteryPct = laptopBat?.percentage ?? 100;
  const batteryCharging = laptopBat?.isCharging ?? false;

  const pillRef = useRef<HTMLDivElement | null>(null);
  const idleRowRef = useRef<HTMLDivElement | null>(null);
  const closeTimerRef = useRef<number | null>(null);
  const toastTimerRef = useRef<number | null>(null);
  const endAtMsRef = useRef<number | null>(null);
  const openedAtRef = useRef<number>(0);
  const lastWheelAtRef = useRef<number>(0);
  const isDraggingOutRef = useRef(false);
  const prevBatteryRef = useRef<BatteryDevice[]>([]);
  const hadBatterySnapshotRef = useRef(false);
  const lastSentRectKeyRef = useRef<string>("");
  const dndEnabledRef = useRef(false);

  const selectTab = useCallback(
    (nextTab: PillTabId, forcedDirection?: -1 | 1) => {
      const currentTab = useShellStore.getState().activePillTab;
      if (currentTab === nextTab) return;
      setSlideDirection(
        forcedDirection ?? computeCarouselDirection(currentTab, nextTab),
      );
      setActivePillTab(nextTab);
    },
    [setActivePillTab],
  );

  const stepCarousel = useCallback(
    (delta: -1 | 1) => {
      const currentTab = useShellStore.getState().activePillTab;
      const nextTab = stepPillTab(currentTab, delta);
      setSlideDirection(delta);
      setActivePillTab(nextTab);
    },
    [setActivePillTab],
  );

  const syncInteractiveRects = useCallback(() => {
    if (!isPillVisible) {
      if (lastSentRectKeyRef.current !== "hidden") {
        lastSentRectKeyRef.current = "hidden";
        void invoke("set_top_pill_interactive_rects", {
          rects: [],
          isExpanded: false,
        }).catch(() => {});
      }
      return;
    }

    const el = pillRef.current;
    const measured = el ? el.getBoundingClientRect() : null;
    const rect: DockRect = computeActivePillInteractiveRect({
      measuredRect: measured
        ? {
            left: measured.left,
            top: measured.top,
            width: measured.width,
            height: measured.height,
          }
        : null,
      viewportWidth: window.innerWidth || 476,
      isExpanded: isPillExpanded,
      expandedWidth: EXPANDED_PILL_WIDTH,
      expandedMinHeight: EXPANDED_MIN_HEIGHT,
      isDragHovering,
      dropZoneWidth: DROP_ZONE_WIDTH,
      dropZoneHeight: DROP_ZONE_HEIGHT,
    });

    const expandedFlag = isPillExpanded || isDragHovering || activeToast !== null;
    const key = `${expandedFlag ? 1 : 0}|${rect.x}:${rect.y}:${rect.width}:${rect.height}`;
    if (lastSentRectKeyRef.current === key) {
      return;
    }
    lastSentRectKeyRef.current = key;
    void invoke("set_top_pill_interactive_rects", {
      rects: [rect],
      isExpanded: expandedFlag,
    }).catch(() => {});
  }, [activeToast, isDragHovering, isPillExpanded, isPillVisible]);

  const showLiveToast = useCallback((payload: PillToastPayload) => {
    if (dndEnabledRef.current && payload.kind !== "emergency-restore") {
      return;
    }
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

  // Clock tick aligned to minute boundaries when idle (or 15s while Stash relative ages are visible)
  const needSubMinuteClock = isPillExpanded && activePillTab === "stash";
  useEffect(() => {
    if (!isPillVisible) return;
    let cancelled = false;
    let timerId: number | null = null;

    const nextDelayMs = (refDate: Date) =>
      needSubMinuteClock
        ? 15_000
        : Math.max(
            500,
            (60 - refDate.getSeconds()) * 1000 - refDate.getMilliseconds() + 30,
          );

    const syncAndSchedule = () => {
      if (cancelled) return;
      const current = new Date();
      setNow((prev) =>
        shouldUpdateClockSnapshot(prev, current, needSubMinuteClock) ? current : prev,
      );
      timerId = window.setTimeout(syncAndSchedule, nextDelayMs(current));
    };

    const initial = new Date();
    setNow((prev) =>
      shouldUpdateClockSnapshot(prev, initial, needSubMinuteClock) ? initial : prev,
    );
    timerId = window.setTimeout(syncAndSchedule, nextDelayMs(initial));

    return () => {
      cancelled = true;
      if (timerId !== null) window.clearTimeout(timerId);
    };
  }, [isPillVisible, needSubMinuteClock]);

  // Backend IPC hydration & event listeners (media, fullscreen, stash, clipboard, battery)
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
        if (!active) return;
        const mode: FullscreenMode =
          initial.mode ?? (initial.isFullscreen ? "borderlessOrVideo" : "none");
        setFullscreenHidden(initial.isFullscreen);
        setFullscreenMode(mode);
      })
      .catch(() => {});

    void invoke<StashItem[]>("get_stash_items")
      .then((initial) => {
        if (active) setStashItems(initial);
      })
      .catch(() => {});

    void invoke<ClipboardItem[]>("get_clipboard_history")
      .then((initial) => {
        if (active) setClipboardItems(initial);
      })
      .catch(() => {});

    void invoke<BatteryDevice[]>("get_battery_devices")
      .then((initial) => {
        if (active) applyBatterySnapshot(initial);
      })
      .catch(() => {});

    void invoke<NotificationsState>("get_notifications_state")
      .then((initial) => {
        if (active) dndEnabledRef.current = initial.dndEnabled;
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
    register<ClipboardItem[]>(SHELL_EVENTS.CLIPBOARD_UPDATED, setClipboardItems);
    register<BatteryDevice[]>(SHELL_EVENTS.BATTERY_UPDATED, applyBatterySnapshot);
    register<NotificationsState>(SHELL_EVENTS.NOTIFICATIONS_UPDATED, (payload) => {
      dndEnabledRef.current = payload.dndEnabled;
    });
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
      selectTab("pomodoro");
      showLiveToast({
        kind: "pomodoro",
        title: "Focus Timer Started",
        subtitle: "Triggered via Search Launcher",
        badgeText: `${clampedMins}m`,
      });
    });
    register<FullscreenEvent>(SHELL_EVENTS.FULLSCREEN_CHANGED, (payload) => {
      const hidden = payload.isFullscreen;
      const mode: FullscreenMode =
        payload.mode ?? (hidden ? "borderlessOrVideo" : "none");
      setFullscreenHidden(hidden);
      setFullscreenMode(mode);
      if (hidden) {
        setPillExpanded(false);
        setIsDragHovering(false);
      }
      if (mode !== "borderlessOrVideo") {
        setEdgePeeking(false);
      }
    });
    register<EdgePeekEvent>(SHELL_EVENTS.TOP_PILL_PEEK_CHANGED, (payload) => {
      setEdgePeeking(payload.peeking);
      if (!payload.peeking) {
        setPillExpanded(false);
        setIsDragHovering(false);
      }
    });

    // Native OS drag-in listener from Explorer onto Top Pill
    void getCurrentWebview()
      .onDragDropEvent((event) => {
        const snap = useShellStore.getState();
        const visibleNow = computeTopPillVisibility({
          fullscreenHidden: snap.isFullscreenHidden,
          fullscreenMode: snap.fullscreenMode,
          edgePeeking: snap.isEdgePeeking,
        }).isPillVisible;
        if (!active || !visibleNow) return;
        const payload = event.payload;
        if (payload.type === "enter") {
          setIsDragHovering(true);
          setDragHoverCount(payload.paths.length);
          setStashSubTab("files");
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
            )
              .then(() => invoke<StashItem[]>("get_stash_items"))
              .then((fresh) => {
                if (!active) return;
                setStashItems(fresh);
                setStashSubTab("files");
                selectTab("stash");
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
    selectTab,
    setClipboardItems,
    setEdgePeeking,
    setFullscreenHidden,
    setFullscreenMode,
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
        const finishedPhase = useShellStore.getState().pomodoro.phase;
        setPomodoro((prev) => ({
          ...prev,
          isRunning: false,
          remainingSecs: 0,
          completedSessions:
            prev.phase === "focus"
              ? prev.completedSessions + 1
              : prev.completedSessions,
        }));
        if (!dndEnabledRef.current) {
          playCompletionChime();
        }
        void invoke("push_shell_notification", {
          appName: "Pomodoro",
          title: finishedPhase === "focus" ? "Focus Session Complete" : "Break Complete",
          body:
            finishedPhase === "focus"
              ? "Time for a short break."
              : "Ready for the next session.",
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
  }, [pomodoro.isRunning, setPomodoro]);

  // Measure intrinsic idle wrapper width (w-max) via offsetWidth + ResizeObserver
  // so parent pill width during collapse never stretches idle measurement.
  useLayoutEffect(() => {
    if (!isPillVisible || isPillExpanded || isDragHovering) return;
    const el = idleRowRef.current;
    if (!el) return;

    const exclusive = pomodoro.isRunning;
    const updateWidth = () => {
      const next = computeIdlePillWidth(el.offsetWidth, exclusive);
      setIdleWidth((prev) => (prev === next ? prev : next));
    };

    updateWidth();
    const observer = new ResizeObserver(updateWidth);
    observer.observe(el);
    return () => observer.disconnect();
  }, [
    isPillVisible,
    isPillExpanded,
    isDragHovering,
    pomodoro.isRunning,
    media.hasSession,
    media.isPlaying,
    pomodoro.phase,
    stashItems.length,
    batteryDevices.length,
    laptopBat?.percentage,
    laptopBat?.isCharging,
  ]);

  // Report hit-tested active visual capsule rect to Rust without resizing native HWND
  useLayoutEffect(() => {
    syncInteractiveRects();
    const raf = window.requestAnimationFrame(syncInteractiveRects);
    const settleTimer = window.setTimeout(syncInteractiveRects, 450);

    const el = pillRef.current;
    let observer: ResizeObserver | null = null;
    if (el) {
      observer = new ResizeObserver(() => {
        syncInteractiveRects();
      });
      observer.observe(el);
    }

    return () => {
      window.cancelAnimationFrame(raf);
      window.clearTimeout(settleTimer);
      observer?.disconnect();
    };
  }, [
    syncInteractiveRects,
    isPillVisible,
    isPillExpanded,
    isDragHovering,
    activeToast,
    activePillTab,
    stashSubTab,
    idleWidth,
    pomodoro.isRunning,
    stashItems.length,
    clipboardItems.length,
    batteryDevices.length,
    laptopBat?.percentage,
    laptopBat?.isCharging,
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

  const openPillFromIdle = () => {
    openedAtRef.current = Date.now();
    const currentTab = useShellStore.getState().activePillTab;
    const nextTab = resolveIdleOpenTab(
      currentTab,
      media.hasSession,
      pomodoro.phase,
      pomodoro.isRunning,
    );
    if (nextTab !== currentTab) {
      selectTab(nextTab);
    }
    setPillExpanded(true);
  };

  const handleMouseEnter = () => {
    clearPendingClose();
    if (!isPillVisible || isPillExpanded || isDragHovering) return;
    openPillFromIdle();
  };

  const handleMouseLeave = () => {
    clearPendingClose();
    if (isDraggingOutRef.current || isDragHovering) return;
    closeTimerRef.current = window.setTimeout(() => {
      closeTimerRef.current = null;
      if (!isDraggingOutRef.current) {
        setPillExpanded(false);
      }
    }, HOVER_CLOSE_DEBOUNCE_MS);
  };

  const handleIdleClick = () => {
    if (!isPillVisible || isDragHovering) return;
    if (!isPillExpanded) {
      openPillFromIdle();
    } else if (Date.now() - openedAtRef.current > 280) {
      setPillExpanded(false);
    }
  };

  const handleExpandedWheel = (event: WheelEvent<HTMLDivElement>) => {
    if (!isPillExpanded || isDragHovering) return;
    const target = event.target as HTMLElement | null;
    const scrollContainer = target?.closest('[data-pill-scrollable="true"]');
    if (
      scrollContainer &&
      scrollContainer.scrollHeight > scrollContainer.clientHeight &&
      Math.abs(event.deltaY) >= Math.abs(event.deltaX)
    ) {
      return;
    }

    const dominantDelta =
      Math.abs(event.deltaX) > Math.abs(event.deltaY)
        ? event.deltaX
        : event.deltaY;
    if (Math.abs(dominantDelta) < 8) return;

    const nowMs = Date.now();
    if (nowMs - lastWheelAtRef.current < WHEEL_STEP_COOLDOWN_MS) return;
    lastWheelAtRef.current = nowMs;
    stepCarousel(dominantDelta > 0 ? 1 : -1);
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

  const handleCopyClipboardItem = async (id: string) => {
    await invoke("copy_clipboard_item", { id });
  };

  const handleTogglePinClipboardItem = (id: string) => {
    void invoke<boolean>("toggle_pin_clipboard_item", { id }).catch(() => {});
  };

  const handleDeleteClipboardItem = (id: string) => {
    void invoke<boolean>("delete_clipboard_item", { id }).catch(() => {});
  };

  const handleClearClipboardHistory = () => {
    void invoke("clear_clipboard_history").catch(() => {});
  };

  const handleRefreshBatteries = () => {
    void invoke<BatteryDevice[]>("get_battery_devices")
      .then((devices) => applyBatterySnapshot(devices))
      .catch(() => {});
  };

  const showIdleMedia = media.hasSession && media.isPlaying;
  const showIdlePomodoro = pomodoro.phase !== "idle";
  const isExclusivePomodoro = pomodoro.isRunning;
  const pomodoroRatio = computeProgressRatio(
    pomodoro.remainingSecs,
    pomodoro.totalSecs,
  );

  const targetWidth = isDragHovering
    ? DROP_ZONE_WIDTH
    : isPillExpanded
      ? EXPANDED_PILL_WIDTH
      : activeToast
        ? TOAST_PILL_WIDTH
        : idleWidth;
  const targetRadius = isDragHovering
    ? 24
    : isPillExpanded
      ? 28
      : activeToast
        ? 22
        : 18;

  return (
    <div className="pointer-events-none relative flex h-full w-full items-start justify-center bg-transparent pt-1">
      <AnimatePresence>
        {showEdgeIndicator && (
          <motion.div
            key="top-pill-edge-indicator"
            initial={{ opacity: 0, scaleX: 0.72, y: -4 }}
            animate={{ opacity: 1, scaleX: 1, y: 0 }}
            exit={{ opacity: 0, scaleX: 0.72, y: -4 }}
            transition={EDGE_INDICATOR_SPRING}
            aria-hidden="true"
            className="pointer-events-none absolute top-0 left-1/2 h-[4px] w-[72px] -translate-x-1/2 rounded-full"
            style={{
              background: "rgba(5, 5, 7, 0.58)",
              border: "1px solid rgba(255, 255, 255, 0.24)",
              boxShadow: "0 1px 6px rgba(0, 0, 0, 0.45)",
            }}
          />
        )}
        {isPillVisible && (
          <motion.div
            key="top-pill-main"
            ref={pillRef}
            initial={{ opacity: 0, y: -24, scale: 0.94, width: idleWidth, borderRadius: 18 }}
            animate={{
              opacity: 1,
              y: 0,
              scale: 1,
              width: targetWidth,
              borderRadius: targetRadius,
            }}
            exit={{ opacity: 0, y: -24, scale: 0.94 }}
            transition={DYNAMIC_ISLAND_SPRING}
            onMouseEnter={handleMouseEnter}
            onMouseLeave={handleMouseLeave}
            onWheel={handleExpandedWheel}
            onAnimationComplete={() => syncInteractiveRects()}
            style={{
              transformOrigin: "top center",
              willChange: "transform, width, height",
            }}
            className={`relative pointer-events-auto overflow-hidden text-white/95 ${
              isDragHovering
                ? "border border-emerald-400/55 bg-[#05120c] px-3 py-2 shadow-[0_10px_28px_rgba(16,185,129,0.24)]"
                : "glass-surface glass-border"
            }`}
          >
            {isDragHovering ? (
              <motion.div
                initial={{ opacity: 0.65, scale: 0.96 }}
                animate={{ opacity: 1, scale: 1 }}
                transition={DYNAMIC_ISLAND_SPRING}
                style={{ willChange: "transform, opacity" }}
                className="flex items-center justify-center gap-2.5 rounded-2xl border border-dashed border-emerald-300/45 bg-[#0a1d14] px-4 py-3 text-emerald-100"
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
              <AnimatePresence mode="popLayout" initial={false}>
                {!isPillExpanded ? (
                  <motion.div
                    key="idle-shell"
                    initial={{ opacity: 0, scale: 0.96 }}
                    animate={{ opacity: 1, scale: 1 }}
                    exit={{ opacity: 0, scale: 0.96 }}
                    transition={DYNAMIC_ISLAND_SPRING}
                    style={{ willChange: "transform, opacity" }}
                    className="flex flex-col items-center px-3.5 py-1.5"
                  >
                    {/* Compact Idle Row (intrinsic w-max so width never stretches from expanding parent) */}
                    <div
                      ref={idleRowRef}
                      onClick={handleIdleClick}
                      className="inline-flex h-[22px] w-max shrink-0 cursor-pointer items-center justify-center whitespace-nowrap"
                    >
                      <motion.div
                        key={isExclusivePomodoro ? "pomo-exclusive" : "idle-standard"}
                        initial={{ opacity: 0, scale: 0.95 }}
                        animate={{ opacity: 1, scale: 1 }}
                        transition={DYNAMIC_ISLAND_SPRING}
                        className="inline-flex items-center justify-center gap-2.5"
                      >
                        {isExclusivePomodoro ? (
                          <div className="inline-flex items-center gap-2">
                            <MiniProgressRing
                              ratio={pomodoroRatio}
                              phase={pomodoro.phase}
                              glowing
                            />
                            <Timer className="h-3.5 w-3.5 shrink-0 text-white/80" aria-hidden="true" />
                            <span className="text-[12.5px] leading-none font-bold tracking-tight text-white tabular-nums">
                              {formatDurationSecs(pomodoro.remainingSecs)}
                            </span>
                          </div>
                        ) : (
                          <>
                            {showIdleMedia ? (
                              <div className="flex items-center gap-1.5">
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
                                <AudioVisualizerBars active={showIdleMedia && isPillVisible} />
                                <span className="ml-0.5 h-3 w-px bg-white/15" />
                              </div>
                            ) : (
                              <span
                                className={`h-2 w-2 shrink-0 rounded-full ${
                                  isLowBattery
                                    ? "bg-[#FF4D5A] shadow-[0_0_8px_rgba(255,77,90,0.85)]"
                                    : "bg-[#22C55E] shadow-[0_0_8px_rgba(34,197,94,0.75)]"
                                }`}
                              />
                            )}

                            <div className="flex items-center gap-1.5">
                              <span className="text-xs font-bold tracking-tight text-white tabular-nums">
                                {formatHeaderTime(now)}
                              </span>
                              <span className="text-[11px] font-medium text-[#8E8E93]">
                                {formatIdleDate(now)}
                              </span>
                            </div>

                            {(showIdlePomodoro || stashItems.length > 0 || Boolean(laptopBat)) && (
                              <div className="flex items-center gap-1.5">
                                <span className="h-3 w-px bg-white/15" />
                                {showIdlePomodoro && (
                                  <>
                                    <MiniProgressRing ratio={pomodoroRatio} phase={pomodoro.phase} />
                                    <span className="text-[11px] font-semibold text-white/60 tabular-nums">
                                      {formatDurationSecs(pomodoro.remainingSecs)}
                                    </span>
                                  </>
                                )}
                                {stashItems.length > 0 && (
                                  <span className="flex items-center gap-0.5 rounded-full border border-sky-400/25 bg-[#0e1a26] px-1.5 py-0.5 text-[10px] font-medium text-sky-200 tabular-nums">
                                    <FolderArchive className="h-2.5 w-2.5" />
                                    {stashItems.length}
                                  </span>
                                )}
                                {laptopBat && (
                                  <IdleBatteryGlyph
                                    percentage={laptopBat.percentage}
                                    isCharging={laptopBat.isCharging}
                                  />
                                )}
                              </div>
                            )}
                          </>
                        )}
                      </motion.div>
                    </div>

                    {/* Live Toast Morphing */}
                    <AnimatePresence initial={false}>
                      {activeToast && (
                        <motion.div
                          initial={{ opacity: 0, height: 0 }}
                          animate={{ opacity: 1, height: "auto" }}
                          exit={{ opacity: 0, height: 0 }}
                          transition={DYNAMIC_ISLAND_SPRING}
                          style={{ willChange: "transform, opacity, height" }}
                          className="w-full"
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
                                <p className="truncate text-[10px] text-[#8E8E93]">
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
                  </motion.div>
                ) : (
                  <motion.div
                    key="expanded-shell"
                    initial={{ opacity: 0, height: 0, scale: 0.96 }}
                    animate={{ opacity: 1, height: "auto", scale: 1 }}
                    exit={{ opacity: 0, height: 0, scale: 0.96 }}
                    transition={DYNAMIC_ISLAND_SPRING}
                    style={{ willChange: "transform, opacity, height", transformOrigin: "top center" }}
                    className="flex flex-col"
                  >
                {/* Unified Persistent Header */}
                <div className="flex items-center justify-between gap-2 px-4 pt-3 pb-2">
                  <button
                    type="button"
                    onClick={() => setPillExpanded(false)}
                    className="cursor-pointer text-left text-[13px] font-bold tracking-tight text-white transition-opacity hover:opacity-80"
                    title="Collapse Pill"
                  >
                    {PILL_TAB_TITLES[activePillTab]}
                  </button>

                  <div className="flex items-center gap-2">
                    <button
                      type="button"
                      onClick={() => selectTab("battery")}
                      className="flex cursor-pointer items-center transition-transform hover:scale-105"
                      aria-label="Open Battery view"
                    >
                      <MiniBatteryRing
                        percentage={batteryPct}
                        isCharging={batteryCharging}
                      />
                    </button>
                    <div className="flex items-center gap-1.5">
                      <span className="text-[11px] font-medium text-[#8E8E93]">
                        {formatExpandedHeaderDate(now)}
                      </span>
                      <span className="text-[12px] font-bold text-white tabular-nums">
                        {formatHeaderTime(now)}
                      </span>
                    </div>
                  </div>

                  <button
                    type="button"
                    onClick={() => selectTab("media")}
                    className="flex cursor-pointer items-center justify-end pl-2"
                    aria-label="Open Media view"
                    title={media.hasSession ? media.title || "Media" : "Media"}
                  >
                    <AudioVisualizerBars active={showIdleMedia && isPillVisible} />
                  </button>
                </div>

                {/* Carousel Body: < [Active View] > */}
                <div className="flex items-center gap-1.5 px-3 py-1">
                  <motion.button
                    type="button"
                    onClick={() => stepCarousel(-1)}
                    whileHover={{ scale: 1.04 }}
                    whileTap={{ scale: 0.94 }}
                    transition={MICRO_BUTTON_SPRING}
                    aria-label="Previous pill page"
                    className="oled-interactive flex h-6 w-6 shrink-0 cursor-pointer items-center justify-center rounded-full text-white/70 transition-colors hover:text-white"
                  >
                    <ChevronLeft className="h-3.5 w-3.5" />
                  </motion.button>

                  <div className="relative min-w-0 flex-1 overflow-hidden px-0.5">
                    <AnimatePresence mode="popLayout" initial={false} custom={slideDirection}>
                      <motion.div
                        key={activePillTab}
                        custom={slideDirection}
                        variants={CAROUSEL_VARIANTS}
                        initial="enter"
                        animate="center"
                        exit="exit"
                        transition={DYNAMIC_ISLAND_SPRING}
                        style={{ willChange: "transform, opacity" }}
                        className="w-full"
                      >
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
                          />
                        )}
                        {activePillTab === "stash" && (
                          <StashView
                            activeSubTab={stashSubTab}
                            onSubTabChange={setStashSubTab}
                            items={stashItems}
                            clipboardItems={clipboardItems}
                            nowMs={now.getTime()}
                            onOpenItem={handleOpenStashItem}
                            onCopyItem={handleCopyStashItem}
                            onRemoveItem={handleRemoveStashItem}
                            onClearAll={handleClearStash}
                            onStartDragOut={handleStartDragOut}
                            onCopyClipboardItem={handleCopyClipboardItem}
                            onTogglePinClipboardItem={handleTogglePinClipboardItem}
                            onDeleteClipboardItem={handleDeleteClipboardItem}
                            onClearClipboardHistory={handleClearClipboardHistory}
                          />
                        )}
                        {activePillTab === "battery" && (
                          <BatteryView
                            devices={batteryDevices}
                            onRefresh={handleRefreshBatteries}
                          />
                        )}
                      </motion.div>
                    </AnimatePresence>
                  </div>

                  <motion.button
                    type="button"
                    onClick={() => stepCarousel(1)}
                    whileHover={{ scale: 1.04 }}
                    whileTap={{ scale: 0.94 }}
                    transition={MICRO_BUTTON_SPRING}
                    aria-label="Next pill page"
                    className="oled-interactive flex h-6 w-6 shrink-0 cursor-pointer items-center justify-center rounded-full text-white/70 transition-colors hover:text-white"
                  >
                    <ChevronRight className="h-3.5 w-3.5" />
                  </motion.button>
                </div>

                {/* Pagination Indicator Dots */}
                <div className="flex items-center justify-center gap-1.5 pt-1.5 pb-2.5">
                  {PILL_TABS.map((tab) => {
                    const isActive = activePillTab === tab;
                    return (
                      <button
                        key={tab}
                        type="button"
                        onClick={() => selectTab(tab)}
                        aria-label={`Switch to ${PILL_TAB_TITLES[tab]}`}
                        className="flex h-3 cursor-pointer items-center justify-center px-0.5"
                      >
                        <motion.span
                          animate={{ width: isActive ? 20 : 6 }}
                          transition={DYNAMIC_ISLAND_SPRING}
                          className="relative block h-1.5 overflow-hidden rounded-full bg-white/25 hover:bg-white/40"
                        >
                          {isActive && (
                            <motion.span
                              layoutId="pill-pagination-active"
                              transition={DYNAMIC_ISLAND_SPRING}
                              className="absolute inset-0 rounded-full bg-white"
                            />
                          )}
                        </motion.span>
                      </button>
                    );
                  })}
                </div>
              </motion.div>
                )}
              </AnimatePresence>
            )}
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}

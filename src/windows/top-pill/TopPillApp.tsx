import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useReducer,
  useRef,
  useState,
  type WheelEvent,
} from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { getCurrentWebview } from "@tauri-apps/api/webview";
import { AnimatePresence, motion } from "framer-motion";
import {
  BatteryWarning,
  Bell,
  BellOff,
  Bluetooth,
  CheckCircle2,
  ChevronLeft,
  ChevronRight,
  Coffee,
  Disc3,
  FolderArchive,
  Play,
  RotateCcw,
  Sun,
  Timer,
  UploadCloud,
  Volume,
  Volume1,
  Volume2,
  VolumeX,
  X,
  Zap,
} from "lucide-react";
import { resolveShellSpringPresets } from "@/stores/shellCustomization";
import { useShellStore } from "@/stores/useShellStore";
import {
  SHELL_EVENTS,
  type BatteryDevice,
  type ClipboardItem,
  type DockControlsOpenEvent,
  type DockRect,
  type EdgePeekEvent,
  type EmergencyRestoreEvent,
  type FullscreenEvent,
  type FullscreenMode,
  type MediaState,
  type NotificationsState,
  type PomodoroPhase,
  type ShellCustomizationConfig,
  type ShellNotification,
  type ShellSizePreset,
  type StartPomodoroEvent,
  type StashItem,
  type SystemBrightnessEvent,
  type SystemVolumeEvent,
} from "@/types/ipc";
import { BatteryView } from "./BatteryView";
import { MediaView } from "./MediaView";
import { NotificationsView } from "./NotificationsView";
import { PomodoroView } from "./PomodoroView";
import { StashView, type StashSubTab } from "./StashView";
import {
  computeProgressRatio,
  computeRemainingFromEnd,
  formatDurationSecs,
  resolveNextPomodoroSession,
  startCompletionChimeLoop,
  stopCompletionChime,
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
  getIdleNotificationBadgeState,
  resolveIdleOpenTab,
  shouldRenderIdleBattery,
  shouldUpdateClockSnapshot,
  stepPillTab,
  type PillTabId,
} from "./topPillHelpers";
import {
  HARDWARE_HUD_DURATION_MS,
  INCOMING_NOTIFICATION_DURATION_MS,
  INITIAL_TOP_PILL_MACHINE_STATE,
  SYSTEM_TOAST_DURATION_MS,
  computeTopPillMorphMetrics,
  getTopPillSizeMetrics,
  reduceTopPillState,
  resolveTopPillMode,
  shouldAutoOpenOnIdleHover,
  type PillToastPayload,
} from "./topPillStateMachine";

const HOVER_CLOSE_DEBOUNCE_MS = 220;
const WHEEL_STEP_COOLDOWN_MS = 240;

const DEFAULT_NOTIFICATIONS_STATE: NotificationsState = {
  items: [],
  unreadCount: 0,
  dndEnabled: false,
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
  sizePreset = "default",
}: {
  percentage: number;
  isCharging: boolean;
  sizePreset?: ShellSizePreset;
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
  const svgSizeClass =
    sizePreset === "compact"
      ? "h-[9px] w-[14px]"
      : sizePreset === "large"
        ? "h-[11px] w-[17px]"
        : "h-[10px] w-[16px]";
  const labelSizeClass =
    sizePreset === "compact"
      ? "text-[10px]"
      : sizePreset === "large"
        ? "text-[11.5px]"
        : "text-[11px]";

  return (
    <span
      className={`inline-flex items-center gap-1 ${textColor}`}
      title={`Battery ${clamped}%${isCharging ? " (Charging)" : ""}`}
    >
      <svg
        className={`${svgSizeClass} shrink-0`}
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
      <span className={`${labelSizeClass} leading-none font-semibold tabular-nums`}>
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

function HardwareHudIcon({
  kind,
  level,
  muted,
}: {
  kind: "volume" | "brightness";
  level: number;
  muted: boolean;
}) {
  if (kind === "brightness") {
    return <Sun className="h-4 w-4 shrink-0 text-amber-300" />;
  }
  if (muted || level === 0) {
    return <VolumeX className="h-4 w-4 shrink-0 text-rose-300" />;
  }
  if (level <= 33) {
    return <Volume className="h-4 w-4 shrink-0 text-emerald-300" />;
  }
  if (level <= 66) {
    return <Volume1 className="h-4 w-4 shrink-0 text-emerald-300" />;
  }
  return <Volume2 className="h-4 w-4 shrink-0 text-emerald-300" />;
}

export function TopPillApp() {
  const [now, setNow] = useState<Date>(() => new Date());
  const [machineState, dispatch] = useReducer(
    reduceTopPillState,
    INITIAL_TOP_PILL_MACHINE_STATE,
  );
  const [dragHoverCount, setDragHoverCount] = useState(0);
  const [slideDirection, setSlideDirection] = useState<-1 | 1>(1);
  const [stashSubTab, setStashSubTab] = useState<StashSubTab>("files");
  const [idleWidth, setIdleWidth] = useState<number>(DEFAULT_IDLE_PILL_WIDTH);
  const [measuredExpandedHeight, setMeasuredExpandedHeight] = useState<number>(212);
  const [measuredNotifHeight, setMeasuredNotifHeight] = useState<number>(92);
  const [measuredToastHeight, setMeasuredToastHeight] = useState<number>(86);
  const [notificationsState, setNotificationsState] = useState<NotificationsState>(
    DEFAULT_NOTIFICATIONS_STATE,
  );

  const {
    isFullscreenHidden,
    fullscreenMode,
    isEdgePeeking,
    customization,
    activePillTab,
    media,
    pomodoro,
    stashItems,
    clipboardItems,
    batteryDevices,
    setFullscreenHidden,
    setFullscreenMode,
    setEdgePeeking,
    setCustomization,
    setPillExpanded,
    setActivePillTab,
    setMedia,
    setStashItems,
    setClipboardItems,
    setBatteryDevices,
    setPomodoro,
    setPomodoroPreset,
  } = useShellStore();

  const resolvedMode = resolveTopPillMode(machineState);
  const isManualExpanded = resolvedMode === "manualExpanded";
  const pillSizeMetrics = getTopPillSizeMetrics(customization.topPillSize);
  const springPresets = resolveShellSpringPresets(customization.animationStyle);

  const { isPillVisible, showEdgeIndicator } = computeTopPillVisibility({
    fullscreenHidden: isFullscreenHidden,
    fullscreenMode,
    edgePeeking: isEdgePeeking,
    autoHidePillInFullscreen: customization.autoHidePillInFullscreen,
    edgeIndicatorMode: customization.edgeIndicatorMode,
  });

  const laptopBat = batteryDevices.find((d) => d.source === "laptop");
  const isLowBattery = Boolean(laptopBat && !laptopBat.isCharging && laptopBat.percentage <= 20);
  const batteryPct = laptopBat?.percentage ?? 100;
  const batteryCharging = laptopBat?.isCharging ?? false;

  const pillRef = useRef<HTMLDivElement | null>(null);
  const idleRowRef = useRef<HTMLDivElement | null>(null);
  const expandedContentRef = useRef<HTMLDivElement | null>(null);
  const incomingNotifRef = useRef<HTMLDivElement | null>(null);
  const systemToastRef = useRef<HTMLDivElement | null>(null);

  const closeTimerRef = useRef<number | null>(null);
  const incomingNotifTimerRef = useRef<number | null>(null);
  const toastTimerRef = useRef<number | null>(null);
  const hudTimerRef = useRef<number | null>(null);

  const endAtMsRef = useRef<number | null>(null);
  const openedAtRef = useRef<number>(0);
  const lastWheelAtRef = useRef<number>(0);
  const isDraggingOutRef = useRef(false);
  const prevBatteryRef = useRef<BatteryDevice[]>([]);
  const hadBatterySnapshotRef = useRef(false);
  const lastSentRectKeyRef = useRef<string>("");
  const pillDndEnabledRef = useRef(false);
  const dockControlsOpenRef = useRef(false);
  const hudSeqRef = useRef(0);
  const resolvedModeRef = useRef(resolvedMode);
  resolvedModeRef.current = resolvedMode;
  const customizationRef = useRef(customization);
  customizationRef.current = customization;

  useEffect(() => {
    setPillExpanded(isManualExpanded);
  }, [isManualExpanded, setPillExpanded]);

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

  const clearIncomingNotifTimer = useCallback(() => {
    if (incomingNotifTimerRef.current !== null) {
      window.clearTimeout(incomingNotifTimerRef.current);
      incomingNotifTimerRef.current = null;
    }
  }, []);

  const scheduleIncomingNotifExpiry = useCallback(
    (id: string, delayMs?: number) => {
      const effectiveDelay =
        delayMs ??
        (customizationRef.current.notificationBannerDurationMs ||
          INCOMING_NOTIFICATION_DURATION_MS);
      clearIncomingNotifTimer();
      incomingNotifTimerRef.current = window.setTimeout(() => {
        incomingNotifTimerRef.current = null;
        dispatch({ type: "DISMISS_INCOMING_NOTIFICATION", id });
      }, effectiveDelay);
    },
    [clearIncomingNotifTimer],
  );

  const showLiveToast = useCallback((payload: PillToastPayload) => {
    dispatch({
      type: "RECEIVE_SYSTEM_TOAST",
      toast: payload,
      pillDndEnabled: pillDndEnabledRef.current,
    });
    if (toastTimerRef.current !== null) {
      window.clearTimeout(toastTimerRef.current);
    }
    toastTimerRef.current = window.setTimeout(() => {
      toastTimerRef.current = null;
      dispatch({ type: "EXPIRE_SYSTEM_TOAST" });
    }, SYSTEM_TOAST_DURATION_MS);
  }, []);

  const triggerHardwareHud = useCallback(
    (kind: "volume" | "brightness", level: number, muted: boolean) => {
      const hudEnabled = customizationRef.current.hardwareHudEnabled;
      const seq = ++hudSeqRef.current;
      dispatch({
        type: "RECEIVE_HARDWARE_HUD",
        hud: { kind, level, muted, seq },
        dockControlsOpen: dockControlsOpenRef.current,
        hardwareHudEnabled: hudEnabled,
      });
      if (!hudEnabled) {
        return;
      }
      if (hudTimerRef.current !== null) {
        window.clearTimeout(hudTimerRef.current);
      }
      hudTimerRef.current = window.setTimeout(() => {
        hudTimerRef.current = null;
        dispatch({ type: "EXPIRE_HARDWARE_HUD", seq });
      }, HARDWARE_HUD_DURATION_MS);
    },
    [],
  );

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

  const morphMetrics = computeTopPillMorphMetrics({
    mode: resolvedMode,
    idleWidth,
    measuredExpandedHeight,
    measuredNotifHeight,
    measuredToastHeight,
    sizePreset: customization.topPillSize,
  });

  useEffect(() => {
    if (!customization.hardwareHudEnabled && machineState.hardwareHud !== null) {
      if (hudTimerRef.current !== null) {
        window.clearTimeout(hudTimerRef.current);
        hudTimerRef.current = null;
      }
      dispatch({ type: "EXPIRE_HARDWARE_HUD" });
    }
  }, [customization.hardwareHudEnabled, machineState.hardwareHud]);

  useEffect(() => {
    if (
      !customization.notificationExpandEnabled &&
      machineState.incomingNotification !== null
    ) {
      clearIncomingNotifTimer();
      dispatch({ type: "DISMISS_INCOMING_NOTIFICATION" });
      void invoke("clear_top_pill_alert_peek").catch(() => {});
    }
  }, [
    clearIncomingNotifTimer,
    customization.notificationExpandEnabled,
    machineState.incomingNotification,
  ]);

  useEffect(() => {
    if (!customization.pomodoroChimeEnabled) {
      stopCompletionChime();
    }
  }, [customization.pomodoroChimeEnabled]);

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
    const isNonIdle = resolvedMode !== "idle";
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
      isExpanded: isManualExpanded,
      expandedWidth: pillSizeMetrics.expandedWidth,
      expandedMinHeight: Math.max(pillSizeMetrics.expandedMinHeight, morphMetrics.height),
      isDragHovering: resolvedMode === "dragDrop",
      dropZoneWidth: pillSizeMetrics.dropZoneWidth,
      dropZoneHeight: pillSizeMetrics.dropZoneHeight,
      minWidth: isNonIdle ? morphMetrics.width : 0,
      minHeight: isNonIdle ? morphMetrics.height : 0,
    });

    const expandedFlag = isNonIdle;
    const key = `${expandedFlag ? 1 : 0}|${rect.x}:${rect.y}:${rect.width}:${rect.height}`;
    if (lastSentRectKeyRef.current === key) {
      return;
    }
    lastSentRectKeyRef.current = key;
    void invoke("set_top_pill_interactive_rects", {
      rects: [rect],
      isExpanded: expandedFlag,
    }).catch(() => {});
  }, [
    isManualExpanded,
    isPillVisible,
    morphMetrics.height,
    morphMetrics.width,
    pillSizeMetrics.dropZoneHeight,
    pillSizeMetrics.dropZoneWidth,
    pillSizeMetrics.expandedMinHeight,
    pillSizeMetrics.expandedWidth,
    resolvedMode,
  ]);

  // Clock tick aligned to minute boundaries when idle (or 15s while Stash/Notifications relative ages are visible)
  const needSubMinuteClock =
    isManualExpanded &&
    (activePillTab === "stash" || activePillTab === "notifications");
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

  // Auto-mark notifications read while Notifications view is open
  useEffect(() => {
    if (
      isManualExpanded &&
      activePillTab === "notifications" &&
      notificationsState.unreadCount > 0
    ) {
      void invoke<NotificationsState>("mark_notifications_read")
        .then(setNotificationsState)
        .catch(() => {});
    }
  }, [activePillTab, isManualExpanded, notificationsState.unreadCount]);

  // Backend IPC hydration & event listeners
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
        if (!active) return;
        pillDndEnabledRef.current = initial.dndEnabled;
        setNotificationsState(initial);
      })
      .catch(() => {});

    void invoke<ShellCustomizationConfig>("get_shell_customization")
      .then((initial) => {
        if (active) setCustomization(initial);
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
    register<ShellCustomizationConfig>(
      SHELL_EVENTS.SHELL_CUSTOMIZATION_UPDATED,
      setCustomization,
    );
    register<NotificationsState>(SHELL_EVENTS.NOTIFICATIONS_UPDATED, (payload) => {
      pillDndEnabledRef.current = payload.dndEnabled;
      setNotificationsState(payload);
    });
    register<ShellNotification>(SHELL_EVENTS.NOTIFICATION_ARRIVED, (notif) => {
      const currentMode = resolvedModeRef.current;
      const expandEnabled = customizationRef.current.notificationExpandEnabled;
      dispatch({
        type: "RECEIVE_INCOMING_NOTIFICATION",
        notification: notif,
        pillDndEnabled: pillDndEnabledRef.current,
        notificationExpandEnabled: expandEnabled,
      });
      if (
        expandEnabled &&
        !pillDndEnabledRef.current &&
        currentMode !== "manualExpanded" &&
        currentMode !== "pomodoroAlert"
      ) {
        scheduleIncomingNotifExpiry(
          notif.id,
          customizationRef.current.notificationBannerDurationMs,
        );
      }
    });
    register<SystemVolumeEvent>(SHELL_EVENTS.SYSTEM_VOLUME_CHANGED, (payload) => {
      triggerHardwareHud("volume", payload.level, payload.muted);
    });
    register<SystemBrightnessEvent>(SHELL_EVENTS.SYSTEM_BRIGHTNESS_CHANGED, (payload) => {
      triggerHardwareHud("brightness", payload.level, false);
    });
    register<DockControlsOpenEvent>(
      SHELL_EVENTS.DOCK_CONTROLS_OPEN_CHANGED,
      (payload) => {
        dockControlsOpenRef.current = payload.open;
      },
    );
    register<EmergencyRestoreEvent>(SHELL_EVENTS.EMERGENCY_RESTORE_TRIGGERED, (payload) => {
      showLiveToast(createEmergencyRestoreToast(payload.message));
    });
    register<StartPomodoroEvent>(SHELL_EVENTS.START_POMODORO, (payload) => {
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
    });
    register<FullscreenEvent>(SHELL_EVENTS.FULLSCREEN_CHANGED, (payload) => {
      const hidden = payload.isFullscreen;
      const mode: FullscreenMode =
        payload.mode ?? (hidden ? "borderlessOrVideo" : "none");
      setFullscreenHidden(hidden);
      setFullscreenMode(mode);
      if (
        mode === "exclusiveGame" ||
        (hidden && customizationRef.current.autoHidePillInFullscreen)
      ) {
        dispatch({ type: "FULLSCREEN_HIDDEN" });
      }
      if (mode !== "borderlessOrVideo") {
        setEdgePeeking(false);
      }
    });
    register<EdgePeekEvent>(SHELL_EVENTS.TOP_PILL_PEEK_CHANGED, (payload) => {
      setEdgePeeking(payload.peeking);
      if (!payload.peeking) {
        dispatch({ type: "FULLSCREEN_HIDDEN" });
        dispatch({ type: "DISMISS_INCOMING_NOTIFICATION" });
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
          autoHidePillInFullscreen: snap.customization.autoHidePillInFullscreen,
          edgeIndicatorMode: snap.customization.edgeIndicatorMode,
        }).isPillVisible;
        if (!active || !visibleNow) return;
        const payload = event.payload;
        if (payload.type === "enter") {
          dispatch({ type: "SET_DRAG_HOVERING", hovering: true });
          setDragHoverCount(payload.paths.length);
          setStashSubTab("files");
        } else if (payload.type === "over") {
          dispatch({ type: "SET_DRAG_HOVERING", hovering: true });
        } else if (payload.type === "leave") {
          dispatch({ type: "SET_DRAG_HOVERING", hovering: false });
          setDragHoverCount(0);
        } else if (payload.type === "drop") {
          dispatch({ type: "SET_DRAG_HOVERING", hovering: false });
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
                dispatch({ type: "OPEN_MANUAL" });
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
    scheduleIncomingNotifExpiry,
    selectTab,
    setClipboardItems,
    setCustomization,
    setEdgePeeking,
    setFullscreenHidden,
    setFullscreenMode,
    setMedia,
    setPomodoro,
    setStashItems,
    showLiveToast,
    triggerHardwareHud,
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

        const { pomodoroChimeEnabled, pomodoroChimeVolume } =
          useShellStore.getState().customization;
        if (pomodoroChimeEnabled) {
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
  }, [pomodoro.isRunning, setPomodoro]);

  // Measure intrinsic idle width via ResizeObserver without stretching from parent spring
  useLayoutEffect(() => {
    if (!isPillVisible || resolvedMode !== "idle") return;
    const el = idleRowRef.current;
    if (!el) return;

    const exclusive = pomodoro.isRunning;
    const sizePreset = customization.topPillSize;
    const updateWidth = () => {
      const next = computeIdlePillWidth(el.offsetWidth, exclusive, sizePreset);
      setIdleWidth((prev) => (prev === next ? prev : next));
    };

    updateWidth();
    const observer = new ResizeObserver(updateWidth);
    observer.observe(el);
    return () => observer.disconnect();
  }, [
    isPillVisible,
    resolvedMode,
    customization.topPillSize,
    customization.showIdleBattery,
    pomodoro.isRunning,
    media.hasSession,
    media.isPlaying,
    pomodoro.phase,
    stashItems.length,
    batteryDevices.length,
    laptopBat?.percentage,
    laptopBat?.isCharging,
    notificationsState.unreadCount,
    notificationsState.dndEnabled,
  ]);

  // Measure expanded content height numerically for numeric-to-numeric Framer Motion spring
  useLayoutEffect(() => {
    if (!isPillVisible || resolvedMode !== "manualExpanded") return;
    const el = expandedContentRef.current;
    if (!el) return;

    const measure = () => {
      const h = Math.min(
        pillSizeMetrics.expandedMaxHeight,
        Math.max(pillSizeMetrics.expandedMinHeight, Math.ceil(el.offsetHeight)),
      );
      setMeasuredExpandedHeight((prev) => (prev === h ? prev : h));
    };
    measure();
    const raf = window.requestAnimationFrame(measure);
    const observer = new ResizeObserver(measure);
    observer.observe(el);
    return () => {
      window.cancelAnimationFrame(raf);
      observer.disconnect();
    };
  }, [
    isPillVisible,
    resolvedMode,
    activePillTab,
    stashSubTab,
    stashItems.length,
    clipboardItems.length,
    batteryDevices.length,
    notificationsState.items.length,
    notificationsState.dndEnabled,
    customization.topPillSize,
    pillSizeMetrics.expandedMaxHeight,
    pillSizeMetrics.expandedMinHeight,
  ]);

  // Measure IncomingNotification & SystemToast heights numerically
  useLayoutEffect(() => {
    if (!isPillVisible) return;
    if (resolvedMode === "incomingNotification" && incomingNotifRef.current) {
      const el = incomingNotifRef.current;
      const measure = () => {
        const h = Math.ceil(el.offsetHeight);
        if (h > 0) setMeasuredNotifHeight((prev) => (prev === h ? prev : h));
      };
      measure();
      const observer = new ResizeObserver(measure);
      observer.observe(el);
      return () => observer.disconnect();
    }
    if (resolvedMode === "systemToast" && systemToastRef.current) {
      const el = systemToastRef.current;
      const measure = () => {
        const h = Math.ceil(el.offsetHeight);
        if (h > 0) setMeasuredToastHeight((prev) => (prev === h ? prev : h));
      };
      measure();
      const observer = new ResizeObserver(measure);
      observer.observe(el);
      return () => observer.disconnect();
    }
  }, [isPillVisible, resolvedMode, machineState.incomingNotification, machineState.systemToast]);

  // Report hit-tested active capsule rect to Rust without resizing native HWND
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
    resolvedMode,
    morphMetrics.width,
    morphMetrics.height,
  ]);

  useEffect(() => {
    return () => {
      if (closeTimerRef.current !== null) window.clearTimeout(closeTimerRef.current);
      if (incomingNotifTimerRef.current !== null) {
        window.clearTimeout(incomingNotifTimerRef.current);
      }
      if (toastTimerRef.current !== null) window.clearTimeout(toastTimerRef.current);
      if (hudTimerRef.current !== null) window.clearTimeout(hudTimerRef.current);
      stopCompletionChime();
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
    dispatch({ type: "OPEN_MANUAL" });
  };

  const handleMouseEnter = () => {
    clearPendingClose();
    if (!isPillVisible) return;
    if (resolvedMode === "incomingNotification") {
      clearIncomingNotifTimer();
      return;
    }
    if (shouldAutoOpenOnIdleHover(resolvedMode)) {
      openPillFromIdle();
    }
  };

  const handleMouseLeave = () => {
    clearPendingClose();
    if (resolvedMode === "incomingNotification" && machineState.incomingNotification) {
      scheduleIncomingNotifExpiry(machineState.incomingNotification.id, 1800);
      return;
    }
    if (!isManualExpanded || isDraggingOutRef.current) return;
    closeTimerRef.current = window.setTimeout(() => {
      closeTimerRef.current = null;
      if (!isDraggingOutRef.current) {
        dispatch({ type: "CLOSE_MANUAL" });
      }
    }, HOVER_CLOSE_DEBOUNCE_MS);
  };

  const handleIdleClick = () => {
    if (!isPillVisible || resolvedMode === "dragDrop") return;
    if (!isManualExpanded) {
      openPillFromIdle();
    } else if (Date.now() - openedAtRef.current > 280) {
      dispatch({ type: "CLOSE_MANUAL" });
    }
  };

  const handleOpenNotificationsTab = () => {
    clearIncomingNotifTimer();
    void invoke("clear_top_pill_alert_peek").catch(() => {});
    selectTab("notifications");
    dispatch({ type: "OPEN_MANUAL" });
    openedAtRef.current = Date.now();
  };

  const handleExpandedWheel = (event: WheelEvent<HTMLDivElement>) => {
    if (!isManualExpanded) return;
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
    stopCompletionChime();
    dispatch({ type: "RESOLVE_POMODORO_ALERT" });
    endAtMsRef.current = null;
    setPomodoroPreset(phase, minutes);
  };

  const handleTogglePomodoro = () => {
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
  };

  const handleResetPomodoro = () => {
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
  };

  const handlePomodoroAlertStartNext = () => {
    const alert = machineState.pomodoroAlert;
    if (!alert) return;
    stopCompletionChime();
    warmUpAudioContext();
    const { nextPhase, minutes } = resolveNextPomodoroSession(
      alert.finishedPhase,
      alert.completedSessions,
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
  };

  const handlePomodoroAlertDismiss = () => {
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
  };

  const handleDismissIncomingNotification = (id: string) => {
    clearIncomingNotifTimer();
    dispatch({ type: "DISMISS_INCOMING_NOTIFICATION", id });
    void invoke("clear_top_pill_alert_peek").catch(() => {});
    void invoke<NotificationsState>("dismiss_notification", { id })
      .then(setNotificationsState)
      .catch(() => {});
  };

  const handleToggleDnd = () => {
    const nextDnd = !notificationsState.dndEnabled;
    pillDndEnabledRef.current = nextDnd;
    setNotificationsState((prev) => ({ ...prev, dndEnabled: nextDnd }));
    void invoke<NotificationsState>("set_dnd_enabled", { enabled: nextDnd })
      .then((fresh) => {
        pillDndEnabledRef.current = fresh.dndEnabled;
        setNotificationsState(fresh);
      })
      .catch(() => {});
  };

  const handleDismissNotification = (id: string) => {
    setNotificationsState((prev) => ({
      ...prev,
      items: prev.items.filter((item) => item.id !== id),
    }));
    void invoke<NotificationsState>("dismiss_notification", { id })
      .then(setNotificationsState)
      .catch(() => {});
  };

  const handleClearAllNotifications = () => {
    setNotificationsState((prev) => ({ ...prev, items: [], unreadCount: 0 }));
    void invoke<NotificationsState>("clear_all_notifications")
      .then(setNotificationsState)
      .catch(() => {});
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
  const showIdleBatteryGlyph = shouldRenderIdleBattery(
    customization.showIdleBattery,
    laptopBat,
  );
  const isExclusivePomodoro = pomodoro.isRunning;
  const idleOuterPadClass =
    customization.topPillSize === "compact"
      ? "px-2.5 py-1"
      : customization.topPillSize === "large"
        ? "px-4 py-1.5"
        : "px-3.5 py-1.5";
  const idleInnerRowHeightClass =
    customization.topPillSize === "large" ? "h-[26px]" : "h-[22px]";
  const idleGapClass =
    customization.topPillSize === "compact"
      ? "gap-2"
      : customization.topPillSize === "large"
        ? "gap-3"
        : "gap-2.5";
  const idleTimeClass =
    customization.topPillSize === "compact"
      ? "text-[11px]"
      : customization.topPillSize === "large"
        ? "text-[13px]"
        : "text-xs";
  const idleDateClass =
    customization.topPillSize === "compact"
      ? "text-[10px]"
      : customization.topPillSize === "large"
        ? "text-[11.5px]"
        : "text-[11px]";
  const expandedHeaderPadClass =
    customization.topPillSize === "compact"
      ? "px-3.5 pt-2.5 pb-1.5"
      : customization.topPillSize === "large"
        ? "px-4.5 pt-3 pb-2"
        : "px-4 pt-3 pb-2";
  const expandedCarouselPadClass =
    customization.topPillSize === "compact"
      ? "px-2.5 py-0.5"
      : customization.topPillSize === "large"
        ? "px-3.5 py-1"
        : "px-3 py-1";
  const pomodoroRatio = computeProgressRatio(
    pomodoro.remainingSecs,
    pomodoro.totalSecs,
  );
  const unreadCount = notificationsState.unreadCount;
  const pillDndEnabled = notificationsState.dndEnabled;
  const idleNotifBadge = getIdleNotificationBadgeState(pillDndEnabled, unreadCount);

  const pomoAlert = machineState.pomodoroAlert;
  const incomingNotif = machineState.incomingNotification;
  const systemToast = machineState.systemToast;
  const hardwareHud = machineState.hardwareHud;

  const pomoAlertNext = pomoAlert
    ? resolveNextPomodoroSession(pomoAlert.finishedPhase, pomoAlert.completedSessions)
    : null;
  const pomoAlertIsBreakFinished =
    pomoAlert?.finishedPhase === "shortBreak" ||
    pomoAlert?.finishedPhase === "longBreak";

  return (
    <div className="pointer-events-none relative flex h-full w-full items-start justify-center bg-transparent pt-1">
      <AnimatePresence>
        {showEdgeIndicator && (
          <motion.div
            key="top-pill-edge-indicator"
            initial={{ opacity: 0, scaleX: 0.72, y: -4 }}
            animate={{ opacity: 1, scaleX: 1, y: 0 }}
            exit={{ opacity: 0, scaleX: 0.72, y: -4 }}
            transition={springPresets.edgeIndicator}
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
            initial={{
              opacity: 0,
              y: -24,
              scale: 0.94,
              width: morphMetrics.width,
              height: morphMetrics.height,
              borderRadius: morphMetrics.borderRadius,
            }}
            animate={{
              opacity: 1,
              y: 0,
              scale: 1,
              width: morphMetrics.width,
              height: morphMetrics.height,
              borderRadius: morphMetrics.borderRadius,
            }}
            exit={{ opacity: 0, y: -24, scale: 0.94 }}
            transition={springPresets.topPillMorph}
            onMouseEnter={handleMouseEnter}
            onMouseLeave={handleMouseLeave}
            onWheel={handleExpandedWheel}
            onAnimationComplete={() => syncInteractiveRects()}
            style={{
              transformOrigin: "top center",
              willChange: "transform, width, height",
            }}
            className={`relative pointer-events-auto overflow-hidden text-white/95 ${
              resolvedMode === "dragDrop"
                ? "border border-emerald-400/55 bg-[#05120c] px-3 py-2 shadow-[0_10px_28px_rgba(16,185,129,0.24)]"
                : resolvedMode === "pomodoroAlert"
                  ? pomoAlertIsBreakFinished
                    ? "glass-surface border border-emerald-400/40 shadow-[0_0_26px_rgba(34,197,94,0.22)]"
                    : "glass-surface border border-rose-400/40 shadow-[0_0_26px_rgba(255,77,90,0.24)]"
                  : "glass-surface glass-border"
            }`}
          >
            {resolvedMode === "dragDrop" ? (
              <motion.div
                initial={{ opacity: 0.65, scale: 0.96 }}
                animate={{ opacity: 1, scale: 1 }}
                transition={springPresets.topPillMorph}
                style={{ willChange: "transform, opacity" }}
                className="flex h-full items-center justify-center gap-2.5 rounded-2xl border border-dashed border-emerald-300/45 bg-[#0a1d14] px-4 py-3 text-emerald-100"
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
                {resolvedMode === "manualExpanded" && (
                  <motion.div
                    key="manual-expanded-shell"
                    ref={expandedContentRef}
                    initial={{ opacity: 0, scale: 0.97 }}
                    animate={{ opacity: 1, scale: 1 }}
                    exit={{ opacity: 0, scale: 0.97 }}
                    transition={springPresets.topPillMorph}
                    style={{ willChange: "transform, opacity", transformOrigin: "top center" }}
                    className="flex flex-col"
                  >
                    {/* Unified Persistent Header */}
                    <div className={`flex items-center justify-between gap-2 ${expandedHeaderPadClass}`}>
                      <button
                        type="button"
                        onClick={() => dispatch({ type: "CLOSE_MANUAL" })}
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
                    <div className={`flex items-center gap-1.5 ${expandedCarouselPadClass}`}>
                      <motion.button
                        type="button"
                        onClick={() => stepCarousel(-1)}
                        whileHover={{ scale: 1.04 }}
                        whileTap={{ scale: 0.94 }}
                        transition={springPresets.microButton}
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
                            transition={springPresets.topPillMorph}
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
                            {activePillTab === "notifications" && (
                              <NotificationsView
                                state={notificationsState}
                                nowMs={now.getTime()}
                                onToggleDnd={handleToggleDnd}
                                onDismiss={handleDismissNotification}
                                onClearAll={handleClearAllNotifications}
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
                        transition={springPresets.microButton}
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
                        const hasUnreadDot =
                          tab === "notifications" &&
                          idleNotifBadge.showPaginationDot &&
                          !isActive;
                        return (
                          <button
                            key={tab}
                            type="button"
                            onClick={() => selectTab(tab)}
                            aria-label={`Switch to ${PILL_TAB_TITLES[tab]}`}
                            className="relative flex h-3 cursor-pointer items-center justify-center px-0.5"
                          >
                            <motion.span
                              animate={{ width: isActive ? 20 : 6 }}
                              transition={springPresets.topPillMorph}
                              className={`relative block h-1.5 overflow-hidden rounded-full ${
                                hasUnreadDot
                                  ? "bg-sky-400 shadow-[0_0_6px_rgba(56,189,248,0.85)]"
                                  : "bg-white/25 hover:bg-white/40"
                              }`}
                            >
                              {isActive && (
                                <motion.span
                                  layoutId="pill-pagination-active"
                                  transition={springPresets.topPillMorph}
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

                {resolvedMode === "pomodoroAlert" && pomoAlert && pomoAlertNext && (
                  <motion.div
                    key="pomodoro-alert-shell"
                    initial={{ opacity: 0, scale: 0.95 }}
                    animate={{ opacity: 1, scale: 1 }}
                    exit={{ opacity: 0, scale: 0.95 }}
                    transition={springPresets.topPillMorph}
                    className="flex h-full w-full items-center justify-between gap-2.5 px-3.5 py-2.5"
                  >
                    <div className="flex min-w-0 items-center gap-2.5">
                      <div
                        className={`flex h-9 w-9 shrink-0 items-center justify-center rounded-full border ${
                          pomoAlertIsBreakFinished
                            ? "border-emerald-400/40 bg-[#0e2217] text-emerald-300 shadow-[0_0_16px_rgba(34,197,94,0.3)]"
                            : "border-rose-400/40 bg-[#271217] text-rose-300 shadow-[0_0_16px_rgba(255,77,90,0.32)]"
                        }`}
                      >
                        {pomoAlertIsBreakFinished ? (
                          <CheckCircle2 className="h-4.5 w-4.5" />
                        ) : (
                          <Coffee className="h-4.5 w-4.5" />
                        )}
                      </div>
                      <div className="min-w-0">
                        <p className="truncate text-[12px] font-semibold text-white">
                          {pomoAlertIsBreakFinished
                            ? "Break Finished"
                            : "Focus Session Complete"}
                        </p>
                        <p className="truncate text-[10px] text-[#8E8E93] tabular-nums">
                          {pomoAlertIsBreakFinished
                            ? "Ready for next 25m focus"
                            : `Session #${pomoAlert.completedSessions} • ${pomoAlertNext.minutes}m break next`}
                        </p>
                      </div>
                    </div>

                    <div className="flex shrink-0 items-center gap-1.5">
                      <motion.button
                        type="button"
                        onClick={handlePomodoroAlertStartNext}
                        whileHover={{ scale: 1.04 }}
                        whileTap={{ scale: 0.94 }}
                        transition={springPresets.microButton}
                        className={`flex h-7 cursor-pointer items-center gap-1 rounded-full px-2.5 text-[10.5px] font-semibold text-white shadow-sm ${
                          pomoAlertIsBreakFinished
                            ? "bg-[#FF4D5A] shadow-[0_2px_10px_rgba(255,77,90,0.36)]"
                            : "bg-emerald-500 text-black shadow-[0_2px_10px_rgba(34,197,94,0.36)]"
                        }`}
                      >
                        <Play className="h-3 w-3 fill-current" />
                        <span>{pomoAlertNext.actionLabel}</span>
                      </motion.button>

                      <motion.button
                        type="button"
                        onClick={handlePomodoroAlertDismiss}
                        whileHover={{ scale: 1.04 }}
                        whileTap={{ scale: 0.94 }}
                        transition={springPresets.microButton}
                        className="oled-interactive h-7 cursor-pointer rounded-full px-2.5 text-[10.5px] font-medium text-white/80 hover:text-white"
                      >
                        Dismiss
                      </motion.button>
                    </div>
                  </motion.div>
                )}

                {resolvedMode === "incomingNotification" && incomingNotif && (
                  <motion.div
                    key={`incoming-notif-${incomingNotif.id}`}
                    ref={incomingNotifRef}
                    initial={{ opacity: 0, scale: 0.96 }}
                    animate={{ opacity: 1, scale: 1 }}
                    exit={{ opacity: 0, scale: 0.96 }}
                    transition={springPresets.topPillMorph}
                    onClick={handleOpenNotificationsTab}
                    className="flex w-full cursor-pointer items-start justify-between gap-2.5 px-3.5 py-2.5"
                  >
                    <div className="flex min-w-0 flex-1 items-start gap-2.5">
                      <span
                        className={`mt-0.5 flex h-8 w-8 shrink-0 items-center justify-center rounded-full border ${
                          incomingNotif.source === "internal"
                            ? "border-emerald-400/30 bg-[#0d2117] text-emerald-300"
                            : "border-sky-400/30 bg-[#0e1a26] text-sky-300"
                        }`}
                      >
                        <Bell className="h-4 w-4" />
                      </span>
                      <div className="min-w-0 flex-1">
                        <div className="flex items-center gap-1.5">
                          <span className="truncate text-[9.5px] font-semibold uppercase tracking-wider text-sky-300/90">
                            {incomingNotif.appName}
                          </span>
                          <span className="text-[9px] text-white/35">• now</span>
                        </div>
                        {incomingNotif.title && (
                          <p className="truncate text-[11.5px] font-semibold text-white/95">
                            {incomingNotif.title}
                          </p>
                        )}
                        {incomingNotif.body && (
                          <p className="mt-0.5 line-clamp-2 text-[10px] leading-snug text-[#8E8E93]">
                            {incomingNotif.body}
                          </p>
                        )}
                      </div>
                    </div>

                    <motion.button
                      type="button"
                      onClick={(e) => {
                        e.stopPropagation();
                        handleDismissIncomingNotification(incomingNotif.id);
                      }}
                      whileHover={{ scale: 1.08 }}
                      whileTap={{ scale: 0.92 }}
                      transition={springPresets.microButton}
                      aria-label="Dismiss incoming notification"
                      title="Dismiss"
                      className="oled-interactive mt-0.5 flex h-6 w-6 shrink-0 cursor-pointer items-center justify-center rounded-full text-white/70 hover:text-white"
                    >
                      <X className="h-3 w-3" />
                    </motion.button>
                  </motion.div>
                )}

                {resolvedMode === "hardwareHud" && hardwareHud && (
                  <motion.div
                    key={`hud-${hardwareHud.kind}`}
                    initial={{ opacity: 0, scale: 0.95 }}
                    animate={{ opacity: 1, scale: 1 }}
                    exit={{ opacity: 0, scale: 0.95 }}
                    transition={springPresets.topPillMorph}
                    className="flex h-full w-full items-center gap-2.5 px-3.5"
                  >
                    <HardwareHudIcon
                      kind={hardwareHud.kind}
                      level={hardwareHud.level}
                      muted={hardwareHud.muted}
                    />
                    <div className="h-1.5 flex-1 overflow-hidden rounded-full bg-[#1a1a21]">
                      <div
                        className={`h-full w-full origin-left rounded-full transition-transform duration-100 ease-out ${
                          hardwareHud.kind === "brightness"
                            ? "bg-amber-300"
                            : hardwareHud.muted
                              ? "bg-rose-400/75"
                              : "bg-emerald-400"
                        }`}
                        style={{
                          transform: `scaleX(${
                            hardwareHud.muted
                              ? 0
                              : Math.min(1, Math.max(0, hardwareHud.level / 100))
                          })`,
                          willChange: "transform",
                        }}
                      />
                    </div>
                    <span className="w-[34px] shrink-0 text-right text-[11px] font-semibold text-white/95 tabular-nums">
                      {hardwareHud.muted ? "Mute" : `${hardwareHud.level}%`}
                    </span>
                  </motion.div>
                )}

                {(resolvedMode === "idle" || resolvedMode === "systemToast") && (
                  <motion.div
                    key="idle-shell"
                    initial={{ opacity: 0, scale: 0.96 }}
                    animate={{ opacity: 1, scale: 1 }}
                    exit={{ opacity: 0, scale: 0.96 }}
                    transition={springPresets.topPillMorph}
                    style={{ willChange: "transform, opacity" }}
                    className={`flex flex-col items-center ${idleOuterPadClass}`}
                  >
                    <div
                      ref={idleRowRef}
                      onClick={handleIdleClick}
                      className={`inline-flex ${idleInnerRowHeightClass} w-max shrink-0 cursor-pointer items-center justify-center whitespace-nowrap`}
                    >
                      <motion.div
                        key={isExclusivePomodoro ? "pomo-exclusive" : "idle-standard"}
                        initial={{ opacity: 0, scale: 0.95 }}
                        animate={{ opacity: 1, scale: 1 }}
                        transition={springPresets.topPillMorph}
                        className={`inline-flex items-center justify-center ${idleGapClass}`}
                      >
                        {isExclusivePomodoro ? (
                          <div className="inline-flex items-center gap-2">
                            <MiniProgressRing
                              ratio={pomodoroRatio}
                              phase={pomodoro.phase}
                              glowing
                            />
                            <Timer className="h-3.5 w-3.5 shrink-0 text-white/80" aria-hidden="true" />
                            <span className={`${idleTimeClass} leading-none font-bold tracking-tight text-white tabular-nums`}>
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
                              <span className={`${idleTimeClass} font-bold tracking-tight text-white tabular-nums`}>
                                {formatHeaderTime(now)}
                              </span>
                              <span className={`${idleDateClass} font-medium text-[#8E8E93]`}>
                                {formatIdleDate(now)}
                              </span>
                            </div>

                            {(showIdlePomodoro ||
                              stashItems.length > 0 ||
                              idleNotifBadge.showBadge ||
                              showIdleBatteryGlyph) && (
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
                                {idleNotifBadge.showBadge && (
                                  <button
                                    type="button"
                                    onClick={(e) => {
                                      e.stopPropagation();
                                      handleOpenNotificationsTab();
                                    }}
                                    title={
                                      pillDndEnabled
                                        ? idleNotifBadge.showUnreadCount
                                          ? `Do Not Disturb On — ${unreadCount} unread`
                                          : "Do Not Disturb On — Open Notifications"
                                        : `${unreadCount} unread notifications`
                                    }
                                    aria-label="Open Notifications"
                                    className={`flex cursor-pointer items-center gap-0.5 rounded-full border px-1.5 py-0.5 text-[10px] font-semibold tabular-nums transition-colors ${
                                      pillDndEnabled
                                        ? idleNotifBadge.showUnreadCount
                                          ? "border-indigo-400/45 bg-indigo-500/25 text-indigo-100 hover:bg-indigo-500/35"
                                          : "border-indigo-400/30 bg-indigo-500/15 text-indigo-300"
                                        : "border-sky-400/35 bg-sky-500/20 text-sky-200 hover:bg-sky-500/30"
                                    }`}
                                  >
                                    {pillDndEnabled ? (
                                      <BellOff className="h-2.5 w-2.5" />
                                    ) : (
                                      <Bell className="h-2.5 w-2.5" />
                                    )}
                                    {idleNotifBadge.showUnreadCount && (
                                      <span>{idleNotifBadge.badgeText}</span>
                                    )}
                                  </button>
                                )}
                                {showIdleBatteryGlyph && laptopBat && (
                                  <IdleBatteryGlyph
                                    percentage={laptopBat.percentage}
                                    isCharging={laptopBat.isCharging}
                                    sizePreset={customization.topPillSize}
                                  />
                                )}
                              </div>
                            )}
                          </>
                        )}
                      </motion.div>
                    </div>

                    {resolvedMode === "systemToast" && systemToast && (
                      <div
                        ref={systemToastRef}
                        className="mt-1.5 flex w-full items-center justify-between gap-2 border-t border-white/10 pt-1.5 pb-1"
                      >
                        <div className="flex min-w-0 items-center gap-2">
                          <span
                            className={`flex h-6 w-6 shrink-0 items-center justify-center rounded-full ${
                              systemToast.kind === "low-battery"
                                ? "bg-[#221015] text-rose-300"
                                : systemToast.kind === "emergency-restore"
                                  ? "bg-[#0d2117] text-emerald-300"
                                  : systemToast.kind === "pomodoro"
                                    ? "bg-[#241117] text-rose-300"
                                    : "bg-[#0e1a26] text-sky-300"
                            }`}
                          >
                            {systemToast.kind === "low-battery" ? (
                              <BatteryWarning className="h-3.5 w-3.5" />
                            ) : systemToast.kind === "emergency-restore" ? (
                              <RotateCcw className="h-3.5 w-3.5" />
                            ) : systemToast.kind === "pomodoro" ? (
                              <Timer className="h-3.5 w-3.5" />
                            ) : (
                              <Bluetooth className="h-3.5 w-3.5" />
                            )}
                          </span>
                          <div className="min-w-0">
                            <p className="truncate text-[11px] font-medium text-white/95">
                              {systemToast.title}
                            </p>
                            <p className="truncate text-[10px] text-[#8E8E93]">
                              {systemToast.subtitle}
                            </p>
                          </div>
                        </div>
                        <span
                          className={`shrink-0 text-[11px] font-semibold tabular-nums ${
                            systemToast.kind === "low-battery"
                              ? "text-rose-300"
                              : "text-emerald-300"
                          }`}
                        >
                          {systemToast.badgeText ?? `${systemToast.percentage ?? 0}%`}
                        </span>
                      </div>
                    )}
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

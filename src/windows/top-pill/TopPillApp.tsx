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
  IconBatteryWarning,
  IconBell,
  IconBellOff,
  IconBluetooth,
  IconCheckCircle,
  IconChevronUp,
  IconCoffee,
  IconFolderArchive,
  IconMediaDisc,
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
  IconZap,
} from "@/components/icons/ShellIcons";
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
    x: direction >= 0 ? 28 : -28,
    opacity: 0,
    scale: 0.96,
  }),
  center: {
    x: 0,
    opacity: 1,
    scale: 1,
  },
  exit: (direction: number) => ({
    x: direction >= 0 ? -28 : 28,
    opacity: 0,
    scale: 0.97,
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
    <span className="flex h-4 items-end gap-[2.5px]" aria-hidden="true">
      {heights.map((base, idx) =>
        active ? (
          <motion.span
            key={idx}
            className="h-4 w-[2.5px] origin-bottom rounded-full bg-[#8B9DFF]"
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
            className="h-4 w-[2.5px] origin-bottom rounded-full bg-[#646B78]"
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
  const fillWidth = Math.max(1.4, (clamped / 100) * 11.4);
  const fillColor =
    tone === "charging"
      ? "#34D399"
      : tone === "low"
        ? "#F87171"
        : "#F8FAFC";
  const textColor =
    tone === "charging"
      ? "text-[#34D399]"
      : tone === "low"
        ? "text-[#F87171]"
        : "text-[#F8FAFC]";
  const svgSizeClass =
    sizePreset === "compact"
      ? "h-[11px] w-[17px]"
      : sizePreset === "large"
        ? "h-[13px] w-[21px]"
        : "h-[12px] w-[19px]";
  const labelSizeClass =
    sizePreset === "compact"
      ? "text-[11.5px]"
      : sizePreset === "large"
        ? "text-[14px]"
        : "text-[13px]";

  return (
    <span
      className={`inline-flex items-center gap-1.5 ${textColor}`}
      title={`Battery ${clamped}%${isCharging ? " (Charging)" : ""}`}
    >
      <svg
        className={`${svgSizeClass} shrink-0`}
        viewBox="0 0 19 12"
        fill="none"
        aria-hidden="true"
      >
        <rect
          x="0.8"
          y="1.2"
          width="15"
          height="9.6"
          rx="2.4"
          fill="currentColor"
          fillOpacity="0.12"
          stroke="currentColor"
          strokeOpacity="0.54"
          strokeWidth="1.25"
        />
        <rect
          x="2.6"
          y="3.1"
          width={fillWidth}
          height="5.8"
          rx="1.1"
          fill={fillColor}
        />
        <path
          d="M16.7 4C17.5 4 18 4.55 18 6C18 7.45 17.5 8 16.7 8V4Z"
          fill="currentColor"
          fillOpacity="0.54"
        />
      </svg>
      {isCharging && (
        <IconZap active glowColor="rgba(52, 211, 153, 0.5)" className="-ml-0.5 h-3 w-3 shrink-0 text-[#34D399]" />
      )}
      <span className={`${labelSizeClass} leading-none font-semibold tracking-[-0.015em] tabular-nums`}>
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
  const radius = 7.2;
  const circumference = 2 * Math.PI * radius;
  const offset = circumference * (1 - clamped / 100);
  const strokeColor = isCharging
    ? "#34D399"
    : clamped <= 20
      ? "#F87171"
      : clamped <= 45
        ? "#FBBF24"
        : "#34D399";

  return (
    <span
      className="relative flex h-[18px] w-[18px] shrink-0 items-center justify-center"
      title={`Battery ${clamped}%${isCharging ? " (Charging)" : ""}`}
    >
      <svg className="h-[18px] w-[18px] -rotate-90" viewBox="0 0 20 20" aria-hidden="true">
        <circle
          cx="10"
          cy="10"
          r={radius}
          fill="none"
          stroke="rgba(255,255,255,0.12)"
          strokeWidth="2"
        />
        <circle
          cx="10"
          cy="10"
          r={radius}
          fill="none"
          stroke={strokeColor}
          strokeWidth="2"
          strokeLinecap="round"
          strokeDasharray={circumference}
          strokeDashoffset={offset}
          style={{
            transition: "stroke-dashoffset 280ms cubic-bezier(0.22, 1, 0.36, 1)",
          }}
        />
      </svg>
      {isCharging ? (
        <IconZap className="absolute h-2.5 w-2.5 text-[#34D399]" />
      ) : (
        <span
          className="absolute h-1.5 w-1.5 rounded-full"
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
}: {
  ratio: number;
  phase: PomodoroPhase;
}) {
  const radius = 6.5;
  const circumference = 2 * Math.PI * radius;
  const offset = circumference * (1 - Math.min(1, Math.max(0, ratio)));
  const isBreak = phase === "shortBreak" || phase === "longBreak";
  const accentColor = isBreak ? "#FBBF24" : "#34D399";

  return (
    <span className="relative flex h-[17px] w-[17px] shrink-0 items-center justify-center">
      <svg className="h-[17px] w-[17px] -rotate-90" viewBox="0 0 18 18" aria-hidden="true">
        <circle
          cx="9"
          cy="9"
          r={radius}
          fill="none"
          stroke="rgba(255,255,255,0.12)"
          strokeWidth="2"
        />
        <circle
          cx="9"
          cy="9"
          r={radius}
          fill="none"
          stroke={accentColor}
          strokeWidth="2"
          strokeLinecap="round"
          strokeDasharray={circumference}
          strokeDashoffset={offset}
        />
      </svg>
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
    return <IconSun active glowColor="rgba(251, 191, 36, 0.45)" className="h-5 w-5 shrink-0 text-[#FBBF24]" />;
  }
  if (muted || level === 0) {
    return <IconVolumeMute active glowColor="rgba(248, 113, 113, 0.48)" className="h-5 w-5 shrink-0 text-[#F87171]" />;
  }
  if (level <= 33) {
    return <IconVolumeLow active className="h-5 w-5 shrink-0 text-[#F8FAFC]" />;
  }
  if (level <= 66) {
    return <IconVolumeMid active className="h-5 w-5 shrink-0 text-[#F8FAFC]" />;
  }
  return <IconVolumeHigh active className="h-5 w-5 shrink-0 text-[#F8FAFC]" />;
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
  const [measuredExpandedHeight, setMeasuredExpandedHeight] = useState<number>(236);
  const [measuredNotifHeight, setMeasuredNotifHeight] = useState<number>(106);
  const [measuredToastHeight, setMeasuredToastHeight] = useState<number>(100);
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
      ? "px-3 py-[4px]"
      : customization.topPillSize === "large"
        ? "px-4 py-[6px]"
        : "px-3.5 py-[5px]";
  const idleInnerRowHeightClass =
    customization.topPillSize === "compact"
      ? "h-[24px]"
      : customization.topPillSize === "large"
        ? "h-[32px]"
        : "h-[28px]";
  const idleGapClass =
    customization.topPillSize === "compact"
      ? "gap-2"
      : customization.topPillSize === "large"
        ? "gap-3"
        : "gap-2.5";
  const idleTimeClass =
    customization.topPillSize === "compact"
      ? "text-[13px]"
      : customization.topPillSize === "large"
        ? "text-[16px]"
        : "text-[14.5px]";
  const idleDateClass =
    customization.topPillSize === "compact"
      ? "text-[11.5px]"
      : customization.topPillSize === "large"
        ? "text-[14px]"
        : "text-[13px]";
  const expandedHeaderPadClass =
    customization.topPillSize === "compact"
      ? "px-3 pt-2.5 pb-1.5"
      : customization.topPillSize === "large"
        ? "px-4 pt-3 pb-1.5"
        : "px-3.5 pt-3 pb-1.5";
  const expandedBodyPadClass =
    customization.topPillSize === "compact"
      ? "px-3 pb-2.5"
      : customization.topPillSize === "large"
        ? "px-4 pb-3"
        : "px-3.5 pb-3";
  const pomodoroRatio = computeProgressRatio(
    pomodoro.remainingSecs,
    pomodoro.totalSecs,
  );
  const unreadCount = notificationsState.unreadCount;
  const pillDndEnabled = notificationsState.dndEnabled;
  const idleNotifBadge = getIdleNotificationBadgeState(pillDndEnabled, unreadCount);
  const hasIdleMiddleZone =
    showIdleMedia || showIdlePomodoro || stashItems.length > 0 || idleNotifBadge.showBadge;
  const hasIdleBatteryZone = showIdleBatteryGlyph && Boolean(laptopBat);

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
              background:
                "linear-gradient(180deg, rgba(13, 14, 18, 0.94), rgba(4, 5, 7, 0.94))",
              border: "1px solid rgba(255, 255, 255, 0.14)",
              boxShadow:
                "inset 0 1px 0 rgba(255, 255, 255, 0.12), 0 2px 8px rgba(0, 0, 0, 0.6)",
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
            transition={springPresets.morphTransition}
            onMouseEnter={handleMouseEnter}
            onMouseLeave={handleMouseLeave}
            onWheel={handleExpandedWheel}
            onAnimationComplete={() => syncInteractiveRects()}
            style={{
              transformOrigin: "top center",
              willChange: "transform, width, height",
            }}
            className={`glass-surface glass-border relative pointer-events-auto overflow-hidden text-[#F8FAFC] ${
              resolvedMode === "dragDrop" ? "p-2.5" : ""
            }`}
          >
            {resolvedMode === "dragDrop" ? (
              <motion.div
                initial={{ opacity: 0, scale: 0.96, y: 4 }}
                animate={{ opacity: 1, scale: 1, y: 0 }}
                transition={springPresets.contentTransition}
                style={{ willChange: "transform, opacity" }}
                className="recessed-well flex h-full items-center justify-center gap-3 rounded-[14px] border border-dashed border-[#8B9DFF]/55 px-4 py-2.5"
              >
                <IconUploadCloud active className="h-5 w-5 shrink-0 text-[#8B9DFF]" />
                <div className="text-left">
                  <p className="text-[14px] font-semibold tracking-[-0.015em] text-[#F8FAFC]">
                    Drop to File Stash
                  </p>
                  <p className="text-[12.5px] text-[#CBD5E1] tabular-nums">
                    {dragHoverCount > 1
                      ? `${dragHoverCount} items ready to stage`
                      : "Originals remain in source folder"}
                  </p>
                </div>
              </motion.div>
            ) : (
              <AnimatePresence mode="popLayout" initial={false}>
                {resolvedMode === "manualExpanded" && (
                  <motion.div
                    key="manual-expanded-shell"
                    ref={expandedContentRef}
                    initial={{ opacity: 0, scale: 0.96, y: 4 }}
                    animate={{ opacity: 1, scale: 1, y: 0 }}
                    exit={{ opacity: 0, scale: 0.97, y: 2 }}
                    transition={springPresets.contentTransition}
                    style={{ willChange: "transform, opacity", transformOrigin: "top center" }}
                    className="flex flex-col"
                  >
                    {/* Hardware HUD Header: Telemetry + Collapse */}
                    <div className={`flex items-center justify-between gap-2 ${expandedHeaderPadClass}`}>
                      <div className="flex items-center gap-2">
                        <motion.button
                          type="button"
                          whileTap={{ scale: 0.95 }}
                          onClick={() => selectTab("battery")}
                          className="ui-transition flex items-center"
                          aria-label="Open Battery view"
                          title="Battery"
                        >
                          <MiniBatteryRing
                            percentage={batteryPct}
                            isCharging={batteryCharging}
                          />
                        </motion.button>
                        <div className="flex items-center gap-2">
                          <span className="text-[14px] font-semibold tracking-[-0.015em] text-[#F8FAFC] tabular-nums">
                            {formatHeaderTime(now)}
                          </span>
                          <span className="text-[12.5px] font-normal text-[#949BA8] tabular-nums">
                            {formatExpandedHeaderDate(now)}
                          </span>
                        </div>
                      </div>

                      <div className="flex items-center gap-2.5">
                        <motion.button
                          type="button"
                          whileTap={{ scale: 0.95 }}
                          onClick={() => selectTab("media")}
                          className="ui-transition flex items-center justify-end py-0.5"
                          aria-label="Open Media view"
                          title={media.hasSession ? media.title || "Media" : "Media"}
                        >
                          <AudioVisualizerBars active={showIdleMedia && isPillVisible} />
                        </motion.button>
                        <motion.button
                          type="button"
                          whileTap={{ scale: 0.95 }}
                          onClick={() => dispatch({ type: "CLOSE_MANUAL" })}
                          aria-label="Collapse Top Pill"
                          title="Collapse"
                          className="ui-transition flex h-6 w-6 items-center justify-center rounded-[8px] text-[#949BA8] hover:bg-white/[0.06] hover:text-[#F8FAFC]"
                        >
                          <IconChevronUp className="h-4 w-4" />
                        </motion.button>
                      </div>
                    </div>

                    {/* Minimalist Tab Navigation */}
                    <div className="px-3.5 pb-2">
                      <div
                        role="tablist"
                        aria-label="Top Pill sections"
                        onKeyDown={(e) => {
                          if (e.key === "ArrowLeft") {
                            e.preventDefault();
                            stepCarousel(-1);
                          } else if (e.key === "ArrowRight") {
                            e.preventDefault();
                            stepCarousel(1);
                          }
                        }}
                        className="grid grid-cols-5 border-b border-white/[0.065]"
                      >
                        {PILL_TABS.map((tab) => {
                          const isActive = activePillTab === tab;
                          const hasUnreadDot =
                            tab === "notifications" &&
                            idleNotifBadge.showPaginationDot &&
                            !isActive;
                          const shortLabel =
                            tab === "notifications" ? "Alerts" : PILL_TAB_TITLES[tab];

                          return (
                            <motion.button
                              key={tab}
                              type="button"
                              role="tab"
                              whileTap={{ scale: 0.95 }}
                              aria-selected={isActive}
                              aria-label={PILL_TAB_TITLES[tab]}
                              title={PILL_TAB_TITLES[tab]}
                              onClick={() => selectTab(tab)}
                              className={`ui-transition relative flex h-8 items-center justify-center gap-1 px-1 text-[13px] font-medium ${
                                isActive
                                  ? "text-[#F8FAFC]"
                                  : "text-[#949BA8] hover:text-[#CBD5E1]"
                              }`}
                            >
                              <span className="truncate">{shortLabel}</span>
                              {hasUnreadDot && (
                                <span
                                  aria-hidden="true"
                                  className="h-1.5 w-1.5 shrink-0 rounded-full bg-[#8B9DFF]"
                                />
                              )}
                              {isActive && (
                                <motion.span
                                  layoutId="pill-segmented-active"
                                  transition={springPresets.indicatorTransition}
                                  className="active-indicator-h pointer-events-none absolute inset-x-3 bottom-0"
                                />
                              )}
                            </motion.button>
                          );
                        })}
                      </div>
                    </div>

                    {/* Active Panel View */}
                    <div className={`relative overflow-hidden ${expandedBodyPadClass}`}>
                      <AnimatePresence mode="popLayout" initial={false} custom={slideDirection}>
                        <motion.div
                          key={activePillTab}
                          custom={slideDirection}
                          variants={CAROUSEL_VARIANTS}
                          initial="enter"
                          animate="center"
                          exit="exit"
                          transition={springPresets.contentTransition}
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
                  </motion.div>
                )}

                {resolvedMode === "pomodoroAlert" && pomoAlert && pomoAlertNext && (
                  <motion.div
                    key="pomodoro-alert-shell"
                    initial={{ opacity: 0, scale: 0.96, y: 4 }}
                    animate={{ opacity: 1, scale: 1, y: 0 }}
                    exit={{ opacity: 0, scale: 0.97, y: 2 }}
                    transition={springPresets.contentTransition}
                    className="flex h-full w-full items-center justify-between gap-3 px-3.5 py-2.5"
                  >
                    <div className="flex min-w-0 items-center gap-2.5">
                      {pomoAlertIsBreakFinished ? (
                        <IconCheckCircle active glowColor="rgba(52, 211, 153, 0.45)" className="h-5 w-5 shrink-0 text-[#34D399]" />
                      ) : (
                        <IconCoffee active glowColor="rgba(251, 191, 36, 0.45)" className="h-5 w-5 shrink-0 text-[#FBBF24]" />
                      )}
                      <div className="min-w-0">
                        <p className="truncate text-[14px] font-semibold tracking-[-0.015em] text-[#F8FAFC]">
                          {pomoAlertIsBreakFinished
                            ? "Break Finished"
                            : "Focus Complete"}
                        </p>
                        <p className="truncate text-[13px] text-[#949BA8] tabular-nums">
                          {pomoAlertIsBreakFinished
                            ? "Ready for 25m focus"
                            : `#${pomoAlert.completedSessions} · ${pomoAlertNext.minutes}m break`}
                        </p>
                      </div>
                    </div>

                    <div className="flex shrink-0 items-center gap-1.5">
                      <motion.button
                        type="button"
                        whileTap={{ scale: 0.95 }}
                        onClick={handlePomodoroAlertStartNext}
                        className={`ui-transition flex h-8 items-center gap-1.5 rounded-[12px] px-3 text-[13px] font-semibold text-[#040507] hover:brightness-105 ${
                          pomoAlertIsBreakFinished ? "bg-[#34D399]" : "bg-[#FBBF24]"
                        }`}
                      >
                        <IconPlay className="h-3.5 w-3.5" />
                        <span>{pomoAlertNext.actionLabel}</span>
                      </motion.button>

                      <motion.button
                        type="button"
                        whileTap={{ scale: 0.95 }}
                        onClick={handlePomodoroAlertDismiss}
                        className="ui-transition h-8 rounded-[12px] px-2.5 text-[13px] font-medium text-[#949BA8] hover:bg-white/[0.06] hover:text-[#F8FAFC]"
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
                    role="button"
                    tabIndex={0}
                    initial={{ opacity: 0, scale: 0.96, y: 4 }}
                    animate={{ opacity: 1, scale: 1, y: 0 }}
                    exit={{ opacity: 0, scale: 0.97, y: 2 }}
                    transition={springPresets.contentTransition}
                    onClick={handleOpenNotificationsTab}
                    onKeyDown={(e) => {
                      if (e.key === "Enter" || e.key === " ") {
                        e.preventDefault();
                        handleOpenNotificationsTab();
                      }
                    }}
                    className="flex w-full cursor-pointer items-start justify-between gap-3 px-4 py-3 text-left"
                  >
                    <div className="flex min-w-0 flex-1 items-start gap-3">
                      <IconBell
                        active={incomingNotif.source === "internal"}
                        className={`mt-1 h-5 w-5 shrink-0 ${
                          incomingNotif.source === "internal"
                            ? "text-[#8B9DFF]"
                            : "text-[#F8FAFC]"
                        }`}
                      />
                      <div className="min-w-0 flex-1">
                        <div className="flex items-center gap-1.5">
                          <span className="truncate text-[12px] font-medium text-[#949BA8]">
                            {incomingNotif.appName}
                          </span>
                          <span className="text-[11.5px] text-[#949BA8]">· now</span>
                        </div>
                        {incomingNotif.title && (
                          <p className="truncate text-[14px] font-semibold tracking-[-0.015em] text-[#F8FAFC]">
                            {incomingNotif.title}
                          </p>
                        )}
                        {incomingNotif.body && (
                          <p className="mt-0.5 line-clamp-2 text-[13px] leading-snug text-[#CBD5E1]">
                            {incomingNotif.body}
                          </p>
                        )}
                      </div>
                    </div>

                    <motion.button
                      type="button"
                      whileTap={{ scale: 0.95 }}
                      onClick={(e) => {
                        e.stopPropagation();
                        handleDismissIncomingNotification(incomingNotif.id);
                      }}
                      aria-label="Dismiss incoming notification"
                      title="Dismiss"
                      className="ui-transition mt-0.5 flex h-7 w-7 shrink-0 items-center justify-center rounded-[10px] text-[#949BA8] hover:bg-white/[0.06] hover:text-[#F8FAFC]"
                    >
                      <IconX className="h-3.5 w-3.5" />
                    </motion.button>
                  </motion.div>
                )}

                {resolvedMode === "hardwareHud" && hardwareHud && (
                  <motion.div
                    key={`hud-${hardwareHud.kind}`}
                    initial={{ opacity: 0, scale: 0.96, y: 4 }}
                    animate={{ opacity: 1, scale: 1, y: 0 }}
                    exit={{ opacity: 0, scale: 0.97, y: 2 }}
                    transition={springPresets.contentTransition}
                    className="flex h-full w-full items-center gap-3 px-4"
                  >
                    <HardwareHudIcon
                      kind={hardwareHud.kind}
                      level={hardwareHud.level}
                      muted={hardwareHud.muted}
                    />
                    <div className="recessed-well h-[8px] flex-1 overflow-hidden rounded-full">
                      <motion.div
                        animate={{
                          scaleX: hardwareHud.muted
                            ? 0
                            : Math.min(1, Math.max(0, hardwareHud.level / 100)),
                        }}
                        transition={springPresets.progressBarTransition}
                        className={`h-full w-full origin-left rounded-full ${
                          hardwareHud.kind === "brightness"
                            ? "bg-[#F8FAFC]"
                            : hardwareHud.muted
                              ? "bg-[#F87171]"
                              : "bg-[#8B9DFF]"
                        }`}
                        style={{ willChange: "transform" }}
                      />
                    </div>
                    <span className="w-[42px] shrink-0 text-right text-[13.5px] font-semibold tracking-[-0.015em] text-[#F8FAFC] tabular-nums">
                      {hardwareHud.muted ? "Mute" : `${hardwareHud.level}%`}
                    </span>
                  </motion.div>
                )}

                {(resolvedMode === "idle" || resolvedMode === "systemToast") && (
                  <motion.div
                    key="idle-shell"
                    initial={{ opacity: 0, scale: 0.96, y: 4 }}
                    animate={{ opacity: 1, scale: 1, y: 0 }}
                    exit={{ opacity: 0, scale: 0.97, y: 2 }}
                    transition={springPresets.contentTransition}
                    style={{ willChange: "transform, opacity" }}
                    className={`flex flex-col items-center ${idleOuterPadClass}`}
                  >
                    <div
                      ref={idleRowRef}
                      role="button"
                      tabIndex={0}
                      aria-label="Expand Top Pill"
                      onClick={handleIdleClick}
                      onKeyDown={(e) => {
                        if (e.target === e.currentTarget && (e.key === "Enter" || e.key === " ")) {
                          e.preventDefault();
                          handleIdleClick();
                        }
                      }}
                      className={`inline-flex ${idleInnerRowHeightClass} w-max shrink-0 cursor-pointer items-center justify-center whitespace-nowrap`}
                    >
                      <motion.div
                        key={isExclusivePomodoro ? "pomo-exclusive" : "idle-standard"}
                        initial={{ opacity: 0, scale: 0.96 }}
                        animate={{ opacity: 1, scale: 1 }}
                        transition={springPresets.contentTransition}
                        className={`inline-flex items-center justify-center ${idleGapClass}`}
                      >
                        {isExclusivePomodoro ? (
                          <div className="inline-flex items-center gap-2">
                            <MiniProgressRing
                              ratio={pomodoroRatio}
                              phase={pomodoro.phase}
                            />
                            <IconTimer className="h-[17px] w-[17px] shrink-0 text-[#949BA8]" />
                            <span className={`${idleTimeClass} leading-none font-semibold tracking-[-0.015em] text-[#F8FAFC] tabular-nums`}>
                              {formatDurationSecs(pomodoro.remainingSecs)}
                            </span>
                          </div>
                        ) : (
                          <>
                            {/* Zone 1: Clock & Date */}
                            <div className="flex items-center gap-2">
                              <span className={`${idleTimeClass} leading-none font-semibold tracking-[-0.015em] text-[#F8FAFC] tabular-nums`}>
                                {formatHeaderTime(now)}
                              </span>
                              <span className={`${idleDateClass} leading-none font-normal text-[#949BA8] tabular-nums`}>
                                {formatIdleDate(now)}
                              </span>
                            </div>

                            {/* Zone 2: Mini Media / Pomodoro / Stash / Alerts */}
                            {hasIdleMiddleZone && (
                              <>
                                <span className="h-3.5 w-px shrink-0 bg-white/[0.09]" aria-hidden="true" />
                                <div className="flex items-center gap-2.5">
                                  {showIdleMedia && (
                                    <div className="flex items-center gap-2">
                                      <div className="h-5 w-5 shrink-0 overflow-hidden rounded-full bg-[#020304] ring-1 ring-white/[0.08]">
                                        {media.thumbnailBase64 ? (
                                          <img
                                            src={media.thumbnailBase64}
                                            alt={media.title || "Track art"}
                                            width={20}
                                            height={20}
                                            className="h-full w-full object-cover"
                                            draggable={false}
                                          />
                                        ) : (
                                          <div className="flex h-full w-full items-center justify-center text-[#8B9DFF]">
                                            <IconMediaDisc active className="h-4 w-4" />
                                          </div>
                                        )}
                                      </div>
                                      <AudioVisualizerBars active={showIdleMedia && isPillVisible} />
                                    </div>
                                  )}

                                  {showIdlePomodoro && (
                                    <div className="flex items-center gap-1.5">
                                      <MiniProgressRing ratio={pomodoroRatio} phase={pomodoro.phase} />
                                      <span className="text-[13px] font-medium text-[#CBD5E1] tabular-nums">
                                        {formatDurationSecs(pomodoro.remainingSecs)}
                                      </span>
                                    </div>
                                  )}

                                  {stashItems.length > 0 && (
                                    <span className="flex items-center gap-1 text-[12.5px] font-medium text-[#CBD5E1] tabular-nums">
                                      <IconFolderArchive className="h-4 w-4 text-[#949BA8]" />
                                      {stashItems.length}
                                    </span>
                                  )}

                                  {idleNotifBadge.showBadge && (
                                    <motion.button
                                      type="button"
                                      whileTap={{ scale: 0.95 }}
                                      onClick={(e) => {
                                        e.stopPropagation();
                                        handleOpenNotificationsTab();
                                      }}
                                      title={
                                        pillDndEnabled
                                          ? idleNotifBadge.showUnreadCount
                                            ? `Do Not Disturb · ${unreadCount} unread`
                                            : "Do Not Disturb · Open Notifications"
                                          : `${unreadCount} unread notifications`
                                      }
                                      aria-label="Open Notifications"
                                      className="ui-transition flex items-center gap-1 text-[12.5px] font-medium text-[#F8FAFC] tabular-nums hover:text-[#8B9DFF]"
                                    >
                                      {pillDndEnabled ? (
                                        <IconBellOff active glowColor="rgba(251, 191, 36, 0.45)" className="h-4 w-4 text-[#FBBF24]" />
                                      ) : (
                                        <IconBell active className="h-4 w-4 text-[#8B9DFF]" />
                                      )}
                                      {idleNotifBadge.showUnreadCount && (
                                        <span>{idleNotifBadge.badgeText}</span>
                                      )}
                                    </motion.button>
                                  )}
                                </div>
                              </>
                            )}

                            {/* Zone 3: Battery */}
                            {hasIdleBatteryZone && laptopBat && (
                              <>
                                <span className="h-3.5 w-px shrink-0 bg-white/[0.09]" aria-hidden="true" />
                                <IdleBatteryGlyph
                                  percentage={laptopBat.percentage}
                                  isCharging={laptopBat.isCharging}
                                  sizePreset={customization.topPillSize}
                                />
                              </>
                            )}
                          </>
                        )}
                      </motion.div>
                    </div>

                    <AnimatePresence>
                      {resolvedMode === "systemToast" && systemToast && (
                        <motion.div
                          key={`toast-${systemToast.kind}-${systemToast.title}`}
                          ref={systemToastRef}
                          initial={{ opacity: 0, scale: 0.96, y: 4 }}
                          animate={{ opacity: 1, scale: 1, y: 0 }}
                          exit={{ opacity: 0, scale: 0.97, y: 2 }}
                          transition={springPresets.contentTransition}
                          className="mt-2 flex w-full items-center justify-between gap-2.5 border-t border-white/[0.065] pt-2 pb-0.5"
                        >
                          <div className="flex min-w-0 items-center gap-2.5">
                            {systemToast.kind === "low-battery" ? (
                              <IconBatteryWarning active className="h-5 w-5 shrink-0 text-[#F87171]" />
                            ) : systemToast.kind === "emergency-restore" ? (
                              <IconReset className="h-5 w-5 shrink-0 text-[#34D399]" />
                            ) : systemToast.kind === "pomodoro" ? (
                              <IconTimer active glowColor="rgba(52, 211, 153, 0.45)" className="h-5 w-5 shrink-0 text-[#34D399]" />
                            ) : (
                              <IconBluetooth active className="h-5 w-5 shrink-0 text-[#8B9DFF]" />
                            )}
                            <div className="min-w-0">
                              <p className="truncate text-[14px] font-medium tracking-[-0.015em] text-[#F8FAFC]">
                                {systemToast.title}
                              </p>
                              <p className="truncate text-[13px] text-[#949BA8]">
                                {systemToast.subtitle}
                              </p>
                            </div>
                          </div>
                          <span
                            className={`shrink-0 text-[13px] font-semibold tabular-nums ${
                              systemToast.kind === "low-battery"
                                ? "text-[#F87171]"
                                : "text-[#34D399]"
                            }`}
                          >
                            {systemToast.badgeText ?? `${systemToast.percentage ?? 0}%`}
                          </span>
                        </motion.div>
                      )}
                    </AnimatePresence>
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

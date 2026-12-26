import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  type Dispatch,
  type MutableRefObject,
  type WheelEvent,
} from "react";
import { invoke } from "@tauri-apps/api/core";
import { useShellStore } from "@/stores/useShellStore";
import type {
  BatteryDevice,
  MediaState,
  NotificationsState,
  PomodoroState,
  PrivacyIndicatorState,
  ShellCustomizationConfig,
  ShellNotification,
} from "@/types/ipc";
import type { StashSubTab } from "../components/StashView";
import {
  DEFAULT_IDLE_PILL_WIDTH,
  computeActivePillInteractiveRect,
  computeIdlePillWidth,
  resolveIdleOpenTab,
  shouldUpdateClockSnapshot,
  type PillTabId,
} from "../topPillHelpers";
import {
  computeTopPillMorphMetrics,
  getTopPillSizeMetrics,
  shouldAutoOpenOnIdleHover,
  type PillToastPayload,
  type TopPillMachineAction,
  type TopPillResolvedMode,
} from "../topPillStateMachine";

const HOVER_CLOSE_DEBOUNCE_MS = 220;
const WHEEL_STEP_COOLDOWN_MS = 240;

interface UseTopPillLayoutParams {
  hostMode?: "standalone" | "embedded-top-split";
  forcedIdleHeightPx?: number;
  externalPillRef?: MutableRefObject<HTMLDivElement | null>;
  onBoundsChange?: () => void;
  onSettled?: () => void;
  isPillVisible: boolean;
  isManualExpanded: boolean;
  resolvedMode: TopPillResolvedMode;
  activePillTab: PillTabId;
  stashSubTab: StashSubTab;
  customization: ShellCustomizationConfig;
  pomodoro: PomodoroState;
  media: MediaState;
  stashCount: number;
  clipboardCount: number;
  batteryDevices: BatteryDevice[];
  laptopBat: BatteryDevice | undefined;
  caffeineActive: boolean;
  privacyStatus: PrivacyIndicatorState;
  notificationsState: NotificationsState;
  incomingNotification: ShellNotification | null;
  systemToast: PillToastPayload | null;
  dispatch: Dispatch<TopPillMachineAction>;
  selectTab: (nextTab: PillTabId, forcedDirection?: -1 | 1) => void;
  stepCarousel: (delta: -1 | 1) => void;
  isDraggingOutRef: MutableRefObject<boolean>;
  clearIncomingNotifTimer: () => void;
  scheduleIncomingNotifExpiry: (id: string, delayMs?: number) => void;
}

export function useTopPillLayout({
  hostMode = "standalone",
  forcedIdleHeightPx,
  externalPillRef,
  onBoundsChange,
  onSettled,
  isPillVisible,
  isManualExpanded,
  resolvedMode,
  activePillTab,
  stashSubTab,
  customization,
  pomodoro,
  media,
  stashCount,
  clipboardCount,
  batteryDevices,
  laptopBat,
  caffeineActive,
  privacyStatus,
  notificationsState,
  incomingNotification,
  systemToast,
  dispatch,
  selectTab,
  stepCarousel,
  isDraggingOutRef,
  clearIncomingNotifTimer,
  scheduleIncomingNotifExpiry,
}: UseTopPillLayoutParams) {
  const [now, setNow] = useState<Date>(() => new Date());
  const [idleWidth, setIdleWidth] = useState<number>(DEFAULT_IDLE_PILL_WIDTH);
  const [measuredExpandedHeight, setMeasuredExpandedHeight] = useState<number>(236);
  const [measuredNotifHeight, setMeasuredNotifHeight] = useState<number>(106);
  const [measuredToastHeight, setMeasuredToastHeight] = useState<number>(100);

  const isEmbedded = hostMode === "embedded-top-split";
  const effectiveLayoutMode = isEmbedded ? "floating" : customization.topPillLayoutMode;
  const pillRef = useRef<HTMLDivElement | null>(null);
  const setPillRef = useCallback(
    (node: HTMLDivElement | null) => {
      pillRef.current = node;
      if (externalPillRef) {
        externalPillRef.current = node;
      }
    },
    [externalPillRef],
  );
  const idleRowRef = useRef<HTMLDivElement | null>(null);
  const expandedContentRef = useRef<HTMLDivElement | null>(null);
  const incomingNotifRef = useRef<HTMLDivElement | null>(null);
  const systemToastRef = useRef<HTMLDivElement | null>(null);
  const lastSentRectKeyRef = useRef<string>("");
  const closeTimerRef = useRef<number | null>(null);
  const openedAtRef = useRef<number>(0);
  const lastWheelAtRef = useRef<number>(0);

  useEffect(() => {
    return () => {
      if (closeTimerRef.current !== null) window.clearTimeout(closeTimerRef.current);
    };
  }, []);

  const clearPendingClose = useCallback(() => {
    if (closeTimerRef.current !== null) {
      window.clearTimeout(closeTimerRef.current);
      closeTimerRef.current = null;
    }
  }, []);

  const needSubMinuteClock =
    isManualExpanded && (activePillTab === "stash" || activePillTab === "notifications");
  useEffect(() => {
    if (!isPillVisible) return;
    let cancelled = false;
    let timerId: number | null = null;

    const nextDelayMs = (refDate: Date) =>
      needSubMinuteClock
        ? 15_000
        : Math.max(500, (60 - refDate.getSeconds()) * 1000 - refDate.getMilliseconds() + 30);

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

  const pillSizeMetrics = getTopPillSizeMetrics(
    customization.topPillSize,
    customization.topPillScalePercent,
  );
  const morphMetrics = computeTopPillMorphMetrics({
    mode: resolvedMode,
    idleWidth,
    measuredExpandedHeight,
    measuredNotifHeight,
    measuredToastHeight,
    sizePreset: customization.topPillSize,
    scalePercent: customization.topPillScalePercent,
    shapeProfile: customization.shapeProfile,
    layoutMode: effectiveLayoutMode,
    forcedIdleHeightPx,
  });

  const syncInteractiveRects = useCallback(() => {
    if (isEmbedded) {
      onBoundsChange?.();
      onSettled?.();
      return;
    }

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
    const rect = computeActivePillInteractiveRect({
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
      layoutMode: effectiveLayoutMode,
    });

    const expandedFlag = isNonIdle;
    const key = `${expandedFlag ? 1 : 0}|${rect.x}:${rect.y}:${rect.width}:${rect.height}`;
    if (lastSentRectKeyRef.current === key) return;
    lastSentRectKeyRef.current = key;
    void invoke("set_top_pill_interactive_rects", {
      rects: [rect],
      isExpanded: expandedFlag,
    }).catch(() => {});
  }, [
    effectiveLayoutMode,
    isEmbedded,
    isManualExpanded,
    isPillVisible,
    morphMetrics.height,
    morphMetrics.width,
    onBoundsChange,
    onSettled,
    pillSizeMetrics.dropZoneHeight,
    pillSizeMetrics.dropZoneWidth,
    pillSizeMetrics.expandedMinHeight,
    pillSizeMetrics.expandedWidth,
    resolvedMode,
  ]);

  useLayoutEffect(() => {
    if (!isPillVisible || resolvedMode !== "idle") return;
    const el = idleRowRef.current;
    if (!el) return;

    const exclusive = pomodoro.isRunning;
    const sizePreset = customization.topPillSize;
    const scalePercent = customization.topPillScalePercent;
    const layoutMode = effectiveLayoutMode;
    const updateWidth = () => {
      const measured = Math.max(
        el.scrollWidth,
        el.offsetWidth,
        Math.ceil(el.getBoundingClientRect().width),
      );
      const next = computeIdlePillWidth(measured, exclusive, sizePreset, layoutMode, scalePercent);
      setIdleWidth((prev) => (prev === next ? prev : next));
    };

    updateWidth();
    const raf = window.requestAnimationFrame(updateWidth);
    const observer = new ResizeObserver(updateWidth);
    observer.observe(el);
    return () => {
      window.cancelAnimationFrame(raf);
      observer.disconnect();
    };
  }, [
    isPillVisible,
    resolvedMode,
    customization.topPillSize,
    customization.topPillScalePercent,
    effectiveLayoutMode,
    forcedIdleHeightPx,
    customization.showIdleBattery,
    pomodoro.isRunning,
    media.hasSession,
    media.isPlaying,
    pomodoro.phase,
    stashCount,
    batteryDevices.length,
    laptopBat?.percentage,
    laptopBat?.isCharging,
    caffeineActive,
    privacyStatus.cameraActive,
    privacyStatus.micActive,
    privacyStatus.micMuted,
    notificationsState.unreadCount,
    notificationsState.dndEnabled,
  ]);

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
    stashCount,
    clipboardCount,
    batteryDevices.length,
    notificationsState.items.length,
    notificationsState.dndEnabled,
    customization.topPillSize,
    pillSizeMetrics.expandedMaxHeight,
    pillSizeMetrics.expandedMinHeight,
  ]);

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
  }, [isPillVisible, resolvedMode, incomingNotification, systemToast]);

  useLayoutEffect(() => {
    syncInteractiveRects();
    const raf = window.requestAnimationFrame(syncInteractiveRects);
    const settleTimer = window.setTimeout(syncInteractiveRects, 450);

    const el = pillRef.current;
    const observer = el ? new ResizeObserver(() => syncInteractiveRects()) : null;
    if (el && observer) observer.observe(el);

    const onResize = () => syncInteractiveRects();
    window.addEventListener("resize", onResize);

    return () => {
      window.cancelAnimationFrame(raf);
      window.clearTimeout(settleTimer);
      window.removeEventListener("resize", onResize);
      observer?.disconnect();
    };
  }, [syncInteractiveRects, isPillVisible, resolvedMode, morphMetrics.width, morphMetrics.height]);

  const openPillFromIdle = () => {
    openedAtRef.current = Date.now();
    const currentTab = useShellStore.getState().activePillTab;
    const nextTab = resolveIdleOpenTab(
      currentTab,
      media.hasSession,
      pomodoro.phase,
      pomodoro.isRunning,
    );
    if (nextTab !== currentTab) selectTab(nextTab);
    dispatch({ type: "OPEN_MANUAL" });
  };

  const handleMouseEnter = () => {
    clearPendingClose();
    if (!isPillVisible) return;
    if (resolvedMode === "incomingNotification") {
      clearIncomingNotifTimer();
      return;
    }
    if (shouldAutoOpenOnIdleHover(resolvedMode)) openPillFromIdle();
  };

  const handleMouseLeave = () => {
    clearPendingClose();
    if (resolvedMode === "incomingNotification" && incomingNotification) {
      scheduleIncomingNotifExpiry(incomingNotification.id, 1800);
      return;
    }
    if (!isManualExpanded || isDraggingOutRef.current) return;
    closeTimerRef.current = window.setTimeout(() => {
      closeTimerRef.current = null;
      if (!isDraggingOutRef.current) dispatch({ type: "CLOSE_MANUAL" });
    }, HOVER_CLOSE_DEBOUNCE_MS);
  };

  const handleIdleClick = () => {
    if (!isPillVisible || resolvedMode === "dragDrop") return;
    if (!isManualExpanded) openPillFromIdle();
    else if (Date.now() - openedAtRef.current > 280) dispatch({ type: "CLOSE_MANUAL" });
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
      Math.abs(event.deltaX) > Math.abs(event.deltaY) ? event.deltaX : event.deltaY;
    if (Math.abs(dominantDelta) < 8) return;
    const nowMs = Date.now();
    if (nowMs - lastWheelAtRef.current < WHEEL_STEP_COOLDOWN_MS) return;
    lastWheelAtRef.current = nowMs;
    stepCarousel(dominantDelta > 0 ? 1 : -1);
  };

  return {
    now,
    pillRef,
    setPillRef,
    idleRowRef,
    expandedContentRef,
    incomingNotifRef,
    systemToastRef,
    morphMetrics,
    clearPendingClose,
    syncInteractiveRects,
    handleMouseEnter,
    handleMouseLeave,
    handleIdleClick,
    handleOpenNotificationsTab,
    handleExpandedWheel,
  };
}

import { useCallback, useEffect, useReducer, useRef, useState, type MutableRefObject } from "react";
import { AnimatePresence, m } from "framer-motion";
import { useShallow } from "zustand/react/shallow";
import { EdgeConcaveWing } from "@/components/EdgeConcaveWing";
import { ShellErrorBoundary } from "@/components/ShellErrorBoundary";
import { resolveShellSpringPresets } from "@/stores/shellCustomization";
import { useShellStore } from "@/stores/useShellStore";
import type { StartPomodoroEvent } from "@/types/ipc";
import type { StashSubTab } from "./components/StashView";
import { preloadTopPillTab, TopPillExpandedPanel } from "./components/TopPillExpandedPanel";
import {
  TopPillDragDropContent,
  TopPillHardwareHudContent,
  TopPillIncomingNotificationContent,
  TopPillPomodoroAlertContent,
} from "./components/TopPillHudBanner";
import { TopPillIdleView } from "./components/TopPillIdleView";
import { usePomodoroTimer } from "./hooks/usePomodoroTimer";
import { useTopPillEvents } from "./hooks/useTopPillEvents";
import { useTopPillLayout } from "./hooks/useTopPillLayout";
import {
  computeCarouselDirection,
  computeTopPillVisibility,
  getIdleNotificationBadgeState,
  stepPillTab,
  type PillTabId,
} from "./topPillHelpers";
import {
  INITIAL_TOP_PILL_MACHINE_STATE,
  TOP_PILL_NOTCH_WING_HEIGHT,
  TOP_PILL_NOTCH_WING_WIDTH,
  getTopPillSizeMetrics,
  reduceTopPillState,
  resolveTopPillMode,
} from "./topPillStateMachine";

export interface TopPillCoreProps {
  hostMode?: "standalone" | "embedded-top-split";
  forcedIdleHeightPx?: number;
  embeddedVisible?: boolean;
  externalPillRef?: MutableRefObject<HTMLDivElement | null>;
  collapseSignal?: number;
  onManualExpandChange?: (expanded: boolean) => void;
  onBoundsChange?: () => void;
  onSettled?: () => void;
}

export function TopPillCore({
  hostMode = "standalone",
  forcedIdleHeightPx,
  embeddedVisible = true,
  externalPillRef,
  collapseSignal = 0,
  onManualExpandChange,
  onBoundsChange,
  onSettled,
}: TopPillCoreProps) {
  const isEmbedded = hostMode === "embedded-top-split";
  const [machineState, dispatch] = useReducer(reduceTopPillState, INITIAL_TOP_PILL_MACHINE_STATE);
  const [slideDirection, setSlideDirection] = useState<-1 | 1>(1);
  const [stashSubTab, setStashSubTab] = useState<StashSubTab>("files");

  const {
    isFullscreenHidden,
    fullscreenMode,
    isEdgePeeking,
    customization,
    activePillTab,
    media,
    pomodoro,
    stashCount,
    clipboardCount,
    batteryDevices,
    caffeineActive,
    privacyStatus,
  } = useShellStore(
    useShallow((s) => ({
      isFullscreenHidden: s.isFullscreenHidden,
      fullscreenMode: s.fullscreenMode,
      isEdgePeeking: s.isEdgePeeking,
      customization: s.customization,
      activePillTab: s.activePillTab,
      media: s.media,
      pomodoro: s.pomodoro,
      stashCount: s.stashItems.length,
      clipboardCount: s.clipboardItems.length,
      batteryDevices: s.batteryDevices,
      caffeineActive: s.caffeineStatus.active,
      privacyStatus: s.privacyStatus,
    })),
  );

  const resolvedMode = resolveTopPillMode(machineState);
  const isManualExpanded = resolvedMode === "manualExpanded";
  const springPresets = resolveShellSpringPresets(customization.animationStyle);

  const standaloneVisibility = computeTopPillVisibility({
    fullscreenHidden: isFullscreenHidden,
    fullscreenMode,
    edgePeeking: isEdgePeeking,
    autoHidePillInFullscreen: customization.autoHidePillInFullscreen,
    idleAutoHide: customization.topPillIdleAutoHide,
    edgeIndicatorMode: customization.edgeIndicatorMode,
  });

  const isPillVisible = isEmbedded ? embeddedVisible : standaloneVisibility.isPillVisible;
  const showEdgeIndicator = isEmbedded ? false : standaloneVisibility.showEdgeIndicator;

  const laptopBat = batteryDevices.find((d) => d.source === "laptop");
  const startPomodoroHandlerRef = useRef<(payload: StartPomodoroEvent) => void>(() => {});
  const clearPendingCloseRef = useRef<() => void>(() => {});
  const onManualExpandChangeRef = useRef(onManualExpandChange);
  onManualExpandChangeRef.current = onManualExpandChange;

  useEffect(() => {
    useShellStore.getState().setPillExpanded(isManualExpanded);
    onManualExpandChangeRef.current?.(isManualExpanded);
    return () => {
      onManualExpandChangeRef.current?.(false);
    };
  }, [isManualExpanded]);

  useEffect(() => {
    if (collapseSignal > 0) {
      dispatch({ type: "CLOSE_MANUAL" });
    }
  }, [collapseSignal]);

  useEffect(() => {
    if (isEmbedded && !embeddedVisible) {
      dispatch({ type: "FULLSCREEN_HIDDEN" });
      dispatch({ type: "DISMISS_INCOMING_NOTIFICATION" });
    }
  }, [embeddedVisible, isEmbedded]);

  const selectTab = useCallback((nextTab: PillTabId, forcedDirection?: -1 | 1) => {
    const { activePillTab: currentTab, setActivePillTab } = useShellStore.getState();
    if (currentTab === nextTab) return;
    setSlideDirection(forcedDirection ?? computeCarouselDirection(currentTab, nextTab));
    setActivePillTab(nextTab);
  }, []);

  const stepCarousel = useCallback((delta: -1 | 1) => {
    const { activePillTab: currentTab, setActivePillTab } = useShellStore.getState();
    setSlideDirection(delta);
    setActivePillTab(stepPillTab(currentTab, delta));
  }, []);

  const events = useTopPillEvents({
    hostMode,
    isPillVisible,
    isManualExpanded,
    resolvedMode,
    incomingNotification: machineState.incomingNotification,
    hardwareHud: machineState.hardwareHud,
    dispatch,
    selectTab,
    setStashSubTab,
    onStartPomodoro: (payload) => startPomodoroHandlerRef.current(payload),
    onClearPendingClose: () => clearPendingCloseRef.current(),
  });

  const pomodoroControls = usePomodoroTimer({
    pomodoroAlert: machineState.pomodoroAlert,
    pomodoroChimeEnabled: customization.pomodoroChimeEnabled,
    dispatch,
    selectTab,
    showLiveToast: events.showLiveToast,
  });
  startPomodoroHandlerRef.current = pomodoroControls.handleStartPomodoroFromEvent;

  const layout = useTopPillLayout({
    hostMode,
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
    notificationsState: events.notificationsState,
    incomingNotification: machineState.incomingNotification,
    systemToast: machineState.systemToast,
    dispatch,
    selectTab,
    stepCarousel,
    isDraggingOutRef: events.isDraggingOutRef,
    clearIncomingNotifTimer: events.clearIncomingNotifTimer,
    scheduleIncomingNotifExpiry: events.scheduleIncomingNotifExpiry,
  });
  clearPendingCloseRef.current = layout.clearPendingClose;

  const isNotch = !isEmbedded && customization.topPillLayoutMode === "notch";
  const idleSizeMetrics = getTopPillSizeMetrics(
    customization.topPillSize,
    customization.topPillScalePercent,
  );
  const effectiveIdleHeight =
    forcedIdleHeightPx !== undefined &&
    Number.isFinite(forcedIdleHeightPx) &&
    forcedIdleHeightPx > 0
      ? Math.max(24, Math.round(forcedIdleHeightPx))
      : idleSizeMetrics.idleHeight;
  const idleOuterPadX =
    Math.max(7, Math.round((idleSizeMetrics.idleHorizontalChrome - 2) / 2)) + (isNotch ? 4 : 0);
  const idleOuterPadY = Math.max(2, Math.round((effectiveIdleHeight - 24) / 4));
  const idleNotifBadge = getIdleNotificationBadgeState(
    events.notificationsState.dndEnabled,
    events.notificationsState.unreadCount,
  );
  const { pomodoroAlert, incomingNotification, systemToast, hardwareHud } = machineState;

  const pillSurface = (
    <m.div
      ref={layout.setPillRef}
      initial={false}
      animate={{
        width: layout.morphMetrics.width,
        height: layout.morphMetrics.height,
        borderTopLeftRadius: layout.morphMetrics.borderTopLeftRadius,
        borderTopRightRadius: layout.morphMetrics.borderTopRightRadius,
        borderBottomLeftRadius: layout.morphMetrics.borderBottomLeftRadius,
        borderBottomRightRadius: layout.morphMetrics.borderBottomRightRadius,
      }}
      transition={springPresets.morphTransition}
      onUpdate={() => {
        if (isEmbedded) onBoundsChange?.();
      }}
      onMouseEnter={() => {
        preloadTopPillTab(activePillTab);
        layout.handleMouseEnter();
      }}
      onMouseLeave={layout.handleMouseLeave}
      onWheel={layout.handleExpandedWheel}
      onClick={(e) => {
        if (isEmbedded) e.stopPropagation();
      }}
      onAnimationComplete={() => layout.syncInteractiveRects()}
      style={{
        transformOrigin: "top center",
        willChange: "transform, width, height",
      }}
      className={`glass-surface glass-border relative shrink-0 pointer-events-auto overflow-hidden text-[var(--shell-text-primary)] ${
        isNotch ? "shell-notch-surface border-t-0" : ""
      } ${resolvedMode === "dragDrop" ? "p-2.5" : ""}`}
    >
      {resolvedMode === "dragDrop" ? (
        <m.div
          initial={{ opacity: 0, scale: 0.96, y: 4 }}
          animate={{ opacity: 1, scale: 1, y: 0 }}
          transition={springPresets.contentTransition}
          style={{ willChange: "transform, opacity" }}
          className="recessed-well flex h-full items-center justify-center gap-3 rounded-[var(--shell-radius-control)] border border-dashed border-[var(--accent-border)] px-4 py-2.5"
        >
          <TopPillDragDropContent dragHoverCount={events.dragHoverCount} />
        </m.div>
      ) : (
        <AnimatePresence mode="popLayout" initial={false}>
          {resolvedMode === "manualExpanded" && (
            <m.div
              key="manual-expanded-shell"
              ref={layout.expandedContentRef}
              initial={{ opacity: 0, scale: 0.96, y: 4 }}
              animate={{ opacity: 1, scale: 1, y: 0 }}
              exit={{ opacity: 0, scale: 0.97, y: 2 }}
              transition={springPresets.contentTransition}
              style={{
                willChange: "transform, opacity",
                transformOrigin: "top center",
              }}
              className="flex flex-col"
            >
              <ShellErrorBoundary
                surfaceName="Top Pill Panel"
                variant="panel"
                onErrorStateChange={layout.syncInteractiveRects}
              >
                <TopPillExpandedPanel
                  now={layout.now}
                  topPillSize={customization.topPillSize}
                  slideDirection={slideDirection}
                  stashSubTab={stashSubTab}
                  isPillVisible={isPillVisible}
                  showPaginationDot={idleNotifBadge.showPaginationDot}
                  notificationsState={events.notificationsState}
                  contentTransition={springPresets.contentTransition}
                  indicatorTransition={springPresets.indicatorTransition}
                  onSelectTab={selectTab}
                  onStepCarousel={stepCarousel}
                  onCollapse={() => dispatch({ type: "CLOSE_MANUAL" })}
                  onStashSubTabChange={setStashSubTab}
                  onSelectPreset={pomodoroControls.handleSelectPreset}
                  onTogglePomodoro={pomodoroControls.handleTogglePomodoro}
                  onResetPomodoro={pomodoroControls.handleResetPomodoro}
                  onStartDragOut={events.handleStartDragOut}
                  onRefreshBatteries={events.handleRefreshBatteries}
                  onToggleDnd={events.handleToggleDnd}
                  onDismissNotification={events.handleDismissNotification}
                  onClearAllNotifications={events.handleClearAllNotifications}
                />
              </ShellErrorBoundary>
            </m.div>
          )}

          {resolvedMode === "pomodoroAlert" && pomodoroAlert && (
            <m.div
              key="pomodoro-alert-shell"
              initial={{ opacity: 0, scale: 0.96, y: 4 }}
              animate={{ opacity: 1, scale: 1, y: 0 }}
              exit={{ opacity: 0, scale: 0.97, y: 2 }}
              transition={springPresets.contentTransition}
              className="flex h-full w-full items-center justify-between gap-3 px-3.5 py-2.5"
            >
              <TopPillPomodoroAlertContent
                alert={pomodoroAlert}
                onStartNext={pomodoroControls.handlePomodoroAlertStartNext}
                onDismiss={pomodoroControls.handlePomodoroAlertDismiss}
              />
            </m.div>
          )}

          {resolvedMode === "incomingNotification" && incomingNotification && (
            <m.div
              key={`incoming-notif-${incomingNotification.id}`}
              ref={layout.incomingNotifRef}
              role="button"
              tabIndex={0}
              initial={{ opacity: 0, scale: 0.96, y: 4 }}
              animate={{ opacity: 1, scale: 1, y: 0 }}
              exit={{ opacity: 0, scale: 0.97, y: 2 }}
              transition={springPresets.contentTransition}
              onClick={layout.handleOpenNotificationsTab}
              onKeyDown={(e) => {
                if (e.key === "Enter" || e.key === " ") {
                  e.preventDefault();
                  layout.handleOpenNotificationsTab();
                }
              }}
              className="flex w-full cursor-pointer items-start justify-between gap-3 px-4 py-3 text-left"
            >
              <TopPillIncomingNotificationContent
                notification={incomingNotification}
                onDismiss={events.handleDismissIncomingNotification}
              />
            </m.div>
          )}

          {resolvedMode === "hardwareHud" && hardwareHud && (
            <m.div
              key={`hud-${hardwareHud.kind}`}
              initial={{ opacity: 0, scale: 0.96, y: 4 }}
              animate={{ opacity: 1, scale: 1, y: 0 }}
              exit={{ opacity: 0, scale: 0.97, y: 2 }}
              transition={springPresets.contentTransition}
              className="flex h-full w-full items-center gap-3 px-4"
            >
              <TopPillHardwareHudContent
                hud={hardwareHud}
                progressBarTransition={springPresets.progressBarTransition}
              />
            </m.div>
          )}

          {(resolvedMode === "idle" || resolvedMode === "systemToast") && (
            <m.div
              key="idle-shell"
              initial={{ opacity: 0, scale: 0.96, y: 4 }}
              animate={{ opacity: 1, scale: 1, y: 0 }}
              exit={{ opacity: 0, scale: 0.97, y: 2 }}
              transition={springPresets.contentTransition}
              style={{
                willChange: "transform, opacity",
                paddingLeft: idleOuterPadX,
                paddingRight: idleOuterPadX,
                paddingTop: resolvedMode === "systemToast" ? idleOuterPadY : 0,
                paddingBottom: resolvedMode === "systemToast" ? idleOuterPadY : 0,
              }}
              className={`flex flex-col items-center ${
                resolvedMode === "idle" ? "h-full justify-center" : ""
              }`}
            >
              <ShellErrorBoundary
                surfaceName="Top Pill"
                variant="inline"
                fallbackRef={layout.idleRowRef}
                onErrorStateChange={layout.syncInteractiveRects}
              >
                <TopPillIdleView
                  idleRowRef={layout.idleRowRef}
                  systemToastRef={layout.systemToastRef}
                  now={layout.now}
                  resolvedMode={resolvedMode}
                  isPillVisible={isPillVisible}
                  topPillSize={customization.topPillSize}
                  topPillScalePercent={customization.topPillScalePercent}
                  forcedIdleHeightPx={forcedIdleHeightPx}
                  showIdleBattery={customization.showIdleBattery}
                  media={media}
                  pomodoro={pomodoro}
                  stashCount={stashCount}
                  laptopBattery={laptopBat}
                  caffeineActive={caffeineActive}
                  privacyStatus={privacyStatus}
                  unreadCount={events.notificationsState.unreadCount}
                  pillDndEnabled={events.notificationsState.dndEnabled}
                  systemToast={systemToast}
                  contentTransition={springPresets.contentTransition}
                  onIdleClick={layout.handleIdleClick}
                  onOpenNotificationsTab={layout.handleOpenNotificationsTab}
                />
              </ShellErrorBoundary>
            </m.div>
          )}
        </AnimatePresence>
      )}
    </m.div>
  );

  if (isEmbedded) {
    return pillSurface;
  }

  return (
    <div
      className={`pointer-events-none relative flex h-full w-full items-start justify-center bg-transparent ${
        isNotch ? "pt-0" : "pt-1"
      }`}
    >
      <AnimatePresence>
        {showEdgeIndicator && (
          <m.div
            key="top-pill-edge-indicator"
            initial={{ opacity: 0, scaleX: 0.72, y: -4 }}
            animate={{ opacity: 1, scaleX: 1, y: 0 }}
            exit={{ opacity: 0, scaleX: 0.72, y: -4 }}
            transition={springPresets.edgeIndicator}
            aria-hidden="true"
            className="shell-edge-indicator pointer-events-none absolute top-0 left-1/2 h-[4px] w-[72px] -translate-x-1/2"
          />
        )}
        {isPillVisible && (
          <m.div
            key="top-pill-main"
            initial={{ opacity: 0, y: -24, scale: 0.94 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: -24, scale: 0.94 }}
            transition={springPresets.morphTransition}
            style={{ transformOrigin: "top center" }}
            className="pointer-events-none flex items-start justify-center"
          >
            {isNotch && (
              <EdgeConcaveWing
                position="top-left"
                width={TOP_PILL_NOTCH_WING_WIDTH}
                height={TOP_PILL_NOTCH_WING_HEIGHT}
              />
            )}
            {pillSurface}
            {isNotch && (
              <EdgeConcaveWing
                position="top-right"
                width={TOP_PILL_NOTCH_WING_WIDTH}
                height={TOP_PILL_NOTCH_WING_HEIGHT}
              />
            )}
          </m.div>
        )}
      </AnimatePresence>
    </div>
  );
}

import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { AnimatePresence, m } from "framer-motion";
import { useShallow } from "zustand/react/shallow";
import { ShellErrorBoundary } from "@/components/ShellErrorBoundary";
import {
  applyShellAppearanceToDocument,
  resolveShellSpringPresets,
} from "@/stores/shellCustomization";
import { useShellStore } from "@/stores/useShellStore";
import type { AppUpdateInfo } from "@/types/ipc";
import { CenterIsland } from "./CenterIsland";
import { LeftIsland, type LeftIslandMode } from "./LeftIsland";
import { useQuickControlsState } from "./QuickControlsPill";
import { RightIsland, type RightIslandMode } from "./RightIsland";
import { DockContextMenu } from "./components/DockContextMenu";
import { TopPillCore } from "../top-pill/TopPillCore";
import {
  computeBottomDockMaxCenterWidth,
  computeBottomDockVisibility,
  computeTopSplitAppsMaxWidth,
  getBottomDockSizeMetrics,
  type CenterIslandMode,
  type DockDisplayItem,
} from "./dockHelpers";
import { useCenterOverlay } from "./hooks/useCenterOverlay";
import { useDockHitTestSync } from "./hooks/useDockHitTestSync";
import { useHoverPreview } from "./hooks/useHoverPreview";
import { useDockTelemetryAndPins, useSystemStatsPolling } from "./hooks/useSystemStatsPolling";

interface ContextMenuState {
  item: DockDisplayItem | null;
  x: number;
}

export function BottomDockApp() {
  const {
    isFullscreenHidden,
    fullscreenMode,
    isAutoHidden,
    isEdgePeeking,
    taskbarSettings,
    customization,
    laptopBattery,
  } = useShellStore(
    useShallow((s) => ({
      isFullscreenHidden: s.isFullscreenHidden,
      fullscreenMode: s.fullscreenMode,
      isAutoHidden: s.isAutoHidden,
      isEdgePeeking: s.isEdgePeeking,
      taskbarSettings: s.taskbarSettings,
      customization: s.customization,
      laptopBattery: s.batteryDevices.find((d) => d.source === "laptop") ?? null,
    })),
  );

  const [leftMode, setLeftMode] = useState<LeftIslandMode>(null);
  const [rightMode, setRightMode] = useState<RightIslandMode>(null);
  const [contextMenu, setContextMenu] = useState<ContextMenuState | null>(null);
  const [embeddedPillExpanded, setEmbeddedPillExpanded] = useState(false);
  const [pillCollapseSignal, setPillCollapseSignal] = useState(0);
  const [measuredRowWidths, setMeasuredRowWidths] = useState({
    left: 176,
    pill: 220,
    right: 182,
  });

  const rootRef = useRef<HTMLDivElement | null>(null);
  const rowRef = useRef<HTMLDivElement | null>(null);
  const leftIslandRef = useRef<HTMLDivElement | null>(null);
  const centerIslandRef = useRef<HTMLDivElement | null>(null);
  const rightIslandRef = useRef<HTMLDivElement | null>(null);
  const embeddedPillRef = useRef<HTMLDivElement | null>(null);
  const contextMenuRef = useRef<HTMLDivElement | null>(null);

  const dockLayoutMode = customization.bottomDockLayoutMode;
  const isTopFloatingSplit = dockLayoutMode === "top-floating-split";
  const dockSizeMetrics = getBottomDockSizeMetrics(
    customization.bottomDockSize,
    customization.bottomDockScalePercent,
    dockLayoutMode,
  );
  const springPresets = resolveShellSpringPresets(customization.animationStyle);

  useEffect(() => {
    applyShellAppearanceToDocument(customization);
  }, [
    customization.surfaceTheme,
    customization.shapeProfile,
    customization.borderStyle,
    customization.accentColor,
    customization.topPillLayoutMode,
    customization.bottomDockLayoutMode,
  ]);

  const telemetry = useDockTelemetryAndPins();
  const isDockVisibleForPoll = computeBottomDockVisibility({
    fullscreenHidden: isFullscreenHidden,
    fullscreenMode,
    autoHidden: isAutoHidden,
    edgePeeking: isEdgePeeking,
    edgeIndicatorMode: customization.edgeIndicatorMode,
  }).isDockVisible;
  const systemStats = useSystemStatsPolling(leftMode === "system", !isDockVisibleForPoll);
  const {
    controls,
    setControls,
    refresh: refreshControls,
  } = useQuickControlsState(
    rightMode === "controls" ||
      rightMode === "wifi" ||
      rightMode === "bluetooth" ||
      rightMode === "sound",
    !isDockVisibleForPoll,
  );

  const closeHoverPreviewRef = useRef<() => void>(() => {});
  const closeOverlayRef = useRef<(notifyBackend: boolean) => void>(() => {});

  const closeAllIslands = useCallback(() => {
    setLeftMode(null);
    setRightMode(null);
    setContextMenu(null);
    setPillCollapseSignal((n) => n + 1);
    closeHoverPreviewRef.current();
    closeOverlayRef.current(true);
  }, []);

  const handleBeforeOverlayOpen = useCallback(() => {
    setLeftMode(null);
    setRightMode(null);
    setContextMenu(null);
    setPillCollapseSignal((n) => n + 1);
    closeHoverPreviewRef.current();
  }, []);

  const handleEmbeddedPillExpandChange = useCallback((expanded: boolean) => {
    setEmbeddedPillExpanded(expanded);
    if (expanded) {
      setLeftMode(null);
      setRightMode(null);
      setContextMenu(null);
      closeHoverPreviewRef.current();
      closeOverlayRef.current(true);
    }
  }, []);

  const isExclusiveGame = fullscreenMode === "exclusiveGame";
  const overlay = useCenterOverlay({
    isFullscreenHidden: isExclusiveGame,
    onBeforeOverlayOpen: handleBeforeOverlayOpen,
    onCloseAllIslands: closeAllIslands,
  });
  closeOverlayRef.current = overlay.closeCenterOverlay;

  const { isDockVisible, showEdgeIndicator } = computeBottomDockVisibility({
    fullscreenHidden: isFullscreenHidden,
    fullscreenMode,
    autoHidden: isAutoHidden,
    edgePeeking: isEdgePeeking,
    overlayOpen: overlay.centerOverlayMode !== null,
    edgeIndicatorMode: customization.edgeIndicatorMode,
  });

  const hasSideIslandOpen = leftMode !== null || rightMode !== null;
  const canShowPreview =
    isDockVisible &&
    !hasSideIslandOpen &&
    contextMenu === null &&
    overlay.centerOverlayMode === null;

  const preview = useHoverPreview({
    canShowPreview,
    centerIslandRef,
    pinnedApps: telemetry.pinnedApps,
    runningApps: telemetry.runningApps,
  });
  closeHoverPreviewRef.current = preview.closeHoverPreviewImmediately;

  const centerMode: CenterIslandMode =
    overlay.centerOverlayMode === "search"
      ? "search"
      : overlay.centerOverlayMode === "switcher"
        ? "switcher"
        : preview.hoverPreview !== null && !hasSideIslandOpen && contextMenu === null
          ? "preview"
          : "idle";

  useEffect(() => {
    if (centerMode !== "idle") return;
    preview.closeHoverPreviewImmediately();
    overlay.clearSwitcherPreviews();
  }, [centerMode, overlay.clearSwitcherPreviews, preview.closeHoverPreviewImmediately]);

  useEffect(() => {
    let active = true;
    const timer = window.setTimeout(() => {
      void invoke<AppUpdateInfo>("check_for_app_update")
        .then((info) => {
          if (active && info.available) {
            useShellStore.getState().setAvailableUpdate(info);
          }
        })
        .catch(() => {
          // Silent background check: ignore offline or unavailable endpoint errors.
        });
    }, 15_000);

    return () => {
      active = false;
      window.clearTimeout(timer);
    };
  }, []);

  const isControlsPanelOpen =
    isDockVisible &&
    (rightMode === "controls" ||
      rightMode === "wifi" ||
      rightMode === "bluetooth" ||
      rightMode === "sound");

  const dockSync = useDockHitTestSync({
    leftIslandRef,
    centerIslandRef,
    rightIslandRef,
    embeddedPillRef,
    contextMenuRef,
    isDockVisible,
    isControlsPanelOpen,
    isEmbeddedPillExpanded: isTopFloatingSplit && embeddedPillExpanded,
    leftMode,
    rightMode,
    centerMode,
    hasContextMenu: contextMenu !== null,
    searchOpenSeq: overlay.searchOpenSeq,
    filteredSwitcherCount: overlay.filteredSwitcherWindows.length,
    switcherFilterQuery: overlay.switcherFilterQuery,
    runningAppsCount: telemetry.runningApps.length,
    pinnedAppsCount: telemetry.pinnedApps.length,
    weatherEnabled: telemetry.weatherConfig.enabled,
    weatherTemp: telemetry.weatherReading?.temperatureC,
    onCloseAllIslands: closeAllIslands,
  });

  const isAlertPeekOnly = computeBottomDockVisibility({
    fullscreenHidden: isFullscreenHidden,
    fullscreenMode,
    autoHidden: isAutoHidden,
    edgePeeking: isEdgePeeking,
    alertPeekOnly: isTopFloatingSplit && dockSync.isAlertPeekOnly,
    overlayOpen: overlay.centerOverlayMode !== null,
    edgeIndicatorMode: customization.edgeIndicatorMode,
  }).isAlertPeekOnly;

  const handleToggleLeftMode = (target: Exclude<LeftIslandMode, null>) => {
    preview.closeHoverPreviewImmediately();
    overlay.closeCenterOverlay(true);
    setContextMenu(null);
    setRightMode(null);
    setPillCollapseSignal((n) => n + 1);
    setLeftMode((prev) => (prev === target ? null : target));
  };

  const handleSelectRightMode = (next: RightIslandMode) => {
    preview.closeHoverPreviewImmediately();
    overlay.closeCenterOverlay(true);
    setContextMenu(null);
    setLeftMode(null);
    setPillCollapseSignal((n) => n + 1);
    setRightMode(next);
  };

  const handleQuitLimzShell = () => {
    closeAllIslands();
    void invoke("quit_limzshell").catch(() => {});
  };

  const handleOpenContextMenu = (
    item: DockDisplayItem | null,
    clientX: number,
    _clientY: number,
  ) => {
    preview.closeHoverPreviewImmediately();
    overlay.closeCenterOverlay(true);
    setLeftMode(null);
    setRightMode(null);
    setPillCollapseSignal((n) => n + 1);
    const rowRect = rowRef.current?.getBoundingClientRect();
    const relX = rowRect ? clientX - rowRect.left - 92 : clientX - 92;
    const maxOffset = Math.max(0, (rowRect?.width ?? 360) - 184);
    setContextMenu({ item, x: Math.max(0, Math.min(maxOffset, relX)) });
  };

  const handleOpenNewInstance = (item: DockDisplayItem) => {
    void invoke("launch_app", {
      path: item.launchPath,
      args: item.args ?? null,
    }).catch(() => {});
    setContextMenu(null);
  };

  const handleCloseWindow = (item: DockDisplayItem) => {
    if (item.hwnd !== null) {
      void invoke("close_window", { hwnd: item.hwnd }).catch(() => {});
    }
    setContextMenu(null);
  };

  const isFullWidthBar = dockLayoutMode === "full-width-bar";
  const isAttachedIsland = dockLayoutMode === "attached-island";
  const isEdgeFlushDock = isAttachedIsland || isFullWidthBar;

  useEffect(() => {
    if (!isTopFloatingSplit || !isDockVisible) return;
    const measure = () => {
      const nextLeft = Math.ceil(leftIslandRef.current?.getBoundingClientRect().width ?? 0);
      const nextPill = Math.ceil(embeddedPillRef.current?.getBoundingClientRect().width ?? 0);
      const nextRight = Math.ceil(rightIslandRef.current?.getBoundingClientRect().width ?? 0);
      setMeasuredRowWidths((prev) => {
        const left = nextLeft > 0 ? nextLeft : prev.left;
        const pill = nextPill > 0 ? nextPill : prev.pill;
        const right = nextRight > 0 ? nextRight : prev.right;
        if (prev.left === left && prev.pill === pill && prev.right === right) {
          return prev;
        }
        return { left, pill, right };
      });
    };

    measure();
    const observer = new ResizeObserver(measure);
    for (const node of [leftIslandRef.current, embeddedPillRef.current, rightIslandRef.current]) {
      if (node) observer.observe(node);
    }
    return () => observer.disconnect();
  }, [isTopFloatingSplit, isDockVisible, isAlertPeekOnly]);

  const leftReserveWidth = isTopFloatingSplit
    ? measuredRowWidths.left
    : (leftIslandRef.current?.offsetWidth ?? 176);
  const rightReserveWidth = isTopFloatingSplit
    ? measuredRowWidths.right
    : (rightIslandRef.current?.offsetWidth ?? 182);
  const maxCenterWidth = computeBottomDockMaxCenterWidth({
    viewportWidth: dockSync.viewportWidth,
    leftReserveWidth,
    rightReserveWidth,
    layoutMode: dockLayoutMode,
  });
  const topSplitAppsMaxWidth = isTopFloatingSplit
    ? computeTopSplitAppsMaxWidth({
        viewportWidth: dockSync.viewportWidth,
        leftIslandWidth: measuredRowWidths.left,
        pillWidth: measuredRowWidths.pill,
        rightIslandWidth: measuredRowWidths.right,
        rowGapPx: dockSizeMetrics.islandRowGapPx,
        edgePadPx: 12,
      })
    : undefined;
  const rowGapPx = isAttachedIsland
    ? Math.max(8, dockSizeMetrics.islandRowGapPx - 4)
    : dockSizeMetrics.islandRowGapPx;

  const leftIslandNode = (
    <ShellErrorBoundary
      surfaceName="Left Island"
      variant="island"
      fallbackRef={leftIslandRef}
      onErrorStateChange={dockSync.scheduleHitRectSync}
    >
      <LeftIsland
        islandRef={leftIslandRef}
        mode={leftMode}
        sizePreset={customization.bottomDockSize}
        scalePercent={customization.bottomDockScalePercent}
        layoutMode={dockLayoutMode}
        animationStyle={customization.animationStyle}
        unfoldDirection={isTopFloatingSplit ? "down" : "up"}
        horizontalAlign={isTopFloatingSplit ? "left" : "center"}
        stats={systemStats}
        weatherConfig={telemetry.weatherConfig}
        weatherLocationMode={customization.weatherLocationMode}
        weatherManualCity={customization.weatherManualCity}
        weatherReading={telemetry.weatherReading}
        weatherRefreshing={telemetry.weatherRefreshing}
        onToggleMode={handleToggleLeftMode}
        onRefreshWeather={telemetry.refreshWeather}
        onChangeWeatherConfig={telemetry.handleWeatherConfigChange}
        onChangeWeatherLocationPreference={dockSync.handleChangeWeatherLocationPreference}
        onBoundsChange={dockSync.scheduleHitRectSync}
        onSettled={dockSync.syncDockInteractiveRects}
      />
    </ShellErrorBoundary>
  );

  const centerIslandNode = (
    <ShellErrorBoundary
      surfaceName="Center Dock"
      variant="island"
      fallbackRef={centerIslandRef}
      onErrorStateChange={dockSync.scheduleHitRectSync}
    >
      <CenterIsland
        islandRef={centerIslandRef}
        mode={centerMode}
        sizePreset={customization.bottomDockSize}
        scalePercent={customization.bottomDockScalePercent}
        layoutMode={dockLayoutMode}
        animationStyle={customization.animationStyle}
        maxCenterWidth={maxCenterWidth}
        maxDockWidthPx={topSplitAppsMaxWidth}
        unfoldDirection={isTopFloatingSplit ? "down" : "up"}
        horizontalAlign="center"
        previewData={preview.hoverPreview}
        searchData={{
          openSeq: overlay.searchOpenSeq,
          apps: overlay.installedApps,
          loadingApps: overlay.loadingApps,
          refreshingApps: overlay.refreshingApps,
          onRefreshApps: () => overlay.loadInstalledApps(true),
          onCloseSearch: () => overlay.closeCenterOverlay(true),
          onItemExecuted: () => overlay.closeCenterOverlay(false),
          onTogglePinApp: telemetry.handleTogglePinInstalledApp,
        }}
        switcherData={{
          windows: overlay.filteredSwitcherWindows,
          selectedIndex: overlay.switcherSelectedIndex,
          filterQuery: overlay.switcherFilterQuery,
          stickyMode: overlay.switcherStickyMode,
          previewsByHwnd: overlay.switcherPreviewsByHwnd,
          loadingPreviews: overlay.switcherLoadingPreviews,
          onSelectIndex: overlay.handleSelectSwitcherIndex,
          onCommitWindow: (hwnd) => overlay.commitSwitcherWindow(hwnd),
          onCloseWindowItem: overlay.handleCloseSwitcherWindowItem,
          onClearFilter: overlay.handleClearSwitcherFilter,
          onToggleSticky: overlay.handleToggleSwitcherSticky,
        }}
        pinnedApps={telemetry.pinnedApps}
        runningApps={telemetry.runningApps}
        importedIcons={telemetry.importedIcons}
        onIconHoverStart={preview.handleIconHoverStart}
        onIconHoverEnd={preview.handleIconHoverEnd}
        onIconAction={preview.closeHoverPreviewImmediately}
        onPreviewMouseEnter={preview.handlePreviewMouseEnter}
        onPreviewMouseLeave={preview.schedulePreviewClose}
        onFocusPreviewWindow={preview.handleFocusPreviewWindow}
        onClosePreviewWindow={preview.handleClosePreviewWindow}
        onContextMenuOpen={handleOpenContextMenu}
        onReorderPinnedApps={telemetry.handleReorderPinnedApps}
        onBoundsChange={dockSync.scheduleHitRectSync}
        onSettled={dockSync.syncDockInteractiveRects}
      />
    </ShellErrorBoundary>
  );

  const rightIslandNode = (
    <ShellErrorBoundary
      surfaceName="Right Island"
      variant="island"
      fallbackRef={rightIslandRef}
      onErrorStateChange={dockSync.scheduleHitRectSync}
    >
      <RightIsland
        islandRef={rightIslandRef}
        mode={rightMode}
        controls={controls}
        dndEnabled={telemetry.dndEnabled}
        laptopBattery={laptopBattery}
        taskbarSettings={taskbarSettings}
        customization={customization}
        unfoldDirection={isTopFloatingSplit ? "down" : "up"}
        horizontalAlign={isTopFloatingSplit ? "left" : "center"}
        onSelectMode={handleSelectRightMode}
        onUpdateControls={setControls}
        onRefreshControls={refreshControls}
        onToggleDnd={telemetry.handleToggleDnd}
        onUpdateTaskbarSettings={dockSync.handleUpdateTaskbarSettings}
        onUpdateCustomization={dockSync.handleUpdateCustomization}
        onResetCustomization={dockSync.handleResetCustomization}
        onWeatherLocationResolved={telemetry.handleWeatherLocationDetected}
        onTestPomodoroChime={dockSync.handleTestPomodoroChime}
        onQuitLimzShell={handleQuitLimzShell}
        onBoundsChange={dockSync.scheduleHitRectSync}
        onSettled={dockSync.syncDockInteractiveRects}
      />
    </ShellErrorBoundary>
  );

  return (
    <div
      ref={rootRef}
      onClick={closeAllIslands}
      className={`relative flex h-full w-full flex-col items-center bg-transparent ${
        isTopFloatingSplit
          ? "justify-start px-0 pt-1"
          : isFullWidthBar
            ? "justify-end px-0 pb-0"
            : isEdgeFlushDock
              ? "justify-end px-4 pb-0"
              : "justify-end px-4 pb-1.5"
      } ${!isDockVisible ? "pointer-events-none" : ""}`}
    >
      <AnimatePresence>
        {showEdgeIndicator && (
          <m.div
            key={isTopFloatingSplit ? "top-split-edge-indicator" : "bottom-dock-edge-indicator"}
            initial={{ opacity: 0, scaleX: 0.72, y: isTopFloatingSplit ? -4 : 4 }}
            animate={{ opacity: 1, scaleX: 1, y: 0 }}
            exit={{ opacity: 0, scaleX: 0.72, y: isTopFloatingSplit ? -4 : 4 }}
            transition={
              springPresets.isReduced
                ? springPresets.contentTransition
                : springPresets.edgeIndicator
            }
            aria-hidden="true"
            className={`shell-edge-indicator pointer-events-none absolute left-1/2 h-[4px] -translate-x-1/2 ${
              isTopFloatingSplit ? "top-0 w-[72px]" : "bottom-0 w-[116px]"
            }`}
          />
        )}
        {isDockVisible && (
          <m.div
            key="bottom-dock-main"
            initial={{ opacity: 0, y: isTopFloatingSplit ? -28 : 34, scale: 0.96 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: isTopFloatingSplit ? -28 : 34, scale: 0.96 }}
            transition={
              springPresets.isReduced ? springPresets.contentTransition : springPresets.dockEntry
            }
            className={`relative flex flex-col items-center ${
              isFullWidthBar || isTopFloatingSplit ? "w-full" : ""
            }`}
          >
            <AnimatePresence>
              {contextMenu && (
                <DockContextMenu
                  menuRef={contextMenuRef}
                  item={contextMenu.item}
                  x={contextMenu.x}
                  bottomOffsetPx={dockSizeMetrics.islandIdleHeight + 8}
                  unfoldDirection={isTopFloatingSplit ? "down" : "up"}
                  transition={
                    springPresets.isReduced
                      ? springPresets.contentTransition
                      : springPresets.contextMenu
                  }
                  pinnedApps={telemetry.pinnedApps}
                  syncingPins={telemetry.syncingPins}
                  onSettled={dockSync.syncDockInteractiveRects}
                  onTogglePin={(item) => {
                    telemetry.handleTogglePin(item);
                    setContextMenu(null);
                  }}
                  onMovePinnedApp={(appKey, dir) => {
                    telemetry.handleMovePinnedApp(appKey, dir);
                    setContextMenu(null);
                  }}
                  onOpenNewInstance={handleOpenNewInstance}
                  onCloseWindow={handleCloseWindow}
                  onSyncWindowsPins={() =>
                    telemetry.handleSyncWindowsPins(() => setContextMenu(null))
                  }
                  onOpenShellSettings={() => handleSelectRightMode("shell")}
                  onQuitLimzShell={handleQuitLimzShell}
                />
              )}
            </AnimatePresence>

            <div
              ref={rowRef}
              onClick={(e) => e.stopPropagation()}
              onContextMenu={(e) => {
                e.preventDefault();
                e.stopPropagation();
                handleOpenContextMenu(null, e.clientX, e.clientY);
              }}
              style={
                isFullWidthBar
                  ? { height: dockSizeMetrics.islandIdleHeight }
                  : isTopFloatingSplit
                    ? { gap: dockSizeMetrics.islandRowGapPx }
                    : { gap: rowGapPx }
              }
              className={
                isTopFloatingSplit
                  ? "flex w-full items-start justify-center px-3"
                  : isFullWidthBar
                    ? "glass-surface shell-full-bar grid w-full grid-cols-[1fr_auto_1fr] items-center px-2.5 text-[var(--shell-text-primary)]"
                    : "flex items-end justify-center"
              }
            >
              {isTopFloatingSplit ? (
                <>
                  <div className={isAlertPeekOnly ? "hidden" : "shrink-0"}>{leftIslandNode}</div>
                  <div className="shrink-0">
                    <TopPillCore
                      hostMode="embedded-top-split"
                      forcedIdleHeightPx={dockSizeMetrics.islandIdleHeight}
                      embeddedVisible={isDockVisible}
                      externalPillRef={embeddedPillRef}
                      collapseSignal={pillCollapseSignal}
                      onManualExpandChange={handleEmbeddedPillExpandChange}
                      onBoundsChange={dockSync.scheduleHitRectSync}
                      onSettled={dockSync.syncDockInteractiveRects}
                    />
                  </div>
                  <div className={isAlertPeekOnly ? "hidden" : "min-w-0 shrink-0"}>
                    {centerIslandNode}
                  </div>
                  <div className={isAlertPeekOnly ? "hidden" : "shrink-0"}>{rightIslandNode}</div>
                </>
              ) : (
                <>
                  <div className={isFullWidthBar ? "justify-self-start" : "contents"}>
                    {leftIslandNode}
                  </div>
                  <div className={isFullWidthBar ? "justify-self-center" : "contents"}>
                    {centerIslandNode}
                  </div>
                  <div className={isFullWidthBar ? "justify-self-end" : "contents"}>
                    {rightIslandNode}
                  </div>
                </>
              )}
            </div>
          </m.div>
        )}
      </AnimatePresence>
    </div>
  );
}

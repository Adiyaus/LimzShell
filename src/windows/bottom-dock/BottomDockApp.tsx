import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { AnimatePresence, motion } from "framer-motion";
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
import {
  computeBottomDockMaxCenterWidth,
  computeBottomDockVisibility,
  getBottomDockSizeMetrics,
  type CenterIslandMode,
  type DockDisplayItem,
} from "./dockHelpers";
import { useCenterOverlay } from "./hooks/useCenterOverlay";
import { useDockHitTestSync } from "./hooks/useDockHitTestSync";
import { useHoverPreview } from "./hooks/useHoverPreview";
import {
  useDockTelemetryAndPins,
  useSystemStatsPolling,
} from "./hooks/useSystemStatsPolling";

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
    batteryDevices,
    setAvailableUpdate,
  } = useShellStore();

  const [leftMode, setLeftMode] = useState<LeftIslandMode>(null);
  const [rightMode, setRightMode] = useState<RightIslandMode>(null);
  const [contextMenu, setContextMenu] = useState<ContextMenuState | null>(null);

  const rootRef = useRef<HTMLDivElement | null>(null);
  const rowRef = useRef<HTMLDivElement | null>(null);
  const leftIslandRef = useRef<HTMLDivElement | null>(null);
  const centerIslandRef = useRef<HTMLDivElement | null>(null);
  const rightIslandRef = useRef<HTMLDivElement | null>(null);
  const contextMenuRef = useRef<HTMLDivElement | null>(null);

  const dockSizeMetrics = getBottomDockSizeMetrics(
    customization.bottomDockSize,
    customization.bottomDockScalePercent,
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
  const { controls, setControls, refresh: refreshControls } = useQuickControlsState(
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
    closeHoverPreviewRef.current();
    closeOverlayRef.current(true);
  }, []);

  const handleBeforeOverlayOpen = useCallback(() => {
    setLeftMode(null);
    setRightMode(null);
    setContextMenu(null);
    closeHoverPreviewRef.current();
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
            setAvailableUpdate(info);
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
  }, [setAvailableUpdate]);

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
    contextMenuRef,
    isDockVisible,
    isControlsPanelOpen,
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

  const handleToggleLeftMode = (target: Exclude<LeftIslandMode, null>) => {
    preview.closeHoverPreviewImmediately();
    overlay.closeCenterOverlay(true);
    setContextMenu(null);
    setRightMode(null);
    setLeftMode((prev) => (prev === target ? null : target));
  };

  const handleSelectRightMode = (next: RightIslandMode) => {
    preview.closeHoverPreviewImmediately();
    overlay.closeCenterOverlay(true);
    setContextMenu(null);
    setLeftMode(null);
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

  const dockLayoutMode = customization.bottomDockLayoutMode;
  const isFullWidthBar = dockLayoutMode === "full-width-bar";
  const isAttachedIsland = dockLayoutMode === "attached-island";
  const isEdgeFlushDock = isAttachedIsland || isFullWidthBar;
  const leftReserveWidth = leftIslandRef.current?.offsetWidth ?? 176;
  const rightReserveWidth = rightIslandRef.current?.offsetWidth ?? 182;
  const maxCenterWidth = computeBottomDockMaxCenterWidth({
    viewportWidth: dockSync.viewportWidth,
    leftReserveWidth,
    rightReserveWidth,
    layoutMode: dockLayoutMode,
  });
  const laptopBattery = batteryDevices.find((d) => d.source === "laptop") ?? null;
  const rowGapPx = isAttachedIsland
    ? Math.max(8, dockSizeMetrics.islandRowGapPx - 4)
    : dockSizeMetrics.islandRowGapPx;

  return (
    <div
      ref={rootRef}
      onClick={closeAllIslands}
      className={`relative flex h-full w-full flex-col items-center justify-end bg-transparent ${
        isFullWidthBar ? "px-0 pb-0" : isEdgeFlushDock ? "px-4 pb-0" : "px-4 pb-1.5"
      } ${!isDockVisible ? "pointer-events-none" : ""}`}
    >
      <AnimatePresence>
        {showEdgeIndicator && (
          <motion.div
            key="bottom-dock-edge-indicator"
            initial={{ opacity: 0, scaleX: 0.72, y: 4 }}
            animate={{ opacity: 1, scaleX: 1, y: 0 }}
            exit={{ opacity: 0, scaleX: 0.72, y: 4 }}
            transition={
              springPresets.isReduced
                ? springPresets.contentTransition
                : springPresets.edgeIndicator
            }
            aria-hidden="true"
            className="shell-edge-indicator pointer-events-none absolute bottom-0 left-1/2 h-[4px] w-[116px] -translate-x-1/2"
          />
        )}
        {isDockVisible && (
          <motion.div
            key="bottom-dock-main"
            initial={{ opacity: 0, y: 34, scale: 0.96 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: 34, scale: 0.96 }}
            transition={
              springPresets.isReduced
                ? springPresets.contentTransition
                : springPresets.dockEntry
            }
            className={`relative flex flex-col items-center ${
              isFullWidthBar ? "w-full" : ""
            }`}
          >
            <AnimatePresence>
              {contextMenu && (
                <DockContextMenu
                  menuRef={contextMenuRef}
                  item={contextMenu.item}
                  x={contextMenu.x}
                  bottomOffsetPx={dockSizeMetrics.islandIdleHeight + 8}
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
                  : { gap: rowGapPx }
              }
              className={
                isFullWidthBar
                  ? "glass-surface shell-full-bar grid w-full grid-cols-[1fr_auto_1fr] items-center px-2.5 text-[var(--shell-text-primary)]"
                  : "flex items-end justify-center"
              }
            >
              <div className={isFullWidthBar ? "justify-self-start" : "contents"}>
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
                    animationStyle={customization.animationStyle}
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
              </div>

              <div className={isFullWidthBar ? "justify-self-center" : "contents"}>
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
                    animationStyle={customization.animationStyle}
                    maxCenterWidth={maxCenterWidth}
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
              </div>

              <div className={isFullWidthBar ? "justify-self-end" : "contents"}>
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
              </div>
            </div>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}

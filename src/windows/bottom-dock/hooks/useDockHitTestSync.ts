import { useCallback, useEffect, useLayoutEffect, useRef, useState, type RefObject } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import {
  normalizeShellCustomizationConfig,
  resetShellCustomizationToDefaults,
} from "@/stores/shellCustomization";
import { useShellStore } from "@/stores/useShellStore";
import { recordDiagnosticError } from "@/lib/diagnostics";
import {
  SHELL_EVENTS,
  type CaffeineStatus,
  type DockVisibilityEvent,
  type EdgePeekEvent,
  type EmergencyRestoreEvent,
  type FullscreenEvent,
  type FullscreenMode,
  type MicrophoneStatus,
  type PrivacyIndicatorState,
  type ShellCustomizationConfig,
  type TaskbarSettings,
  type WeatherLocationMode,
} from "@/types/ipc";
import { playCompletionChime } from "../../top-pill/pomodoro";
import type { LeftIslandMode } from "../LeftIsland";
import type { RightIslandMode } from "../RightIsland";
import {
  computeBottomDockHitTestRects,
  getBottomDockSizeMetrics,
  type CenterIslandMode,
  type RawHitTestRect,
} from "../dockHelpers";

interface UseDockHitTestSyncParams {
  leftIslandRef: RefObject<HTMLDivElement | null>;
  centerIslandRef: RefObject<HTMLDivElement | null>;
  rightIslandRef: RefObject<HTMLDivElement | null>;
  embeddedPillRef?: RefObject<HTMLDivElement | null>;
  contextMenuRef: RefObject<HTMLDivElement | null>;
  isDockVisible: boolean;
  isControlsPanelOpen: boolean;
  isEmbeddedPillExpanded?: boolean;
  leftMode: LeftIslandMode;
  rightMode: RightIslandMode;
  centerMode: CenterIslandMode;
  hasContextMenu: boolean;
  searchOpenSeq: number;
  filteredSwitcherCount: number;
  switcherFilterQuery: string;
  runningAppsCount: number;
  pinnedAppsCount: number;
  weatherEnabled: boolean;
  weatherTemp: number | undefined;
  onCloseAllIslands: () => void;
}

export function useDockHitTestSync({
  leftIslandRef,
  centerIslandRef,
  rightIslandRef,
  embeddedPillRef,
  contextMenuRef,
  isDockVisible,
  isControlsPanelOpen,
  isEmbeddedPillExpanded = false,
  leftMode,
  rightMode,
  centerMode,
  hasContextMenu,
  searchOpenSeq,
  filteredSwitcherCount,
  switcherFilterQuery,
  runningAppsCount,
  pinnedAppsCount,
  weatherEnabled,
  weatherTemp,
  onCloseAllIslands,
}: UseDockHitTestSyncParams) {
  const {
    isFullscreenHidden,
    isAutoHidden,
    isEdgePeeking,
    taskbarSettings,
    customization,
    setFullscreenHidden,
    setFullscreenMode,
    setAutoHidden,
    setEdgePeeking,
    setTaskbarSettings,
    setCustomization,
    setCaffeineStatus,
    setMicStatus,
    setPrivacyStatus,
  } = useShellStore();

  const [viewportWidth, setViewportWidth] = useState<number>(() =>
    typeof window !== "undefined" ? window.innerWidth : 1380,
  );
  const [isAlertPeekOnly, setIsAlertPeekOnly] = useState(false);

  const lastSentHitRectsRef = useRef<string>("");
  const hitSyncRafRef = useRef<number | null>(null);
  const isFullscreenHiddenRef = useRef(isFullscreenHidden);
  isFullscreenHiddenRef.current = isFullscreenHidden;
  const isAutoHiddenRef = useRef(isAutoHidden);
  isAutoHiddenRef.current = isAutoHidden;
  const isEdgePeekingRef = useRef(isEdgePeeking);
  isEdgePeekingRef.current = isEdgePeeking;
  const onCloseAllIslandsRef = useRef(onCloseAllIslands);
  onCloseAllIslandsRef.current = onCloseAllIslands;

  useEffect(() => {
    return () => {
      if (hitSyncRafRef.current !== null) {
        window.cancelAnimationFrame(hitSyncRafRef.current);
      }
    };
  }, []);

  useEffect(() => {
    let active = true;
    const unlisteners: Array<() => void> = [];

    void invoke<FullscreenEvent>("get_fullscreen_state")
      .then((initial) => {
        if (!active) return;
        const mode: FullscreenMode =
          initial.mode ?? (initial.isFullscreen ? "borderlessOrVideo" : "none");
        setFullscreenHidden(initial.isFullscreen);
        setFullscreenMode(mode);
      })
      .catch((err) => recordDiagnosticError("dock.get_fullscreen_state", err));

    void invoke<DockVisibilityEvent>("get_dock_visibility_state")
      .then((initial) => {
        if (active) setAutoHidden(initial.autoHidden);
      })
      .catch((err) => recordDiagnosticError("dock.get_dock_visibility_state", err));

    void invoke<TaskbarSettings>("get_taskbar_settings")
      .then((initial) => {
        if (active) setTaskbarSettings(initial);
      })
      .catch((err) => recordDiagnosticError("dock.get_taskbar_settings", err));

    void invoke<ShellCustomizationConfig>("get_shell_customization")
      .then((initial) => {
        if (active) setCustomization(initial);
      })
      .catch((err) => recordDiagnosticError("dock.get_shell_customization", err));

    void invoke<CaffeineStatus>("get_caffeine_status")
      .then((initial) => {
        if (active) setCaffeineStatus(initial);
      })
      .catch((err) => recordDiagnosticError("dock.get_caffeine_status", err));

    void invoke<MicrophoneStatus>("get_microphone_status")
      .then((initial) => {
        if (active) setMicStatus(initial);
      })
      .catch((err) => recordDiagnosticError("dock.get_microphone_status", err));

    void invoke<PrivacyIndicatorState>("get_privacy_status")
      .then((initial) => {
        if (active) setPrivacyStatus(initial);
      })
      .catch((err) => recordDiagnosticError("dock.get_privacy_status", err));

    const register = <T,>(eventName: string, handler: (payload: T) => void) => {
      void listen<T>(eventName, (event) => {
        if (active) handler(event.payload);
      })
        .then((unlisten) => {
          if (active) unlisteners.push(unlisten);
          else unlisten();
        })
        .catch((err) => recordDiagnosticError(`dock.listen.${eventName}`, err));
    };

    register<EmergencyRestoreEvent>(
      SHELL_EVENTS.EMERGENCY_RESTORE_TRIGGERED,
      (payload) => {
        void invoke("push_shell_notification", {
          id: `emergency-restore-${Math.floor(Date.now() / 5000)}`,
          appName: "LimzShell",
          title: payload.message || "Windows Taskbar Restored",
          body: "Triggered via Ctrl+Alt+Shift+R failsafe",
          suppressBanner: true,
        }).catch((err) => recordDiagnosticError("dock.push_shell_notification", err));
      },
    );
    register<TaskbarSettings>(SHELL_EVENTS.TASKBAR_SETTINGS_CHANGED, setTaskbarSettings);
    register<ShellCustomizationConfig>(
      SHELL_EVENTS.SHELL_CUSTOMIZATION_UPDATED,
      setCustomization,
    );
    register<CaffeineStatus>(
      SHELL_EVENTS.CAFFEINE_STATUS_CHANGED,
      setCaffeineStatus,
    );
    register<MicrophoneStatus>(
      SHELL_EVENTS.MIC_STATUS_CHANGED,
      setMicStatus,
    );
    register<PrivacyIndicatorState>(
      SHELL_EVENTS.PRIVACY_STATUS_CHANGED,
      setPrivacyStatus,
    );
    register<DockVisibilityEvent>(SHELL_EVENTS.DOCK_VISIBILITY_CHANGED, (payload) => {
      setAutoHidden(payload.autoHidden);
      if (payload.autoHidden && !isEdgePeekingRef.current) {
        onCloseAllIslandsRef.current();
      }
      if (!payload.autoHidden && !isFullscreenHiddenRef.current) {
        setEdgePeeking(false);
        setIsAlertPeekOnly(false);
      }
    });
    register<FullscreenEvent>(SHELL_EVENTS.FULLSCREEN_CHANGED, (payload) => {
      const hidden = payload.isFullscreen;
      const mode: FullscreenMode =
        payload.mode ?? (hidden ? "borderlessOrVideo" : "none");
      setFullscreenHidden(hidden);
      setFullscreenMode(mode);
      if (hidden) {
        onCloseAllIslandsRef.current();
      }
      if (mode !== "borderlessOrVideo") {
        setEdgePeeking(false);
        setIsAlertPeekOnly(false);
      }
    });
    register<EdgePeekEvent>(SHELL_EVENTS.BOTTOM_DOCK_PEEK_CHANGED, (payload) => {
      setEdgePeeking(payload.peeking);
      setIsAlertPeekOnly(Boolean(payload.peeking && payload.alertPeekOnly));
      // Do not close open Settings when peek clears solely because auto-hide was turned off.
      if (!payload.peeking && (isAutoHiddenRef.current || isFullscreenHiddenRef.current)) {
        onCloseAllIslandsRef.current();
      }
    });
    register<void>(SHELL_EVENTS.BOTTOM_DOCK_OUTSIDE_CLICK, () => {
      onCloseAllIslandsRef.current();
    });

    return () => {
      active = false;
      for (const unlisten of unlisteners) {
        unlisten();
      }
    };
  }, [
    setAutoHidden,
    setCaffeineStatus,
    setCustomization,
    setEdgePeeking,
    setFullscreenHidden,
    setFullscreenMode,
    setMicStatus,
    setPrivacyStatus,
    setTaskbarSettings,
  ]);

  const syncDockInteractiveRects = useCallback(() => {
    if (!isDockVisible) {
      if (lastSentHitRectsRef.current !== "hidden") {
        lastSentHitRectsRef.current = "hidden";
        void invoke("set_bottom_dock_interactive_rects", {
          interactiveRects: [],
          hasActiveOverlay: false,
          isControlsOpen: false,
        }).catch((err) => recordDiagnosticError("dock.set_rects_hidden", err));
      }
      return;
    }

    const islandRects: RawHitTestRect[] = [];
    const overlayRects: RawHitTestRect[] = [];

    const readNodeRect = (
      node: HTMLElement | null,
      padX: number,
      padTop: number,
      padBottom: number,
    ): RawHitTestRect | null => {
      if (!node) return null;
      const r = node.getBoundingClientRect();
      if (r.width <= 0 || r.height <= 0) return null;
      return {
        left: r.left,
        top: r.top,
        width: r.width,
        height: r.height,
        padX,
        padTop,
        padBottom,
      };
    };

    const isTopSplit = customization.bottomDockLayoutMode === "top-floating-split";
    const alertOnlyNow = isTopSplit && isAlertPeekOnly;

    if (!alertOnlyNow) {
      const leftRect = readNodeRect(leftIslandRef.current, 2, 2, 3);
      if (leftRect) islandRects.push(leftRect);
      const centerRect = readNodeRect(centerIslandRef.current, 4, 4, 3);
      if (centerRect) islandRects.push(centerRect);
      const rightRect = readNodeRect(rightIslandRef.current, 2, 2, 3);
      if (rightRect) islandRects.push(rightRect);
    }
    if (isTopSplit && embeddedPillRef?.current) {
      const pillRect = readNodeRect(embeddedPillRef.current, 4, 2, 6);
      if (pillRect) islandRects.push(pillRect);
    }

    if (customization.bottomDockLayoutMode === "full-width-bar") {
      const fullBarOverlays = document.querySelectorAll<HTMLElement>(
        '[data-fullbar-overlay="true"]',
      );
      for (const node of fullBarOverlays) {
        const rect = readNodeRect(node, 4, 4, 4);
        if (rect) overlayRects.push(rect);
      }
    }

    if (hasContextMenu) {
      const menuRect = readNodeRect(contextMenuRef.current, 4, 4, 4);
      if (menuRect) overlayRects.push(menuRect);
    }

    const sizeMetrics = getBottomDockSizeMetrics(
      customization.bottomDockSize,
      customization.bottomDockScalePercent,
      customization.bottomDockLayoutMode,
    );
    const interactiveRects = computeBottomDockHitTestRects({
      layoutMode: customization.bottomDockLayoutMode,
      viewportWidth: window.innerWidth || 1380,
      viewportHeight: window.innerHeight || 560,
      barHeight: sizeMetrics.islandIdleHeight,
      islandRects,
      overlayRects,
    });

    const hasActiveOverlay =
      leftMode !== null ||
      rightMode !== null ||
      centerMode !== "idle" ||
      hasContextMenu ||
      isEmbeddedPillExpanded;
    const signature = `${customization.bottomDockLayoutMode}|${alertOnlyNow ? 1 : 0}|${hasActiveOverlay ? 1 : 0}|${isControlsPanelOpen ? 1 : 0}|${interactiveRects
      .map((r) => `${r.x}:${r.y}:${r.width}:${r.height}`)
      .join(",")}`;
    if (lastSentHitRectsRef.current === signature) {
      return;
    }
    lastSentHitRectsRef.current = signature;

    void invoke("set_bottom_dock_interactive_rects", {
      interactiveRects,
      hasActiveOverlay,
      isControlsOpen: isControlsPanelOpen,
    }).catch((err) => recordDiagnosticError("dock.set_rects", err));
  }, [
    centerIslandRef,
    centerMode,
    contextMenuRef,
    customization.bottomDockLayoutMode,
    customization.bottomDockSize,
    customization.bottomDockScalePercent,
    embeddedPillRef,
    hasContextMenu,
    isAlertPeekOnly,
    isControlsPanelOpen,
    isDockVisible,
    isEmbeddedPillExpanded,
    leftIslandRef,
    leftMode,
    rightIslandRef,
    rightMode,
  ]);

  const scheduleHitRectSync = useCallback(() => {
    if (hitSyncRafRef.current !== null) return;
    hitSyncRafRef.current = window.requestAnimationFrame(() => {
      hitSyncRafRef.current = null;
      syncDockInteractiveRects();
    });
  }, [syncDockInteractiveRects]);

  useEffect(() => {
    const onResize = () => {
      setViewportWidth(window.innerWidth);
      scheduleHitRectSync();
    };
    window.addEventListener("resize", onResize);
    return () => window.removeEventListener("resize", onResize);
  }, [scheduleHitRectSync]);

  useLayoutEffect(() => {
    syncDockInteractiveRects();
    const raf1 = window.requestAnimationFrame(syncDockInteractiveRects);
    const timer1 = window.setTimeout(syncDockInteractiveRects, 110);
    const timer2 = window.setTimeout(syncDockInteractiveRects, 280);

    const observer = new ResizeObserver(() => {
      scheduleHitRectSync();
    });
    for (const ref of [
      leftIslandRef,
      centerIslandRef,
      rightIslandRef,
      embeddedPillRef,
      contextMenuRef,
    ]) {
      if (ref?.current) observer.observe(ref.current);
    }

    return () => {
      window.cancelAnimationFrame(raf1);
      window.clearTimeout(timer1);
      window.clearTimeout(timer2);
      observer.disconnect();
    };
  }, [
    syncDockInteractiveRects,
    scheduleHitRectSync,
    leftIslandRef,
    centerIslandRef,
    rightIslandRef,
    embeddedPillRef,
    contextMenuRef,
    isDockVisible,
    isAlertPeekOnly,
    isEmbeddedPillExpanded,
    leftMode,
    rightMode,
    centerMode,
    hasContextMenu,
    searchOpenSeq,
    filteredSwitcherCount,
    switcherFilterQuery,
    runningAppsCount,
    pinnedAppsCount,
    weatherEnabled,
    weatherTemp,
    customization.bottomDockSize,
    customization.bottomDockScalePercent,
    customization.bottomDockLayoutMode,
  ]);

  const handleUpdateTaskbarSettings = useCallback(
    (next: TaskbarSettings) => {
      setTaskbarSettings(next);
      void invoke<TaskbarSettings>("set_taskbar_settings", {
        hideTaskbar: next.hideTaskbar,
        maximizedBehavior: next.maximizedBehavior,
        enableCustomHooks: next.enableCustomHooks,
        suppressNativeToasts: next.suppressNativeToasts,
      })
        .then((confirmed) => setTaskbarSettings(confirmed))
        .catch((err) => recordDiagnosticError("dock.set_taskbar_settings", err));
    },
    [setTaskbarSettings],
  );

  const applyAndBroadcastCustomization = useCallback(
    (next: ShellCustomizationConfig) => {
      const normalized = normalizeShellCustomizationConfig(next);
      setCustomization(normalized);
      if (taskbarSettings.suppressNativeToasts !== normalized.suppressNativeToasts) {
        setTaskbarSettings({
          ...taskbarSettings,
          suppressNativeToasts: normalized.suppressNativeToasts,
        });
      }
      void invoke<ShellCustomizationConfig>("set_shell_customization", {
        config: normalized,
      })
        .then((confirmed) => setCustomization(confirmed))
        .catch((err) => recordDiagnosticError("dock.set_shell_customization", err));
    },
    [setCustomization, setTaskbarSettings, taskbarSettings],
  );

  const handleUpdateCustomization = useCallback(
    (patch: Partial<ShellCustomizationConfig>) => {
      applyAndBroadcastCustomization({ ...customization, ...patch });
    },
    [applyAndBroadcastCustomization, customization],
  );

  const handleResetCustomization = useCallback(() => {
    applyAndBroadcastCustomization(resetShellCustomizationToDefaults());
  }, [applyAndBroadcastCustomization]);

  const handleTestPomodoroChime = useCallback(() => {
    playCompletionChime(customization.pomodoroChimeVolume);
  }, [customization.pomodoroChimeVolume]);

  const handleChangeWeatherLocationPreference = useCallback(
    (weatherLocationMode: WeatherLocationMode, weatherManualCity: string) => {
      handleUpdateCustomization({
        weatherLocationMode,
        weatherManualCity,
      });
    },
    [handleUpdateCustomization],
  );

  return {
    viewportWidth,
    isAlertPeekOnly,
    syncDockInteractiveRects,
    scheduleHitRectSync,
    handleUpdateTaskbarSettings,
    handleUpdateCustomization,
    handleResetCustomization,
    handleTestPomodoroChime,
    handleChangeWeatherLocationPreference,
  };
}

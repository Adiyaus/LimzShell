import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { AnimatePresence, motion } from "framer-motion";
import {
  IconArrowLeft,
  IconArrowRight,
  IconPin,
  IconPinOff,
  IconPlusSquare,
  IconPower,
  IconRefresh,
  IconSettings,
  IconXCircle,
} from "@/components/icons/ShellIcons";
import { GlassSurface } from "@/components/glass/GlassSurface";
import {
  normalizeShellCustomizationConfig,
  resetShellCustomizationToDefaults,
  resolveShellSpringPresets,
} from "@/stores/shellCustomization";
import { useShellStore } from "@/stores/useShellStore";
import {
  SHELL_EVENTS,
  type BatteryDevice,
  type DockRect,
  type DockVisibilityEvent,
  type EdgePeekEvent,
  type EmergencyRestoreEvent,
  type FullscreenEvent,
  type FullscreenMode,
  type InstalledApp,
  type NotificationsState,
  type PinnedAppConfig,
  type RunningApp,
  type ShellCustomizationConfig,
  type SwitcherOpenEvent,
  type SwitcherStepEvent,
  type TaskbarSettings,
  type WindowPreview,
} from "@/types/ipc";
import { playCompletionChime } from "../top-pill/pomodoro";
import { CenterIsland, type CenterPreviewData } from "./CenterIsland";
import { LeftIsland, type LeftIslandMode } from "./LeftIsland";
import { useQuickControlsState } from "./QuickControlsPill";
import { RightIsland, type RightIslandMode } from "./RightIsland";
import { useSystemStatsPolling } from "./SystemMonitorPill";
import { useOpenMeteoWeather } from "./WeatherMiniPill";
import {
  buildDockItems,
  collectPreviewHwnds,
  computeBottomDockVisibility,
  getBottomDockSizeMetrics,
  getPinnedAppIndex,
  hasStoredPinnedApps,
  isDefaultOrEmptyPins,
  loadPinnedApps,
  loadWeatherConfig,
  mergeSyncedWindowsPins,
  movePinnedAppLeft,
  movePinnedAppRight,
  reorderPinnedApps,
  savePinnedApps,
  saveWeatherConfig,
  toggleInstalledAppPin,
  togglePinnedApp,
  type CenterIslandMode,
  type DockDisplayItem,
  type WeatherConfig,
  type WeatherLocation,
} from "./dockHelpers";
import { filterSwitcherWindows, stepSelectionIndex } from "./switcherHelpers";

interface ContextMenuState {
  item: DockDisplayItem | null;
  x: number;
}

interface HoverPreviewState extends CenterPreviewData {}

type CenterOverlayMode = "search" | "switcher" | null;

const PREVIEW_OPEN_DELAY_MS = 145;
const PREVIEW_WARM_IPC_DEBOUNCE_MS = 50;
const PREVIEW_CLOSE_GRACE_MS = 180;
const SEARCH_BLUR_GRACE_MS = 200;
const SWITCHER_BLUR_GRACE_MS = 250;
const SWITCHER_PREVIEW_CHUNK_SIZE = 8;

export function BottomDockApp() {
  const {
    isFullscreenHidden,
    fullscreenMode,
    isAutoHidden,
    isEdgePeeking,
    taskbarSettings,
    customization,
    batteryDevices,
    setFullscreenHidden,
    setFullscreenMode,
    setAutoHidden,
    setEdgePeeking,
    setTaskbarSettings,
    setCustomization,
    setBatteryDevices,
  } = useShellStore();

  const [leftMode, setLeftMode] = useState<LeftIslandMode>(null);
  const [rightMode, setRightMode] = useState<RightIslandMode>(null);
  const [contextMenu, setContextMenu] = useState<ContextMenuState | null>(null);
  const [hoverPreview, setHoverPreview] = useState<HoverPreviewState | null>(null);
  const [centerOverlayMode, setCenterOverlayMode] = useState<CenterOverlayMode>(null);
  const [viewportWidth, setViewportWidth] = useState<number>(() =>
    typeof window !== "undefined" ? window.innerWidth : 1380,
  );

  // Unified Search Launcher state
  const [installedApps, setInstalledApps] = useState<InstalledApp[]>([]);
  const [loadingApps, setLoadingApps] = useState(false);
  const [refreshingApps, setRefreshingApps] = useState(false);
  const [searchOpenSeq, setSearchOpenSeq] = useState(0);

  // Unified Alt+Tab Switcher state
  const [switcherWindows, setSwitcherWindows] = useState<RunningApp[]>([]);
  const [switcherSelectedIndex, setSwitcherSelectedIndex] = useState(0);
  const [switcherFilterQuery, setSwitcherFilterQuery] = useState("");
  const [switcherStickyMode, setSwitcherStickyMode] = useState(false);
  const [switcherPreviewsByHwnd, setSwitcherPreviewsByHwnd] = useState<
    Record<number, WindowPreview>
  >({});
  const [switcherLoadingPreviews, setSwitcherLoadingPreviews] = useState(false);

  const [runningApps, setRunningApps] = useState<RunningApp[]>([]);
  const [pinnedApps, setPinnedApps] = useState<PinnedAppConfig[]>(() => loadPinnedApps());
  const [importedIcons, setImportedIcons] = useState<Record<string, string>>({});
  const [syncingPins, setSyncingPins] = useState(false);
  const [weatherConfig, setWeatherConfig] = useState<WeatherConfig>(() => loadWeatherConfig());
  const [dndEnabled, setDndEnabled] = useState(false);

  const rootRef = useRef<HTMLDivElement | null>(null);
  const rowRef = useRef<HTMLDivElement | null>(null);
  const leftIslandRef = useRef<HTMLDivElement | null>(null);
  const centerIslandRef = useRef<HTMLDivElement | null>(null);
  const rightIslandRef = useRef<HTMLDivElement | null>(null);
  const contextMenuRef = useRef<HTMLDivElement | null>(null);

  const previewOpenTimerRef = useRef<number | null>(null);
  const previewIpcTimerRef = useRef<number | null>(null);
  const previewCloseTimerRef = useRef<number | null>(null);
  const previewRequestSeqRef = useRef(0);
  const hoverPreviewRef = useRef<HoverPreviewState | null>(null);
  const activeTargetKeyRef = useRef<string | null>(null);
  const activeTargetHwndsRef = useRef<number[]>([]);
  const ipcStartedKeyRef = useRef<string | null>(null);
  const canShowPreviewRef = useRef(true);
  const lastSentHitRectsRef = useRef<string>("");
  const hitSyncRafRef = useRef<number | null>(null);
  const prevBatterySnapshotRef = useRef<BatteryDevice[]>([]);
  const hadBatterySnapshotRef = useRef(false);

  const isFullscreenHiddenRef = useRef(isFullscreenHidden);
  isFullscreenHiddenRef.current = isFullscreenHidden;
  const isEdgePeekingRef = useRef(isEdgePeeking);
  isEdgePeekingRef.current = isEdgePeeking;
  const centerOverlayModeRef = useRef<CenterOverlayMode>(centerOverlayMode);
  centerOverlayModeRef.current = centerOverlayMode;
  const installedAppsCountRef = useRef(0);
  installedAppsCountRef.current = installedApps.length;
  const searchOpenedAtRef = useRef<number>(0);

  const switcherWindowsRef = useRef<RunningApp[]>([]);
  switcherWindowsRef.current = switcherWindows;
  const switcherFilterRef = useRef("");
  switcherFilterRef.current = switcherFilterQuery;
  const switcherSelectedIdxRef = useRef(0);
  switcherSelectedIdxRef.current = switcherSelectedIndex;
  const switcherStickyRef = useRef(false);
  switcherStickyRef.current = switcherStickyMode;
  const switcherOpenedAtRef = useRef<number>(0);
  const switcherPreviewSeqRef = useRef(0);

  const dockSizeMetrics = getBottomDockSizeMetrics(customization.bottomDockSize);
  const springPresets = resolveShellSpringPresets(customization.animationStyle);

  const { isDockVisible, showEdgeIndicator } = computeBottomDockVisibility({
    fullscreenHidden: isFullscreenHidden,
    fullscreenMode,
    autoHidden: isAutoHidden,
    edgePeeking: isEdgePeeking,
    edgeIndicatorMode: customization.edgeIndicatorMode,
  });
  const hasSideIslandOpen = leftMode !== null || rightMode !== null;
  canShowPreviewRef.current =
    isDockVisible &&
    !hasSideIslandOpen &&
    contextMenu === null &&
    centerOverlayMode === null;

  const centerMode: CenterIslandMode =
    centerOverlayMode === "search"
      ? "search"
      : centerOverlayMode === "switcher"
        ? "switcher"
        : hoverPreview !== null && !hasSideIslandOpen && contextMenu === null
          ? "preview"
          : "idle";

  const filteredSwitcherWindows = useMemo(
    () => filterSwitcherWindows(switcherWindows, switcherFilterQuery),
    [switcherWindows, switcherFilterQuery],
  );

  const handleWeatherLocationDetected = useCallback((loc: WeatherLocation) => {
    setWeatherConfig((prev) => {
      const next: WeatherConfig = {
        ...prev,
        city: loc.city,
        latitude: loc.latitude,
        longitude: loc.longitude,
        source: loc.source ?? prev.source,
        updatedAtMs: Date.now(),
      };
      saveWeatherConfig(next);
      return next;
    });
  }, []);

  const systemStats = useSystemStatsPolling(leftMode === "system", !isDockVisible);
  const {
    reading: weatherReading,
    refreshing: weatherRefreshing,
    refreshAll: refreshWeather,
  } = useOpenMeteoWeather(
    weatherConfig,
    customization.weatherLocationMode,
    customization.weatherManualCity,
    handleWeatherLocationDetected,
  );
  const { controls, setControls, refresh: refreshControls } = useQuickControlsState(
    rightMode === "controls" ||
      rightMode === "wifi" ||
      rightMode === "bluetooth" ||
      rightMode === "sound",
    !isDockVisible,
  );

  const clearPreviewTimers = useCallback(() => {
    if (previewOpenTimerRef.current !== null) {
      window.clearTimeout(previewOpenTimerRef.current);
      previewOpenTimerRef.current = null;
    }
    if (previewIpcTimerRef.current !== null) {
      window.clearTimeout(previewIpcTimerRef.current);
      previewIpcTimerRef.current = null;
    }
    if (previewCloseTimerRef.current !== null) {
      window.clearTimeout(previewCloseTimerRef.current);
      previewCloseTimerRef.current = null;
    }
  }, []);

  const closeHoverPreviewImmediately = useCallback(() => {
    clearPreviewTimers();
    previewRequestSeqRef.current += 1;
    activeTargetKeyRef.current = null;
    activeTargetHwndsRef.current = [];
    ipcStartedKeyRef.current = null;
    hoverPreviewRef.current = null;
    setHoverPreview(null);
  }, [clearPreviewTimers]);

  const loadInstalledApps = useCallback((forceRefresh = false) => {
    if (forceRefresh) {
      setRefreshingApps(true);
    } else if (installedAppsCountRef.current === 0) {
      setLoadingApps(true);
    }
    void invoke<InstalledApp[]>("get_installed_apps", { forceRefresh })
      .then((list) => {
        setInstalledApps(list);
      })
      .catch(() => {})
      .finally(() => {
        setLoadingApps(false);
        setRefreshingApps(false);
      });
  }, []);

  const resetSwitcherUiState = useCallback(() => {
    switcherPreviewSeqRef.current += 1;
    switcherWindowsRef.current = [];
    switcherFilterRef.current = "";
    switcherStickyRef.current = false;
    switcherSelectedIdxRef.current = 0;
    setSwitcherWindows([]);
    setSwitcherFilterQuery("");
    setSwitcherStickyMode(false);
    setSwitcherSelectedIndex(0);
    setSwitcherPreviewsByHwnd({});
    setSwitcherLoadingPreviews(false);
  }, []);

  const syncSwitcherSelectionToBackend = useCallback(
    (hwnd: number | undefined, filtered: boolean) => {
      void invoke("sync_switcher_selection", {
        hwnd: hwnd ?? null,
        customFiltered: filtered,
      }).catch(() => {});
    },
    [],
  );

  const fetchSwitcherPreviews = useCallback((list: RunningApp[]) => {
    const seq = ++switcherPreviewSeqRef.current;
    const hwnds = list.map((w) => w.hwnd).filter((h) => h !== 0);
    if (hwnds.length === 0) {
      setSwitcherLoadingPreviews(false);
      return;
    }

    setSwitcherLoadingPreviews(true);
    const chunks: number[][] = [];
    for (let i = 0; i < hwnds.length; i += SWITCHER_PREVIEW_CHUNK_SIZE) {
      chunks.push(hwnds.slice(i, i + SWITCHER_PREVIEW_CHUNK_SIZE));
    }

    void Promise.allSettled(
      chunks.map((chunk) =>
        invoke<WindowPreview[]>("get_app_window_previews", { hwnds: chunk }).then(
          (batch) => {
            if (switcherPreviewSeqRef.current !== seq) return;
            setSwitcherPreviewsByHwnd((prev) => {
              const next = { ...prev };
              for (const p of batch) {
                next[p.hwnd] = p;
              }
              return next;
            });
          },
        ),
      ),
    ).finally(() => {
      if (switcherPreviewSeqRef.current === seq) {
        setSwitcherLoadingPreviews(false);
      }
    });
  }, []);

  const closeCenterOverlay = useCallback(
    (notifyBackend: boolean) => {
      const current = centerOverlayModeRef.current;
      if (current === null) return;
      centerOverlayModeRef.current = null;
      setCenterOverlayMode(null);

      if (current === "search") {
        if (notifyBackend) {
          void invoke("hide_search_panel").catch(() => {});
        }
        return;
      }

      resetSwitcherUiState();
      if (notifyBackend) {
        void invoke("hide_window_switcher").catch(() => {});
      }
    },
    [resetSwitcherUiState],
  );

  const closeAllIslands = useCallback(() => {
    setLeftMode(null);
    setRightMode(null);
    setContextMenu(null);
    closeHoverPreviewImmediately();
    closeCenterOverlay(true);
  }, [closeCenterOverlay, closeHoverPreviewImmediately]);

  useEffect(() => {
    const onResize = () => setViewportWidth(window.innerWidth);
    window.addEventListener("resize", onResize);
    return () => window.removeEventListener("resize", onResize);
  }, []);

  useEffect(() => {
    return () => {
      clearPreviewTimers();
      if (hitSyncRafRef.current !== null) {
        window.cancelAnimationFrame(hitSyncRafRef.current);
      }
    };
  }, [clearPreviewTimers]);

  const collectPinIcons = useCallback((pins: PinnedAppConfig[]) => {
    const iconEntries: Record<string, string> = {};
    for (const p of pins) {
      if (p.iconBase64) {
        iconEntries[p.launchPath] = p.iconBase64;
      }
    }
    if (Object.keys(iconEntries).length > 0) {
      setImportedIcons((prev) => ({ ...prev, ...iconEntries }));
    }
  }, []);

  const processBatterySnapshot = useCallback(
    (devices: BatteryDevice[]) => {
      if (hadBatterySnapshotRef.current) {
        const prevIds = new Set(prevBatterySnapshotRef.current.map((d) => d.id));
        const newBt = devices.find(
          (d) => d.source !== "laptop" && d.connected && !prevIds.has(d.id),
        );
        if (newBt) {
          void invoke("push_shell_notification", {
            id: `bt-conn-${newBt.id}-${Math.floor(Date.now() / 15000)}`,
            appName: "Bluetooth",
            title: `${newBt.name} Connected`,
            body: `${newBt.percentage}% battery`,
            suppressBanner: true,
          }).catch(() => {});
        }

        const prevLaptop = prevBatterySnapshotRef.current.find(
          (d) => d.source === "laptop",
        );
        const nextLaptop = devices.find((d) => d.source === "laptop");
        if (
          nextLaptop &&
          !nextLaptop.isCharging &&
          nextLaptop.percentage <= 20 &&
          (!prevLaptop || prevLaptop.percentage > 20 || prevLaptop.isCharging)
        ) {
          void invoke("push_shell_notification", {
            id: `low-bat-${nextLaptop.percentage}-${Math.floor(Date.now() / 60000)}`,
            appName: "Power",
            title: "Low Battery",
            body: `${nextLaptop.percentage}% remaining · connect charger`,
            suppressBanner: true,
          }).catch(() => {});
        }
      }
      prevBatterySnapshotRef.current = devices;
      hadBatterySnapshotRef.current = true;
      setBatteryDevices(devices);
    },
    [setBatteryDevices],
  );

  const syncPinnedAppsAllowlist = useCallback((pins: PinnedAppConfig[]) => {
    void invoke("sync_pinned_apps_allowlist", {
      pins: pins.map((p) => ({
        id: p.id,
        appKey: p.appKey,
        name: p.name,
        launchPath: p.launchPath,
        ...(p.args ? { args: p.args } : {}),
        iconBase64: null,
      })),
    }).catch(() => {});
  }, []);

  useEffect(() => {
    syncPinnedAppsAllowlist(pinnedApps);
  }, [pinnedApps, syncPinnedAppsAllowlist]);

  // Hydrate dock data + listen for Search/Switcher & shell events routed to `bottom-dock`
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
      .catch(() => {});

    void invoke<DockVisibilityEvent>("get_dock_visibility_state")
      .then((initial) => {
        if (active) setAutoHidden(initial.autoHidden);
      })
      .catch(() => {});

    void invoke<TaskbarSettings>("get_taskbar_settings")
      .then((initial) => {
        if (active) setTaskbarSettings(initial);
      })
      .catch(() => {});

    void invoke<ShellCustomizationConfig>("get_shell_customization")
      .then((initial) => {
        if (active) setCustomization(initial);
      })
      .catch(() => {});

    void invoke<RunningApp[]>("get_running_apps")
      .then((apps) => {
        if (active) setRunningApps(apps);
      })
      .catch(() => {});

    void invoke<BatteryDevice[]>("get_battery_devices")
      .then((devices) => {
        if (active) processBatterySnapshot(devices);
      })
      .catch(() => {});

    void invoke<NotificationsState>("get_notifications_state")
      .then((state) => {
        if (active) setDndEnabled(state.dndEnabled);
      })
      .catch(() => {});

    void invoke<PinnedAppConfig[]>("get_windows_taskbar_pins")
      .then((winPins) => {
        if (!active || winPins.length === 0) return;
        collectPinIcons(winPins);
        const shouldReplace = isDefaultOrEmptyPins(loadPinnedApps(), hasStoredPinnedApps());
        if (shouldReplace) {
          setPinnedApps((prev) => {
            const next = mergeSyncedWindowsPins(prev, winPins, true);
            savePinnedApps(next);
            return next;
          });
        }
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

    register<RunningApp[]>(SHELL_EVENTS.RUNNING_APPS_CHANGED, setRunningApps);
    register<BatteryDevice[]>(SHELL_EVENTS.BATTERY_UPDATED, processBatterySnapshot);
    register<NotificationsState>(SHELL_EVENTS.NOTIFICATIONS_UPDATED, (payload) => {
      setDndEnabled(payload.dndEnabled);
    });
    register<EmergencyRestoreEvent>(
      SHELL_EVENTS.EMERGENCY_RESTORE_TRIGGERED,
      (payload) => {
        void invoke("push_shell_notification", {
          id: `emergency-restore-${Math.floor(Date.now() / 5000)}`,
          appName: "LimzShell",
          title: payload.message || "Windows Taskbar Restored",
          body: "Triggered via Ctrl+Alt+Shift+R failsafe",
          suppressBanner: true,
        }).catch(() => {});
      },
    );
    register<TaskbarSettings>(SHELL_EVENTS.TASKBAR_SETTINGS_CHANGED, setTaskbarSettings);
    register<ShellCustomizationConfig>(
      SHELL_EVENTS.SHELL_CUSTOMIZATION_UPDATED,
      setCustomization,
    );
    register<DockVisibilityEvent>(SHELL_EVENTS.DOCK_VISIBILITY_CHANGED, (payload) => {
      setAutoHidden(payload.autoHidden);
      if (payload.autoHidden && !isEdgePeekingRef.current) {
        closeAllIslands();
      }
      if (!payload.autoHidden && !isFullscreenHiddenRef.current) {
        setEdgePeeking(false);
      }
    });
    register<FullscreenEvent>(SHELL_EVENTS.FULLSCREEN_CHANGED, (payload) => {
      const hidden = payload.isFullscreen;
      const mode: FullscreenMode =
        payload.mode ?? (hidden ? "borderlessOrVideo" : "none");
      setFullscreenHidden(hidden);
      setFullscreenMode(mode);
      if (hidden) {
        closeAllIslands();
      }
      if (mode !== "borderlessOrVideo") {
        setEdgePeeking(false);
      }
    });
    register<EdgePeekEvent>(SHELL_EVENTS.BOTTOM_DOCK_PEEK_CHANGED, (payload) => {
      setEdgePeeking(payload.peeking);
      if (!payload.peeking) {
        closeAllIslands();
      }
    });
    register<void>(SHELL_EVENTS.BOTTOM_DOCK_OUTSIDE_CLICK, () => {
      closeAllIslands();
    });

    // Search Launcher events routed to `bottom-dock` Center Island
    register<void>(SHELL_EVENTS.SEARCH_OPEN, () => {
      if (isFullscreenHiddenRef.current) return;
      setAutoHidden(false);
      setLeftMode(null);
      setRightMode(null);
      setContextMenu(null);
      closeHoverPreviewImmediately();
      resetSwitcherUiState();
      searchOpenedAtRef.current = Date.now();
      centerOverlayModeRef.current = "search";
      setCenterOverlayMode("search");
      setSearchOpenSeq((seq) => seq + 1);
      if (installedAppsCountRef.current === 0) {
        loadInstalledApps(false);
      }
    });

    register<void>(SHELL_EVENTS.SEARCH_CLOSE, () => {
      if (centerOverlayModeRef.current === "search") {
        centerOverlayModeRef.current = null;
        setCenterOverlayMode(null);
      }
    });

    // Alt+Tab Switcher events routed to `bottom-dock` Center Island
    register<SwitcherOpenEvent>(SHELL_EVENTS.SWITCHER_OPEN, (payload) => {
      if (isFullscreenHiddenRef.current) return;
      setAutoHidden(false);
      setLeftMode(null);
      setRightMode(null);
      setContextMenu(null);
      closeHoverPreviewImmediately();
      switcherOpenedAtRef.current = Date.now();

      const safeIndex =
        payload.windows.length > 0
          ? Math.min(payload.initialIndex, payload.windows.length - 1)
          : 0;
      switcherWindowsRef.current = payload.windows;
      switcherFilterRef.current = "";
      switcherStickyRef.current = false;
      switcherSelectedIdxRef.current = safeIndex;

      setSwitcherWindows(payload.windows);
      setSwitcherFilterQuery("");
      setSwitcherStickyMode(false);
      setSwitcherSelectedIndex(safeIndex);
      setSwitcherPreviewsByHwnd({});
      centerOverlayModeRef.current = "switcher";
      setCenterOverlayMode("switcher");
      fetchSwitcherPreviews(payload.windows);
    });

    register<SwitcherStepEvent>(SHELL_EVENTS.SWITCHER_STEP, (payload) => {
      if (centerOverlayModeRef.current !== "switcher") return;
      const isFiltered = switcherFilterRef.current.trim().length > 0;
      const filtered = filterSwitcherWindows(
        switcherWindowsRef.current,
        switcherFilterRef.current,
      );
      const nextIdx = stepSelectionIndex(
        switcherSelectedIdxRef.current,
        filtered.length,
        payload.reverse,
      );
      switcherSelectedIdxRef.current = nextIdx;
      setSwitcherSelectedIndex(nextIdx);
      if (isFiltered) {
        syncSwitcherSelectionToBackend(filtered[nextIdx]?.hwnd, true);
      }
    });

    const handleSwitcherCloseEvent = () => {
      if (centerOverlayModeRef.current === "switcher") {
        centerOverlayModeRef.current = null;
        setCenterOverlayMode(null);
        resetSwitcherUiState();
      }
    };

    register<void>(SHELL_EVENTS.SWITCHER_COMMIT, handleSwitcherCloseEvent);
    register<void>(SHELL_EVENTS.SWITCHER_CANCEL, handleSwitcherCloseEvent);

    return () => {
      active = false;
      for (const unlisten of unlisteners) {
        unlisten();
      }
    };
  }, [
    closeAllIslands,
    closeHoverPreviewImmediately,
    collectPinIcons,
    fetchSwitcherPreviews,
    loadInstalledApps,
    processBatterySnapshot,
    resetSwitcherUiState,
    setAutoHidden,
    setCustomization,
    setEdgePeeking,
    setFullscreenHidden,
    setFullscreenMode,
    setTaskbarSettings,
    syncSwitcherSelectionToBackend,
  ]);

  const commitSwitcherWindow = useCallback(
    (hwnd: number | undefined) => {
      if (!hwnd) {
        closeCenterOverlay(true);
        return;
      }
      centerOverlayModeRef.current = null;
      setCenterOverlayMode(null);
      resetSwitcherUiState();
      void invoke("commit_switcher_window", { hwnd }).catch(() => {});
    },
    [closeCenterOverlay, resetSwitcherUiState],
  );

  // Guarded keyboard + focus/blur management for Search, Switcher, and side islands
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (centerOverlayModeRef.current === "switcher") {
        if (e.key === "Escape") {
          e.preventDefault();
          closeCenterOverlay(true);
          return;
        }

        if (e.key === "Enter") {
          e.preventDefault();
          const filtered = filterSwitcherWindows(
            switcherWindowsRef.current,
            switcherFilterRef.current,
          );
          const target = filtered[switcherSelectedIdxRef.current] ?? filtered[0];
          commitSwitcherWindow(target?.hwnd);
          return;
        }

        if (e.key === "ArrowRight" || e.key === "ArrowDown" || e.key === "Tab") {
          e.preventDefault();
          const isFiltered = switcherFilterRef.current.trim().length > 0;
          const filtered = filterSwitcherWindows(
            switcherWindowsRef.current,
            switcherFilterRef.current,
          );
          const nextIdx = stepSelectionIndex(
            switcherSelectedIdxRef.current,
            filtered.length,
            e.shiftKey && e.key === "Tab",
          );
          switcherSelectedIdxRef.current = nextIdx;
          setSwitcherSelectedIndex(nextIdx);
          syncSwitcherSelectionToBackend(filtered[nextIdx]?.hwnd, isFiltered);
          return;
        }

        if (e.key === "ArrowLeft" || e.key === "ArrowUp") {
          e.preventDefault();
          const isFiltered = switcherFilterRef.current.trim().length > 0;
          const filtered = filterSwitcherWindows(
            switcherWindowsRef.current,
            switcherFilterRef.current,
          );
          const nextIdx = stepSelectionIndex(
            switcherSelectedIdxRef.current,
            filtered.length,
            true,
          );
          switcherSelectedIdxRef.current = nextIdx;
          setSwitcherSelectedIndex(nextIdx);
          syncSwitcherSelectionToBackend(filtered[nextIdx]?.hwnd, isFiltered);
          return;
        }

        if (e.key === "Backspace") {
          e.preventDefault();
          const nextQuery = e.ctrlKey ? "" : switcherFilterRef.current.slice(0, -1);
          const nextFiltered = filterSwitcherWindows(
            switcherWindowsRef.current,
            nextQuery,
          );
          switcherFilterRef.current = nextQuery;
          switcherSelectedIdxRef.current = 0;
          setSwitcherFilterQuery(nextQuery);
          setSwitcherSelectedIndex(0);
          syncSwitcherSelectionToBackend(
            nextFiltered[0]?.hwnd,
            nextQuery.trim().length > 0,
          );
          return;
        }

        if (e.key.length === 1 && !e.ctrlKey && !e.metaKey) {
          e.preventDefault();
          const nextQuery = switcherFilterRef.current + e.key;
          const nextFiltered = filterSwitcherWindows(
            switcherWindowsRef.current,
            nextQuery,
          );
          switcherFilterRef.current = nextQuery;
          switcherSelectedIdxRef.current = 0;
          setSwitcherFilterQuery(nextQuery);
          setSwitcherSelectedIndex(0);
          if (!switcherStickyRef.current) {
            switcherStickyRef.current = true;
            setSwitcherStickyMode(true);
            void invoke("set_switcher_sticky_mode", { sticky: true }).catch(() => {});
          }
          syncSwitcherSelectionToBackend(
            nextFiltered[0]?.hwnd,
            nextQuery.trim().length > 0,
          );
          return;
        }
        return;
      }

      if (e.key === "Escape" && !e.defaultPrevented) {
        closeAllIslands();
      }
    };

    const onWindowFocus = () => {
      if (centerOverlayModeRef.current === "search") {
        searchOpenedAtRef.current = Date.now();
      }
    };

    const onWindowBlur = () => {
      const mode = centerOverlayModeRef.current;
      if (mode === "search") {
        if (Date.now() - searchOpenedAtRef.current >= SEARCH_BLUR_GRACE_MS) {
          void invoke("hide_search_panel", { fromBlur: true }).catch(() => {});
        }
        return;
      }
      if (mode === "switcher") {
        if (Date.now() - switcherOpenedAtRef.current >= SWITCHER_BLUR_GRACE_MS) {
          void invoke("hide_window_switcher", { fromBlur: true }).catch(() => {});
        }
        return;
      }
      closeAllIslands();
    };

    window.addEventListener("keydown", onKeyDown);
    window.addEventListener("focus", onWindowFocus);
    window.addEventListener("blur", onWindowBlur);
    return () => {
      window.removeEventListener("keydown", onKeyDown);
      window.removeEventListener("focus", onWindowFocus);
      window.removeEventListener("blur", onWindowBlur);
    };
  }, [
    closeAllIslands,
    closeCenterOverlay,
    commitSwitcherWindow,
    syncSwitcherSelectionToBackend,
  ]);

  // Clamp switcher selection when filtered count shrinks
  useEffect(() => {
    if (
      centerOverlayMode === "switcher" &&
      switcherSelectedIndex >= filteredSwitcherWindows.length &&
      filteredSwitcherWindows.length > 0
    ) {
      switcherSelectedIdxRef.current = 0;
      setSwitcherSelectedIndex(0);
    }
  }, [centerOverlayMode, filteredSwitcherWindows.length, switcherSelectedIndex]);

  // Release JS preview thumbnail maps immediately when Center Island returns to idle
  useEffect(() => {
    if (centerMode !== "idle") return;
    switcherPreviewSeqRef.current += 1;
    if (hoverPreviewRef.current !== null) {
      closeHoverPreviewImmediately();
    }
    setSwitcherPreviewsByHwnd((prev) =>
      Object.keys(prev).length === 0 ? prev : {},
    );
  }, [centerMode, closeHoverPreviewImmediately]);

  // Keep an open hover preview synced with live running window list updates
  useEffect(() => {
    const current = hoverPreviewRef.current;
    if (!current) return;
    const { pinnedItems, runningUnpinnedItems } = buildDockItems(pinnedApps, runningApps);
    const updated = [...pinnedItems, ...runningUnpinnedItems].find(
      (candidate) => candidate.key === current.item.key,
    );
    if (!updated || !updated.isRunning || updated.windows.length === 0) {
      closeHoverPreviewImmediately();
      return;
    }
    activeTargetHwndsRef.current = collectPreviewHwnds(updated);
    setHoverPreview((prev) => {
      if (!prev || prev.item.key !== updated.key) return prev;
      const next = { ...prev, item: updated };
      hoverPreviewRef.current = next;
      return next;
    });
  }, [pinnedApps, runningApps, closeHoverPreviewImmediately]);

  const isControlsPanelOpen =
    isDockVisible &&
    (rightMode === "controls" ||
      rightMode === "wifi" ||
      rightMode === "bluetooth" ||
      rightMode === "sound");

  // Multi-rect dynamic click-through reporter across the 3 morphing islands (zero HWND resize)
  const syncDockInteractiveRects = useCallback(() => {
    if (!isDockVisible) {
      if (lastSentHitRectsRef.current !== "hidden") {
        lastSentHitRectsRef.current = "hidden";
        void invoke("set_bottom_dock_interactive_rects", {
          interactiveRects: [],
          hasActiveOverlay: false,
          isControlsOpen: false,
        }).catch(() => {});
      }
      return;
    }

    const interactiveRects: DockRect[] = [];
    const pushNodeRect = (
      node: HTMLDivElement | null,
      padLeft = 2,
      padTop = 2,
      padRight = 2,
      padBottom = 2,
    ) => {
      if (!node) return;
      const r = node.getBoundingClientRect();
      if (r.width > 0 && r.height > 0) {
        interactiveRects.push({
          x: Math.max(0, Math.floor(r.left - padLeft)),
          y: Math.max(0, Math.floor(r.top - padTop)),
          width: Math.ceil(r.width + padLeft + padRight),
          height: Math.ceil(r.height + padTop + padBottom),
        });
      }
    };

    pushNodeRect(leftIslandRef.current, 2, 2, 2, 3);
    pushNodeRect(centerIslandRef.current, 4, 4, 4, 3);
    pushNodeRect(rightIslandRef.current, 2, 2, 2, 3);
    if (contextMenu !== null) {
      pushNodeRect(contextMenuRef.current, 4, 4, 4, 4);
    }

    const hasActiveOverlay =
      leftMode !== null ||
      rightMode !== null ||
      centerMode !== "idle" ||
      contextMenu !== null;
    const signature = `${hasActiveOverlay ? 1 : 0}|${isControlsPanelOpen ? 1 : 0}|${interactiveRects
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
    }).catch(() => {});
  }, [centerMode, contextMenu, isControlsPanelOpen, isDockVisible, leftMode, rightMode]);

  const scheduleHitRectSync = useCallback(() => {
    if (hitSyncRafRef.current !== null) return;
    hitSyncRafRef.current = window.requestAnimationFrame(() => {
      hitSyncRafRef.current = null;
      syncDockInteractiveRects();
    });
  }, [syncDockInteractiveRects]);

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
      contextMenuRef,
    ]) {
      if (ref.current) observer.observe(ref.current);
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
    isDockVisible,
    leftMode,
    rightMode,
    centerMode,
    contextMenu,
    searchOpenSeq,
    filteredSwitcherWindows.length,
    switcherFilterQuery,
    runningApps.length,
    pinnedApps.length,
    weatherConfig.enabled,
    weatherReading?.temperatureC,
    customization.bottomDockSize,
  ]);

  const handleToggleLeftMode = (target: Exclude<LeftIslandMode, null>) => {
    closeHoverPreviewImmediately();
    closeCenterOverlay(true);
    setContextMenu(null);
    setRightMode(null);
    setLeftMode((prev) => (prev === target ? null : target));
  };

  const handleSelectRightMode = (next: RightIslandMode) => {
    closeHoverPreviewImmediately();
    closeCenterOverlay(true);
    setContextMenu(null);
    setLeftMode(null);
    setRightMode(next);
  };

  const handleUpdateTaskbarSettings = (next: TaskbarSettings) => {
    setTaskbarSettings(next);
    void invoke<TaskbarSettings>("set_taskbar_settings", {
      hideTaskbar: next.hideTaskbar,
      maximizedBehavior: next.maximizedBehavior,
      enableCustomHooks: next.enableCustomHooks,
      suppressNativeToasts: next.suppressNativeToasts,
    })
      .then((confirmed) => setTaskbarSettings(confirmed))
      .catch(() => {});
  };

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
        .catch(() => {});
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

  const handleQuitLimzShell = () => {
    closeAllIslands();
    void invoke("quit_limzshell").catch(() => {});
  };

  const handleToggleDnd = useCallback(() => {
    const next = !dndEnabled;
    setDndEnabled(next);
    void invoke<NotificationsState>("set_dnd_enabled", { enabled: next })
      .then((fresh) => setDndEnabled(fresh.dndEnabled))
      .catch(() => {});
  }, [dndEnabled]);

  const handleWeatherConfigChange = (next: WeatherConfig) => {
    setWeatherConfig(next);
    saveWeatherConfig(next);
  };

  const handleChangeWeatherLocationPreference = useCallback(
    (weatherLocationMode: "auto" | "manual", weatherManualCity: string) => {
      handleUpdateCustomization({
        weatherLocationMode,
        weatherManualCity,
      });
    },
    [handleUpdateCustomization],
  );

  const handleOpenContextMenu = (
    item: DockDisplayItem | null,
    clientX: number,
    _clientY: number,
  ) => {
    closeHoverPreviewImmediately();
    closeCenterOverlay(true);
    setLeftMode(null);
    setRightMode(null);
    const rowRect = rowRef.current?.getBoundingClientRect();
    const relX = rowRect ? clientX - rowRect.left - 92 : clientX - 92;
    const maxOffset = Math.max(0, (rowRect?.width ?? 360) - 184);
    setContextMenu({ item, x: Math.max(0, Math.min(maxOffset, relX)) });
  };

  const computeOffsetFromCenter = useCallback((clientCenterX: number): number => {
    const centerRect = centerIslandRef.current?.getBoundingClientRect();
    if (!centerRect) return 0;
    return clientCenterX - (centerRect.left + centerRect.width / 2);
  }, []);

  const fetchPreviewsForTarget = useCallback((item: DockDisplayItem) => {
    const hwnds = collectPreviewHwnds(item);
    const targetKey = item.key;
    activeTargetKeyRef.current = targetKey;
    activeTargetHwndsRef.current = hwnds;
    ipcStartedKeyRef.current = targetKey;

    if (hwnds.length === 0) {
      setHoverPreview((prev) => {
        if (!prev || prev.item.key !== targetKey) return prev;
        const next = { ...prev, previews: [], loading: false };
        hoverPreviewRef.current = next;
        return next;
      });
      return;
    }

    const reqId = ++previewRequestSeqRef.current;
    const allowedHwnds = new Set(hwnds);

    void invoke<WindowPreview[]>("get_app_window_previews", { hwnds })
      .then((previews) => {
        if (
          previewRequestSeqRef.current !== reqId ||
          activeTargetKeyRef.current !== targetKey
        ) {
          return;
        }
        const activeAllowed = new Set(activeTargetHwndsRef.current);
        const filtered = previews.filter(
          (p) => allowedHwnds.has(p.hwnd) && activeAllowed.has(p.hwnd),
        );
        setHoverPreview((prev) => {
          if (!prev || prev.item.key !== targetKey) return prev;
          const next = { ...prev, previews: filtered, loading: false };
          hoverPreviewRef.current = next;
          return next;
        });
      })
      .catch(() => {
        if (
          previewRequestSeqRef.current !== reqId ||
          activeTargetKeyRef.current !== targetKey
        ) {
          return;
        }
        setHoverPreview((prev) => {
          if (!prev || prev.item.key !== targetKey) return prev;
          const next = { ...prev, loading: false };
          hoverPreviewRef.current = next;
          return next;
        });
      });
  }, []);

  const schedulePreviewClose = useCallback(() => {
    if (previewCloseTimerRef.current !== null) {
      window.clearTimeout(previewCloseTimerRef.current);
    }
    previewCloseTimerRef.current = window.setTimeout(() => {
      closeHoverPreviewImmediately();
    }, PREVIEW_CLOSE_GRACE_MS);
  }, [closeHoverPreviewImmediately]);

  const handleIconHoverStart = useCallback(
    (item: DockDisplayItem, clientCenterX: number, resolvedIcon: string | null) => {
      if (!canShowPreviewRef.current) {
        return;
      }

      if (!item.isRunning) {
        if (previewOpenTimerRef.current !== null) {
          window.clearTimeout(previewOpenTimerRef.current);
          previewOpenTimerRef.current = null;
        }
        if (previewIpcTimerRef.current !== null) {
          window.clearTimeout(previewIpcTimerRef.current);
          previewIpcTimerRef.current = null;
        }
        if (hoverPreviewRef.current !== null && previewCloseTimerRef.current === null) {
          schedulePreviewClose();
        }
        return;
      }

      if (previewCloseTimerRef.current !== null) {
        window.clearTimeout(previewCloseTimerRef.current);
        previewCloseTimerRef.current = null;
      }
      if (previewOpenTimerRef.current !== null) {
        window.clearTimeout(previewOpenTimerRef.current);
        previewOpenTimerRef.current = null;
      }

      const offsetFromCenter = computeOffsetFromCenter(clientCenterX);

      if (hoverPreviewRef.current !== null) {
        if (activeTargetKeyRef.current === item.key) {
          if (Math.abs(hoverPreviewRef.current.offsetFromCenter - offsetFromCenter) > 1) {
            const updated: HoverPreviewState = {
              ...hoverPreviewRef.current,
              item,
              resolvedIcon,
              offsetFromCenter,
            };
            hoverPreviewRef.current = updated;
            setHoverPreview(updated);
          }
          if (
            ipcStartedKeyRef.current !== item.key &&
            previewIpcTimerRef.current === null
          ) {
            previewIpcTimerRef.current = window.setTimeout(() => {
              previewIpcTimerRef.current = null;
              if (!canShowPreviewRef.current || activeTargetKeyRef.current !== item.key) {
                return;
              }
              fetchPreviewsForTarget(item);
            }, PREVIEW_WARM_IPC_DEBOUNCE_MS);
          }
          return;
        }

        if (previewIpcTimerRef.current !== null) {
          window.clearTimeout(previewIpcTimerRef.current);
          previewIpcTimerRef.current = null;
        }
        previewRequestSeqRef.current += 1;
        activeTargetKeyRef.current = item.key;
        activeTargetHwndsRef.current = collectPreviewHwnds(item);
        ipcStartedKeyRef.current = null;

        const nextPreview: HoverPreviewState = {
          item,
          resolvedIcon,
          offsetFromCenter,
          previews: [],
          loading: true,
        };
        hoverPreviewRef.current = nextPreview;
        setHoverPreview(nextPreview);

        previewIpcTimerRef.current = window.setTimeout(() => {
          previewIpcTimerRef.current = null;
          if (!canShowPreviewRef.current || activeTargetKeyRef.current !== item.key) {
            return;
          }
          fetchPreviewsForTarget(item);
        }, PREVIEW_WARM_IPC_DEBOUNCE_MS);
        return;
      }

      if (previewIpcTimerRef.current !== null) {
        window.clearTimeout(previewIpcTimerRef.current);
        previewIpcTimerRef.current = null;
      }
      previewOpenTimerRef.current = window.setTimeout(() => {
        previewOpenTimerRef.current = null;
        if (!canShowPreviewRef.current) {
          return;
        }
        const freshOffset = computeOffsetFromCenter(clientCenterX);
        activeTargetKeyRef.current = item.key;
        activeTargetHwndsRef.current = collectPreviewHwnds(item);

        const initialPreview: HoverPreviewState = {
          item,
          resolvedIcon,
          offsetFromCenter: freshOffset,
          previews: [],
          loading: true,
        };
        hoverPreviewRef.current = initialPreview;
        setHoverPreview(initialPreview);
        fetchPreviewsForTarget(item);
      }, PREVIEW_OPEN_DELAY_MS);
    },
    [computeOffsetFromCenter, fetchPreviewsForTarget, schedulePreviewClose],
  );

  const handleIconHoverEnd = useCallback(() => {
    if (previewOpenTimerRef.current !== null) {
      window.clearTimeout(previewOpenTimerRef.current);
      previewOpenTimerRef.current = null;
    }
    if (hoverPreviewRef.current !== null) {
      schedulePreviewClose();
    }
  }, [schedulePreviewClose]);

  const handlePreviewMouseEnter = useCallback(() => {
    if (previewCloseTimerRef.current !== null) {
      window.clearTimeout(previewCloseTimerRef.current);
      previewCloseTimerRef.current = null;
    }
  }, []);

  const handleFocusPreviewWindow = useCallback(
    (hwnd: number) => {
      closeHoverPreviewImmediately();
      void invoke("focus_or_toggle_window", { hwnd }).catch(() => {});
    },
    [closeHoverPreviewImmediately],
  );

  const handleClosePreviewWindow = useCallback(
    (hwnd: number) => {
      void invoke("close_window", { hwnd }).catch(() => {});
      const current = hoverPreviewRef.current;
      if (!current) return;
      const remainingWindows = current.item.windows.filter((w) => w.hwnd !== hwnd);
      if (remainingWindows.length === 0) {
        closeHoverPreviewImmediately();
        return;
      }
      const nextItem: DockDisplayItem = {
        ...current.item,
        windows: remainingWindows,
        windowCount: remainingWindows.length,
        hwnd: remainingWindows[0].hwnd,
      };
      activeTargetHwndsRef.current = collectPreviewHwnds(nextItem);
      const nextPreview: HoverPreviewState = {
        ...current,
        item: nextItem,
        previews: current.previews.filter((p) => p.hwnd !== hwnd),
      };
      hoverPreviewRef.current = nextPreview;
      setHoverPreview(nextPreview);
    },
    [closeHoverPreviewImmediately],
  );

  const handleSyncWindowsPins = () => {
    setSyncingPins(true);
    void invoke<PinnedAppConfig[]>("get_windows_taskbar_pins")
      .then((winPins) => {
        collectPinIcons(winPins);
        setPinnedApps((prev) => {
          const next = mergeSyncedWindowsPins(prev, winPins, false);
          savePinnedApps(next);
          return next;
        });
      })
      .catch(() => {})
      .finally(() => {
        setSyncingPins(false);
        setContextMenu(null);
      });
  };

  const handleTogglePin = (item: DockDisplayItem) => {
    const cleanName = item.name.split(" · ")[0] || item.appKey;
    if (item.iconBase64) {
      setImportedIcons((prev) => ({
        ...prev,
        [item.launchPath]: item.iconBase64 as string,
      }));
    }
    const next = togglePinnedApp(pinnedApps, {
      id: `pin-${item.appKey}`,
      appKey: item.appKey,
      name: cleanName,
      launchPath: item.launchPath,
      args: item.args,
    });
    setPinnedApps(next);
    savePinnedApps(next);
    setContextMenu(null);
  };

  const handleTogglePinInstalledApp = useCallback((app: InstalledApp) => {
    if (app.iconBase64) {
      setImportedIcons((prev) => ({
        ...prev,
        [app.launchPath]: app.iconBase64 as string,
      }));
    }
    setPinnedApps((prev) => {
      const next = toggleInstalledAppPin(prev, app);
      savePinnedApps(next);
      return next;
    });
  }, []);

  const handleReorderPinnedApps = useCallback(
    (fromIndex: number, toIndex: number) => {
      setPinnedApps((prev) => {
        const next = reorderPinnedApps(prev, fromIndex, toIndex);
        savePinnedApps(next);
        return next;
      });
    },
    [],
  );

  const handleMovePinnedApp = useCallback(
    (appKey: string, direction: "left" | "right") => {
      setPinnedApps((prev) => {
        const next =
          direction === "left"
            ? movePinnedAppLeft(prev, appKey)
            : movePinnedAppRight(prev, appKey);
        savePinnedApps(next);
        return next;
      });
      setContextMenu(null);
    },
    [],
  );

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

  const handleSelectSwitcherIndex = useCallback(
    (idx: number, hwnd: number) => {
      switcherSelectedIdxRef.current = idx;
      setSwitcherSelectedIndex(idx);
      syncSwitcherSelectionToBackend(
        hwnd,
        switcherFilterRef.current.trim().length > 0,
      );
    },
    [syncSwitcherSelectionToBackend],
  );

  const handleCloseSwitcherWindowItem = useCallback(
    (hwnd: number) => {
      void invoke("close_window", { hwnd }).catch(() => {});
      setSwitcherWindows((prev) => {
        const next = prev.filter((w) => w.hwnd !== hwnd);
        switcherWindowsRef.current = next;
        const nextFiltered = filterSwitcherWindows(
          next,
          switcherFilterRef.current,
        );
        const nextIdx =
          nextFiltered.length > 0
            ? Math.min(switcherSelectedIdxRef.current, nextFiltered.length - 1)
            : 0;
        switcherSelectedIdxRef.current = nextIdx;
        setSwitcherSelectedIndex(nextIdx);
        syncSwitcherSelectionToBackend(
          nextFiltered[nextIdx]?.hwnd,
          switcherFilterRef.current.trim().length > 0,
        );
        if (next.length === 0) {
          closeCenterOverlay(true);
        }
        return next;
      });
    },
    [closeCenterOverlay, syncSwitcherSelectionToBackend],
  );

  const handleClearSwitcherFilter = useCallback(() => {
    switcherFilterRef.current = "";
    switcherSelectedIdxRef.current = 0;
    setSwitcherFilterQuery("");
    setSwitcherSelectedIndex(0);
    syncSwitcherSelectionToBackend(switcherWindowsRef.current[0]?.hwnd, false);
  }, [syncSwitcherSelectionToBackend]);

  const handleToggleSwitcherSticky = useCallback(() => {
    const next = !switcherStickyRef.current;
    switcherStickyRef.current = next;
    setSwitcherStickyMode(next);
    void invoke("set_switcher_sticky_mode", { sticky: next }).catch(() => {});
  }, []);

  const leftReserveWidth = leftIslandRef.current?.offsetWidth ?? 176;
  const rightReserveWidth = rightIslandRef.current?.offsetWidth ?? 182;
  const maxCenterWidth = Math.max(
    480,
    Math.min(1040, viewportWidth - leftReserveWidth - rightReserveWidth - 56),
  );

  const laptopBattery = batteryDevices.find((d) => d.source === "laptop") ?? null;

  return (
    <div
      ref={rootRef}
      onClick={closeAllIslands}
      className={`relative flex h-full w-full flex-col items-center justify-end bg-transparent px-4 pb-1.5 ${
        !isDockVisible ? "pointer-events-none" : ""
      }`}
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
            className="pointer-events-none absolute bottom-0 left-1/2 h-[4px] w-[116px] -translate-x-1/2 rounded-full"
            style={{
              background:
                "linear-gradient(180deg, rgba(13, 14, 18, 0.94), rgba(4, 5, 7, 0.94))",
              border: "1px solid rgba(255, 255, 255, 0.14)",
              boxShadow:
                "inset 0 1px 0 rgba(255, 255, 255, 0.12), 0 2px 8px rgba(0, 0, 0, 0.6)",
            }}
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
            className="relative flex flex-col items-center"
          >
            {/* Right-Click Context Menu above Dock */}
            <AnimatePresence>
              {contextMenu && (
                <motion.div
                  ref={contextMenuRef}
                  initial={{ opacity: 0, y: 8, scale: 0.95 }}
                  animate={{ opacity: 1, y: 0, scale: 1 }}
                  exit={{ opacity: 0, y: 6, scale: 0.96 }}
                  transition={
                    springPresets.isReduced
                      ? springPresets.contentTransition
                      : springPresets.contextMenu
                  }
                  onAnimationComplete={syncDockInteractiveRects}
                  style={{
                    bottom: dockSizeMetrics.islandIdleHeight + 8,
                    left: contextMenu.x,
                    transformOrigin: "bottom center",
                    willChange: "transform, opacity",
                  }}
                  onClick={(e) => e.stopPropagation()}
                  className="absolute z-40"
                >
                  <GlassSurface className="w-52 rounded-[14px] p-1.5 text-[13px]">
                    <div className="mb-1 truncate border-b border-white/[0.065] px-2.5 py-1.5 text-[12px] font-medium text-[#949BA8]">
                      {contextMenu.item
                        ? contextMenu.item.name.split(" · ")[0]
                        : "Center Dock"}
                    </div>

                    {contextMenu.item && (() => {
                      const activeItem = contextMenu.item;
                      const pinIndex = activeItem.isPinned
                        ? getPinnedAppIndex(pinnedApps, activeItem.appKey)
                        : -1;
                      const canMoveLeft = pinIndex > 0;
                      const canMoveRight =
                        pinIndex >= 0 && pinIndex < pinnedApps.length - 1;

                      return (
                        <>
                          <button
                            type="button"
                            onClick={() => handleTogglePin(activeItem)}
                            className="ui-transition flex w-full items-center gap-2 rounded-[8px] px-2.5 py-1.5 text-left text-[#CBD5E1] hover:bg-white/[0.06] hover:text-[#F8FAFC]"
                          >
                            {activeItem.isPinned ? (
                              <>
                                <IconPinOff className="h-4 w-4 text-[#949BA8]" />
                                <span>Unpin from Dock</span>
                              </>
                            ) : (
                              <>
                                <IconPin className="h-4 w-4 text-[#949BA8]" />
                                <span>Pin to Dock</span>
                              </>
                            )}
                          </button>

                          {activeItem.isPinned && (
                            <div className="my-0.5 flex items-center gap-1">
                              <button
                                type="button"
                                disabled={!canMoveLeft}
                                onClick={() =>
                                  handleMovePinnedApp(activeItem.appKey, "left")
                                }
                                className="ui-transition flex flex-1 items-center justify-center gap-1 rounded-[8px] px-2 py-1 text-[12px] font-medium text-[#CBD5E1] hover:bg-white/[0.06] hover:text-[#F8FAFC] disabled:opacity-35 disabled:hover:bg-transparent"
                              >
                                <IconArrowLeft className="h-3.5 w-3.5 text-[#949BA8]" />
                                <span>Move Left</span>
                              </button>
                              <button
                                type="button"
                                disabled={!canMoveRight}
                                onClick={() =>
                                  handleMovePinnedApp(activeItem.appKey, "right")
                                }
                                className="ui-transition flex flex-1 items-center justify-center gap-1 rounded-[8px] px-2 py-1 text-[12px] font-medium text-[#CBD5E1] hover:bg-white/[0.06] hover:text-[#F8FAFC] disabled:opacity-35 disabled:hover:bg-transparent"
                              >
                                <span>Move Right</span>
                                <IconArrowRight className="h-3.5 w-3.5 text-[#949BA8]" />
                              </button>
                            </div>
                          )}

                          <button
                            type="button"
                            onClick={() => handleOpenNewInstance(activeItem)}
                            className="ui-transition flex w-full items-center gap-2 rounded-[8px] px-2.5 py-1.5 text-left text-[#CBD5E1] hover:bg-white/[0.06] hover:text-[#F8FAFC]"
                          >
                            <IconPlusSquare className="h-4 w-4 text-[#949BA8]" />
                            <span>Open New Instance</span>
                          </button>

                          {activeItem.isRunning && (
                            <button
                              type="button"
                              onClick={() => handleCloseWindow(activeItem)}
                              className="ui-transition flex w-full items-center gap-2 rounded-[8px] px-2.5 py-1.5 text-left text-[#F87171] hover:bg-[#F87171]/12"
                            >
                              <IconXCircle className="h-4 w-4" />
                              <span>Close Window</span>
                            </button>
                          )}

                          <div className="my-1 h-px bg-white/[0.065]" />
                        </>
                      );
                    })()}

                    <button
                      type="button"
                      disabled={syncingPins}
                      onClick={handleSyncWindowsPins}
                      className="ui-transition flex w-full items-center gap-2 rounded-[8px] px-2.5 py-1.5 text-left text-[#CBD5E1] hover:bg-white/[0.06] hover:text-[#F8FAFC] disabled:opacity-50"
                    >
                      <IconRefresh
                        className={`h-4 w-4 text-[#949BA8] ${syncingPins ? "animate-spin" : ""}`}
                      />
                      <span>Sync Windows Pins</span>
                    </button>

                    <div className="my-1 h-px bg-white/[0.065]" />

                    <button
                      type="button"
                      onClick={() => handleSelectRightMode("shell")}
                      className="ui-transition flex w-full items-center gap-2 rounded-[8px] px-2.5 py-1.5 text-left text-[#CBD5E1] hover:bg-white/[0.06] hover:text-[#F8FAFC]"
                    >
                      <IconSettings className="h-4 w-4 text-[#949BA8]" />
                      <span>Shell &amp; Taskbar</span>
                    </button>

                    <button
                      type="button"
                      onClick={handleQuitLimzShell}
                      className="ui-transition flex w-full items-center gap-2 rounded-[8px] px-2.5 py-1.5 text-left text-[#F87171] hover:bg-[#F87171]/12"
                    >
                      <IconPower className="h-4 w-4" />
                      <span>Restore &amp; Quit</span>
                    </button>
                  </GlassSurface>
                </motion.div>
              )}
            </AnimatePresence>

            {/* 3 Living Morphing Islands Row (bottom-aligned) */}
            <div
              ref={rowRef}
              onClick={(e) => e.stopPropagation()}
              onContextMenu={(e) => {
                e.preventDefault();
                e.stopPropagation();
                handleOpenContextMenu(null, e.clientX, e.clientY);
              }}
              style={{ gap: dockSizeMetrics.islandRowGapPx }}
              className="flex items-end justify-center"
            >
              <LeftIsland
                islandRef={leftIslandRef}
                mode={leftMode}
                sizePreset={customization.bottomDockSize}
                animationStyle={customization.animationStyle}
                stats={systemStats}
                weatherConfig={weatherConfig}
                weatherLocationMode={customization.weatherLocationMode}
                weatherManualCity={customization.weatherManualCity}
                weatherReading={weatherReading}
                weatherRefreshing={weatherRefreshing}
                onToggleMode={handleToggleLeftMode}
                onRefreshWeather={refreshWeather}
                onChangeWeatherConfig={handleWeatherConfigChange}
                onChangeWeatherLocationPreference={handleChangeWeatherLocationPreference}
                onBoundsChange={scheduleHitRectSync}
                onSettled={syncDockInteractiveRects}
              />

              <CenterIsland
                islandRef={centerIslandRef}
                mode={centerMode}
                sizePreset={customization.bottomDockSize}
                animationStyle={customization.animationStyle}
                maxCenterWidth={maxCenterWidth}
                previewData={hoverPreview}
                searchData={{
                  openSeq: searchOpenSeq,
                  apps: installedApps,
                  loadingApps,
                  refreshingApps,
                  onRefreshApps: () => loadInstalledApps(true),
                  onCloseSearch: () => closeCenterOverlay(true),
                  onItemExecuted: () => closeCenterOverlay(false),
                  onTogglePinApp: handleTogglePinInstalledApp,
                }}
                switcherData={{
                  windows: filteredSwitcherWindows,
                  selectedIndex: switcherSelectedIndex,
                  filterQuery: switcherFilterQuery,
                  stickyMode: switcherStickyMode,
                  previewsByHwnd: switcherPreviewsByHwnd,
                  loadingPreviews: switcherLoadingPreviews,
                  onSelectIndex: handleSelectSwitcherIndex,
                  onCommitWindow: (hwnd) => commitSwitcherWindow(hwnd),
                  onCloseWindowItem: handleCloseSwitcherWindowItem,
                  onClearFilter: handleClearSwitcherFilter,
                  onToggleSticky: handleToggleSwitcherSticky,
                }}
                pinnedApps={pinnedApps}
                runningApps={runningApps}
                importedIcons={importedIcons}
                onIconHoverStart={handleIconHoverStart}
                onIconHoverEnd={handleIconHoverEnd}
                onIconAction={closeHoverPreviewImmediately}
                onPreviewMouseEnter={handlePreviewMouseEnter}
                onPreviewMouseLeave={schedulePreviewClose}
                onFocusPreviewWindow={handleFocusPreviewWindow}
                onClosePreviewWindow={handleClosePreviewWindow}
                onContextMenuOpen={handleOpenContextMenu}
                onReorderPinnedApps={handleReorderPinnedApps}
                onBoundsChange={scheduleHitRectSync}
                onSettled={syncDockInteractiveRects}
              />

              <RightIsland
                islandRef={rightIslandRef}
                mode={rightMode}
                controls={controls}
                dndEnabled={dndEnabled}
                laptopBattery={laptopBattery}
                taskbarSettings={taskbarSettings}
                customization={customization}
                onSelectMode={handleSelectRightMode}
                onUpdateControls={setControls}
                onRefreshControls={refreshControls}
                onToggleDnd={handleToggleDnd}
                onUpdateTaskbarSettings={handleUpdateTaskbarSettings}
                onUpdateCustomization={handleUpdateCustomization}
                onResetCustomization={handleResetCustomization}
                onWeatherLocationResolved={handleWeatherLocationDetected}
                onTestPomodoroChime={handleTestPomodoroChime}
                onQuitLimzShell={handleQuitLimzShell}
                onBoundsChange={scheduleHitRectSync}
                onSettled={syncDockInteractiveRects}
              />
            </div>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}

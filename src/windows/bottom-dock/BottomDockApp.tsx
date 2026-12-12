import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { AnimatePresence, motion } from "framer-motion";
import { Pin, PinOff, PlusSquare, Power, RefreshCw, Settings, XCircle } from "lucide-react";
import { GLASS_SPRING_TRANSITION, GlassSurface } from "@/components/glass/GlassSurface";
import { useShellStore } from "@/stores/useShellStore";
import {
  SHELL_EVENTS,
  type BatteryDevice,
  type DockRect,
  type DockVisibilityEvent,
  type FullscreenEvent,
  type PinnedAppConfig,
  type RunningApp,
  type TaskbarSettings,
  type WindowPreview,
} from "@/types/ipc";
import { CenterDock } from "./CenterDock";
import { DockWindowPreviewCard } from "./DockWindowPreviewCard";
import {
  QuickControlsPill,
  QuickControlsPopover,
  useQuickControlsState,
  type ControlsSubView,
} from "./QuickControlsPill";
import {
  SystemMonitorPill,
  SystemMonitorPopover,
  useSystemStatsPolling,
} from "./SystemMonitorPill";
import {
  WeatherMiniPill,
  WeatherPopover,
  useOpenMeteoWeather,
} from "./WeatherMiniPill";
import {
  buildDockItems,
  collectPreviewHwnds,
  computeHoverPreviewInteractiveRects,
  computeLayoutViewportShift,
  computePreviewCardWidth,
  hasStoredPinnedApps,
  isDefaultOrEmptyPins,
  loadPinnedApps,
  loadWeatherConfig,
  mergeSyncedWindowsPins,
  savePinnedApps,
  saveWeatherConfig,
  togglePinnedApp,
  type DockDisplayItem,
  type WeatherConfig,
} from "./dockHelpers";

type ActivePopover = "system" | "weather" | "controls" | null;
type OverlayHeightMode = "closed" | "preview" | "open";

interface ContextMenuState {
  item: DockDisplayItem | null;
  x: number;
}

interface HoverPreviewState {
  item: DockDisplayItem;
  resolvedIcon: string | null;
  anchorCenterX: number;
  previews: WindowPreview[];
  loading: boolean;
}

const DOCK_CLOSED_HEIGHT = 120;
const DOCK_PREVIEW_HEIGHT = 280;
const DOCK_OPEN_HEIGHT = 460;
const DOCK_PAD_X = 32;
const PREVIEW_OPEN_DELAY_MS = 160;
const PREVIEW_WARM_IPC_DEBOUNCE_MS = 50;
const PREVIEW_CLOSE_GRACE_MS = 180;

export function BottomDockApp() {
  const {
    isFullscreenHidden,
    isAutoHidden,
    taskbarSettings,
    batteryDevices,
    setFullscreenHidden,
    setAutoHidden,
    setTaskbarSettings,
    setBatteryDevices,
  } = useShellStore();

  const [activePopover, setActivePopover] = useState<ActivePopover>(null);
  const [controlsSubView, setControlsSubView] = useState<ControlsSubView>("main");
  const [contextMenu, setContextMenu] = useState<ContextMenuState | null>(null);
  const [hoverPreview, setHoverPreview] = useState<HoverPreviewState | null>(null);
  const [overlayHeightMode, setOverlayHeightMode] = useState<OverlayHeightMode>("closed");
  const [runningApps, setRunningApps] = useState<RunningApp[]>([]);
  const [pinnedApps, setPinnedApps] = useState<PinnedAppConfig[]>(() => loadPinnedApps());
  const [importedIcons, setImportedIcons] = useState<Record<string, string>>({});
  const [syncingPins, setSyncingPins] = useState(false);
  const [weatherConfig, setWeatherConfig] = useState<WeatherConfig>(() => loadWeatherConfig());

  const rootRef = useRef<HTMLDivElement | null>(null);
  const rowRef = useRef<HTMLDivElement | null>(null);
  const leftRef = useRef<HTMLDivElement | null>(null);
  const centerRef = useRef<HTMLDivElement | null>(null);
  const rightRef = useRef<HTMLDivElement | null>(null);
  const popoverRef = useRef<HTMLDivElement | null>(null);
  const contextMenuRef = useRef<HTMLDivElement | null>(null);
  const previewRef = useRef<HTMLDivElement | null>(null);
  const previewOpenTimerRef = useRef<number | null>(null);
  const previewIpcTimerRef = useRef<number | null>(null);
  const previewCloseTimerRef = useRef<number | null>(null);
  const previewRequestSeqRef = useRef(0);
  const hoverPreviewRef = useRef<HoverPreviewState | null>(null);
  const activeTargetKeyRef = useRef<string | null>(null);
  const activeTargetHwndsRef = useRef<number[]>([]);
  const ipcStartedKeyRef = useRef<string | null>(null);
  const canShowPreviewRef = useRef(true);

  const isDockHidden = isFullscreenHidden || isAutoHidden;
  canShowPreviewRef.current =
    !isDockHidden && activePopover === null && contextMenu === null;

  const systemStats = useSystemStatsPolling(activePopover === "system");
  const weatherReading = useOpenMeteoWeather(weatherConfig);
  const { controls, setControls, refresh: refreshControls } = useQuickControlsState(
    activePopover === "controls",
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

  useEffect(() => {
    return () => {
      clearPreviewTimers();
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

  // Hydrate fullscreen, running apps, Windows taskbar pins, and battery state
  useEffect(() => {
    let active = true;
    const unlisteners: Array<() => void> = [];

    void invoke<FullscreenEvent>("get_fullscreen_state")
      .then((initial) => {
        if (active) setFullscreenHidden(initial.isFullscreen);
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

    void invoke<RunningApp[]>("get_running_apps")
      .then((apps) => {
        if (active) setRunningApps(apps);
      })
      .catch(() => {});

    void invoke<BatteryDevice[]>("get_battery_devices")
      .then((devices) => {
        if (active) setBatteryDevices(devices);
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
    register<BatteryDevice[]>(SHELL_EVENTS.BATTERY_UPDATED, setBatteryDevices);
    register<TaskbarSettings>(SHELL_EVENTS.TASKBAR_SETTINGS_CHANGED, setTaskbarSettings);
    register<DockVisibilityEvent>(SHELL_EVENTS.DOCK_VISIBILITY_CHANGED, (payload) => {
      setAutoHidden(payload.autoHidden);
      if (payload.autoHidden) {
        setActivePopover(null);
        setContextMenu(null);
        closeHoverPreviewImmediately();
        setOverlayHeightMode("closed");
      }
    });
    register<FullscreenEvent>(SHELL_EVENTS.FULLSCREEN_CHANGED, (payload) => {
      const hidden = payload.isFullscreen;
      setFullscreenHidden(hidden);
      if (hidden) {
        setActivePopover(null);
        setContextMenu(null);
        closeHoverPreviewImmediately();
        setOverlayHeightMode("closed");
      }
    });

    return () => {
      active = false;
      for (const unlisten of unlisteners) {
        unlisten();
      }
    };
  }, [
    closeHoverPreviewImmediately,
    collectPinIcons,
    setAutoHidden,
    setBatteryDevices,
    setFullscreenHidden,
    setTaskbarSettings,
  ]);

  // Dismiss popovers and hover previews on Escape or window blur
  useEffect(() => {
    const closeAll = () => {
      setActivePopover(null);
      setContextMenu(null);
      closeHoverPreviewImmediately();
    };
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape") {
        closeAll();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    window.addEventListener("blur", closeAll);
    return () => {
      window.removeEventListener("keydown", onKeyDown);
      window.removeEventListener("blur", closeAll);
    };
  }, [closeHoverPreviewImmediately]);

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

  const syncDockLayout = useCallback(() => {
    if (isDockHidden) return;
    const rowEl = rowRef.current;
    if (!rowEl) return;

    const rowRect = rowEl.getBoundingClientRect();
    const hasOpenOverlay = activePopover !== null || contextMenu !== null;
    const hasPreview = hoverPreview !== null && !hasOpenOverlay;
    const effectiveMode: OverlayHeightMode = hasOpenOverlay
      ? "open"
      : hasPreview
        ? overlayHeightMode === "open"
          ? "open"
          : "preview"
        : overlayHeightMode;
    const measuredPreviewRect = hasPreview
      ? (previewRef.current?.getBoundingClientRect() ?? null)
      : null;
    const expectedPreviewWidth =
      hasPreview && hoverPreview
        ? computePreviewCardWidth(Math.max(1, hoverPreview.item.windows.length))
        : 0;
    const previewWidth = hasPreview
      ? Math.max(measuredPreviewRect?.width ?? 0, expectedPreviewWidth)
      : 0;
    const measuredPopoverRect =
      activePopover !== null
        ? (popoverRef.current?.getBoundingClientRect() ?? null)
        : null;
    const targetWidth = Math.max(
      Math.ceil(rowRect.width) + DOCK_PAD_X,
      Math.ceil(previewWidth) + DOCK_PAD_X,
      Math.ceil(measuredPopoverRect?.width ?? 0) + DOCK_PAD_X,
      effectiveMode === "open" ? 680 : 320,
    );
    const targetHeight =
      effectiveMode === "open"
        ? Math.max(
            DOCK_OPEN_HEIGHT,
            Math.min(520, Math.ceil(measuredPopoverRect?.height ?? 0) + 84),
          )
        : effectiveMode === "preview"
          ? DOCK_PREVIEW_HEIGHT
          : DOCK_CLOSED_HEIGHT;

    const { shiftX, shiftY } = computeLayoutViewportShift(
      window.innerWidth,
      window.innerHeight,
      targetWidth,
      targetHeight,
    );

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
          x: Math.max(0, r.left + shiftX - padLeft),
          y: Math.max(0, r.top + shiftY - padTop),
          width: r.width + padLeft + padRight,
          height: r.height + padTop + padBottom,
        });
      }
    };

    pushNodeRect(leftRef.current);
    // Keep top padding generous for lifted hovered icons (-4px) so click-through never flickers.
    pushNodeRect(centerRef.current, 4, 6, 4, 4);
    pushNodeRect(rightRef.current);
    if (activePopover !== null) {
      pushNodeRect(popoverRef.current);
    }
    if (contextMenu !== null) {
      pushNodeRect(contextMenuRef.current);
    }
    if (hasPreview && hoverPreview) {
      const centerRect = centerRef.current?.getBoundingClientRect() ?? null;
      interactiveRects.push(
        ...computeHoverPreviewInteractiveRects({
          rowRect,
          centerRect,
          previewRect: measuredPreviewRect,
          anchorCenterX: hoverPreview.anchorCenterX,
          windowCount: Math.max(1, hoverPreview.item.windows.length),
          shiftX,
          shiftY,
        }),
      );
    }

    const hasActiveOverlay =
      activePopover !== null || contextMenu !== null || hoverPreview !== null;

    void invoke("set_bottom_dock_layout", {
      width: targetWidth,
      height: targetHeight,
      interactiveRects,
      hasActiveOverlay,
    }).catch(() => {});
  }, [activePopover, contextMenu, hoverPreview, overlayHeightMode, isDockHidden]);

  useLayoutEffect(() => {
    if (activePopover !== null || contextMenu !== null) {
      setOverlayHeightMode("open");
    } else if (hoverPreview !== null) {
      setOverlayHeightMode((prev) => (prev === "open" ? "open" : "preview"));
    }
  }, [activePopover, contextMenu, hoverPreview]);

  useLayoutEffect(() => {
    syncDockLayout();
    const raf1 = window.requestAnimationFrame(syncDockLayout);
    const timer1 = window.setTimeout(syncDockLayout, 110);
    const timer2 = window.setTimeout(syncDockLayout, 250);
    const timer3 = window.setTimeout(syncDockLayout, 380);

    const observer = new ResizeObserver(() => {
      syncDockLayout();
    });
    for (const ref of [
      rootRef,
      rowRef,
      leftRef,
      centerRef,
      rightRef,
      popoverRef,
      contextMenuRef,
      previewRef,
    ]) {
      if (ref.current) observer.observe(ref.current);
    }

    return () => {
      window.cancelAnimationFrame(raf1);
      window.clearTimeout(timer1);
      window.clearTimeout(timer2);
      window.clearTimeout(timer3);
      observer.disconnect();
    };
  }, [
    syncDockLayout,
    isDockHidden,
    activePopover,
    controlsSubView,
    contextMenu,
    hoverPreview,
    overlayHeightMode,
    runningApps.length,
    pinnedApps.length,
    weatherConfig.enabled,
    weatherReading?.temperatureC,
  ]);

  const handleTogglePopover = (next: Exclude<ActivePopover, null>) => {
    closeHoverPreviewImmediately();
    setContextMenu(null);
    if (next === "controls") {
      if (activePopover === "controls" && controlsSubView === "shell") {
        setControlsSubView("main");
        return;
      }
      if (activePopover !== "controls") {
        setControlsSubView("main");
      }
    }
    setActivePopover((prev) => (prev === next ? null : next));
  };

  const handleToggleShellSettings = () => {
    closeHoverPreviewImmediately();
    setContextMenu(null);
    if (activePopover === "controls" && controlsSubView === "shell") {
      setActivePopover(null);
      return;
    }
    setControlsSubView("shell");
    setActivePopover("controls");
  };

  const handleOpenShellSettings = () => {
    closeHoverPreviewImmediately();
    setContextMenu(null);
    setControlsSubView("shell");
    setActivePopover("controls");
  };

  const handleUpdateTaskbarSettings = (next: TaskbarSettings) => {
    setTaskbarSettings(next);
    void invoke<TaskbarSettings>("set_taskbar_settings", {
      hideTaskbar: next.hideTaskbar,
      maximizedBehavior: next.maximizedBehavior,
      enableCustomHooks: next.enableCustomHooks,
    })
      .then((confirmed) => setTaskbarSettings(confirmed))
      .catch(() => {});
  };

  const handleQuitLimzShell = () => {
    setActivePopover(null);
    setContextMenu(null);
    void invoke("quit_limzshell").catch(() => {});
  };

  const handleWeatherConfigChange = (next: WeatherConfig) => {
    setWeatherConfig(next);
    saveWeatherConfig(next);
  };

  const handleOpenContextMenu = (
    item: DockDisplayItem | null,
    clientX: number,
    _clientY: number,
  ) => {
    closeHoverPreviewImmediately();
    setActivePopover(null);
    const rowRect = rowRef.current?.getBoundingClientRect();
    const relX = rowRect ? clientX - rowRect.left - 92 : clientX - 92;
    const maxOffset = Math.max(0, (rowRect?.width ?? 360) - 184);
    setContextMenu({ item, x: Math.max(0, Math.min(maxOffset, relX)) });
  };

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

      const rowRect = rowRef.current?.getBoundingClientRect();
      const anchorCenterX = rowRect ? clientCenterX - rowRect.left : clientCenterX;

      if (hoverPreviewRef.current !== null) {
        // Warm switch: keep single container open and slide smoothly without re-mounting.
        if (activeTargetKeyRef.current === item.key) {
          if (hoverPreviewRef.current.anchorCenterX !== anchorCenterX) {
            const updated: HoverPreviewState = {
              ...hoverPreviewRef.current,
              item,
              resolvedIcon,
              anchorCenterX,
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
          anchorCenterX,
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

      // Cold open: require intentional hover (~160ms) before showing card.
      if (previewIpcTimerRef.current !== null) {
        window.clearTimeout(previewIpcTimerRef.current);
        previewIpcTimerRef.current = null;
      }
      previewOpenTimerRef.current = window.setTimeout(() => {
        previewOpenTimerRef.current = null;
        if (!canShowPreviewRef.current) {
          return;
        }
        const currentRowRect = rowRef.current?.getBoundingClientRect();
        const freshAnchorCenterX = currentRowRect
          ? clientCenterX - currentRowRect.left
          : clientCenterX;
        activeTargetKeyRef.current = item.key;
        activeTargetHwndsRef.current = collectPreviewHwnds(item);

        const initialPreview: HoverPreviewState = {
          item,
          resolvedIcon,
          anchorCenterX: freshAnchorCenterX,
          previews: [],
          loading: true,
        };
        hoverPreviewRef.current = initialPreview;
        setHoverPreview(initialPreview);
        fetchPreviewsForTarget(item);
      }, PREVIEW_OPEN_DELAY_MS);
    },
    [fetchPreviewsForTarget, schedulePreviewClose],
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
    const cleanName = item.name.split(" — ")[0] || item.appKey;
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

  const handleTriggerQuickSettings = (kind: "quick-settings" | "notifications") => {
    setActivePopover(null);
    setContextMenu(null);
    void invoke("trigger_quick_settings", { kind }).catch(() => {});
  };

  const laptopBattery = batteryDevices.find((d) => d.source === "laptop") ?? null;
  const rowWidth = rowRef.current?.getBoundingClientRect().width ?? 640;

  return (
    <div
      ref={rootRef}
      onClick={() => {
        setActivePopover(null);
        setContextMenu(null);
        closeHoverPreviewImmediately();
      }}
      className={`relative flex h-full w-full flex-col items-center justify-end bg-transparent px-4 pb-2 ${
        isDockHidden ? "pointer-events-none" : ""
      }`}
    >
      <AnimatePresence>
        {!isDockHidden && (
          <motion.div
            initial={{ opacity: 0, y: 34, scale: 0.96 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: 34, scale: 0.96 }}
            transition={GLASS_SPRING_TRANSITION}
            className="relative flex flex-col items-center"
          >
            {/* Popover Layer above Left / Right Zones */}
            <AnimatePresence
              onExitComplete={() => {
                if (activePopover === null && contextMenu === null) {
                  setOverlayHeightMode(hoverPreview !== null ? "preview" : "closed");
                }
              }}
            >
              {activePopover && (
                <motion.div
                  ref={popoverRef}
                  key={activePopover}
                  initial={{ opacity: 0, y: 12, scale: 0.96 }}
                  animate={{ opacity: 1, y: 0, scale: 1 }}
                  exit={{ opacity: 0, y: 10, scale: 0.96 }}
                  transition={GLASS_SPRING_TRANSITION}
                  onClick={(e) => e.stopPropagation()}
                  className={`absolute bottom-14 z-30 ${
                    activePopover === "controls" ? "right-0" : "left-0"
                  }`}
                >
                  {activePopover === "system" && (
                    <SystemMonitorPopover stats={systemStats} />
                  )}
                  {activePopover === "weather" && (
                    <WeatherPopover
                      config={weatherConfig}
                      reading={weatherReading}
                      onChangeConfig={handleWeatherConfigChange}
                    />
                  )}
                  {activePopover === "controls" && (
                    <QuickControlsPopover
                      controls={controls}
                      taskbarSettings={taskbarSettings}
                      subView={controlsSubView}
                      onChangeSubView={setControlsSubView}
                      onUpdateControls={setControls}
                      onRefreshControls={refreshControls}
                      onUpdateTaskbarSettings={handleUpdateTaskbarSettings}
                      onQuitLimzShell={handleQuitLimzShell}
                    />
                  )}
                </motion.div>
              )}
            </AnimatePresence>

            {/* Hover Visual Window Preview Card above Center Dock */}
            <AnimatePresence
              onExitComplete={() => {
                if (activePopover === null && contextMenu === null && hoverPreview === null) {
                  setOverlayHeightMode("closed");
                }
              }}
            >
              {hoverPreview && activePopover === null && contextMenu === null && (
                <DockWindowPreviewCard
                  ref={previewRef}
                  key="dock-window-preview"
                  item={hoverPreview.item}
                  resolvedIcon={hoverPreview.resolvedIcon}
                  previews={hoverPreview.previews}
                  loading={hoverPreview.loading}
                  anchorCenterX={hoverPreview.anchorCenterX}
                  containerWidth={rowWidth}
                  onMouseEnter={handlePreviewMouseEnter}
                  onMouseLeave={schedulePreviewClose}
                  onFocusWindow={handleFocusPreviewWindow}
                  onCloseWindow={handleClosePreviewWindow}
                />
              )}
            </AnimatePresence>

            {/* Right-Click Context Menu above Center Dock */}
            <AnimatePresence
              onExitComplete={() => {
                if (activePopover === null && contextMenu === null) {
                  setOverlayHeightMode(hoverPreview !== null ? "preview" : "closed");
                }
              }}
            >
              {contextMenu && (
                <motion.div
                  ref={contextMenuRef}
                  initial={{ opacity: 0, y: 8, scale: 0.95 }}
                  animate={{ opacity: 1, y: 0, scale: 1 }}
                  exit={{ opacity: 0, y: 8, scale: 0.95 }}
                  transition={GLASS_SPRING_TRANSITION}
                  style={{ left: contextMenu.x, willChange: "transform, opacity" }}
                  onClick={(e) => e.stopPropagation()}
                  className="absolute bottom-15 z-40"
                >
                  <GlassSurface className="w-48 rounded-xl p-1.5 text-[11px]">
                    <div className="mb-1 truncate border-b border-white/10 px-2 py-1 text-[10px] font-semibold text-white/60">
                      {contextMenu.item
                        ? contextMenu.item.name.split(" — ")[0]
                        : "Center Dock"}
                    </div>

                    {contextMenu.item && (
                      <>
                        <button
                          type="button"
                          onClick={() =>
                            contextMenu.item && handleTogglePin(contextMenu.item)
                          }
                          className="flex w-full cursor-pointer items-center gap-2 rounded-lg px-2 py-1.5 text-left text-white/90 transition-colors hover:bg-[#1a1a20]"
                        >
                          {contextMenu.item.isPinned ? (
                            <>
                              <PinOff className="h-3.5 w-3.5 text-amber-300" />
                              <span>Unpin from Dock</span>
                            </>
                          ) : (
                            <>
                              <Pin className="h-3.5 w-3.5 text-sky-300" />
                              <span>Pin to Dock</span>
                            </>
                          )}
                        </button>

                        <button
                          type="button"
                          onClick={() =>
                            contextMenu.item && handleOpenNewInstance(contextMenu.item)
                          }
                          className="flex w-full cursor-pointer items-center gap-2 rounded-lg px-2 py-1.5 text-left text-white/90 transition-colors hover:bg-[#1a1a20]"
                        >
                          <PlusSquare className="h-3.5 w-3.5 text-emerald-300" />
                          <span>Open New Instance</span>
                        </button>

                        {contextMenu.item.isRunning && (
                          <button
                            type="button"
                            onClick={() =>
                              contextMenu.item && handleCloseWindow(contextMenu.item)
                            }
                            className="flex w-full cursor-pointer items-center gap-2 rounded-lg px-2 py-1.5 text-left text-rose-200 transition-colors hover:bg-rose-500/20"
                          >
                            <XCircle className="h-3.5 w-3.5 text-rose-300" />
                            <span>Close Window</span>
                          </button>
                        )}

                        <div className="my-1 h-px bg-white/10" />
                      </>
                    )}

                    <button
                      type="button"
                      disabled={syncingPins}
                      onClick={handleSyncWindowsPins}
                      className="flex w-full cursor-pointer items-center gap-2 rounded-lg px-2 py-1.5 text-left text-white/90 transition-colors hover:bg-[#1a1a20] disabled:opacity-50"
                    >
                      <RefreshCw
                        className={`h-3.5 w-3.5 text-sky-300 ${syncingPins ? "animate-spin" : ""}`}
                      />
                      <span>Sync Windows Pins</span>
                    </button>

                    <div className="my-1 h-px bg-white/10" />

                    <button
                      type="button"
                      onClick={handleOpenShellSettings}
                      className="flex w-full cursor-pointer items-center gap-2 rounded-lg px-2 py-1.5 text-left text-white/90 transition-colors hover:bg-[#1a1a20]"
                    >
                      <Settings className="h-3.5 w-3.5 text-emerald-300" />
                      <span>Shell &amp; Taskbar</span>
                    </button>

                    <button
                      type="button"
                      onClick={handleQuitLimzShell}
                      className="flex w-full cursor-pointer items-center gap-2 rounded-lg px-2 py-1.5 text-left text-rose-200 transition-colors hover:bg-rose-500/20"
                    >
                      <Power className="h-3.5 w-3.5 text-rose-300" />
                      <span>Restore &amp; Quit</span>
                    </button>
                  </GlassSurface>
                </motion.div>
              )}
            </AnimatePresence>

            {/* 3-Zone Floating Capsules Row */}
            <div
              ref={rowRef}
              onClick={(e) => e.stopPropagation()}
              onContextMenu={(e) => {
                e.preventDefault();
                e.stopPropagation();
                handleOpenContextMenu(null, e.clientX, e.clientY);
              }}
              className="flex items-end justify-center gap-3"
            >
              {/* Zone Left: System Monitor + Weather Mini-Pills */}
              <div ref={leftRef} className="flex items-center gap-1.5">
                <SystemMonitorPill
                  stats={systemStats}
                  isOpen={activePopover === "system"}
                  onToggle={() => handleTogglePopover("system")}
                />
                <WeatherMiniPill
                  config={weatherConfig}
                  reading={weatherReading}
                  isOpen={activePopover === "weather"}
                  onToggle={() => handleTogglePopover("weather")}
                />
              </div>

              {/* Zone Center: Pinned + Running Apps Dock */}
              <div ref={centerRef}>
                <CenterDock
                  pinnedApps={pinnedApps}
                  runningApps={runningApps}
                  importedIcons={importedIcons}
                  activePreviewKey={hoverPreview?.item.key ?? null}
                  onIconHoverStart={handleIconHoverStart}
                  onIconHoverEnd={handleIconHoverEnd}
                  onIconAction={closeHoverPreviewImmediately}
                  onContextMenuOpen={handleOpenContextMenu}
                />
              </div>

              {/* Zone Right: Quick Controls + Tray/Quick Settings + Shell Settings */}
              <div ref={rightRef}>
                <QuickControlsPill
                  controls={controls}
                  laptopBattery={laptopBattery}
                  isOpen={activePopover === "controls" && controlsSubView !== "shell"}
                  isShellOpen={activePopover === "controls" && controlsSubView === "shell"}
                  onToggle={() => handleTogglePopover("controls")}
                  onToggleShellSettings={handleToggleShellSettings}
                  onTriggerQuickSettings={handleTriggerQuickSettings}
                />
              </div>
            </div>
          </motion.div>
        )}
      </AnimatePresence>
    </div>
  );
}

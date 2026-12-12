import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { AnimatePresence, motion, type Transition } from "framer-motion";
import { Pin, PinOff, PlusSquare, Power, RefreshCw, Settings, XCircle } from "lucide-react";
import { GLASS_SPRING_TRANSITION, GlassSurface } from "@/components/glass/GlassSurface";
import { useShellStore } from "@/stores/useShellStore";
import {
  SHELL_EVENTS,
  type BatteryDevice,
  type DockRect,
  type DockVisibilityEvent,
  type EmergencyRestoreEvent,
  type FullscreenEvent,
  type NotificationsState,
  type PinnedAppConfig,
  type RunningApp,
  type TaskbarSettings,
  type WindowPreview,
} from "@/types/ipc";
import { CenterIsland, type CenterPreviewData } from "./CenterIsland";
import { LeftIsland, type LeftIslandMode } from "./LeftIsland";
import { useQuickControlsState } from "./QuickControlsPill";
import { RightIsland, type RightIslandMode } from "./RightIsland";
import { useSystemStatsPolling } from "./SystemMonitorPill";
import { useOpenMeteoWeather } from "./WeatherMiniPill";
import {
  buildDockItems,
  collectPreviewHwnds,
  hasStoredPinnedApps,
  isDefaultOrEmptyPins,
  loadPinnedApps,
  loadWeatherConfig,
  mergeSyncedWindowsPins,
  savePinnedApps,
  saveWeatherConfig,
  togglePinnedApp,
  type CenterIslandMode,
  type DockDisplayItem,
  type WeatherConfig,
  type WeatherLocation,
} from "./dockHelpers";

interface ContextMenuState {
  item: DockDisplayItem | null;
  x: number;
}

interface HoverPreviewState extends CenterPreviewData {}

const DEFAULT_NOTIFICATIONS_STATE: NotificationsState = {
  items: [],
  unreadCount: 0,
  dndEnabled: false,
};

const CONTEXT_MENU_SPRING: Transition = {
  type: "spring",
  stiffness: 380,
  damping: 28,
  mass: 0.78,
};

const PREVIEW_OPEN_DELAY_MS = 145;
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

  const [leftMode, setLeftMode] = useState<LeftIslandMode>(null);
  const [rightMode, setRightMode] = useState<RightIslandMode>(null);
  const [contextMenu, setContextMenu] = useState<ContextMenuState | null>(null);
  const [hoverPreview, setHoverPreview] = useState<HoverPreviewState | null>(null);
  const [runningApps, setRunningApps] = useState<RunningApp[]>([]);
  const [pinnedApps, setPinnedApps] = useState<PinnedAppConfig[]>(() => loadPinnedApps());
  const [importedIcons, setImportedIcons] = useState<Record<string, string>>({});
  const [syncingPins, setSyncingPins] = useState(false);
  const [weatherConfig, setWeatherConfig] = useState<WeatherConfig>(() => loadWeatherConfig());
  const [notificationsState, setNotificationsState] = useState<NotificationsState>(
    DEFAULT_NOTIFICATIONS_STATE,
  );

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

  const isDockHidden = isFullscreenHidden || isAutoHidden;
  const hasSideIslandOpen = leftMode !== null || rightMode !== null;
  canShowPreviewRef.current = !isDockHidden && !hasSideIslandOpen && contextMenu === null;

  const centerMode: CenterIslandMode =
    hoverPreview !== null && !hasSideIslandOpen && contextMenu === null
      ? "preview"
      : "idle";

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

  const systemStats = useSystemStatsPolling(leftMode === "system");
  const {
    reading: weatherReading,
    refreshing: weatherRefreshing,
    refreshAll: refreshWeather,
  } = useOpenMeteoWeather(weatherConfig, handleWeatherLocationDetected);
  const { controls, setControls, refresh: refreshControls } = useQuickControlsState(
    rightMode === "controls" ||
      rightMode === "wifi" ||
      rightMode === "bluetooth" ||
      rightMode === "sound",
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

  const closeAllIslands = useCallback(() => {
    setLeftMode(null);
    setRightMode(null);
    setContextMenu(null);
    closeHoverPreviewImmediately();
  }, [closeHoverPreviewImmediately]);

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
            body: `${nextLaptop.percentage}% remaining — connect charger`,
          }).catch(() => {});
        }
      }
      prevBatterySnapshotRef.current = devices;
      hadBatterySnapshotRef.current = true;
      setBatteryDevices(devices);
    },
    [setBatteryDevices],
  );

  // Hydrate fullscreen, running apps, Windows taskbar pins, battery, and notifications state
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
        if (active) processBatterySnapshot(devices);
      })
      .catch(() => {});

    void invoke<NotificationsState>("get_notifications_state")
      .then((state) => {
        if (active) setNotificationsState(state);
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
    register<NotificationsState>(
      SHELL_EVENTS.NOTIFICATIONS_UPDATED,
      setNotificationsState,
    );
    register<EmergencyRestoreEvent>(
      SHELL_EVENTS.EMERGENCY_RESTORE_TRIGGERED,
      (payload) => {
        void invoke("push_shell_notification", {
          id: `emergency-restore-${Math.floor(Date.now() / 5000)}`,
          appName: "LimzShell",
          title: payload.message || "Windows Taskbar Restored",
          body: "Triggered via Ctrl+Alt+Shift+R failsafe",
        }).catch(() => {});
      },
    );
    register<TaskbarSettings>(SHELL_EVENTS.TASKBAR_SETTINGS_CHANGED, setTaskbarSettings);
    register<DockVisibilityEvent>(SHELL_EVENTS.DOCK_VISIBILITY_CHANGED, (payload) => {
      setAutoHidden(payload.autoHidden);
      if (payload.autoHidden) {
        closeAllIslands();
      }
    });
    register<FullscreenEvent>(SHELL_EVENTS.FULLSCREEN_CHANGED, (payload) => {
      const hidden = payload.isFullscreen;
      setFullscreenHidden(hidden);
      if (hidden) {
        closeAllIslands();
      }
    });
    register<void>(SHELL_EVENTS.BOTTOM_DOCK_OUTSIDE_CLICK, () => {
      closeAllIslands();
    });

    return () => {
      active = false;
      for (const unlisten of unlisteners) {
        unlisten();
      }
    };
  }, [
    closeAllIslands,
    collectPinIcons,
    processBatterySnapshot,
    setAutoHidden,
    setFullscreenHidden,
    setTaskbarSettings,
  ]);

  // Dismiss expanded islands on Escape or window blur
  useEffect(() => {
    const onKeyDown = (e: KeyboardEvent) => {
      if (e.key === "Escape" && !e.defaultPrevented) {
        closeAllIslands();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    window.addEventListener("blur", closeAllIslands);
    return () => {
      window.removeEventListener("keydown", onKeyDown);
      window.removeEventListener("blur", closeAllIslands);
    };
  }, [closeAllIslands]);

  // Mark notifications read whenever Notification Center is open and unread > 0
  useEffect(() => {
    if (rightMode === "notifications" && notificationsState.unreadCount > 0) {
      void invoke<NotificationsState>("mark_notifications_read")
        .then(setNotificationsState)
        .catch(() => {});
    }
  }, [rightMode, notificationsState.unreadCount]);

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

  // Multi-rect dynamic click-through reporter across the 3 morphing islands (zero HWND resize)
  const syncDockInteractiveRects = useCallback(() => {
    if (isDockHidden) {
      if (lastSentHitRectsRef.current !== "hidden") {
        lastSentHitRectsRef.current = "hidden";
        void invoke("set_bottom_dock_interactive_rects", {
          interactiveRects: [],
          hasActiveOverlay: false,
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
    const signature = `${hasActiveOverlay ? 1 : 0}|${interactiveRects
      .map((r) => `${r.x}:${r.y}:${r.width}:${r.height}`)
      .join(",")}`;
    if (lastSentHitRectsRef.current === signature) {
      return;
    }
    lastSentHitRectsRef.current = signature;

    void invoke("set_bottom_dock_interactive_rects", {
      interactiveRects,
      hasActiveOverlay,
    }).catch(() => {});
  }, [centerMode, contextMenu, isDockHidden, leftMode, rightMode]);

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
    isDockHidden,
    leftMode,
    rightMode,
    centerMode,
    contextMenu,
    runningApps.length,
    pinnedApps.length,
    weatherConfig.enabled,
    weatherReading?.temperatureC,
    notificationsState.items.length,
  ]);

  const handleToggleLeftMode = (target: Exclude<LeftIslandMode, null>) => {
    closeHoverPreviewImmediately();
    setContextMenu(null);
    setRightMode(null);
    setLeftMode((prev) => (prev === target ? null : target));
  };

  const handleSelectRightMode = (next: RightIslandMode) => {
    closeHoverPreviewImmediately();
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
    })
      .then((confirmed) => setTaskbarSettings(confirmed))
      .catch(() => {});
  };

  const handleQuitLimzShell = () => {
    closeAllIslands();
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

  const handleOpenWindowsNotificationPanel = () => {
    closeAllIslands();
    void invoke("trigger_quick_settings", { kind: "notifications" }).catch(() => {});
  };

  const laptopBattery = batteryDevices.find((d) => d.source === "laptop") ?? null;

  return (
    <div
      ref={rootRef}
      onClick={closeAllIslands}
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
            {/* Right-Click Context Menu above Dock */}
            <AnimatePresence>
              {contextMenu && (
                <motion.div
                  ref={contextMenuRef}
                  initial={{ opacity: 0, y: 10, scale: 0.93 }}
                  animate={{ opacity: 1, y: 0, scale: 1 }}
                  exit={{ opacity: 0, y: 8, scale: 0.95 }}
                  transition={CONTEXT_MENU_SPRING}
                  onAnimationComplete={syncDockInteractiveRects}
                  style={{
                    left: contextMenu.x,
                    transformOrigin: "bottom center",
                    willChange: "transform, opacity",
                  }}
                  onClick={(e) => e.stopPropagation()}
                  className="absolute bottom-[60px] z-40"
                >
                  <GlassSurface className="w-48 rounded-2xl p-1.5 text-[11px]">
                    <div className="mb-1 truncate border-b border-white/[0.08] px-2 py-1 text-[10px] font-semibold text-[#8E8E93]">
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
                          className="flex w-full cursor-pointer items-center gap-2 rounded-lg px-2 py-1.5 text-left text-white/90 transition-colors hover:bg-[#1a1a21]"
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
                          className="flex w-full cursor-pointer items-center gap-2 rounded-lg px-2 py-1.5 text-left text-white/90 transition-colors hover:bg-[#1a1a21]"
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

                        <div className="my-1 h-px bg-white/[0.08]" />
                      </>
                    )}

                    <button
                      type="button"
                      disabled={syncingPins}
                      onClick={handleSyncWindowsPins}
                      className="flex w-full cursor-pointer items-center gap-2 rounded-lg px-2 py-1.5 text-left text-white/90 transition-colors hover:bg-[#1a1a21] disabled:opacity-50"
                    >
                      <RefreshCw
                        className={`h-3.5 w-3.5 text-sky-300 ${syncingPins ? "animate-spin" : ""}`}
                      />
                      <span>Sync Windows Pins</span>
                    </button>

                    <div className="my-1 h-px bg-white/[0.08]" />

                    <button
                      type="button"
                      onClick={() => handleSelectRightMode("shell")}
                      className="flex w-full cursor-pointer items-center gap-2 rounded-lg px-2 py-1.5 text-left text-white/90 transition-colors hover:bg-[#1a1a21]"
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

            {/* 3 Living Morphing Islands Row (bottom-aligned) */}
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
              <LeftIsland
                islandRef={leftIslandRef}
                mode={leftMode}
                stats={systemStats}
                weatherConfig={weatherConfig}
                weatherReading={weatherReading}
                weatherRefreshing={weatherRefreshing}
                onToggleMode={handleToggleLeftMode}
                onRefreshWeather={refreshWeather}
                onChangeWeatherConfig={handleWeatherConfigChange}
                onBoundsChange={scheduleHitRectSync}
                onSettled={syncDockInteractiveRects}
              />

              <CenterIsland
                islandRef={centerIslandRef}
                mode={centerMode}
                previewData={hoverPreview}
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
                onBoundsChange={scheduleHitRectSync}
                onSettled={syncDockInteractiveRects}
              />

              <RightIsland
                islandRef={rightIslandRef}
                mode={rightMode}
                controls={controls}
                laptopBattery={laptopBattery}
                notificationsState={notificationsState}
                taskbarSettings={taskbarSettings}
                onSelectMode={handleSelectRightMode}
                onUpdateControls={setControls}
                onRefreshControls={refreshControls}
                onUpdateNotifications={setNotificationsState}
                onOpenWindowsNotificationPanel={handleOpenWindowsNotificationPanel}
                onUpdateTaskbarSettings={handleUpdateTaskbarSettings}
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

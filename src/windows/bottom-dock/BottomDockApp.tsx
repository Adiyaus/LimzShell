import { useCallback, useEffect, useLayoutEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { AnimatePresence, motion } from "framer-motion";
import { Pin, PinOff, PlusSquare, RefreshCw, XCircle } from "lucide-react";
import { GLASS_SPRING_TRANSITION, GlassSurface } from "@/components/glass/GlassSurface";
import { useShellStore } from "@/stores/useShellStore";
import {
  SHELL_EVENTS,
  type BatteryDevice,
  type DockRect,
  type FullscreenEvent,
  type PinnedAppConfig,
  type RunningApp,
  type WindowPreview,
} from "@/types/ipc";
import { CenterDock } from "./CenterDock";
import { DockWindowPreviewCard } from "./DockWindowPreviewCard";
import {
  QuickControlsPill,
  QuickControlsPopover,
  useQuickControlsState,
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
  PREVIEW_MAX_WINDOWS,
  buildDockItems,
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
const DOCK_OPEN_HEIGHT = 440;
const DOCK_PAD_X = 32;
const PREVIEW_OPEN_DELAY_MS = 150;
const PREVIEW_CLOSE_GRACE_MS = 200;

export function BottomDockApp() {
  const {
    isFullscreenHidden,
    batteryDevices,
    setFullscreenHidden,
    setBatteryDevices,
  } = useShellStore();

  const [activePopover, setActivePopover] = useState<ActivePopover>(null);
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
  const previewCloseTimerRef = useRef<number | null>(null);
  const previewRequestSeqRef = useRef(0);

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
    if (previewCloseTimerRef.current !== null) {
      window.clearTimeout(previewCloseTimerRef.current);
      previewCloseTimerRef.current = null;
    }
  }, []);

  const closeHoverPreviewImmediately = useCallback(() => {
    clearPreviewTimers();
    previewRequestSeqRef.current += 1;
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
  }, [closeHoverPreviewImmediately, collectPinIcons, setBatteryDevices, setFullscreenHidden]);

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
    setHoverPreview((prev) => {
      if (!prev) return null;
      const { pinnedItems, runningUnpinnedItems } = buildDockItems(pinnedApps, runningApps);
      const updated = [...pinnedItems, ...runningUnpinnedItems].find(
        (candidate) => candidate.key === prev.item.key,
      );
      if (!updated || !updated.isRunning || updated.windows.length === 0) {
        return null;
      }
      return { ...prev, item: updated };
    });
  }, [pinnedApps, runningApps]);

  const syncDockLayout = useCallback(() => {
    if (isFullscreenHidden) return;
    const rowEl = rowRef.current;
    if (!rowEl) return;

    const rowRect = rowEl.getBoundingClientRect();
    const hasOpenOverlay = activePopover !== null || contextMenu !== null;
    const hasPreview = hoverPreview !== null;
    const effectiveMode: OverlayHeightMode = hasOpenOverlay
      ? "open"
      : hasPreview
        ? overlayHeightMode === "open"
          ? "open"
          : "preview"
        : overlayHeightMode;
    const previewWidth = hasPreview
      ? (previewRef.current?.getBoundingClientRect().width ?? 0)
      : 0;
    const targetWidth = Math.max(
      Math.ceil(rowRect.width) + DOCK_PAD_X,
      Math.ceil(previewWidth) + DOCK_PAD_X,
      effectiveMode === "open" ? 680 : 320,
    );
    const targetHeight =
      effectiveMode === "open"
        ? DOCK_OPEN_HEIGHT
        : effectiveMode === "preview"
          ? DOCK_PREVIEW_HEIGHT
          : DOCK_CLOSED_HEIGHT;

    const interactiveRects: DockRect[] = [];
    const activeNodes: Array<HTMLDivElement | null> = [
      leftRef.current,
      centerRef.current,
      rightRef.current,
      activePopover !== null ? popoverRef.current : null,
      contextMenu !== null ? contextMenuRef.current : null,
      hoverPreview !== null ? previewRef.current : null,
    ];
    for (const node of activeNodes) {
      if (!node) continue;
      const r = node.getBoundingClientRect();
      if (r.width > 0 && r.height > 0) {
        interactiveRects.push({
          x: Math.max(0, r.left - 2),
          y: Math.max(0, r.top - 2),
          width: r.width + 4,
          height: r.height + 4,
        });
      }
    }

    void invoke("set_bottom_dock_layout", {
      width: targetWidth,
      height: targetHeight,
      interactiveRects,
    }).catch(() => {});
  }, [activePopover, contextMenu, hoverPreview, overlayHeightMode, isFullscreenHidden]);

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
      observer.disconnect();
    };
  }, [
    syncDockLayout,
    activePopover,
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
    setActivePopover((prev) => (prev === next ? null : next));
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

  const openHoverPreviewForItem = useCallback(
    (item: DockDisplayItem, clientCenterX: number, resolvedIcon: string | null) => {
      if (isFullscreenHidden || activePopover !== null || contextMenu !== null) {
        return;
      }
      const rowRect = rowRef.current?.getBoundingClientRect();
      const anchorCenterX = rowRect ? clientCenterX - rowRect.left : clientCenterX;
      const reqSeq = ++previewRequestSeqRef.current;

      setHoverPreview({
        item,
        resolvedIcon,
        anchorCenterX,
        previews: [],
        loading: true,
      });

      const hwnds = item.windows.slice(0, PREVIEW_MAX_WINDOWS).map((w) => w.hwnd);
      if (hwnds.length === 0 && item.hwnd !== null) {
        hwnds.push(item.hwnd);
      }
      if (hwnds.length === 0) {
        return;
      }

      void invoke<WindowPreview[]>("get_app_window_previews", { hwnds })
        .then((previews) => {
          if (previewRequestSeqRef.current !== reqSeq) return;
          setHoverPreview((prev) =>
            prev && prev.item.key === item.key ? { ...prev, previews, loading: false } : prev,
          );
        })
        .catch(() => {
          if (previewRequestSeqRef.current !== reqSeq) return;
          setHoverPreview((prev) =>
            prev && prev.item.key === item.key ? { ...prev, loading: false } : prev,
          );
        });
    },
    [activePopover, contextMenu, isFullscreenHidden],
  );

  const schedulePreviewClose = useCallback(() => {
    if (previewCloseTimerRef.current !== null) {
      window.clearTimeout(previewCloseTimerRef.current);
    }
    previewCloseTimerRef.current = window.setTimeout(() => {
      previewCloseTimerRef.current = null;
      previewRequestSeqRef.current += 1;
      setHoverPreview(null);
    }, PREVIEW_CLOSE_GRACE_MS);
  }, []);

  const handleIconHoverStart = useCallback(
    (item: DockDisplayItem, clientCenterX: number, resolvedIcon: string | null) => {
      clearPreviewTimers();
      if (!item.isRunning) {
        closeHoverPreviewImmediately();
        return;
      }
      if (isFullscreenHidden || activePopover !== null || contextMenu !== null) {
        return;
      }
      if (hoverPreview?.item.key === item.key) {
        return;
      }
      previewOpenTimerRef.current = window.setTimeout(() => {
        previewOpenTimerRef.current = null;
        openHoverPreviewForItem(item, clientCenterX, resolvedIcon);
      }, PREVIEW_OPEN_DELAY_MS);
    },
    [
      activePopover,
      clearPreviewTimers,
      closeHoverPreviewImmediately,
      contextMenu,
      hoverPreview?.item.key,
      isFullscreenHidden,
      openHoverPreviewForItem,
    ],
  );

  const handleIconHoverEnd = useCallback(() => {
    if (previewOpenTimerRef.current !== null) {
      window.clearTimeout(previewOpenTimerRef.current);
      previewOpenTimerRef.current = null;
    }
    schedulePreviewClose();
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
      setHoverPreview((prev) => {
        if (!prev) return null;
        const remainingWindows = prev.item.windows.filter((w) => w.hwnd !== hwnd);
        if (remainingWindows.length === 0) {
          return null;
        }
        return {
          ...prev,
          item: {
            ...prev.item,
            windows: remainingWindows,
            windowCount: remainingWindows.length,
            hwnd: remainingWindows[0].hwnd,
          },
          previews: prev.previews.filter((p) => p.hwnd !== hwnd),
        };
      });
    },
    [],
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
        isFullscreenHidden ? "pointer-events-none" : ""
      }`}
    >
      <AnimatePresence>
        {!isFullscreenHidden && (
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
                      onUpdateControls={setControls}
                      onRefreshControls={refreshControls}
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
                  </GlassSurface>
                </motion.div>
              )}
            </AnimatePresence>

            {/* 3-Zone Floating Capsules Row */}
            <div
              ref={rowRef}
              onClick={(e) => e.stopPropagation()}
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

              {/* Zone Right: Quick Controls + Tray/Quick Settings */}
              <div ref={rightRef}>
                <QuickControlsPill
                  controls={controls}
                  laptopBattery={laptopBattery}
                  isOpen={activePopover === "controls"}
                  onToggle={() => handleTogglePopover("controls")}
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

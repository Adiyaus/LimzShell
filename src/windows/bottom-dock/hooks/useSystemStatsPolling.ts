import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { useShellStore } from "@/stores/useShellStore";
import { recordDiagnosticError } from "@/lib/diagnostics";
import {
  SHELL_EVENTS,
  type BatteryDevice,
  type InstalledApp,
  type NotificationsState,
  type PinnedAppConfig,
  type RunningApp,
  type SystemStats,
} from "@/types/ipc";
import { useOpenMeteoWeather } from "../WeatherMiniPill";
import {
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
  type DockDisplayItem,
  type WeatherConfig,
  type WeatherLocation,
} from "../dockHelpers";

const DEFAULT_STATS: SystemStats = {
  cpuUsagePercent: 0,
  memoryUsedMb: 0,
  memoryTotalMb: 0,
  memoryUsagePercent: 0,
  uptimeSecs: 0,
  topProcesses: [],
  runningApps: [],
};

export function useSystemStatsPolling(includeProcesses: boolean, paused = false) {
  const [stats, setStats] = useState<SystemStats>(DEFAULT_STATS);

  useEffect(() => {
    if (paused) return;
    let active = true;
    const poll = () => {
      void invoke<SystemStats>("get_system_stats", { includeProcesses })
        .then((next) => {
          if (active) setStats(next);
        })
        .catch((err) => recordDiagnosticError("stats.get_system_stats", err));
    };
    poll();
    const timer = window.setInterval(poll, includeProcesses ? 2000 : 6000);
    return () => {
      active = false;
      window.clearInterval(timer);
    };
  }, [includeProcesses, paused]);

  return stats;
}

export function useDockTelemetryAndPins() {
  const customization = useShellStore((s) => s.customization);
  const setBatteryDevices = useShellStore((s) => s.setBatteryDevices);

  const [runningApps, setRunningApps] = useState<RunningApp[]>([]);
  const [pinnedApps, setPinnedApps] = useState<PinnedAppConfig[]>(() => loadPinnedApps());
  const [importedIcons, setImportedIcons] = useState<Record<string, string>>({});
  const [syncingPins, setSyncingPins] = useState(false);
  const [weatherConfig, setWeatherConfig] = useState<WeatherConfig>(() => loadWeatherConfig());
  const [dndEnabled, setDndEnabled] = useState(false);

  const prevBatterySnapshotRef = useRef<BatteryDevice[]>([]);
  const hadBatterySnapshotRef = useRef(false);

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
          }).catch((err) => recordDiagnosticError("stats.push_bt_notif", err));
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
          }).catch((err) => recordDiagnosticError("stats.push_battery_notif", err));
        }
      }
      prevBatterySnapshotRef.current = devices;
      hadBatterySnapshotRef.current = true;
      setBatteryDevices(devices);
    },
    [setBatteryDevices],
  );

  useEffect(() => {
    void invoke("sync_pinned_apps_allowlist", {
      pins: pinnedApps.map((p) => ({
        id: p.id,
        appKey: p.appKey,
        name: p.name,
        launchPath: p.launchPath,
        ...(p.args ? { args: p.args } : {}),
        iconBase64: null,
      })),
    }).catch((err) => recordDiagnosticError("dock.sync_pinned_apps_allowlist", err));
  }, [pinnedApps]);

  useEffect(() => {
    let active = true;
    const unlisteners: Array<() => void> = [];

    void invoke<RunningApp[]>("get_running_apps")
      .then((apps) => {
        if (active) setRunningApps(apps);
      })
      .catch((err) => recordDiagnosticError("dock.get_running_apps", err));

    void invoke<BatteryDevice[]>("get_battery_devices")
      .then((devices) => {
        if (active) processBatterySnapshot(devices);
      })
      .catch((err) => recordDiagnosticError("dock.get_battery_devices", err));

    void invoke<NotificationsState>("get_notifications_state")
      .then((state) => {
        if (active) setDndEnabled(state.dndEnabled);
      })
      .catch((err) => recordDiagnosticError("dock.get_notifications_state", err));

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
      .catch((err) => recordDiagnosticError("dock.get_windows_taskbar_pins", err));

    const register = <T,>(eventName: string, handler: (payload: T) => void) => {
      void listen<T>(eventName, (event) => {
        if (active) handler(event.payload);
      })
        .then((unlisten) => {
          if (active) unlisteners.push(unlisten);
          else unlisten();
        })
        .catch((err) => recordDiagnosticError(`stats.listen.${eventName}`, err));
    };

    register<RunningApp[]>(SHELL_EVENTS.RUNNING_APPS_CHANGED, setRunningApps);
    register<BatteryDevice[]>(SHELL_EVENTS.BATTERY_UPDATED, processBatterySnapshot);
    register<NotificationsState>(SHELL_EVENTS.NOTIFICATIONS_UPDATED, (payload) => {
      setDndEnabled(payload.dndEnabled);
    });

    return () => {
      active = false;
      for (const unlisten of unlisteners) {
        unlisten();
      }
    };
  }, [collectPinIcons, processBatterySnapshot]);

  const handleToggleDnd = useCallback(() => {
    const next = !dndEnabled;
    setDndEnabled(next);
    void invoke<NotificationsState>("set_dnd_enabled", { enabled: next })
      .then((fresh) => setDndEnabled(fresh.dndEnabled))
      .catch((err) => recordDiagnosticError("dock.set_dnd_enabled", err));
  }, [dndEnabled]);

  const handleWeatherConfigChange = useCallback((next: WeatherConfig) => {
    setWeatherConfig(next);
    saveWeatherConfig(next);
  }, []);

  const handleSyncWindowsPins = useCallback(
    (onDone?: () => void) => {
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
        .catch((err) => recordDiagnosticError("dock.sync_windows_pins", err))
        .finally(() => {
          setSyncingPins(false);
          onDone?.();
        });
    },
    [collectPinIcons],
  );

  const handleTogglePin = useCallback(
    (item: DockDisplayItem) => {
      const cleanName = item.name.split(" · ")[0] || item.appKey;
      if (item.iconBase64) {
        setImportedIcons((prev) => ({
          ...prev,
          [item.launchPath]: item.iconBase64 as string,
        }));
      }
      setPinnedApps((prev) => {
        const next = togglePinnedApp(prev, {
          id: `pin-${item.appKey}`,
          appKey: item.appKey,
          name: cleanName,
          launchPath: item.launchPath,
          args: item.args,
        });
        savePinnedApps(next);
        return next;
      });
    },
    [],
  );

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

  const handleReorderPinnedApps = useCallback((fromIndex: number, toIndex: number) => {
    setPinnedApps((prev) => {
      const next = reorderPinnedApps(prev, fromIndex, toIndex);
      savePinnedApps(next);
      return next;
    });
  }, []);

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
    },
    [],
  );

  return {
    runningApps,
    pinnedApps,
    importedIcons,
    syncingPins,
    weatherConfig,
    weatherReading,
    weatherRefreshing,
    dndEnabled,
    refreshWeather,
    handleWeatherLocationDetected,
    handleWeatherConfigChange,
    handleToggleDnd,
    handleSyncWindowsPins,
    handleTogglePin,
    handleTogglePinInstalledApp,
    handleReorderPinnedApps,
    handleMovePinnedApp,
  };
}

import { useCallback, useEffect, useId, useState, type FormEvent } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { AnimatePresence, motion, type Transition } from "framer-motion";
import {
  IconArrowLeft,
  IconBellRing,
  IconBluetooth,
  IconBluetoothOff,
  IconCheck,
  IconChevronRight,
  IconExternalLink,
  IconHeadphones,
  IconLaptop,
  IconLock,
  IconMoon,
  IconMouse,
  IconPower,
  IconRefresh,
  IconReset,
  IconSettings,
  IconSliders,
  IconSmartphone,
  IconSpeaker,
  IconSun,
  IconVolumeHigh,
  IconVolumeMute,
  IconWifi,
  IconWifiOff,
} from "@/components/icons/ShellIcons";
import {
  isDefaultShellCustomization,
  resolveShellSpringPresets,
} from "@/stores/shellCustomization";
import {
  SHELL_EVENTS,
  type AudioOutputDevice,
  type AudioSessionVolume,
  type BluetoothDeviceInfo,
  type CursorPeekDelayMs,
  type EdgeIndicatorMode,
  type MaximizedDockBehavior,
  type NotificationBannerDurationMs,
  type PomodoroChimeVolume,
  type QuickControlsState,
  type ShellAnimationStyle,
  type ShellCustomizationConfig,
  type ShellSizePreset,
  type SystemBrightnessEvent,
  type SystemVolumeEvent,
  type TaskbarSettings,
  type WeatherLocationMode,
  type WifiNetwork,
} from "@/types/ipc";
import { OledSlider, PillSwitch } from "./MorphingIslandShell";
import { resolveManualWeatherLocation } from "./WeatherMiniPill";
import {
  MAXIMIZED_BEHAVIOR_OPTIONS,
  describeMaximizedBehavior,
  type WeatherLocation,
} from "./dockHelpers";

export type ControlsSubView = "main" | "wifi" | "bluetooth" | "sound" | "shell";
export type ShellSettingsSubTab = "general" | "customization";

const SIZE_PRESET_OPTIONS: ReadonlyArray<{ value: ShellSizePreset; label: string }> = [
  { value: "compact", label: "Compact" },
  { value: "default", label: "Default" },
  { value: "large", label: "Large" },
];

const EDGE_INDICATOR_OPTIONS: ReadonlyArray<{
  value: EdgeIndicatorMode;
  label: string;
}> = [
  { value: "off", label: "Off" },
  { value: "maximize-only", label: "Max Only" },
  { value: "always", label: "Always" },
];

const PEEK_DELAY_OPTIONS: ReadonlyArray<{
  value: CursorPeekDelayMs;
  label: string;
}> = [
  { value: 150, label: "150ms" },
  { value: 280, label: "280ms" },
  { value: 450, label: "450ms" },
];

const BANNER_DURATION_OPTIONS: ReadonlyArray<{
  value: NotificationBannerDurationMs;
  label: string;
}> = [
  { value: 3000, label: "3s" },
  { value: 4500, label: "4.5s" },
  { value: 7000, label: "7s" },
];

const CHIME_VOLUME_OPTIONS: ReadonlyArray<{
  value: PomodoroChimeVolume;
  label: string;
}> = [
  { value: "low", label: "Low" },
  { value: "medium", label: "Medium" },
  { value: "high", label: "High" },
];

const ANIMATION_STYLE_OPTIONS: ReadonlyArray<{
  value: ShellAnimationStyle;
  label: string;
}> = [
  { value: "snappy", label: "Snappy" },
  { value: "smooth", label: "Smooth" },
  { value: "reduced", label: "Reduced" },
];

const WEATHER_LOCATION_MODE_OPTIONS: ReadonlyArray<{
  value: WeatherLocationMode;
  label: string;
}> = [
  { value: "auto", label: "Auto" },
  { value: "manual", label: "Manual" },
];

function SegmentedPills<T extends string | number>({
  options,
  value,
  onChange,
  disabled = false,
  ariaLabel,
  indicatorTransition,
}: {
  options: ReadonlyArray<{ value: T; label: string }>;
  value: T;
  onChange: (next: T) => void;
  disabled?: boolean;
  ariaLabel: string;
  indicatorTransition: Transition;
}) {
  const groupId = useId();
  const gridColsClass = options.length === 2 ? "grid-cols-2" : "grid-cols-3";
  return (
    <div
      role="radiogroup"
      aria-label={ariaLabel}
      className={`recessed-well grid ${gridColsClass} gap-0.5 rounded-[12px] p-0.5 transition-opacity ${
        disabled ? "pointer-events-none opacity-40" : ""
      }`}
    >
      {options.map((opt) => {
        const selected = value === opt.value;
        return (
          <motion.button
            key={String(opt.value)}
            type="button"
            role="radio"
            whileTap={{ scale: 0.95 }}
            aria-checked={selected}
            disabled={disabled}
            onClick={() => onChange(opt.value)}
            className={`ui-transition relative truncate rounded-[10px] px-2 py-1.5 text-[12.5px] font-medium ${
              selected
                ? "text-[#F8FAFC]"
                : "text-[#949BA8] hover:text-[#CBD5E1]"
            }`}
          >
            {selected && (
              <motion.span
                layoutId={`segmented-active-${groupId}`}
                transition={indicatorTransition}
                aria-hidden="true"
                className="surface-selected pointer-events-none absolute inset-0 rounded-[10px]"
              >
                <span className="active-indicator-h absolute inset-x-3 bottom-0" />
              </motion.span>
            )}
            <span className="relative z-10">{opt.label}</span>
          </motion.button>
        );
      })}
    </div>
  );
}

const DEFAULT_CONTROLS: QuickControlsState = {
  volumePercent: 50,
  isMuted: false,
  brightnessSupported: false,
  brightnessPercent: null,
  wifiConnected: false,
  wifiEnabled: false,
  bluetoothEnabled: false,
  networkLabel: "Offline",
};

export function useQuickControlsState(isOpen: boolean, paused = false) {
  const [controls, setControls] = useState<QuickControlsState>(DEFAULT_CONTROLS);

  const refresh = useCallback(() => {
    void invoke<QuickControlsState>("get_quick_controls_state")
      .then((next) => setControls(next))
      .catch(() => {});
  }, []);

  useEffect(() => {
    if (paused) return;
    refresh();
    const timer = window.setInterval(refresh, isOpen ? 2500 : 15000);
    return () => window.clearInterval(timer);
  }, [isOpen, paused, refresh]);

  useEffect(() => {
    if (paused) return;
    let active = true;
    const unlisteners: Array<() => void> = [];

    void listen<SystemVolumeEvent>(SHELL_EVENTS.SYSTEM_VOLUME_CHANGED, (event) => {
      if (!active) return;
      setControls((prev) => ({
        ...prev,
        volumePercent: event.payload.level,
        isMuted: event.payload.muted,
      }));
    })
      .then((u) => {
        if (active) unlisteners.push(u);
        else u();
      })
      .catch(() => {});

    void listen<SystemBrightnessEvent>(SHELL_EVENTS.SYSTEM_BRIGHTNESS_CHANGED, (event) => {
      if (!active) return;
      setControls((prev) => ({
        ...prev,
        brightnessSupported: true,
        brightnessPercent: event.payload.level,
      }));
    })
      .then((u) => {
        if (active) unlisteners.push(u);
        else u();
      })
      .catch(() => {});

    return () => {
      active = false;
      for (const u of unlisteners) u();
    };
  }, [paused]);

  return { controls, setControls, refresh };
}

function BtDeviceKindGlyph({ kind, isConnected }: { kind: string; isConnected: boolean }) {
  const color = isConnected ? "text-[#F8FAFC]" : "text-[#949BA8]";
  switch (kind) {
    case "audio":
      return <IconHeadphones active={isConnected} className={`h-[18px] w-[18px] shrink-0 ${color}`} />;
    case "peripheral":
      return <IconMouse active={isConnected} className={`h-[18px] w-[18px] shrink-0 ${color}`} />;
    case "phone":
      return <IconSmartphone active={isConnected} className={`h-[18px] w-[18px] shrink-0 ${color}`} />;
    case "computer":
      return <IconLaptop active={isConnected} className={`h-[18px] w-[18px] shrink-0 ${color}`} />;
    default:
      return <IconBluetooth active={isConnected} className={`h-[18px] w-[18px] shrink-0 ${color}`} />;
  }
}

function formatBtKindLabel(kind: string): string {
  switch (kind) {
    case "audio":
      return "Audio";
    case "peripheral":
      return "Peripheral";
    case "phone":
      return "Phone";
    case "computer":
      return "PC";
    case "wearable":
      return "Wearable";
    default:
      return "Bluetooth";
  }
}

export function QuickControlsPanel({
  controls,
  dndEnabled,
  taskbarSettings,
  customization,
  subView,
  onChangeSubView,
  onUpdateControls,
  onRefreshControls,
  onToggleDnd,
  onUpdateTaskbarSettings,
  onUpdateCustomization,
  onResetCustomization,
  onWeatherLocationResolved,
  onTestPomodoroChime,
  onQuitLimzShell,
}: {
  controls: QuickControlsState;
  dndEnabled: boolean;
  taskbarSettings: TaskbarSettings;
  customization: ShellCustomizationConfig;
  subView: ControlsSubView;
  onChangeSubView: (view: ControlsSubView) => void;
  onUpdateControls: (updater: (prev: QuickControlsState) => QuickControlsState) => void;
  onRefreshControls?: () => void;
  onToggleDnd: () => void;
  onUpdateTaskbarSettings: (next: TaskbarSettings) => void;
  onUpdateCustomization: (patch: Partial<ShellCustomizationConfig>) => void;
  onResetCustomization: () => void;
  onWeatherLocationResolved?: (loc: WeatherLocation) => void;
  onTestPomodoroChime: () => void;
  onQuitLimzShell: () => void;
}) {
  const [shellTab, setShellTab] = useState<ShellSettingsSubTab>("general");
  const [resetConfirmed, setResetConfirmed] = useState(false);
  const [wifiNetworks, setWifiNetworks] = useState<WifiNetwork[]>([]);
  const [loadingWifi, setLoadingWifi] = useState(false);
  const [connectingSsid, setConnectingSsid] = useState<string | null>(null);
  const [wifiNotice, setWifiNotice] = useState<string | null>(null);

  const [btDevices, setBtDevices] = useState<BluetoothDeviceInfo[]>([]);
  const [loadingBt, setLoadingBt] = useState(false);
  const [btNotice, setBtNotice] = useState<string | null>(null);

  const [audioDevices, setAudioDevices] = useState<AudioOutputDevice[]>([]);
  const [audioSessions, setAudioSessions] = useState<AudioSessionVolume[]>([]);
  const [loadingSound, setLoadingSound] = useState(false);
  const [soundNotice, setSoundNotice] = useState<string | null>(null);

  const [autostartEnabled, setAutostartEnabled] = useState(false);
  const [loadingAutostart, setLoadingAutostart] = useState(false);
  const [autostartNotice, setAutostartNotice] = useState<string | null>(null);
  const [manualCityDraft, setManualCityDraft] = useState(customization.weatherManualCity);
  const [savingWeatherCity, setSavingWeatherCity] = useState(false);
  const [weatherCityNotice, setWeatherCityNotice] = useState<{
    tone: "ok" | "error";
    text: string;
  } | null>(null);

  useEffect(() => {
    setManualCityDraft(customization.weatherManualCity);
  }, [customization.weatherManualCity]);

  const springs = resolveShellSpringPresets(customization.animationStyle);

  const loadWifiList = useCallback((triggerScan: boolean) => {
    setLoadingWifi(true);
    setWifiNotice(null);
    void invoke<WifiNetwork[]>("list_wifi_networks", { triggerScan })
      .then((list) => setWifiNetworks(list))
      .catch((err) => {
        setWifiNetworks([]);
        setWifiNotice(typeof err === "string" ? err : "Unable to scan Wi-Fi");
      })
      .finally(() => setLoadingWifi(false));
  }, []);

  const loadBluetoothList = useCallback(() => {
    setLoadingBt(true);
    setBtNotice(null);
    void invoke<BluetoothDeviceInfo[]>("list_bluetooth_devices")
      .then((list) => setBtDevices(list))
      .catch((err) => {
        setBtDevices([]);
        setBtNotice(typeof err === "string" ? err : "Unable to query Bluetooth devices");
      })
      .finally(() => setLoadingBt(false));
  }, []);

  const loadSoundPanel = useCallback(() => {
    setLoadingSound(true);
    setSoundNotice(null);
    void Promise.allSettled([
      invoke<AudioOutputDevice[]>("list_audio_output_devices"),
      invoke<AudioSessionVolume[]>("list_audio_sessions"),
    ])
      .then(([devRes, sessRes]) => {
        if (devRes.status === "fulfilled") {
          setAudioDevices(devRes.value);
        } else {
          setAudioDevices([]);
        }
        if (sessRes.status === "fulfilled") {
          setAudioSessions(sessRes.value);
        } else {
          setAudioSessions([]);
        }
      })
      .finally(() => setLoadingSound(false));
  }, []);

  useEffect(() => {
    if (subView === "wifi" && controls.wifiEnabled) {
      loadWifiList(false);
    } else if (subView === "bluetooth" && controls.bluetoothEnabled) {
      loadBluetoothList();
    } else if (subView === "sound") {
      loadSoundPanel();
    } else if (subView === "shell") {
      setAutostartNotice(null);
      setLoadingAutostart(true);
      void invoke<boolean>("get_autostart_enabled")
        .then((enabled) => setAutostartEnabled(enabled))
        .catch((err) => {
          setAutostartEnabled(false);
          setAutostartNotice(
            typeof err === "string" ? err : "Unable to verify Windows Startup status",
          );
        })
        .finally(() => setLoadingAutostart(false));
    }
  }, [
    subView,
    controls.wifiEnabled,
    controls.bluetoothEnabled,
    loadWifiList,
    loadBluetoothList,
    loadSoundPanel,
  ]);

  const handleVolumeChange = (nextPct: number) => {
    onUpdateControls((prev) => ({
      ...prev,
      volumePercent: nextPct,
      isMuted: nextPct === 0 ? prev.isMuted : false,
    }));
    void invoke<number>("set_master_volume", { percent: nextPct }).catch(() => {});
    if (controls.isMuted && nextPct > 0) {
      void invoke<boolean>("set_master_mute", { muted: false }).catch(() => {});
    }
  };

  const handleToggleMute = () => {
    const nextMuted = !controls.isMuted;
    onUpdateControls((prev) => ({ ...prev, isMuted: nextMuted }));
    void invoke<boolean>("set_master_mute", { muted: nextMuted }).catch(() => {});
  };

  const handleBrightnessChange = (nextPct: number) => {
    onUpdateControls((prev) => ({ ...prev, brightnessPercent: nextPct }));
    void invoke<number>("set_brightness", { percent: nextPct }).catch(() => {});
  };

  const handleToggleWifi = () => {
    setWifiNotice(null);
    void invoke<boolean>("toggle_wifi_radio")
      .then((enabled) => {
        onUpdateControls((prev) => ({
          ...prev,
          wifiEnabled: enabled,
          wifiConnected: enabled ? prev.wifiConnected : false,
          networkLabel: enabled ? prev.networkLabel : "Off",
        }));
        window.setTimeout(() => {
          onRefreshControls?.();
          if (enabled && subView === "wifi") {
            loadWifiList(true);
          }
        }, 450);
      })
      .catch((err) => {
        setWifiNotice(typeof err === "string" ? err : "Wi-Fi toggle unavailable");
      });
  };

  const handleConnectWifi = (net: WifiNetwork) => {
    setWifiNotice(null);
    setConnectingSsid(net.ssid);
    void invoke("connect_wifi", { ssid: net.ssid })
      .then(() => {
        onUpdateControls((prev) => ({
          ...prev,
          wifiConnected: true,
          networkLabel: net.ssid,
        }));
        window.setTimeout(() => {
          onRefreshControls?.();
          loadWifiList(false);
        }, 650);
      })
      .catch((err) => {
        setWifiNotice(
          typeof err === "string"
            ? err
            : `Cannot connect to ${net.ssid}. Try More Settings.`,
        );
      })
      .finally(() => setConnectingSsid(null));
  };

  const handleDisconnectWifi = () => {
    setWifiNotice(null);
    void invoke("disconnect_wifi")
      .then(() => {
        onUpdateControls((prev) => ({
          ...prev,
          wifiConnected: false,
          networkLabel: "Disconnected",
        }));
        window.setTimeout(() => {
          onRefreshControls?.();
          loadWifiList(false);
        }, 350);
      })
      .catch((err) => {
        setWifiNotice(typeof err === "string" ? err : "Disconnect failed");
      });
  };

  const handleToggleBluetooth = () => {
    setBtNotice(null);
    void invoke<boolean>("toggle_bluetooth_radio")
      .then((enabled) => {
        onUpdateControls((prev) => ({ ...prev, bluetoothEnabled: enabled }));
        window.setTimeout(() => {
          onRefreshControls?.();
          if (enabled && subView === "bluetooth") {
            loadBluetoothList();
          }
        }, 400);
      })
      .catch((err) => {
        setBtNotice(typeof err === "string" ? err : "Bluetooth toggle unavailable");
      });
  };

  const handleSelectAudioDevice = (deviceId: string) => {
    setSoundNotice(null);
    void invoke("set_default_audio_device", { deviceId })
      .then(() => {
        setAudioDevices((prev) =>
          prev.map((d) => ({ ...d, isDefault: d.id === deviceId })),
        );
        window.setTimeout(() => {
          onRefreshControls?.();
          loadSoundPanel();
        }, 250);
      })
      .catch((err) => {
        setSoundNotice(
          typeof err === "string"
            ? err
            : "Switching output blocked; use Windows Sound Settings.",
        );
      });
  };

  const handleSessionVolumeChange = (sessionId: string, nextPct: number) => {
    setAudioSessions((prev) =>
      prev.map((s) =>
        s.sessionId === sessionId
          ? { ...s, volumePercent: nextPct, isMuted: nextPct > 0 ? false : s.isMuted }
          : s,
      ),
    );
    void invoke<number>("set_app_session_volume", { sessionId, percent: nextPct }).catch(
      () => {},
    );
    const current = audioSessions.find((s) => s.sessionId === sessionId);
    if (current?.isMuted && nextPct > 0) {
      void invoke<boolean>("set_app_session_mute", { sessionId, muted: false }).catch(
        () => {},
      );
    }
  };

  const handleSessionMuteToggle = (sessionId: string, currentMuted: boolean) => {
    const nextMuted = !currentMuted;
    setAudioSessions((prev) =>
      prev.map((s) => (s.sessionId === sessionId ? { ...s, isMuted: nextMuted } : s)),
    );
    void invoke<boolean>("set_app_session_mute", { sessionId, muted: nextMuted }).catch(
      () => {},
    );
  };

  const openSettings = (uri: string) => {
    void invoke("open_windows_settings", { uri }).catch(() => {});
  };

  const handleToggleAutostart = () => {
    if (loadingAutostart) return;
    const prev = autostartEnabled;
    const next = !prev;
    setAutostartEnabled(next);
    setAutostartNotice(null);
    setLoadingAutostart(true);
    void invoke<boolean>("set_autostart_enabled", { enabled: next })
      .then((confirmed) => setAutostartEnabled(confirmed))
      .catch((err) => {
        setAutostartEnabled(prev);
        setAutostartNotice(
          typeof err === "string" ? err : "Failed to update Windows Startup",
        );
      })
      .finally(() => setLoadingAutostart(false));
  };

  const handleWeatherLocationModeChange = (weatherLocationMode: WeatherLocationMode) => {
    setWeatherCityNotice(null);
    onUpdateCustomization({ weatherLocationMode });
  };

  const handleApplyManualWeatherCity = async (e: FormEvent) => {
    e.preventDefault();
    const trimmed = manualCityDraft.trim();
    if (!trimmed) {
      setWeatherCityNotice({ tone: "error", text: "Enter a city name" });
      return;
    }
    if (savingWeatherCity) return;

    setSavingWeatherCity(true);
    setWeatherCityNotice(null);
    try {
      const loc = await resolveManualWeatherLocation(trimmed);
      if (!loc) {
        setWeatherCityNotice({ tone: "error", text: "City not found" });
        return;
      }
      setManualCityDraft(loc.city);
      onUpdateCustomization({
        weatherLocationMode: "manual",
        weatherManualCity: loc.city,
      });
      onWeatherLocationResolved?.(loc);
      setWeatherCityNotice({ tone: "ok", text: `Pinned to ${loc.city}` });
    } finally {
      setSavingWeatherCity(false);
    }
  };

  return (
    <div className="p-3.5 text-[13px]">
      {subView === "main" && (
        <div>
          <div className="mb-2.5 flex items-center justify-between">
            <span className="text-[14px] font-semibold tracking-[-0.015em] text-[#F8FAFC]">
              Control Center
            </span>
            <motion.button
              type="button"
              whileTap={{ scale: 0.95 }}
              onClick={() => onChangeSubView("shell")}
              title="Shell & Taskbar Settings"
              aria-label="Shell & Taskbar Settings"
              className="ui-transition flex h-7 w-7 items-center justify-center rounded-[8px] text-[#949BA8] hover:bg-white/[0.06] hover:text-[#F8FAFC]"
            >
              <IconSettings className="h-[18px] w-[18px]" />
            </motion.button>
          </div>

          {/* Zone 1: Flat Quick-Toggle Row (Wi-Fi, Bluetooth, DND) */}
          <div className="grid grid-cols-3 gap-1.5 border-t border-white/[0.065] py-2.5">
            {/* Wi-Fi */}
            <div
              className={`group ui-transition relative flex items-center rounded-[10px] ${
                controls.wifiEnabled ? "surface-selected" : "hover:bg-white/[0.055]"
              }`}
            >
              {controls.wifiEnabled && (
                <span
                  aria-hidden="true"
                  className="active-indicator-h absolute inset-x-3 bottom-0"
                />
              )}
              <motion.button
                type="button"
                whileTap={{ scale: 0.95 }}
                onClick={handleToggleWifi}
                title="Toggle Wi-Fi Radio"
                className="flex min-w-0 flex-1 items-center gap-2 py-2 pr-1 pl-2 text-left"
              >
                {controls.wifiEnabled ? (
                  <IconWifi active className="h-[19px] w-[19px] shrink-0 text-[#F8FAFC]" />
                ) : (
                  <IconWifiOff className="h-[19px] w-[19px] shrink-0 text-[#949BA8]" />
                )}
                <div className="min-w-0">
                  <p
                    className={`truncate text-[13.5px] leading-tight font-medium ${
                      controls.wifiEnabled ? "text-[#F8FAFC]" : "text-[#949BA8]"
                    }`}
                  >
                    Wi-Fi
                  </p>
                  <p className="truncate text-[11.5px] text-[#949BA8]">
                    {controls.wifiConnected
                      ? controls.networkLabel
                      : controls.wifiEnabled
                        ? "On"
                        : "Off"}
                  </p>
                </div>
              </motion.button>
              <motion.button
                type="button"
                whileTap={{ scale: 0.95 }}
                onClick={() => onChangeSubView("wifi")}
                title="Show Wi-Fi networks"
                aria-label="Show Wi-Fi networks"
                className="ui-transition flex h-7 w-5 shrink-0 items-center justify-center rounded-[6px] text-[#949BA8] opacity-75 hover:bg-white/[0.06] hover:text-[#F8FAFC] hover:opacity-100"
              >
                <IconChevronRight className="h-3.5 w-3.5" />
              </motion.button>
            </div>

            {/* Bluetooth */}
            <div
              className={`group ui-transition relative flex items-center rounded-[10px] ${
                controls.bluetoothEnabled ? "surface-selected" : "hover:bg-white/[0.055]"
              }`}
            >
              {controls.bluetoothEnabled && (
                <span
                  aria-hidden="true"
                  className="active-indicator-h absolute inset-x-3 bottom-0"
                />
              )}
              <motion.button
                type="button"
                whileTap={{ scale: 0.95 }}
                onClick={handleToggleBluetooth}
                title="Toggle Bluetooth Radio"
                className="flex min-w-0 flex-1 items-center gap-2 py-2 pr-1 pl-2 text-left"
              >
                {controls.bluetoothEnabled ? (
                  <IconBluetooth active className="h-[19px] w-[19px] shrink-0 text-[#F8FAFC]" />
                ) : (
                  <IconBluetoothOff className="h-[19px] w-[19px] shrink-0 text-[#949BA8]" />
                )}
                <div className="min-w-0">
                  <p
                    className={`truncate text-[13.5px] leading-tight font-medium ${
                      controls.bluetoothEnabled ? "text-[#F8FAFC]" : "text-[#949BA8]"
                    }`}
                  >
                    BT
                  </p>
                  <p className="truncate text-[11.5px] text-[#949BA8]">
                    {controls.bluetoothEnabled ? "On" : "Off"}
                  </p>
                </div>
              </motion.button>
              <motion.button
                type="button"
                whileTap={{ scale: 0.95 }}
                onClick={() => onChangeSubView("bluetooth")}
                title="Show paired Bluetooth devices"
                aria-label="Show paired Bluetooth devices"
                className="ui-transition flex h-7 w-5 shrink-0 items-center justify-center rounded-[6px] text-[#949BA8] opacity-75 hover:bg-white/[0.06] hover:text-[#F8FAFC] hover:opacity-100"
              >
                <IconChevronRight className="h-3.5 w-3.5" />
              </motion.button>
            </div>

            {/* Do Not Disturb */}
            <motion.button
              type="button"
              whileTap={{ scale: 0.95 }}
              onClick={onToggleDnd}
              aria-pressed={dndEnabled}
              title={dndEnabled ? "Disable Do Not Disturb" : "Enable Do Not Disturb"}
              className={`ui-transition relative flex items-center gap-2 rounded-[10px] px-2.5 py-2 text-left ${
                dndEnabled ? "surface-selected" : "hover:bg-white/[0.055]"
              }`}
            >
              {dndEnabled && (
                <span
                  aria-hidden="true"
                  className="active-indicator-h absolute inset-x-3 bottom-0"
                />
              )}
              <IconMoon
                active={dndEnabled}
                className={`h-[19px] w-[19px] shrink-0 ${
                  dndEnabled ? "text-[#F8FAFC]" : "text-[#949BA8]"
                }`}
              />
              <div className="min-w-0">
                <p
                  className={`truncate text-[13.5px] leading-tight font-medium ${
                    dndEnabled ? "text-[#F8FAFC]" : "text-[#949BA8]"
                  }`}
                >
                  DND
                </p>
                <p className="truncate text-[11.5px] text-[#949BA8]">
                  {dndEnabled ? "Silent" : "Off"}
                </p>
              </div>
            </motion.button>
          </div>

          {/* Zone 2: Recessed Pill Sliders (Display Brightness & Sound Volume) */}
          <div className="space-y-3 border-t border-white/[0.065] pt-3">
            {/* Display Brightness Row */}
            <div className="flex items-center gap-2.5">
              <div className="flex w-[84px] shrink-0 items-center gap-2 text-[13.5px] font-medium text-[#CBD5E1]">
                <IconSun
                  active={controls.brightnessSupported}
                  glowColor="rgba(251, 191, 36, 0.4)"
                  className={`h-[18px] w-[18px] shrink-0 ${
                    controls.brightnessSupported ? "text-[#F8FAFC]" : "text-[#949BA8]"
                  }`}
                />
                <span>Display</span>
              </div>

              <div className="min-w-0 flex-1">
                {controls.brightnessSupported && controls.brightnessPercent !== null ? (
                  <OledSlider
                    value={controls.brightnessPercent}
                    onChange={handleBrightnessChange}
                    ariaLabel="Display Brightness"
                    accentClass="bg-[#F8FAFC]"
                  />
                ) : (
                  <div className="recessed-well h-[8px] w-full rounded-full opacity-45" />
                )}
              </div>

              <span className="w-[56px] shrink-0 text-right text-[13.5px] font-semibold text-[#F8FAFC] tabular-nums">
                {controls.brightnessSupported && controls.brightnessPercent !== null
                  ? `${controls.brightnessPercent}%`
                  : "N/A"}
              </span>
            </div>

            {/* Sound Volume Row */}
            <div className="flex items-center gap-2.5">
              <motion.button
                type="button"
                whileTap={{ scale: 0.95 }}
                onClick={handleToggleMute}
                title={controls.isMuted ? "Unmute Sound" : "Mute Sound"}
                className="ui-transition flex w-[84px] shrink-0 items-center gap-2 text-left text-[13.5px] font-medium text-[#CBD5E1] hover:text-[#F8FAFC]"
              >
                {controls.isMuted ? (
                  <IconVolumeMute active className="h-[18px] w-[18px] shrink-0 text-[#F87171]" />
                ) : (
                  <IconVolumeHigh active className="h-[18px] w-[18px] shrink-0 text-[#8B9DFF]" />
                )}
                <span>Sound</span>
              </motion.button>

              <div className="min-w-0 flex-1">
                <OledSlider
                  value={controls.isMuted ? 0 : controls.volumePercent}
                  onChange={handleVolumeChange}
                  ariaLabel="Master Volume"
                  accentClass={controls.isMuted ? "bg-[#646B78]" : "bg-[#8B9DFF]"}
                />
              </div>

              <div className="flex w-[56px] shrink-0 items-center justify-end gap-0.5">
                <span className="text-[13.5px] font-semibold text-[#F8FAFC] tabular-nums">
                  {controls.isMuted ? "Mute" : `${controls.volumePercent}%`}
                </span>
                <motion.button
                  type="button"
                  whileTap={{ scale: 0.95 }}
                  onClick={() => onChangeSubView("sound")}
                  title="Sound Output & App Volume Mixer"
                  aria-label="Open Sound Output and App Mixer"
                  className="ui-transition flex h-6 w-4.5 shrink-0 items-center justify-center rounded-[6px] text-[#949BA8] hover:bg-white/[0.06] hover:text-[#F8FAFC]"
                >
                  <IconChevronRight className="h-3.5 w-3.5" />
                </motion.button>
              </div>
            </div>
          </div>

          {(wifiNotice || btNotice) && (
            <p className="mt-2.5 border-t border-white/[0.065] pt-2 text-[12px] text-[#FBBF24]">
              {wifiNotice ?? btNotice}
            </p>
          )}
        </div>
      )}

      {subView === "sound" && (
        <div>
          <div className="mb-2.5 flex items-center justify-between gap-2">
            <div className="flex items-center gap-1.5">
              <motion.button
                type="button"
                whileTap={{ scale: 0.95 }}
                onClick={() => onChangeSubView("main")}
                aria-label="Back to Control Center"
                title="Back"
                className="ui-transition flex h-7 w-7 items-center justify-center rounded-[8px] text-[#949BA8] hover:bg-white/[0.06] hover:text-[#F8FAFC]"
              >
                <IconArrowLeft className="h-4 w-4" />
              </motion.button>
              <span className="text-[14px] font-semibold tracking-[-0.015em] text-[#F8FAFC]">
                Sound Mixer
              </span>
            </div>

            <div className="flex items-center gap-2">
              <span className="text-[12.5px] font-medium text-[#949BA8] tabular-nums">
                {controls.isMuted ? "Muted" : `${controls.volumePercent}%`}
              </span>
              <motion.button
                type="button"
                whileTap={{ scale: 0.95 }}
                onClick={() => {
                  onRefreshControls?.();
                  loadSoundPanel();
                }}
                disabled={loadingSound}
                title="Refresh audio devices & apps"
                aria-label="Refresh audio devices and apps"
                className="ui-transition flex h-7 w-7 items-center justify-center rounded-[8px] text-[#949BA8] hover:bg-white/[0.06] hover:text-[#F8FAFC] disabled:opacity-40"
              >
                <IconRefresh className={`h-4 w-4 ${loadingSound ? "animate-spin" : ""}`} />
              </motion.button>
            </div>
          </div>

          {/* Flat Output Devices List */}
          <div className="border-t border-white/[0.065] pt-2.5 pb-2">
            <p className="section-label mb-1.5">Output device</p>
            {audioDevices.length === 0 ? (
              <p className="py-2 text-[12.5px] text-[#949BA8]">
                {loadingSound ? "Loading output devices..." : "No active output devices"}
              </p>
            ) : (
              <div className="pill-scroll max-h-[108px] divide-y divide-white/[0.05] overflow-y-auto pr-0.5">
                {audioDevices.map((dev) => (
                  <motion.button
                    key={dev.id}
                    type="button"
                    whileTap={{ scale: 0.97 }}
                    onClick={() => handleSelectAudioDevice(dev.id)}
                    className={`ui-transition relative flex w-full items-center justify-between gap-2 rounded-[10px] py-2 pr-2 pl-3.5 text-left ${
                      dev.isDefault
                        ? "surface-selected text-[#F8FAFC]"
                        : "text-[#CBD5E1] hover:bg-white/[0.055] hover:text-[#F8FAFC]"
                    }`}
                  >
                    {dev.isDefault && (
                      <motion.span
                        layoutId="sound-output-active-bar"
                        transition={springs.indicatorTransition}
                        aria-hidden="true"
                        className="active-indicator-v absolute top-2 bottom-2 left-1"
                      />
                    )}
                    <div className="flex min-w-0 flex-1 items-center gap-2">
                      {dev.name.toLowerCase().includes("head") ||
                      dev.name.toLowerCase().includes("buds") ||
                      dev.name.toLowerCase().includes("pods") ? (
                        <IconHeadphones
                          active={dev.isDefault}
                          className={`h-[18px] w-[18px] shrink-0 ${
                            dev.isDefault ? "text-[#F8FAFC]" : "text-[#949BA8]"
                          }`}
                        />
                      ) : (
                        <IconSpeaker
                          active={dev.isDefault}
                          className={`h-[18px] w-[18px] shrink-0 ${
                            dev.isDefault ? "text-[#F8FAFC]" : "text-[#949BA8]"
                          }`}
                        />
                      )}
                      <span className="truncate text-[13.5px] font-medium">{dev.name}</span>
                    </div>
                    {dev.isDefault && (
                      <IconCheck className="h-4 w-4 shrink-0 text-[#8B9DFF]" />
                    )}
                  </motion.button>
                ))}
              </div>
            )}
          </div>

          {/* Flat Per-App Volume Mixer */}
          <div className="border-t border-white/[0.065] pt-2.5">
            <p className="section-label mb-1.5">App volume</p>
            {audioSessions.length === 0 ? (
              <p className="py-3 text-center text-[12.5px] text-[#949BA8]">
                {loadingSound ? "Reading audio sessions..." : "No active app audio streams"}
              </p>
            ) : (
              <div className="pill-scroll max-h-[146px] divide-y divide-white/[0.05] overflow-y-auto pr-0.5">
                {audioSessions.map((sess) => (
                  <div key={sess.sessionId} className="group py-2">
                    <div className="mb-1.5 flex items-center justify-between gap-2">
                      <div className="flex min-w-0 flex-1 items-center gap-2">
                        {sess.iconBase64 ? (
                          <img
                            src={sess.iconBase64}
                            alt=""
                            width={16}
                            height={16}
                            draggable={false}
                            className="h-4 w-4 shrink-0 object-contain"
                          />
                        ) : (
                          <IconSpeaker className="h-4 w-4 shrink-0 text-[#949BA8]" />
                        )}
                        <span className="truncate text-[13.5px] font-medium text-[#F8FAFC]">
                          {sess.name}
                        </span>
                      </div>

                      <div className="flex shrink-0 items-center gap-1.5">
                        <span className="text-[12.5px] font-medium text-[#CBD5E1] tabular-nums">
                          {sess.isMuted ? "Muted" : `${sess.volumePercent}%`}
                        </span>
                        <motion.button
                          type="button"
                          whileTap={{ scale: 0.95 }}
                          onClick={() =>
                            handleSessionMuteToggle(sess.sessionId, sess.isMuted)
                          }
                          aria-label={`Mute ${sess.name}`}
                          className={`ui-transition flex h-6 w-6 items-center justify-center rounded-[8px] hover:bg-white/[0.08] ${
                            sess.isMuted
                              ? "text-[#F87171] opacity-100"
                              : "text-[#949BA8] opacity-0 group-hover:opacity-100 group-focus-within:opacity-100 hover:text-[#F8FAFC] focus-visible:opacity-100"
                          }`}
                        >
                          {sess.isMuted ? (
                            <IconVolumeMute className="h-3.5 w-3.5" />
                          ) : (
                            <IconVolumeHigh className="h-3.5 w-3.5" />
                          )}
                        </motion.button>
                      </div>
                    </div>

                    <OledSlider
                      compact
                      value={sess.isMuted ? 0 : sess.volumePercent}
                      onChange={(next) =>
                        handleSessionVolumeChange(sess.sessionId, next)
                      }
                      ariaLabel={`${sess.name} Volume`}
                      accentClass={sess.isMuted ? "bg-[#646B78]" : "bg-[#8B9DFF]"}
                    />
                  </div>
                ))}
              </div>
            )}
          </div>

          {soundNotice && (
            <p className="mt-1.5 text-[12px] text-[#FBBF24]">{soundNotice}</p>
          )}

          <div className="mt-2.5 flex items-center justify-between border-t border-white/[0.065] pt-2.5">
            <span className="text-[12px] text-[#949BA8] tabular-nums">
              {audioSessions.length} active {audioSessions.length === 1 ? "app" : "apps"}
            </span>
            <button
              type="button"
              onClick={() => openSettings("ms-settings:sound")}
              className="ui-transition flex items-center gap-1 text-[12px] text-[#949BA8] hover:text-[#F8FAFC]"
            >
              <span>Windows Sound Settings</span>
              <IconExternalLink className="h-3.5 w-3.5" />
            </button>
          </div>
        </div>
      )}

      {subView === "wifi" && (
        <div>
          <div className="mb-2.5 flex items-center justify-between gap-2">
            <div className="flex items-center gap-1.5">
              <motion.button
                type="button"
                whileTap={{ scale: 0.95 }}
                onClick={() => onChangeSubView("main")}
                aria-label="Back to Control Center"
                title="Back"
                className="ui-transition flex h-7 w-7 items-center justify-center rounded-[8px] text-[#949BA8] hover:bg-white/[0.06] hover:text-[#F8FAFC]"
              >
                <IconArrowLeft className="h-4 w-4" />
              </motion.button>
              <span className="text-[14px] font-semibold tracking-[-0.015em] text-[#F8FAFC]">
                Wi-Fi
              </span>
            </div>

            <div className="flex items-center gap-2">
              <motion.button
                type="button"
                whileTap={{ scale: 0.95 }}
                onClick={() => loadWifiList(true)}
                disabled={loadingWifi || !controls.wifiEnabled}
                title="Refresh Wi-Fi list"
                aria-label="Refresh Wi-Fi list"
                className="ui-transition flex h-7 w-7 items-center justify-center rounded-[8px] text-[#949BA8] hover:bg-white/[0.06] hover:text-[#F8FAFC] disabled:opacity-40"
              >
                <IconRefresh className={`h-4 w-4 ${loadingWifi ? "animate-spin" : ""}`} />
              </motion.button>
              <PillSwitch
                checked={controls.wifiEnabled}
                onToggle={handleToggleWifi}
                ariaLabel="Toggle Wi-Fi"
              />
            </div>
          </div>

          {!controls.wifiEnabled ? (
            <div className="border-t border-white/[0.065] py-5 text-center">
              <IconWifiOff className="mx-auto mb-2 h-6 w-6 text-[#949BA8]" />
              <p className="text-[13.5px] font-medium text-[#F8FAFC]">Wi-Fi is off</p>
              <motion.button
                type="button"
                whileTap={{ scale: 0.95 }}
                onClick={handleToggleWifi}
                className="oled-interactive mt-3 rounded-[10px] px-3.5 py-1.5 text-[12.5px] font-medium text-[#F8FAFC]"
              >
                Turn On Wi-Fi
              </motion.button>
            </div>
          ) : (
            <div className="pill-scroll flex max-h-[196px] flex-col divide-y divide-white/[0.05] overflow-y-auto border-t border-white/[0.065] pr-0.5">
              {loadingWifi && wifiNetworks.length === 0 ? (
                <p className="py-5 text-center text-[13px] text-[#949BA8]">
                  Scanning nearby networks...
                </p>
              ) : wifiNetworks.length === 0 ? (
                <p className="py-5 text-center text-[13px] text-[#949BA8]">
                  No Wi-Fi networks detected
                </p>
              ) : (
                wifiNetworks.map((net) => {
                  const isBusy = connectingSsid === net.ssid;
                  return (
                    <div
                      key={net.ssid}
                      className={`group ui-transition relative flex items-center justify-between gap-2 rounded-[10px] py-2 pr-2 pl-3.5 ${
                        net.isConnected
                          ? "surface-selected"
                          : "hover:bg-white/[0.055]"
                      }`}
                    >
                      {net.isConnected && (
                        <motion.span
                          layoutId="wifi-active-row-bar"
                          transition={springs.indicatorTransition}
                          aria-hidden="true"
                          className="active-indicator-v absolute top-2 bottom-2 left-1"
                        />
                      )}
                      <button
                        type="button"
                        disabled={isBusy}
                        onClick={() =>
                          net.isConnected
                            ? handleDisconnectWifi()
                            : handleConnectWifi(net)
                        }
                        className="flex min-w-0 flex-1 items-center gap-2.5 text-left"
                      >
                        <IconWifi
                          active={net.isConnected}
                          className={`h-[18px] w-[18px] shrink-0 ${
                            net.isConnected
                              ? "text-[#F8FAFC]"
                              : net.signalQuality >= 60
                                ? "text-[#CBD5E1]"
                                : "text-[#949BA8]"
                          }`}
                        />
                        <div className="min-w-0 flex-1">
                          <div className="flex items-center gap-1.5">
                            <span
                              className={`truncate text-[13.5px] font-medium ${
                                net.isConnected ? "text-[#F8FAFC]" : "text-[#CBD5E1]"
                              }`}
                            >
                              {net.ssid}
                            </span>
                            {net.isSecured && (
                              <IconLock className="h-3 w-3 shrink-0 text-[#949BA8]" />
                            )}
                          </div>
                          <p className="text-[12px] text-[#949BA8] tabular-nums">
                            {net.securityLabel} · {net.signalQuality}%
                            {net.hasProfile && !net.isConnected ? " · Saved" : ""}
                          </p>
                        </div>
                      </button>

                      {net.isConnected ? (
                        <motion.button
                          type="button"
                          whileTap={{ scale: 0.95 }}
                          onClick={handleDisconnectWifi}
                          title="Disconnect Wi-Fi"
                          className="ui-transition shrink-0 rounded-[8px] px-2.5 py-1 text-[12px] font-medium text-[#34D399] hover:bg-[#F87171]/12 hover:text-[#F87171]"
                        >
                          Connected
                        </motion.button>
                      ) : (
                        <motion.button
                          type="button"
                          whileTap={{ scale: 0.95 }}
                          disabled={isBusy}
                          onClick={() => handleConnectWifi(net)}
                          className="oled-interactive shrink-0 rounded-[8px] px-2.5 py-1 text-[12px] font-medium text-[#F8FAFC] opacity-0 group-hover:opacity-100 group-focus-within:opacity-100 focus-visible:opacity-100 disabled:opacity-45"
                        >
                          {isBusy ? "..." : "Connect"}
                        </motion.button>
                      )}
                    </div>
                  );
                })
              )}
            </div>
          )}

          {wifiNotice && (
            <p className="mt-1.5 text-[12px] text-[#FBBF24]">{wifiNotice}</p>
          )}

          <div className="mt-2.5 flex items-center justify-between border-t border-white/[0.065] pt-2.5">
            <span className="text-[12px] text-[#949BA8] tabular-nums">
              {wifiNetworks.length > 0 ? `${wifiNetworks.length} networks` : "WLAN"}
            </span>
            <button
              type="button"
              onClick={() => openSettings("ms-settings:network-wifi")}
              className="ui-transition flex items-center gap-1 text-[12px] text-[#949BA8] hover:text-[#F8FAFC]"
            >
              <span>More Settings</span>
              <IconExternalLink className="h-3.5 w-3.5" />
            </button>
          </div>
        </div>
      )}

      {subView === "bluetooth" && (
        <div>
          <div className="mb-2.5 flex items-center justify-between gap-2">
            <div className="flex items-center gap-1.5">
              <motion.button
                type="button"
                whileTap={{ scale: 0.95 }}
                onClick={() => onChangeSubView("main")}
                aria-label="Back to Control Center"
                title="Back"
                className="ui-transition flex h-7 w-7 items-center justify-center rounded-[8px] text-[#949BA8] hover:bg-white/[0.06] hover:text-[#F8FAFC]"
              >
                <IconArrowLeft className="h-4 w-4" />
              </motion.button>
              <span className="text-[14px] font-semibold tracking-[-0.015em] text-[#F8FAFC]">
                Bluetooth
              </span>
            </div>

            <div className="flex items-center gap-2">
              <motion.button
                type="button"
                whileTap={{ scale: 0.95 }}
                onClick={loadBluetoothList}
                disabled={loadingBt || !controls.bluetoothEnabled}
                title="Refresh Bluetooth devices"
                aria-label="Refresh Bluetooth devices"
                className="ui-transition flex h-7 w-7 items-center justify-center rounded-[8px] text-[#949BA8] hover:bg-white/[0.06] hover:text-[#F8FAFC] disabled:opacity-40"
              >
                <IconRefresh className={`h-4 w-4 ${loadingBt ? "animate-spin" : ""}`} />
              </motion.button>
              <PillSwitch
                checked={controls.bluetoothEnabled}
                onToggle={handleToggleBluetooth}
                ariaLabel="Toggle Bluetooth"
              />
            </div>
          </div>

          {!controls.bluetoothEnabled ? (
            <div className="border-t border-white/[0.065] py-5 text-center">
              <IconBluetoothOff className="mx-auto mb-2 h-6 w-6 text-[#949BA8]" />
              <p className="text-[13.5px] font-medium text-[#F8FAFC]">
                Bluetooth is off
              </p>
              <motion.button
                type="button"
                whileTap={{ scale: 0.95 }}
                onClick={handleToggleBluetooth}
                className="oled-interactive mt-3 rounded-[10px] px-3.5 py-1.5 text-[12.5px] font-medium text-[#F8FAFC]"
              >
                Turn On Bluetooth
              </motion.button>
            </div>
          ) : (
            <div className="pill-scroll flex max-h-[196px] flex-col divide-y divide-white/[0.05] overflow-y-auto border-t border-white/[0.065] pr-0.5">
              {loadingBt && btDevices.length === 0 ? (
                <p className="py-5 text-center text-[13px] text-[#949BA8]">
                  Loading paired devices...
                </p>
              ) : btDevices.length === 0 ? (
                <p className="py-5 text-center text-[13px] text-[#949BA8]">
                  No paired Bluetooth devices
                </p>
              ) : (
                btDevices.map((dev) => (
                  <div
                    key={dev.id}
                    className={`relative flex items-center justify-between gap-2 rounded-[10px] py-2 pr-2 pl-3.5 ${
                      dev.isConnected ? "surface-selected" : ""
                    }`}
                  >
                    {dev.isConnected && (
                      <span
                        aria-hidden="true"
                        className="active-indicator-v absolute top-2 bottom-2 left-1"
                      />
                    )}
                    <div className="flex min-w-0 flex-1 items-center gap-2.5">
                      <BtDeviceKindGlyph
                        kind={dev.deviceKind}
                        isConnected={dev.isConnected}
                      />
                      <div className="min-w-0">
                        <p
                          className={`truncate text-[13.5px] font-medium ${
                            dev.isConnected ? "text-[#F8FAFC]" : "text-[#CBD5E1]"
                          }`}
                        >
                          {dev.name}
                        </p>
                        <p className="text-[12px] text-[#949BA8] tabular-nums">
                          {formatBtKindLabel(dev.deviceKind)}
                          {dev.batteryPercent !== null ? ` · ${dev.batteryPercent}%` : ""}
                        </p>
                      </div>
                    </div>

                    <span className="flex shrink-0 items-center gap-1.5 text-[12px] font-medium">
                      {dev.isConnected && (
                        <span
                          aria-hidden="true"
                          className="h-1.5 w-1.5 rounded-full bg-[#34D399]"
                        />
                      )}
                      <span className={dev.isConnected ? "text-[#F8FAFC]" : "text-[#949BA8]"}>
                        {dev.isConnected ? "Connected" : "Paired"}
                      </span>
                    </span>
                  </div>
                ))
              )}
            </div>
          )}

          {btNotice && (
            <p className="mt-1.5 text-[12px] text-[#FBBF24]">{btNotice}</p>
          )}

          <div className="mt-2.5 flex items-center justify-between border-t border-white/[0.065] pt-2.5">
            <span className="text-[12px] text-[#949BA8] tabular-nums">
              {btDevices.filter((d) => d.isConnected).length} connected
            </span>
            <button
              type="button"
              onClick={() => openSettings("ms-settings:bluetooth")}
              className="ui-transition flex items-center gap-1 text-[12px] text-[#949BA8] hover:text-[#F8FAFC]"
            >
              <span>More Settings</span>
              <IconExternalLink className="h-3.5 w-3.5" />
            </button>
          </div>
        </div>
      )}

      {subView === "shell" && (
        <div>
          <div className="mb-2.5 flex items-center justify-between gap-2">
            <div className="flex items-center gap-1.5">
              <motion.button
                type="button"
                whileTap={{ scale: 0.95 }}
                onClick={() => onChangeSubView("main")}
                aria-label="Back to Control Center"
                title="Back"
                className="ui-transition flex h-7 w-7 items-center justify-center rounded-[8px] text-[#949BA8] hover:bg-white/[0.06] hover:text-[#F8FAFC]"
              >
                <IconArrowLeft className="h-4 w-4" />
              </motion.button>
              <span className="text-[14px] font-semibold tracking-[-0.015em] text-[#F8FAFC]">
                Shell Settings
              </span>
            </div>
            <span className="text-[12px] font-medium text-[#949BA8]">
              {taskbarSettings.hideTaskbar ? "Taskbar Hidden" : "Taskbar Visible"}
            </span>
          </div>

          {/* Minimalist Underline Tab Navigation */}
          <div
            role="tablist"
            aria-label="Settings Categories"
            className="mb-2.5 grid grid-cols-2 border-b border-white/[0.065]"
          >
            {(
              [
                { id: "general", label: "General", Icon: IconSettings },
                { id: "customization", label: "Customization", Icon: IconSliders },
              ] as const
            ).map(({ id, label, Icon }) => {
              const active = shellTab === id;
              return (
                <motion.button
                  key={id}
                  type="button"
                  role="tab"
                  whileTap={{ scale: 0.95 }}
                  aria-selected={active}
                  onClick={() => setShellTab(id)}
                  className={`ui-transition relative flex items-center justify-center gap-1.5 py-2 text-[13.5px] font-medium ${
                    active ? "text-[#F8FAFC]" : "text-[#949BA8] hover:text-[#CBD5E1]"
                  }`}
                >
                  <Icon active={active} className="h-4 w-4" />
                  <span>{label}</span>
                  {active && (
                    <motion.span
                      layoutId="shell-settings-subtab-pill"
                      transition={springs.indicatorTransition}
                      className="active-indicator-h absolute inset-x-6 bottom-0"
                    />
                  )}
                </motion.button>
              );
            })}
          </div>

          <AnimatePresence mode="wait" initial={false}>
            {shellTab === "general" ? (
              <motion.div
                key="shell-tab-general"
                initial={{ opacity: 0, scale: 0.97, y: 3 }}
                animate={{ opacity: 1, scale: 1, y: 0 }}
                exit={{ opacity: 0, scale: 0.98, y: 2 }}
                transition={springs.contentTransition}
                className="pill-scroll max-h-[346px] divide-y divide-white/[0.065] overflow-y-auto pr-0.5"
              >
                <div className="flex items-center justify-between gap-2.5 py-2.5">
                  <div className="min-w-0">
                    <p className="text-[13.5px] font-medium text-[#F8FAFC]">
                      Hide Windows Taskbar
                    </p>
                    <p className="text-[12px] text-[#949BA8]">
                      Multi-monitor replacement
                    </p>
                  </div>
                  <PillSwitch
                    checked={taskbarSettings.hideTaskbar}
                    ariaLabel="Hide Windows Taskbar"
                    onToggle={() =>
                      onUpdateTaskbarSettings({
                        ...taskbarSettings,
                        hideTaskbar: !taskbarSettings.hideTaskbar,
                      })
                    }
                  />
                </div>

                <div className="flex items-center justify-between gap-2.5 py-2.5">
                  <div className="min-w-0">
                    <p className="text-[13.5px] font-medium text-[#F8FAFC]">
                      Custom Win Search &amp; Alt+Tab
                    </p>
                    <p className="text-[12px] text-[#949BA8]">
                      Keyboard hook overlays
                    </p>
                  </div>
                  <PillSwitch
                    checked={taskbarSettings.enableCustomHooks}
                    ariaLabel="Custom Win Search and Alt+Tab"
                    onToggle={() =>
                      onUpdateTaskbarSettings({
                        ...taskbarSettings,
                        enableCustomHooks: !taskbarSettings.enableCustomHooks,
                      })
                    }
                  />
                </div>

                <div className="flex items-center justify-between gap-2.5 py-2.5">
                  <div className="min-w-0">
                    <p className="text-[13.5px] font-medium text-[#F8FAFC]">
                      Launch at Windows Startup
                    </p>
                    <p className="text-[12px] text-[#949BA8]">
                      Auto-start on sign-in
                    </p>
                  </div>
                  <PillSwitch
                    checked={autostartEnabled}
                    ariaLabel="Launch at Windows Startup"
                    onToggle={handleToggleAutostart}
                  />
                </div>

                <div className="py-2.5">
                  <p className="mb-2 text-[13.5px] font-medium text-[#F8FAFC]">
                    Maximized Taskbar Mode
                  </p>
                  <SegmentedPills
                    ariaLabel="Maximized Taskbar Mode"
                    indicatorTransition={springs.indicatorTransition}
                    options={MAXIMIZED_BEHAVIOR_OPTIONS.map((opt) => ({
                      value: opt.value as MaximizedDockBehavior,
                      label: opt.label,
                    }))}
                    value={taskbarSettings.maximizedBehavior}
                    onChange={(maximizedBehavior) =>
                      onUpdateTaskbarSettings({
                        ...taskbarSettings,
                        maximizedBehavior,
                      })
                    }
                  />
                  <p className="mt-2 text-[12px] leading-snug text-[#949BA8]">
                    {describeMaximizedBehavior(taskbarSettings.maximizedBehavior)}
                  </p>
                </div>

                <div className="py-2.5">
                  <div className="mb-2 flex items-center justify-between gap-2">
                    <p className="text-[13.5px] font-medium text-[#F8FAFC]">
                      Weather Location
                    </p>
                    <span className="text-[12px] text-[#949BA8]">
                      {customization.weatherLocationMode === "manual"
                        ? customization.weatherManualCity.trim()
                          ? "Manual"
                          : "City needed"
                        : "Auto"}
                    </span>
                  </div>
                  <SegmentedPills
                    ariaLabel="Weather Location Mode"
                    indicatorTransition={springs.indicatorTransition}
                    options={WEATHER_LOCATION_MODE_OPTIONS}
                    value={customization.weatherLocationMode}
                    onChange={handleWeatherLocationModeChange}
                  />
                  <p className="mt-2 text-[12px] leading-snug text-[#949BA8]">
                    {customization.weatherLocationMode === "manual"
                      ? "Queries Open-Meteo by city only; skips location lookup."
                      : "Uses Windows Location / IP lookup and reverse geocoding."}
                  </p>

                  {customization.weatherLocationMode === "manual" && (
                    <form
                      onSubmit={(e) => {
                        void handleApplyManualWeatherCity(e);
                      }}
                      className="mt-2.5 space-y-1.5"
                    >
                      <div className="flex items-center gap-1.5">
                        <label htmlFor="shell-weather-manual-city" className="sr-only">
                          Manual weather city
                        </label>
                        <input
                          id="shell-weather-manual-city"
                          type="text"
                          value={manualCityDraft}
                          onChange={(e) => {
                            setManualCityDraft(e.target.value);
                            if (weatherCityNotice) setWeatherCityNotice(null);
                          }}
                          placeholder="Enter city (e.g. Bandung)"
                          className="recessed-well h-8 min-w-0 flex-1 rounded-full px-3 text-[13px] font-medium text-[#F8FAFC] outline-none placeholder:text-[#646B78] focus-visible:ring-1 focus-visible:ring-[#8B9DFF]/70"
                        />
                        <motion.button
                          type="submit"
                          whileTap={{ scale: 0.95 }}
                          disabled={savingWeatherCity || manualCityDraft.trim().length === 0}
                          className="oled-interactive h-8 shrink-0 rounded-full px-3 text-[12.5px] font-medium text-[#F8FAFC] disabled:opacity-40"
                        >
                          {savingWeatherCity ? "..." : "Apply"}
                        </motion.button>
                      </div>
                      {weatherCityNotice ? (
                        <p
                          className={`text-[12px] ${
                            weatherCityNotice.tone === "error"
                              ? "text-[#F87171]"
                              : "text-[#34D399]"
                          }`}
                        >
                          {weatherCityNotice.text}
                        </p>
                      ) : customization.weatherManualCity.trim().length === 0 ? (
                        <p className="text-[12px] text-[#FBBF24]">
                          Enter a city name to fetch manual weather.
                        </p>
                      ) : null}
                    </form>
                  )}
                </div>

                {autostartNotice && (
                  <p className="py-2 text-[12px] text-[#FBBF24]">
                    {autostartNotice}
                  </p>
                )}

                <div className="space-y-2.5 pt-2.5">
                  <div className="flex items-center justify-between text-[12px] text-[#949BA8]">
                    <span>Emergency Restore</span>
                    <kbd className="recessed-well rounded-[6px] px-2 py-0.5 font-mono text-[11px] text-[#CBD5E1]">
                      Ctrl + Alt + Shift + R
                    </kbd>
                  </div>

                  <motion.button
                    type="button"
                    whileTap={{ scale: 0.96 }}
                    onClick={onQuitLimzShell}
                    className="oled-interactive flex w-full items-center justify-center gap-2 rounded-[10px] px-3 py-2 text-[13px] font-medium text-[#F87171] hover:bg-[#F87171]/12"
                  >
                    <IconPower className="h-4 w-4" />
                    <span>Restore Taskbar &amp; Quit LimzShell</span>
                  </motion.button>
                </div>
              </motion.div>
            ) : (
              <motion.div
                key="shell-tab-customization"
                initial={{ opacity: 0, scale: 0.97, y: 3 }}
                animate={{ opacity: 1, scale: 1, y: 0 }}
                exit={{ opacity: 0, scale: 0.98, y: 2 }}
                transition={springs.contentTransition}
                className="pill-scroll max-h-[346px] divide-y divide-white/[0.065] overflow-y-auto pr-1"
              >
                <div className="space-y-2.5 pb-3">
                  <p className="section-label">Appearance &amp; sizing</p>

                  <div>
                    <div className="mb-1.5 flex items-center justify-between">
                      <span className="text-[13.5px] font-medium text-[#CBD5E1]">
                        Top Pill Size
                      </span>
                      <span className="text-[12px] text-[#949BA8] capitalize">
                        {customization.topPillSize}
                      </span>
                    </div>
                    <SegmentedPills
                      ariaLabel="Top Pill Size"
                      indicatorTransition={springs.indicatorTransition}
                      options={SIZE_PRESET_OPTIONS}
                      value={customization.topPillSize}
                      onChange={(topPillSize) => onUpdateCustomization({ topPillSize })}
                    />
                  </div>

                  <div>
                    <div className="mb-1.5 flex items-center justify-between">
                      <span className="text-[13.5px] font-medium text-[#CBD5E1]">
                        Bottom Dock Size
                      </span>
                      <span className="text-[12px] text-[#949BA8] capitalize">
                        {customization.bottomDockSize}
                      </span>
                    </div>
                    <SegmentedPills
                      ariaLabel="Bottom Dock Size"
                      indicatorTransition={springs.indicatorTransition}
                      options={SIZE_PRESET_OPTIONS}
                      value={customization.bottomDockSize}
                      onChange={(bottomDockSize) =>
                        onUpdateCustomization({ bottomDockSize })
                      }
                    />
                  </div>

                  <div className="flex items-center justify-between gap-2 pt-0.5">
                    <span className="text-[13.5px] font-medium text-[#CBD5E1]">
                      Show Battery in Idle Pill
                    </span>
                    <PillSwitch
                      checked={customization.showIdleBattery}
                      ariaLabel="Show Battery in Idle Pill"
                      onToggle={() =>
                        onUpdateCustomization({
                          showIdleBattery: !customization.showIdleBattery,
                        })
                      }
                    />
                  </div>
                </div>

                <div className="space-y-2.5 py-3">
                  <p className="section-label">Fullscreen &amp; edge behavior</p>

                  <div>
                    <p className="mb-1.5 text-[13.5px] font-medium text-[#CBD5E1]">
                      Edge Indicator Line
                    </p>
                    <SegmentedPills
                      ariaLabel="Edge Indicator Mode"
                      indicatorTransition={springs.indicatorTransition}
                      options={EDGE_INDICATOR_OPTIONS}
                      value={customization.edgeIndicatorMode}
                      onChange={(edgeIndicatorMode) =>
                        onUpdateCustomization({ edgeIndicatorMode })
                      }
                    />
                  </div>

                  <div className="flex items-center justify-between gap-2">
                    <span className="text-[13.5px] font-medium text-[#CBD5E1]">
                      Auto-Hide Pill in Fullscreen
                    </span>
                    <PillSwitch
                      checked={customization.autoHidePillInFullscreen}
                      ariaLabel="Auto-Hide Top Pill in Fullscreen"
                      onToggle={() =>
                        onUpdateCustomization({
                          autoHidePillInFullscreen:
                            !customization.autoHidePillInFullscreen,
                        })
                      }
                    />
                  </div>

                  <div className="flex items-center justify-between gap-2">
                    <span className="text-[13.5px] font-medium text-[#CBD5E1]">
                      Cursor Edge Peek
                    </span>
                    <PillSwitch
                      checked={customization.cursorEdgePeekEnabled}
                      ariaLabel="Cursor Edge Peek"
                      onToggle={() =>
                        onUpdateCustomization({
                          cursorEdgePeekEnabled: !customization.cursorEdgePeekEnabled,
                        })
                      }
                    />
                  </div>

                  <div>
                    <p className="mb-1.5 text-[12.5px] font-medium text-[#949BA8]">
                      Edge Peek Delay
                    </p>
                    <SegmentedPills
                      ariaLabel="Edge Peek Delay"
                      indicatorTransition={springs.indicatorTransition}
                      options={PEEK_DELAY_OPTIONS}
                      value={customization.cursorPeekDelayMs}
                      disabled={!customization.cursorEdgePeekEnabled}
                      onChange={(cursorPeekDelayMs) =>
                        onUpdateCustomization({ cursorPeekDelayMs })
                      }
                    />
                  </div>
                </div>

                <div className="space-y-2.5 py-3">
                  <p className="section-label">Top Pill alerts &amp; HUD</p>

                  <div className="flex items-center justify-between gap-2">
                    <span className="text-[13.5px] font-medium text-[#CBD5E1]">
                      Expand Incoming Notifications
                    </span>
                    <PillSwitch
                      checked={customization.notificationExpandEnabled}
                      ariaLabel="Expand Incoming Notifications"
                      onToggle={() =>
                        onUpdateCustomization({
                          notificationExpandEnabled:
                            !customization.notificationExpandEnabled,
                        })
                      }
                    />
                  </div>

                  <div>
                    <p className="mb-1.5 text-[12.5px] font-medium text-[#949BA8]">
                      Banner Duration
                    </p>
                    <SegmentedPills
                      ariaLabel="Notification Banner Duration"
                      indicatorTransition={springs.indicatorTransition}
                      options={BANNER_DURATION_OPTIONS}
                      value={customization.notificationBannerDurationMs}
                      disabled={!customization.notificationExpandEnabled}
                      onChange={(notificationBannerDurationMs) =>
                        onUpdateCustomization({ notificationBannerDurationMs })
                      }
                    />
                  </div>

                  <div className="flex items-center justify-between gap-2">
                    <span className="text-[13.5px] font-medium text-[#CBD5E1]">
                      Suppress Windows Toast Popups
                    </span>
                    <PillSwitch
                      checked={customization.suppressNativeToasts}
                      ariaLabel="Suppress Windows Toast Popups"
                      onToggle={() =>
                        onUpdateCustomization({
                          suppressNativeToasts: !customization.suppressNativeToasts,
                        })
                      }
                    />
                  </div>

                  <div className="flex items-center justify-between gap-2">
                    <span className="text-[13.5px] font-medium text-[#CBD5E1]">
                      Volume &amp; Brightness HUD
                    </span>
                    <PillSwitch
                      checked={customization.hardwareHudEnabled}
                      ariaLabel="Volume and Brightness HUD"
                      onToggle={() =>
                        onUpdateCustomization({
                          hardwareHudEnabled: !customization.hardwareHudEnabled,
                        })
                      }
                    />
                  </div>
                </div>

                <div className="space-y-2.5 py-3">
                  <p className="section-label">Pomodoro chime &amp; motion</p>

                  <div className="flex items-center justify-between gap-2">
                    <span className="text-[13.5px] font-medium text-[#CBD5E1]">
                      Pomodoro Completion Chime
                    </span>
                    <PillSwitch
                      checked={customization.pomodoroChimeEnabled}
                      ariaLabel="Pomodoro Completion Chime"
                      onToggle={() =>
                        onUpdateCustomization({
                          pomodoroChimeEnabled: !customization.pomodoroChimeEnabled,
                        })
                      }
                    />
                  </div>

                  <div>
                    <div className="mb-1.5 flex items-center justify-between gap-2">
                      <span className="text-[12.5px] font-medium text-[#949BA8]">
                        Chime Volume
                      </span>
                      <motion.button
                        type="button"
                        whileTap={{ scale: 0.95 }}
                        onClick={onTestPomodoroChime}
                        className="ui-transition flex items-center gap-1 rounded-[8px] px-2 py-0.5 text-[12px] font-medium text-[#CBD5E1] hover:bg-white/[0.06] hover:text-[#F8FAFC]"
                      >
                        <IconBellRing active className="h-3.5 w-3.5 text-[#34D399]" />
                        <span>Test Chime</span>
                      </motion.button>
                    </div>
                    <SegmentedPills
                      ariaLabel="Pomodoro Chime Volume"
                      indicatorTransition={springs.indicatorTransition}
                      options={CHIME_VOLUME_OPTIONS}
                      value={customization.pomodoroChimeVolume}
                      disabled={!customization.pomodoroChimeEnabled}
                      onChange={(pomodoroChimeVolume) =>
                        onUpdateCustomization({ pomodoroChimeVolume })
                      }
                    />
                  </div>

                  <div>
                    <p className="mb-1.5 text-[13.5px] font-medium text-[#CBD5E1]">
                      Motion Feel
                    </p>
                    <SegmentedPills
                      ariaLabel="Motion Feel"
                      indicatorTransition={springs.indicatorTransition}
                      options={ANIMATION_STYLE_OPTIONS}
                      value={customization.animationStyle}
                      onChange={(animationStyle) =>
                        onUpdateCustomization({ animationStyle })
                      }
                    />
                  </div>
                </div>

                <div className="pt-3">
                  <motion.button
                    type="button"
                    whileTap={{ scale: 0.96 }}
                    onClick={() => {
                      onResetCustomization();
                      setResetConfirmed(true);
                      window.setTimeout(() => setResetConfirmed(false), 1500);
                    }}
                    className={`ui-transition flex w-full items-center justify-center gap-2 rounded-[10px] px-3 py-2 text-[13px] font-medium ${
                      resetConfirmed
                        ? "bg-[#34D399]/15 text-[#34D399]"
                        : isDefaultShellCustomization(customization)
                          ? "text-[#949BA8] hover:bg-white/[0.06] hover:text-[#F8FAFC]"
                          : "oled-interactive text-[#F8FAFC]"
                    }`}
                  >
                    {resetConfirmed ? (
                      <>
                        <IconCheck className="h-4 w-4 text-[#34D399]" />
                        <span>Customization Reset to Defaults</span>
                      </>
                    ) : (
                      <>
                        <IconReset className="h-4 w-4" />
                        <span>Reset Customization to Defaults</span>
                      </>
                    )}
                  </motion.button>
                </div>
              </motion.div>
            )}
          </AnimatePresence>
        </div>
      )}
    </div>
  );
}

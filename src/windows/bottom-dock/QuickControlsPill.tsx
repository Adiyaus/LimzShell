import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { motion } from "framer-motion";
import {
  ArrowLeft,
  BellRing,
  Bluetooth,
  BluetoothOff,
  Check,
  ChevronRight,
  ExternalLink,
  Headphones,
  Laptop,
  Lock,
  Mouse,
  PanelBottom,
  Power,
  RefreshCw,
  RotateCcw,
  Settings,
  SlidersHorizontal,
  Smartphone,
  Sparkles,
  Speaker,
  Sun,
  Volume2,
  VolumeX,
  Wifi,
  WifiOff,
} from "lucide-react";
import { isDefaultShellCustomization } from "@/stores/shellCustomization";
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
  type WifiNetwork,
} from "@/types/ipc";
import {
  ISLAND_MICRO_SPRING,
  OledSlider,
  PillSwitch,
} from "./MorphingIslandShell";
import { MAXIMIZED_BEHAVIOR_OPTIONS, describeMaximizedBehavior } from "./dockHelpers";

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
  { value: 150, label: "Fast 150ms" },
  { value: 280, label: "Default 280ms" },
  { value: 450, label: "Relaxed 450ms" },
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

function SegmentedPills<T extends string | number>({
  options,
  value,
  onChange,
  disabled = false,
  ariaLabel,
}: {
  options: ReadonlyArray<{ value: T; label: string }>;
  value: T;
  onChange: (next: T) => void;
  disabled?: boolean;
  ariaLabel: string;
}) {
  return (
    <div
      role="radiogroup"
      aria-label={ariaLabel}
      className={`grid grid-cols-3 gap-1 rounded-lg border border-white/[0.08] bg-[#0a0a0d] p-0.5 transition-opacity ${
        disabled ? "pointer-events-none opacity-40" : ""
      }`}
    >
      {options.map((opt) => {
        const selected = value === opt.value;
        return (
          <button
            key={String(opt.value)}
            type="button"
            role="radio"
            aria-checked={selected}
            disabled={disabled}
            onClick={() => onChange(opt.value)}
            className={`cursor-pointer truncate rounded-md px-1.5 py-1 text-[10px] font-medium transition-colors ${
              selected
                ? "border border-white/16 bg-[#1d1d24] text-white"
                : "border border-transparent text-[#8E8E93] hover:text-white/90"
            }`}
          >
            {opt.label}
          </button>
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
  const color = isConnected ? "text-indigo-300" : "text-white/45";
  switch (kind) {
    case "audio":
      return <Headphones className={`h-3.5 w-3.5 ${color}`} />;
    case "peripheral":
      return <Mouse className={`h-3.5 w-3.5 ${color}`} />;
    case "phone":
      return <Smartphone className={`h-3.5 w-3.5 ${color}`} />;
    case "computer":
      return <Laptop className={`h-3.5 w-3.5 ${color}`} />;
    default:
      return <Bluetooth className={`h-3.5 w-3.5 ${color}`} />;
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
  taskbarSettings,
  customization,
  subView,
  onChangeSubView,
  onUpdateControls,
  onRefreshControls,
  onUpdateTaskbarSettings,
  onUpdateCustomization,
  onResetCustomization,
  onTestPomodoroChime,
  onQuitLimzShell,
}: {
  controls: QuickControlsState;
  taskbarSettings: TaskbarSettings;
  customization: ShellCustomizationConfig;
  subView: ControlsSubView;
  onChangeSubView: (view: ControlsSubView) => void;
  onUpdateControls: (updater: (prev: QuickControlsState) => QuickControlsState) => void;
  onRefreshControls?: () => void;
  onUpdateTaskbarSettings: (next: TaskbarSettings) => void;
  onUpdateCustomization: (patch: Partial<ShellCustomizationConfig>) => void;
  onResetCustomization: () => void;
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

  return (
    <div className="p-3.5 text-xs">
      {subView === "main" && (
        <div>
          <div className="mb-2.5 flex items-center justify-between">
            <div className="flex items-center gap-1.5 font-semibold text-white/95">
              <SlidersHorizontal className="h-3.5 w-3.5 text-emerald-300" />
              <span>Control Center</span>
            </div>
            <motion.button
              type="button"
              onClick={() => onChangeSubView("shell")}
              whileHover={{ scale: 1.05 }}
              whileTap={{ scale: 0.94 }}
              transition={ISLAND_MICRO_SPRING}
              title="Shell & Taskbar Settings"
              aria-label="Shell & Taskbar Settings"
              className="oled-interactive flex h-6 w-6 cursor-pointer items-center justify-center rounded-lg text-white/75 transition-colors hover:text-white"
            >
              <Settings className="h-3.5 w-3.5" />
            </motion.button>
          </div>

          {/* Top Section: Wi-Fi & Bluetooth Capsule Grid */}
          <div className="mb-2.5 grid grid-cols-2 gap-2">
            <div
              className={`flex items-stretch overflow-hidden rounded-2xl border transition-colors ${
                controls.wifiEnabled
                  ? "border-sky-400/35 bg-[#121722] text-white"
                  : "border-white/[0.08] bg-[#111115] text-white/75"
              }`}
            >
              <button
                type="button"
                onClick={handleToggleWifi}
                title="Toggle Wi-Fi Radio"
                className="flex min-w-0 flex-1 cursor-pointer items-center gap-2 px-2.5 py-2.5 text-left transition-colors hover:bg-white/[0.04]"
              >
                <span
                  className={`flex h-7 w-7 shrink-0 items-center justify-center rounded-full ${
                    controls.wifiEnabled
                      ? "bg-sky-500/25 text-sky-300"
                      : "bg-white/[0.06] text-[#8E8E93]"
                  }`}
                >
                  {controls.wifiEnabled ? (
                    <Wifi className="h-3.5 w-3.5" />
                  ) : (
                    <WifiOff className="h-3.5 w-3.5" />
                  )}
                </span>
                <div className="min-w-0">
                  <p className="text-[11px] font-semibold leading-tight">Wi-Fi</p>
                  <p className="mt-0.5 truncate text-[9.5px] text-[#8E8E93]">
                    {controls.wifiConnected
                      ? controls.networkLabel
                      : controls.wifiEnabled
                        ? "On"
                        : "Off"}
                  </p>
                </div>
              </button>
              <button
                type="button"
                onClick={() => onChangeSubView("wifi")}
                title="Show Wi-Fi networks"
                aria-label="Show Wi-Fi networks"
                className="flex cursor-pointer items-center border-l border-white/10 px-1.5 text-[#8E8E93] transition-colors hover:bg-white/[0.08] hover:text-white"
              >
                <ChevronRight className="h-3.5 w-3.5" />
              </button>
            </div>

            <div
              className={`flex items-stretch overflow-hidden rounded-2xl border transition-colors ${
                controls.bluetoothEnabled
                  ? "border-indigo-400/35 bg-[#141524] text-white"
                  : "border-white/[0.08] bg-[#111115] text-white/75"
              }`}
            >
              <button
                type="button"
                onClick={handleToggleBluetooth}
                title="Toggle Bluetooth Radio"
                className="flex min-w-0 flex-1 cursor-pointer items-center gap-2 px-2.5 py-2.5 text-left transition-colors hover:bg-white/[0.04]"
              >
                <span
                  className={`flex h-7 w-7 shrink-0 items-center justify-center rounded-full ${
                    controls.bluetoothEnabled
                      ? "bg-indigo-500/25 text-indigo-300"
                      : "bg-white/[0.06] text-[#8E8E93]"
                  }`}
                >
                  {controls.bluetoothEnabled ? (
                    <Bluetooth className="h-3.5 w-3.5" />
                  ) : (
                    <BluetoothOff className="h-3.5 w-3.5" />
                  )}
                </span>
                <div className="min-w-0">
                  <p className="text-[11px] font-semibold leading-tight">Bluetooth</p>
                  <p className="mt-0.5 truncate text-[9.5px] text-[#8E8E93]">
                    {controls.bluetoothEnabled ? "On" : "Off"}
                  </p>
                </div>
              </button>
              <button
                type="button"
                onClick={() => onChangeSubView("bluetooth")}
                title="Show paired Bluetooth devices"
                aria-label="Show paired Bluetooth devices"
                className="flex cursor-pointer items-center border-l border-white/10 px-1.5 text-[#8E8E93] transition-colors hover:bg-white/[0.08] hover:text-white"
              >
                <ChevronRight className="h-3.5 w-3.5" />
              </button>
            </div>
          </div>

          {/* Bottom Section: Display Brightness & Sound Volume Cards */}
          <div className="oled-card mb-2 rounded-2xl p-2.5">
            <div className="mb-1.5 flex items-center justify-between">
              <div className="flex items-center gap-1.5 text-[11px] font-medium text-white/90">
                <Sun className="h-3.5 w-3.5 text-amber-300" />
                <span>Display</span>
              </div>
              <span className="text-[11px] font-semibold text-white/90 tabular-nums">
                {controls.brightnessSupported && controls.brightnessPercent !== null
                  ? `${controls.brightnessPercent}%`
                  : "N/A"}
              </span>
            </div>
            {controls.brightnessSupported && controls.brightnessPercent !== null ? (
              <OledSlider
                value={controls.brightnessPercent}
                onChange={handleBrightnessChange}
                ariaLabel="Display Brightness"
                accentClass="bg-gradient-to-r from-amber-300 to-amber-200"
                glowShadow="0 0 14px rgba(252,211,77,0.45)"
              />
            ) : (
              <p className="py-1 text-[10px] text-[#8E8E93]">
                Hardware brightness not exposed by this display
              </p>
            )}
          </div>

          <div className="oled-card rounded-2xl p-2.5">
            <div className="mb-1.5 flex items-center justify-between gap-2">
              <button
                type="button"
                onClick={handleToggleMute}
                title={controls.isMuted ? "Unmute Sound" : "Mute Sound"}
                className="flex cursor-pointer items-center gap-1.5 text-[11px] font-medium text-white/90 hover:text-white"
              >
                {controls.isMuted ? (
                  <VolumeX className="h-3.5 w-3.5 text-rose-300" />
                ) : (
                  <Volume2 className="h-3.5 w-3.5 text-emerald-300" />
                )}
                <span>Sound</span>
              </button>

              <div className="flex items-center gap-1.5">
                <span className="text-[11px] font-semibold text-white/90 tabular-nums">
                  {controls.isMuted ? "Muted" : `${controls.volumePercent}%`}
                </span>
                <motion.button
                  type="button"
                  onClick={() => onChangeSubView("sound")}
                  whileHover={{ scale: 1.05 }}
                  whileTap={{ scale: 0.94 }}
                  transition={ISLAND_MICRO_SPRING}
                  title="Sound Output & App Volume Mixer"
                  aria-label="Open Sound Output and App Mixer"
                  className="oled-interactive flex h-6 cursor-pointer items-center gap-0.5 rounded-lg px-1.5 text-[10px] text-white/80 transition-colors hover:text-white"
                >
                  <Headphones className="h-3 w-3 text-emerald-300" />
                  <ChevronRight className="h-3 w-3" />
                </motion.button>
              </div>
            </div>
            <OledSlider
              value={controls.isMuted ? 0 : controls.volumePercent}
              onChange={handleVolumeChange}
              ariaLabel="Master Volume"
              accentClass="bg-gradient-to-r from-emerald-400 to-teal-300"
              glowShadow="0 0 14px rgba(52,211,153,0.45)"
            />
          </div>

          {(wifiNotice || btNotice) && (
            <p className="mt-2 rounded-lg border border-amber-400/25 bg-[#19140c] px-2 py-1 text-[10px] text-amber-200">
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
                onClick={() => onChangeSubView("main")}
                whileHover={{ scale: 1.05 }}
                whileTap={{ scale: 0.94 }}
                transition={ISLAND_MICRO_SPRING}
                aria-label="Back to Control Center"
                className="oled-interactive flex h-6 w-6 cursor-pointer items-center justify-center rounded-lg text-white/75 hover:text-white"
              >
                <ArrowLeft className="h-3.5 w-3.5" />
              </motion.button>
              <span className="font-semibold text-white/95">Sound Mixer</span>
            </div>

            <div className="flex items-center gap-1.5">
              <span className="text-[10.5px] font-medium text-[#8E8E93] tabular-nums">
                {controls.isMuted ? "Muted" : `${controls.volumePercent}%`}
              </span>
              <motion.button
                type="button"
                onClick={() => {
                  onRefreshControls?.();
                  loadSoundPanel();
                }}
                disabled={loadingSound}
                whileHover={{ scale: 1.05 }}
                whileTap={{ scale: 0.94 }}
                transition={ISLAND_MICRO_SPRING}
                title="Refresh audio devices & apps"
                aria-label="Refresh audio devices and apps"
                className="oled-interactive flex h-6 w-6 cursor-pointer items-center justify-center rounded-lg text-white/75 hover:text-white disabled:opacity-40"
              >
                <RefreshCw className={`h-3 w-3 ${loadingSound ? "animate-spin" : ""}`} />
              </motion.button>
            </div>
          </div>

          {/* Output Devices */}
          <div className="mb-2.5">
            <p className="mb-1 px-0.5 text-[10px] font-semibold uppercase tracking-wider text-[#8E8E93]">
              Output Device
            </p>
            {audioDevices.length === 0 ? (
              <p className="oled-card rounded-xl px-2.5 py-2 text-[10.5px] text-[#8E8E93]">
                {loadingSound ? "Loading output devices..." : "No active output devices"}
              </p>
            ) : (
              <div className="pill-scroll max-h-[104px] space-y-1 overflow-y-auto pr-0.5">
                {audioDevices.map((dev) => (
                  <button
                    key={dev.id}
                    type="button"
                    onClick={() => handleSelectAudioDevice(dev.id)}
                    className={`flex w-full cursor-pointer items-center justify-between gap-2 rounded-xl border px-2.5 py-1.5 text-left transition-colors ${
                      dev.isDefault
                        ? "border-emerald-400/40 bg-[#101c17] text-white"
                        : "border-white/[0.08] bg-[#111115] text-white/80 hover:border-white/20 hover:bg-[#17171d] hover:text-white"
                    }`}
                  >
                    <div className="flex min-w-0 flex-1 items-center gap-2">
                      {dev.name.toLowerCase().includes("head") ||
                      dev.name.toLowerCase().includes("buds") ||
                      dev.name.toLowerCase().includes("pods") ? (
                        <Headphones
                          className={`h-3.5 w-3.5 shrink-0 ${
                            dev.isDefault ? "text-emerald-300" : "text-[#8E8E93]"
                          }`}
                        />
                      ) : (
                        <Speaker
                          className={`h-3.5 w-3.5 shrink-0 ${
                            dev.isDefault ? "text-emerald-300" : "text-[#8E8E93]"
                          }`}
                        />
                      )}
                      <span className="truncate text-[11px] font-medium">{dev.name}</span>
                    </div>
                    {dev.isDefault && (
                      <Check className="h-3.5 w-3.5 shrink-0 text-emerald-300" />
                    )}
                  </button>
                ))}
              </div>
            )}
          </div>

          {/* Per-App Volume Mixer */}
          <div className="border-t border-white/[0.06] pt-2">
            <p className="mb-1.5 px-0.5 text-[10px] font-semibold uppercase tracking-wider text-[#8E8E93]">
              App Volume
            </p>
            {audioSessions.length === 0 ? (
              <p className="oled-card rounded-xl px-2.5 py-3 text-center text-[10.5px] text-[#8E8E93]">
                {loadingSound ? "Reading audio sessions..." : "No active app audio streams"}
              </p>
            ) : (
              <div className="pill-scroll max-h-[146px] space-y-1.5 overflow-y-auto pr-0.5">
                {audioSessions.map((sess) => (
                  <div
                    key={sess.sessionId}
                    className="oled-card rounded-xl px-2.5 py-1.5"
                  >
                    <div className="mb-1 flex items-center justify-between gap-2">
                      <div className="flex min-w-0 flex-1 items-center gap-1.5">
                        {sess.iconBase64 ? (
                          <img
                            src={sess.iconBase64}
                            alt=""
                            draggable={false}
                            className="h-3.5 w-3.5 shrink-0 object-contain"
                          />
                        ) : (
                          <Speaker className="h-3.5 w-3.5 shrink-0 text-[#8E8E93]" />
                        )}
                        <span className="truncate text-[11px] font-medium text-white/92">
                          {sess.name}
                        </span>
                      </div>

                      <div className="flex shrink-0 items-center gap-1.5">
                        <span className="text-[10px] text-[#8E8E93] tabular-nums">
                          {sess.isMuted ? "Muted" : `${sess.volumePercent}%`}
                        </span>
                        <button
                          type="button"
                          onClick={() =>
                            handleSessionMuteToggle(sess.sessionId, sess.isMuted)
                          }
                          aria-label={`Mute ${sess.name}`}
                          className="flex h-5 w-5 cursor-pointer items-center justify-center rounded-md bg-white/[0.06] text-white/80 transition-colors hover:bg-white/12 hover:text-white"
                        >
                          {sess.isMuted ? (
                            <VolumeX className="h-3 w-3 text-rose-300" />
                          ) : (
                            <Volume2 className="h-3 w-3 text-emerald-300" />
                          )}
                        </button>
                      </div>
                    </div>

                    <OledSlider
                      compact
                      value={sess.isMuted ? 0 : sess.volumePercent}
                      onChange={(next) =>
                        handleSessionVolumeChange(sess.sessionId, next)
                      }
                      ariaLabel={`${sess.name} Volume`}
                      accentClass={
                        sess.isMuted
                          ? "bg-white/25"
                          : "bg-gradient-to-r from-sky-400 to-emerald-400"
                      }
                      glowShadow="0 0 10px rgba(56,189,248,0.4)"
                    />
                  </div>
                ))}
              </div>
            )}
          </div>

          {soundNotice && (
            <p className="mt-1.5 rounded-lg border border-amber-400/25 bg-[#19140c] px-2 py-1 text-[10px] text-amber-200">
              {soundNotice}
            </p>
          )}

          <div className="mt-2 flex items-center justify-between border-t border-white/[0.06] pt-2">
            <span className="text-[10px] text-[#8E8E93] tabular-nums">
              {audioSessions.length} active {audioSessions.length === 1 ? "app" : "apps"}
            </span>
            <button
              type="button"
              onClick={() => openSettings("ms-settings:sound")}
              className="flex cursor-pointer items-center gap-1 text-[10px] text-[#8E8E93] transition-colors hover:text-white"
            >
              <span>Windows Sound Settings</span>
              <ExternalLink className="h-2.5 w-2.5" />
            </button>
          </div>
        </div>
      )}

      {subView === "wifi" && (
        <div>
          <div className="mb-2 flex items-center justify-between gap-2">
            <div className="flex items-center gap-1.5">
              <motion.button
                type="button"
                onClick={() => onChangeSubView("main")}
                whileHover={{ scale: 1.05 }}
                whileTap={{ scale: 0.94 }}
                transition={ISLAND_MICRO_SPRING}
                aria-label="Back to Control Center"
                className="oled-interactive flex h-6 w-6 cursor-pointer items-center justify-center rounded-lg text-white/75 hover:text-white"
              >
                <ArrowLeft className="h-3.5 w-3.5" />
              </motion.button>
              <span className="font-semibold text-white/95">Wi-Fi</span>
            </div>

            <div className="flex items-center gap-1.5">
              <motion.button
                type="button"
                onClick={() => loadWifiList(true)}
                disabled={loadingWifi || !controls.wifiEnabled}
                whileHover={{ scale: 1.05 }}
                whileTap={{ scale: 0.94 }}
                transition={ISLAND_MICRO_SPRING}
                title="Refresh Wi-Fi list"
                aria-label="Refresh Wi-Fi list"
                className="oled-interactive flex h-6 w-6 cursor-pointer items-center justify-center rounded-lg text-white/75 hover:text-white disabled:cursor-not-allowed disabled:opacity-40"
              >
                <RefreshCw className={`h-3 w-3 ${loadingWifi ? "animate-spin" : ""}`} />
              </motion.button>
              <PillSwitch
                checked={controls.wifiEnabled}
                onToggle={handleToggleWifi}
                ariaLabel="Toggle Wi-Fi"
                accent="sky"
              />
            </div>
          </div>

          {!controls.wifiEnabled ? (
            <div className="oled-card rounded-xl px-3 py-5 text-center">
              <WifiOff className="mx-auto mb-1.5 h-5 w-5 text-[#8E8E93]" />
              <p className="text-[11px] font-medium text-white/80">Wi-Fi is turned off</p>
              <button
                type="button"
                onClick={handleToggleWifi}
                className="mt-2 cursor-pointer rounded-lg border border-sky-400/35 bg-sky-500/20 px-2.5 py-1 text-[10px] font-medium text-sky-200 transition-colors hover:bg-sky-500/30"
              >
                Turn On Wi-Fi
              </button>
            </div>
          ) : (
            <div className="pill-scroll flex max-h-[188px] flex-col gap-1 overflow-y-auto pr-0.5">
              {loadingWifi && wifiNetworks.length === 0 ? (
                <p className="py-5 text-center text-[11px] text-[#8E8E93]">
                  Scanning nearby networks...
                </p>
              ) : wifiNetworks.length === 0 ? (
                <p className="py-5 text-center text-[11px] text-[#8E8E93]">
                  No Wi-Fi networks detected
                </p>
              ) : (
                wifiNetworks.map((net) => {
                  const isBusy = connectingSsid === net.ssid;
                  return (
                    <div
                      key={net.ssid}
                      className={`flex items-center justify-between gap-2 rounded-xl border px-2.5 py-2 transition-colors ${
                        net.isConnected
                          ? "border-sky-400/40 bg-[#121824]"
                          : "border-white/[0.08] bg-[#111115] hover:border-white/20 hover:bg-[#17171d]"
                      }`}
                    >
                      <button
                        type="button"
                        disabled={isBusy}
                        onClick={() =>
                          net.isConnected
                            ? handleDisconnectWifi()
                            : handleConnectWifi(net)
                        }
                        className="flex min-w-0 flex-1 cursor-pointer items-center gap-2 text-left"
                      >
                        <Wifi
                          className={`h-3.5 w-3.5 shrink-0 ${
                            net.isConnected
                              ? "text-sky-300"
                              : net.signalQuality >= 60
                                ? "text-white/85"
                                : "text-[#8E8E93]"
                          }`}
                        />
                        <div className="min-w-0 flex-1">
                          <div className="flex items-center gap-1">
                            <span className="truncate text-[11px] font-medium text-white/95">
                              {net.ssid}
                            </span>
                            {net.isSecured && (
                              <Lock className="h-2.5 w-2.5 shrink-0 text-[#8E8E93]" />
                            )}
                          </div>
                          <p className="text-[10px] text-[#8E8E93] tabular-nums">
                            {net.securityLabel} • {net.signalQuality}%
                            {net.hasProfile && !net.isConnected ? " • Saved" : ""}
                          </p>
                        </div>
                      </button>

                      {net.isConnected ? (
                        <button
                          type="button"
                          onClick={handleDisconnectWifi}
                          title="Disconnect Wi-Fi"
                          className="shrink-0 cursor-pointer rounded-md border border-emerald-400/35 bg-emerald-500/18 px-1.5 py-0.5 text-[10px] font-medium text-emerald-200 transition-colors hover:border-rose-400/40 hover:bg-rose-500/20 hover:text-rose-200"
                        >
                          Connected
                        </button>
                      ) : (
                        <button
                          type="button"
                          disabled={isBusy}
                          onClick={() => handleConnectWifi(net)}
                          className="oled-interactive shrink-0 cursor-pointer rounded-md px-2 py-0.5 text-[10px] font-medium text-white/85 hover:text-white disabled:opacity-45"
                        >
                          {isBusy ? "..." : "Connect"}
                        </button>
                      )}
                    </div>
                  );
                })
              )}
            </div>
          )}

          {wifiNotice && (
            <p className="mt-1.5 rounded-lg border border-amber-400/25 bg-[#19140c] px-2 py-1 text-[10px] text-amber-200">
              {wifiNotice}
            </p>
          )}

          <div className="mt-2 flex items-center justify-between border-t border-white/[0.06] pt-2">
            <span className="text-[10px] text-[#8E8E93] tabular-nums">
              {wifiNetworks.length > 0 ? `${wifiNetworks.length} networks` : "WLAN"}
            </span>
            <button
              type="button"
              onClick={() => openSettings("ms-settings:network-wifi")}
              className="flex cursor-pointer items-center gap-1 text-[10px] text-[#8E8E93] transition-colors hover:text-white"
            >
              <span>More Settings</span>
              <ExternalLink className="h-2.5 w-2.5" />
            </button>
          </div>
        </div>
      )}

      {subView === "bluetooth" && (
        <div>
          <div className="mb-2 flex items-center justify-between gap-2">
            <div className="flex items-center gap-1.5">
              <motion.button
                type="button"
                onClick={() => onChangeSubView("main")}
                whileHover={{ scale: 1.05 }}
                whileTap={{ scale: 0.94 }}
                transition={ISLAND_MICRO_SPRING}
                aria-label="Back to Control Center"
                className="oled-interactive flex h-6 w-6 cursor-pointer items-center justify-center rounded-lg text-white/75 hover:text-white"
              >
                <ArrowLeft className="h-3.5 w-3.5" />
              </motion.button>
              <span className="font-semibold text-white/95">Bluetooth</span>
            </div>

            <div className="flex items-center gap-1.5">
              <motion.button
                type="button"
                onClick={loadBluetoothList}
                disabled={loadingBt || !controls.bluetoothEnabled}
                whileHover={{ scale: 1.05 }}
                whileTap={{ scale: 0.94 }}
                transition={ISLAND_MICRO_SPRING}
                title="Refresh Bluetooth devices"
                aria-label="Refresh Bluetooth devices"
                className="oled-interactive flex h-6 w-6 cursor-pointer items-center justify-center rounded-lg text-white/75 hover:text-white disabled:cursor-not-allowed disabled:opacity-40"
              >
                <RefreshCw className={`h-3 w-3 ${loadingBt ? "animate-spin" : ""}`} />
              </motion.button>
              <PillSwitch
                checked={controls.bluetoothEnabled}
                onToggle={handleToggleBluetooth}
                ariaLabel="Toggle Bluetooth"
                accent="indigo"
              />
            </div>
          </div>

          {!controls.bluetoothEnabled ? (
            <div className="oled-card rounded-xl px-3 py-5 text-center">
              <BluetoothOff className="mx-auto mb-1.5 h-5 w-5 text-[#8E8E93]" />
              <p className="text-[11px] font-medium text-white/80">
                Bluetooth is turned off
              </p>
              <button
                type="button"
                onClick={handleToggleBluetooth}
                className="mt-2 cursor-pointer rounded-lg border border-indigo-400/35 bg-indigo-500/20 px-2.5 py-1 text-[10px] font-medium text-indigo-200 transition-colors hover:bg-indigo-500/30"
              >
                Turn On Bluetooth
              </button>
            </div>
          ) : (
            <div className="pill-scroll flex max-h-[188px] flex-col gap-1 overflow-y-auto pr-0.5">
              {loadingBt && btDevices.length === 0 ? (
                <p className="py-5 text-center text-[11px] text-[#8E8E93]">
                  Loading paired devices...
                </p>
              ) : btDevices.length === 0 ? (
                <p className="py-5 text-center text-[11px] text-[#8E8E93]">
                  No paired Bluetooth devices
                </p>
              ) : (
                btDevices.map((dev) => (
                  <div
                    key={dev.id}
                    className={`flex items-center justify-between gap-2 rounded-xl border px-2.5 py-2 ${
                      dev.isConnected
                        ? "border-indigo-400/35 bg-[#141522]"
                        : "border-white/[0.08] bg-[#111115]"
                    }`}
                  >
                    <div className="flex min-w-0 flex-1 items-center gap-2">
                      <div className="flex h-7 w-7 shrink-0 items-center justify-center rounded-lg border border-white/10 bg-[#18181f]">
                        <BtDeviceKindGlyph
                          kind={dev.deviceKind}
                          isConnected={dev.isConnected}
                        />
                      </div>
                      <div className="min-w-0">
                        <p className="truncate text-[11px] font-medium text-white/92">
                          {dev.name}
                        </p>
                        <p className="text-[10px] text-[#8E8E93] tabular-nums">
                          {formatBtKindLabel(dev.deviceKind)}
                          {dev.batteryPercent !== null ? ` • ${dev.batteryPercent}%` : ""}
                        </p>
                      </div>
                    </div>

                    <span
                      className={`shrink-0 rounded-full border px-1.5 py-0.5 text-[9px] font-medium ${
                        dev.isConnected
                          ? "border-emerald-400/35 bg-emerald-500/18 text-emerald-200"
                          : "border-white/10 bg-[#18181f] text-[#8E8E93]"
                      }`}
                    >
                      {dev.isConnected ? "Connected" : "Paired"}
                    </span>
                  </div>
                ))
              )}
            </div>
          )}

          {btNotice && (
            <p className="mt-1.5 rounded-lg border border-amber-400/25 bg-[#19140c] px-2 py-1 text-[10px] text-amber-200">
              {btNotice}
            </p>
          )}

          <div className="mt-2 flex items-center justify-between border-t border-white/[0.06] pt-2">
            <span className="text-[10px] text-[#8E8E93] tabular-nums">
              {btDevices.filter((d) => d.isConnected).length} connected
            </span>
            <button
              type="button"
              onClick={() => openSettings("ms-settings:bluetooth")}
              className="flex cursor-pointer items-center gap-1 text-[10px] text-[#8E8E93] transition-colors hover:text-white"
            >
              <span>More Settings</span>
              <ExternalLink className="h-2.5 w-2.5" />
            </button>
          </div>
        </div>
      )}

      {subView === "shell" && (
        <div>
          <div className="mb-2 flex items-center justify-between gap-2">
            <div className="flex items-center gap-1.5">
              <motion.button
                type="button"
                onClick={() => onChangeSubView("main")}
                whileHover={{ scale: 1.05 }}
                whileTap={{ scale: 0.94 }}
                transition={ISLAND_MICRO_SPRING}
                aria-label="Back to Control Center"
                className="oled-interactive flex h-6 w-6 cursor-pointer items-center justify-center rounded-lg text-white/75 hover:text-white"
              >
                <ArrowLeft className="h-3.5 w-3.5" />
              </motion.button>
              <div className="flex items-center gap-1.5 font-semibold text-white/95">
                <PanelBottom className="h-3.5 w-3.5 text-emerald-300" />
                <span>Shell Settings</span>
              </div>
            </div>
            <span
              className={`rounded-full border px-2 py-0.5 text-[9px] font-medium ${
                taskbarSettings.hideTaskbar
                  ? "border-emerald-400/35 bg-emerald-500/18 text-emerald-200"
                  : "border-white/12 bg-[#16161b] text-[#8E8E93]"
              }`}
            >
              {taskbarSettings.hideTaskbar ? "Active" : "Restored"}
            </span>
          </div>

          {/* Settings Sub-Tab Navigation: General | Customization */}
          <div
            role="tablist"
            aria-label="Settings Categories"
            className="mb-2.5 grid grid-cols-2 gap-1 rounded-xl border border-white/[0.08] bg-[#0b0b0f] p-0.5"
          >
            {(
              [
                { id: "general", label: "General", Icon: Settings },
                { id: "customization", label: "Customization", Icon: Sparkles },
              ] as const
            ).map(({ id, label, Icon }) => {
              const active = shellTab === id;
              return (
                <button
                  key={id}
                  type="button"
                  role="tab"
                  aria-selected={active}
                  onClick={() => setShellTab(id)}
                  className={`relative flex cursor-pointer items-center justify-center gap-1.5 rounded-[9px] px-2.5 py-1.5 text-[11px] font-semibold transition-colors ${
                    active ? "text-white" : "text-[#8E8E93] hover:text-white/85"
                  }`}
                >
                  {active && (
                    <motion.span
                      layoutId="shell-settings-subtab-pill"
                      transition={{ type: "spring", stiffness: 460, damping: 32 }}
                      className="absolute inset-0 rounded-[9px] border border-white/14 bg-[#1a1a22]"
                    />
                  )}
                  <Icon
                    className={`relative z-10 h-3 w-3 ${
                      active ? "text-emerald-300" : "text-[#8E8E93]"
                    }`}
                  />
                  <span className="relative z-10">{label}</span>
                </button>
              );
            })}
          </div>

          {shellTab === "general" ? (
            <div className="pill-scroll max-h-[358px] space-y-2 overflow-y-auto pr-0.5">
              {/* Hide Windows Taskbar Toggle */}
              <div className="oled-card flex items-center justify-between gap-2.5 rounded-xl p-2.5">
                <div className="min-w-0">
                  <p className="text-[11px] font-medium text-white/95">
                    Hide Windows Taskbar
                  </p>
                  <p className="text-[10px] text-[#8E8E93]">
                    Native multi-monitor taskbar replacement
                  </p>
                </div>
                <PillSwitch
                  checked={taskbarSettings.hideTaskbar}
                  ariaLabel="Hide Windows Taskbar"
                  accent="emerald"
                  onToggle={() =>
                    onUpdateTaskbarSettings({
                      ...taskbarSettings,
                      hideTaskbar: !taskbarSettings.hideTaskbar,
                    })
                  }
                />
              </div>

              {/* Maximized Behavior Selector */}
              <div className="oled-card rounded-xl p-2.5">
                <p className="mb-1.5 text-[11px] font-medium text-white/95">
                  Maximized Taskbar Mode
                </p>
                <div className="grid grid-cols-3 gap-1 rounded-lg border border-white/[0.08] bg-[#0a0a0d] p-0.5">
                  {MAXIMIZED_BEHAVIOR_OPTIONS.map((opt) => {
                    const selected = taskbarSettings.maximizedBehavior === opt.value;
                    return (
                      <button
                        key={opt.value}
                        type="button"
                        onClick={() =>
                          onUpdateTaskbarSettings({
                            ...taskbarSettings,
                            maximizedBehavior: opt.value as MaximizedDockBehavior,
                          })
                        }
                        className={`cursor-pointer rounded-md px-1.5 py-1 text-[10px] font-medium transition-colors ${
                          selected
                            ? "border border-white/15 bg-[#1d1d24] text-white"
                            : "border border-transparent text-[#8E8E93] hover:text-white/90"
                        }`}
                      >
                        {opt.label}
                      </button>
                    );
                  })}
                </div>
                <p className="mt-1.5 text-[10px] leading-snug text-[#8E8E93]">
                  {describeMaximizedBehavior(taskbarSettings.maximizedBehavior)}
                </p>
              </div>

              {/* Custom Keyboard Hook Toggle (Win Search & Alt+Tab) */}
              <div className="oled-card flex items-center justify-between gap-2.5 rounded-xl p-2.5">
                <div className="min-w-0">
                  <p className="text-[11px] font-medium text-white/95">
                    Custom Win Search &amp; Alt+Tab
                  </p>
                  <p className="text-[10px] text-[#8E8E93]">
                    Global Win &amp; Alt+Tab overlay hooks
                  </p>
                </div>
                <PillSwitch
                  checked={taskbarSettings.enableCustomHooks}
                  ariaLabel="Custom Win Search and Alt+Tab"
                  accent="sky"
                  onToggle={() =>
                    onUpdateTaskbarSettings({
                      ...taskbarSettings,
                      enableCustomHooks: !taskbarSettings.enableCustomHooks,
                    })
                  }
                />
              </div>

              {/* Launch at Windows Startup Toggle */}
              <div className="oled-card flex items-center justify-between gap-2.5 rounded-xl p-2.5">
                <div className="min-w-0">
                  <p className="text-[11px] font-medium text-white/95">
                    Launch at Windows Startup
                  </p>
                  <p className="text-[10px] text-[#8E8E93]">
                    Auto-start LimzShell on sign-in
                  </p>
                </div>
                <PillSwitch
                  checked={autostartEnabled}
                  ariaLabel="Launch at Windows Startup"
                  accent="emerald"
                  onToggle={handleToggleAutostart}
                />
              </div>

              {autostartNotice && (
                <p className="rounded-lg border border-amber-400/25 bg-[#19140c] px-2 py-1 text-[10px] text-amber-200">
                  {autostartNotice}
                </p>
              )}

              {/* Emergency Shortcut Info */}
              <div className="flex items-center justify-between rounded-xl border border-white/[0.08] bg-[#0d0d11] px-2.5 py-1.5 text-[10px] text-[#8E8E93]">
                <span>Emergency Restore</span>
                <kbd className="rounded border border-white/14 bg-[#18181f] px-1.5 py-0.5 font-mono text-[9px] text-white/85">
                  Ctrl + Alt + Shift + R
                </kbd>
              </div>

              {/* Restore & Quit Button */}
              <motion.button
                type="button"
                onClick={onQuitLimzShell}
                whileHover={{ scale: 1.015 }}
                whileTap={{ scale: 0.985 }}
                transition={ISLAND_MICRO_SPRING}
                className="flex w-full cursor-pointer items-center justify-center gap-1.5 rounded-xl border border-rose-400/30 bg-[#1a0f13] px-2.5 py-2 text-[11px] font-medium text-rose-200 transition-colors hover:border-rose-400/50 hover:bg-rose-500/20"
              >
                <Power className="h-3.5 w-3.5 text-rose-300" />
                <span>Restore Taskbar &amp; Quit LimzShell</span>
              </motion.button>
            </div>
          ) : (
            <div className="pill-scroll max-h-[358px] space-y-2.5 overflow-y-auto pr-1">
              {/* Section 1: Appearance & Sizing */}
              <div className="oled-card space-y-2 rounded-xl p-2.5">
                <p className="text-[9.5px] font-semibold uppercase tracking-wider text-emerald-300/90">
                  Appearance &amp; Sizing
                </p>

                <div>
                  <div className="mb-1 flex items-center justify-between">
                    <span className="text-[11px] font-medium text-white/92">
                      Top Pill Size
                    </span>
                    <span className="text-[9.5px] text-[#8E8E93] capitalize">
                      {customization.topPillSize}
                    </span>
                  </div>
                  <SegmentedPills
                    ariaLabel="Top Pill Size"
                    options={SIZE_PRESET_OPTIONS}
                    value={customization.topPillSize}
                    onChange={(topPillSize) => onUpdateCustomization({ topPillSize })}
                  />
                </div>

                <div>
                  <div className="mb-1 flex items-center justify-between">
                    <span className="text-[11px] font-medium text-white/92">
                      Bottom Dock Size
                    </span>
                    <span className="text-[9.5px] text-[#8E8E93] capitalize">
                      {customization.bottomDockSize}
                    </span>
                  </div>
                  <SegmentedPills
                    ariaLabel="Bottom Dock Size"
                    options={SIZE_PRESET_OPTIONS}
                    value={customization.bottomDockSize}
                    onChange={(bottomDockSize) =>
                      onUpdateCustomization({ bottomDockSize })
                    }
                  />
                </div>

                <div className="flex items-center justify-between gap-2 border-t border-white/[0.06] pt-2">
                  <div className="min-w-0">
                    <p className="text-[11px] font-medium text-white/92">
                      Show Battery in Idle Pill
                    </p>
                    <p className="text-[9.5px] text-[#8E8E93]">
                      Display laptop battery next to clock
                    </p>
                  </div>
                  <PillSwitch
                    checked={customization.showIdleBattery}
                    ariaLabel="Show Battery in Idle Pill"
                    accent="emerald"
                    onToggle={() =>
                      onUpdateCustomization({
                        showIdleBattery: !customization.showIdleBattery,
                      })
                    }
                  />
                </div>
              </div>

              {/* Section 2: Fullscreen & Edge Behavior */}
              <div className="oled-card space-y-2 rounded-xl p-2.5">
                <p className="text-[9.5px] font-semibold uppercase tracking-wider text-sky-300/90">
                  Fullscreen &amp; Edge Behavior
                </p>

                <div>
                  <p className="mb-1 text-[11px] font-medium text-white/92">
                    Edge Indicator Line
                  </p>
                  <SegmentedPills
                    ariaLabel="Edge Indicator Mode"
                    options={EDGE_INDICATOR_OPTIONS}
                    value={customization.edgeIndicatorMode}
                    onChange={(edgeIndicatorMode) =>
                      onUpdateCustomization({ edgeIndicatorMode })
                    }
                  />
                </div>

                <div className="flex items-center justify-between gap-2 border-t border-white/[0.06] pt-2">
                  <div className="min-w-0">
                    <p className="text-[11px] font-medium text-white/92">
                      Auto-Hide Pill in Fullscreen
                    </p>
                    <p className="text-[9.5px] text-[#8E8E93]">
                      Slide Top Pill out on fullscreen video
                    </p>
                  </div>
                  <PillSwitch
                    checked={customization.autoHidePillInFullscreen}
                    ariaLabel="Auto-Hide Top Pill in Fullscreen"
                    accent="sky"
                    onToggle={() =>
                      onUpdateCustomization({
                        autoHidePillInFullscreen:
                          !customization.autoHidePillInFullscreen,
                      })
                    }
                  />
                </div>

                <div className="flex items-center justify-between gap-2 border-t border-white/[0.06] pt-2">
                  <div className="min-w-0">
                    <p className="text-[11px] font-medium text-white/92">
                      Cursor Edge Peek
                    </p>
                    <p className="text-[9.5px] text-[#8E8E93]">
                      Reveal hidden bars at screen edge
                    </p>
                  </div>
                  <PillSwitch
                    checked={customization.cursorEdgePeekEnabled}
                    ariaLabel="Cursor Edge Peek"
                    accent="sky"
                    onToggle={() =>
                      onUpdateCustomization({
                        cursorEdgePeekEnabled: !customization.cursorEdgePeekEnabled,
                      })
                    }
                  />
                </div>

                <div>
                  <p className="mb-1 text-[10.5px] font-medium text-white/85">
                    Edge Peek Delay
                  </p>
                  <SegmentedPills
                    ariaLabel="Edge Peek Delay"
                    options={PEEK_DELAY_OPTIONS}
                    value={customization.cursorPeekDelayMs}
                    disabled={!customization.cursorEdgePeekEnabled}
                    onChange={(cursorPeekDelayMs) =>
                      onUpdateCustomization({ cursorPeekDelayMs })
                    }
                  />
                </div>
              </div>

              {/* Section 3: Top Pill Alerts & HUD */}
              <div className="oled-card space-y-2 rounded-xl p-2.5">
                <p className="text-[9.5px] font-semibold uppercase tracking-wider text-indigo-300/90">
                  Top Pill Alerts &amp; HUD
                </p>

                <div className="flex items-center justify-between gap-2">
                  <div className="min-w-0">
                    <p className="text-[11px] font-medium text-white/92">
                      Expand Incoming Notifications
                    </p>
                    <p className="text-[9.5px] text-[#8E8E93]">
                      Morph Top Pill on new toast alerts
                    </p>
                  </div>
                  <PillSwitch
                    checked={customization.notificationExpandEnabled}
                    ariaLabel="Expand Incoming Notifications"
                    accent="indigo"
                    onToggle={() =>
                      onUpdateCustomization({
                        notificationExpandEnabled:
                          !customization.notificationExpandEnabled,
                      })
                    }
                  />
                </div>

                <div>
                  <p className="mb-1 text-[10.5px] font-medium text-white/85">
                    Notification Banner Duration
                  </p>
                  <SegmentedPills
                    ariaLabel="Notification Banner Duration"
                    options={BANNER_DURATION_OPTIONS}
                    value={customization.notificationBannerDurationMs}
                    disabled={!customization.notificationExpandEnabled}
                    onChange={(notificationBannerDurationMs) =>
                      onUpdateCustomization({ notificationBannerDurationMs })
                    }
                  />
                </div>

                <div className="flex items-center justify-between gap-2 border-t border-white/[0.06] pt-2">
                  <div className="min-w-0">
                    <p className="text-[11px] font-medium text-white/92">
                      Suppress Windows Toast Popups
                    </p>
                    <p className="text-[9.5px] text-[#8E8E93]">
                      Cloak duplicate bottom-right OS toasts
                    </p>
                  </div>
                  <PillSwitch
                    checked={customization.suppressNativeToasts}
                    ariaLabel="Suppress Windows Toast Popups"
                    accent="sky"
                    onToggle={() =>
                      onUpdateCustomization({
                        suppressNativeToasts: !customization.suppressNativeToasts,
                      })
                    }
                  />
                </div>

                <div className="flex items-center justify-between gap-2 border-t border-white/[0.06] pt-2">
                  <div className="min-w-0">
                    <p className="text-[11px] font-medium text-white/92">
                      Volume &amp; Brightness HUD
                    </p>
                    <p className="text-[9.5px] text-[#8E8E93]">
                      Show hardware media key HUD in Pill
                    </p>
                  </div>
                  <PillSwitch
                    checked={customization.hardwareHudEnabled}
                    ariaLabel="Volume and Brightness HUD"
                    accent="emerald"
                    onToggle={() =>
                      onUpdateCustomization({
                        hardwareHudEnabled: !customization.hardwareHudEnabled,
                      })
                    }
                  />
                </div>
              </div>

              {/* Section 4: Pomodoro Chime & Motion Feel */}
              <div className="oled-card space-y-2 rounded-xl p-2.5">
                <p className="text-[9.5px] font-semibold uppercase tracking-wider text-amber-300/90">
                  Pomodoro Chime &amp; Motion
                </p>

                <div className="flex items-center justify-between gap-2">
                  <div className="min-w-0">
                    <p className="text-[11px] font-medium text-white/92">
                      Pomodoro Completion Chime
                    </p>
                    <p className="text-[9.5px] text-[#8E8E93]">
                      Play harmonic bell when timer ends
                    </p>
                  </div>
                  <PillSwitch
                    checked={customization.pomodoroChimeEnabled}
                    ariaLabel="Pomodoro Completion Chime"
                    accent="emerald"
                    onToggle={() =>
                      onUpdateCustomization({
                        pomodoroChimeEnabled: !customization.pomodoroChimeEnabled,
                      })
                    }
                  />
                </div>

                <div>
                  <div className="mb-1 flex items-center justify-between gap-2">
                    <span className="text-[10.5px] font-medium text-white/85">
                      Chime Volume
                    </span>
                    <motion.button
                      type="button"
                      onClick={onTestPomodoroChime}
                      whileHover={{ scale: 1.03 }}
                      whileTap={{ scale: 0.95 }}
                      transition={ISLAND_MICRO_SPRING}
                      className="oled-interactive flex cursor-pointer items-center gap-1 rounded-full px-2 py-0.5 text-[9.5px] font-semibold text-emerald-200 hover:border-emerald-400/40 hover:text-white"
                    >
                      <BellRing className="h-2.5 w-2.5 text-emerald-300" />
                      <span>Test Chime</span>
                    </motion.button>
                  </div>
                  <SegmentedPills
                    ariaLabel="Pomodoro Chime Volume"
                    options={CHIME_VOLUME_OPTIONS}
                    value={customization.pomodoroChimeVolume}
                    disabled={!customization.pomodoroChimeEnabled}
                    onChange={(pomodoroChimeVolume) =>
                      onUpdateCustomization({ pomodoroChimeVolume })
                    }
                  />
                </div>

                <div className="border-t border-white/[0.06] pt-2">
                  <p className="mb-1 text-[11px] font-medium text-white/92">
                    Motion Feel
                  </p>
                  <SegmentedPills
                    ariaLabel="Motion Feel"
                    options={ANIMATION_STYLE_OPTIONS}
                    value={customization.animationStyle}
                    onChange={(animationStyle) =>
                      onUpdateCustomization({ animationStyle })
                    }
                  />
                </div>
              </div>

              {/* Reset Customization to Defaults */}
              <motion.button
                type="button"
                onClick={() => {
                  onResetCustomization();
                  setResetConfirmed(true);
                  window.setTimeout(() => setResetConfirmed(false), 1500);
                }}
                whileHover={{ scale: 1.01 }}
                whileTap={{ scale: 0.985 }}
                transition={ISLAND_MICRO_SPRING}
                className={`flex w-full cursor-pointer items-center justify-center gap-1.5 rounded-xl border px-2.5 py-2 text-[10.5px] font-medium transition-colors ${
                  resetConfirmed
                    ? "border-emerald-400/40 bg-emerald-500/18 text-emerald-200"
                    : isDefaultShellCustomization(customization)
                      ? "border-white/[0.08] bg-[#101014] text-[#8E8E93] hover:border-white/16 hover:text-white/85"
                      : "border-white/14 bg-[#15151b] text-white/90 hover:border-white/25 hover:bg-[#1c1c24] hover:text-white"
                }`}
              >
                {resetConfirmed ? (
                  <>
                    <Check className="h-3.5 w-3.5 text-emerald-300" />
                    <span>Customization Reset to Defaults</span>
                  </>
                ) : (
                  <>
                    <RotateCcw className="h-3.5 w-3.5 text-sky-300" />
                    <span>Reset Customization to Defaults</span>
                  </>
                )}
              </motion.button>
            </div>
          )}
        </div>
      )}
    </div>
  );
}

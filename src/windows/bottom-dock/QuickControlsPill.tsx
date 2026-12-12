import { useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { AnimatePresence, motion } from "framer-motion";
import {
  ArrowLeft,
  Battery,
  BatteryCharging,
  Bell,
  BellOff,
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
  Settings,
  SlidersHorizontal,
  Smartphone,
  Speaker,
  Sun,
  Volume2,
  VolumeX,
  Wifi,
  WifiOff,
} from "lucide-react";
import { GLASS_SPRING_TRANSITION, GlassSurface } from "@/components/glass/GlassSurface";
import type {
  AudioOutputDevice,
  AudioSessionVolume,
  BatteryDevice,
  BluetoothDeviceInfo,
  MaximizedDockBehavior,
  NotificationsState,
  QuickControlsState,
  TaskbarSettings,
  WifiNetwork,
} from "@/types/ipc";
import { MAXIMIZED_BEHAVIOR_OPTIONS, describeMaximizedBehavior } from "./dockHelpers";

export type ControlsSubView = "main" | "wifi" | "bluetooth" | "sound" | "shell";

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

export function useQuickControlsState(isOpen: boolean) {
  const [controls, setControls] = useState<QuickControlsState>(DEFAULT_CONTROLS);

  const refresh = useCallback(() => {
    void invoke<QuickControlsState>("get_quick_controls_state")
      .then((next) => setControls(next))
      .catch(() => {});
  }, []);

  useEffect(() => {
    refresh();
    const timer = window.setInterval(refresh, isOpen ? 2500 : 8000);
    return () => window.clearInterval(timer);
  }, [isOpen, refresh]);

  return { controls, setControls, refresh };
}

function ControlCenterSlider({
  value,
  onChange,
  ariaLabel,
  accentClass,
  disabled = false,
  compact = false,
}: {
  value: number;
  onChange: (nextValue: number) => void;
  ariaLabel: string;
  accentClass: string;
  disabled?: boolean;
  compact?: boolean;
}) {
  const clamped = Math.max(0, Math.min(100, value));
  return (
    <div
      className={`relative w-full overflow-hidden rounded-full border border-white/12 bg-[#18181d] ${
        compact ? "h-4" : "h-6"
      } ${disabled ? "opacity-45" : ""}`}
    >
      <div
        className={`pointer-events-none h-full rounded-full transition-[width] duration-75 ${accentClass}`}
        style={{ width: `${clamped}%` }}
      />
      <input
        type="range"
        min={0}
        max={100}
        value={clamped}
        disabled={disabled}
        onChange={(e) => onChange(Number(e.target.value))}
        aria-label={ariaLabel}
        className="absolute inset-0 h-full w-full cursor-pointer opacity-0 disabled:cursor-not-allowed"
      />
    </div>
  );
}

export function QuickControlsPill({
  controls,
  laptopBattery,
  notificationsState,
  isOpen,
  isNotificationsOpen,
  isShellOpen,
  onToggle,
  onToggleNotifications,
  onToggleShellSettings,
}: {
  controls: QuickControlsState;
  laptopBattery: BatteryDevice | null;
  notificationsState: NotificationsState;
  isOpen: boolean;
  isNotificationsOpen: boolean;
  isShellOpen: boolean;
  onToggle: () => void;
  onToggleNotifications: () => void;
  onToggleShellSettings: () => void;
}) {
  const unread = notificationsState.unreadCount;

  return (
    <div className="flex items-center gap-1.5">
      <button
        type="button"
        onClick={onToggle}
        title="Control Center — Wi-Fi, Bluetooth, Display & Sound"
        className="cursor-pointer outline-none"
      >
        <GlassSurface
          className={`flex h-11 items-center gap-2 px-3 text-[11px] transition-colors ${
            isOpen
              ? "border-emerald-400/50 bg-[#141418] text-white"
              : "text-white/85 hover:border-white/22 hover:bg-[#111114]"
          }`}
        >
          {controls.wifiConnected ? (
            <Wifi className="h-3.5 w-3.5 text-sky-300" />
          ) : controls.wifiEnabled ? (
            <Wifi className="h-3.5 w-3.5 text-white/60" />
          ) : (
            <WifiOff className="h-3.5 w-3.5 text-white/40" />
          )}

          {controls.bluetoothEnabled ? (
            <Bluetooth className="h-3.5 w-3.5 text-indigo-300" />
          ) : (
            <BluetoothOff className="h-3.5 w-3.5 text-white/40" />
          )}

          <span className="h-3 w-px bg-white/12" />

          <div className="flex items-center gap-1 tabular-nums">
            {controls.isMuted ? (
              <VolumeX className="h-3.5 w-3.5 text-rose-300" />
            ) : (
              <Volume2 className="h-3.5 w-3.5 text-emerald-300" />
            )}
            <span>{controls.isMuted ? "0%" : `${controls.volumePercent}%`}</span>
          </div>

          {laptopBattery && (
            <>
              <span className="h-3 w-px bg-white/12" />
              <div className="flex items-center gap-1 tabular-nums">
                {laptopBattery.isCharging ? (
                  <BatteryCharging className="h-3.5 w-3.5 text-emerald-300" />
                ) : (
                  <Battery
                    className={`h-3.5 w-3.5 ${
                      laptopBattery.percentage <= 20 ? "text-rose-300" : "text-white/80"
                    }`}
                  />
                )}
                <span>{laptopBattery.percentage}%</span>
              </div>
            </>
          )}
        </GlassSurface>
      </button>

      <button
        type="button"
        onClick={onToggleNotifications}
        title={
          notificationsState.dndEnabled
            ? "Notifications (Do Not Disturb On)"
            : "Notification Center"
        }
        aria-label="Toggle Notification Center"
        className="relative cursor-pointer outline-none"
      >
        <GlassSurface
          className={`flex h-11 w-11 items-center justify-center transition-colors ${
            isNotificationsOpen
              ? "border-sky-400/50 bg-[#141418] text-white"
              : notificationsState.dndEnabled
                ? "text-indigo-300 hover:border-white/22 hover:bg-[#111114]"
                : "text-white/80 hover:border-white/22 hover:bg-[#111114] hover:text-white"
          }`}
        >
          {notificationsState.dndEnabled ? (
            <BellOff className="h-3.5 w-3.5" />
          ) : (
            <Bell className="h-3.5 w-3.5" />
          )}
        </GlassSurface>
        {unread > 0 && !notificationsState.dndEnabled && (
          <span className="pointer-events-none absolute top-1.5 right-1.5 flex h-4 min-w-[16px] items-center justify-center rounded-full bg-rose-500 px-1 text-[9px] font-bold text-white shadow-[0_0_8px_rgba(244,63,94,0.75)] tabular-nums">
            {unread > 9 ? "9+" : unread}
          </span>
        )}
      </button>

      <button
        type="button"
        onClick={onToggleShellSettings}
        title="Shell & Taskbar Settings"
        aria-label="Shell & Taskbar Settings"
        className="cursor-pointer outline-none"
      >
        <GlassSurface
          className={`flex h-11 w-11 items-center justify-center transition-colors ${
            isShellOpen
              ? "border-emerald-400/50 bg-[#141418] text-white"
              : "text-white/80 hover:border-white/22 hover:bg-[#111114] hover:text-white"
          }`}
        >
          <Settings className="h-3.5 w-3.5" />
        </GlassSurface>
      </button>
    </div>
  );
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

export function QuickControlsPopover({
  controls,
  taskbarSettings,
  subView,
  onChangeSubView,
  onUpdateControls,
  onRefreshControls,
  onUpdateTaskbarSettings,
  onQuitLimzShell,
}: {
  controls: QuickControlsState;
  taskbarSettings: TaskbarSettings;
  subView: ControlsSubView;
  onChangeSubView: (view: ControlsSubView) => void;
  onUpdateControls: (updater: (prev: QuickControlsState) => QuickControlsState) => void;
  onRefreshControls?: () => void;
  onUpdateTaskbarSettings: (next: TaskbarSettings) => void;
  onQuitLimzShell: () => void;
}) {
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

  return (
    <GlassSurface className="w-[310px] rounded-2xl p-3 text-xs">
      <AnimatePresence mode="wait" initial={false}>
        {subView === "main" && (
          <motion.div
            key="main"
            initial={{ opacity: 0, x: -8 }}
            animate={{ opacity: 1, x: 0 }}
            exit={{ opacity: 0, x: -8 }}
            transition={GLASS_SPRING_TRANSITION}
            style={{ willChange: "transform, opacity" }}
          >
            <div className="mb-2.5 flex items-center justify-between">
              <div className="flex items-center gap-1.5 font-semibold text-white/95">
                <SlidersHorizontal className="h-3.5 w-3.5 text-emerald-300" />
                <span>Control Center</span>
              </div>
              <button
                type="button"
                onClick={() => onChangeSubView("shell")}
                title="Shell & Taskbar Settings"
                aria-label="Shell & Taskbar Settings"
                className="oled-interactive flex h-6 w-6 cursor-pointer items-center justify-center rounded-lg text-white/70 transition-colors hover:text-white"
              >
                <Settings className="h-3.5 w-3.5" />
              </button>
            </div>

            {/* Top Section: Wi-Fi & Bluetooth Capsule Grid */}
            <div className="mb-2.5 grid grid-cols-2 gap-2">
              <div
                className={`flex items-stretch overflow-hidden rounded-2xl border transition-colors ${
                  controls.wifiEnabled
                    ? "border-sky-400/35 bg-[#121722] text-white"
                    : "border-white/10 bg-[#111114] text-white/70"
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
                        : "bg-white/[0.06] text-white/45"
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
                    <p className="mt-0.5 truncate text-[9.5px] text-white/60">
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
                  className="flex cursor-pointer items-center border-l border-white/10 px-1.5 text-white/55 transition-colors hover:bg-white/[0.08] hover:text-white"
                >
                  <ChevronRight className="h-3.5 w-3.5" />
                </button>
              </div>

              <div
                className={`flex items-stretch overflow-hidden rounded-2xl border transition-colors ${
                  controls.bluetoothEnabled
                    ? "border-indigo-400/35 bg-[#141524] text-white"
                    : "border-white/10 bg-[#111114] text-white/70"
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
                        : "bg-white/[0.06] text-white/45"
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
                    <p className="mt-0.5 truncate text-[9.5px] text-white/60">
                      {controls.bluetoothEnabled ? "On" : "Off"}
                    </p>
                  </div>
                </button>
                <button
                  type="button"
                  onClick={() => onChangeSubView("bluetooth")}
                  title="Show paired Bluetooth devices"
                  aria-label="Show paired Bluetooth devices"
                  className="flex cursor-pointer items-center border-l border-white/10 px-1.5 text-white/55 transition-colors hover:bg-white/[0.08] hover:text-white"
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
                <span className="text-[11px] font-semibold text-white/85 tabular-nums">
                  {controls.brightnessSupported && controls.brightnessPercent !== null
                    ? `${controls.brightnessPercent}%`
                    : "N/A"}
                </span>
              </div>
              {controls.brightnessSupported && controls.brightnessPercent !== null ? (
                <ControlCenterSlider
                  value={controls.brightnessPercent}
                  onChange={handleBrightnessChange}
                  ariaLabel="Display Brightness"
                  accentClass="bg-gradient-to-r from-amber-300 to-amber-200"
                />
              ) : (
                <p className="py-1 text-[10px] text-white/45">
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
                  <button
                    type="button"
                    onClick={() => onChangeSubView("sound")}
                    title="Sound Output & App Volume Mixer"
                    aria-label="Open Sound Output and App Mixer"
                    className="oled-interactive flex h-6 cursor-pointer items-center gap-0.5 rounded-lg px-1.5 text-[10px] text-white/75 transition-colors hover:text-white"
                  >
                    <Headphones className="h-3 w-3 text-emerald-300" />
                    <ChevronRight className="h-3 w-3" />
                  </button>
                </div>
              </div>
              <ControlCenterSlider
                value={controls.isMuted ? 0 : controls.volumePercent}
                onChange={handleVolumeChange}
                ariaLabel="Master Volume"
                accentClass="bg-gradient-to-r from-emerald-400 to-teal-300"
              />
            </div>

            {(wifiNotice || btNotice) && (
              <p className="mt-2 rounded-lg border border-amber-400/25 bg-[#19140c] px-2 py-1 text-[10px] text-amber-200">
                {wifiNotice ?? btNotice}
              </p>
            )}
          </motion.div>
        )}

        {subView === "sound" && (
          <motion.div
            key="sound"
            initial={{ opacity: 0, x: 10 }}
            animate={{ opacity: 1, x: 0 }}
            exit={{ opacity: 0, x: 10 }}
            transition={GLASS_SPRING_TRANSITION}
            style={{ willChange: "transform, opacity" }}
          >
            <div className="mb-2.5 flex items-center justify-between gap-2">
              <div className="flex items-center gap-1.5">
                <button
                  type="button"
                  onClick={() => onChangeSubView("main")}
                  aria-label="Back to Control Center"
                  className="oled-interactive flex h-6 w-6 cursor-pointer items-center justify-center rounded-lg text-white/75 hover:text-white"
                >
                  <ArrowLeft className="h-3.5 w-3.5" />
                </button>
                <span className="font-semibold text-white/95">Sound Mixer</span>
              </div>

              <div className="flex items-center gap-1.5">
                <span className="text-[10.5px] font-medium text-white/60 tabular-nums">
                  {controls.isMuted ? "Muted" : `${controls.volumePercent}%`}
                </span>
                <button
                  type="button"
                  onClick={() => {
                    onRefreshControls?.();
                    loadSoundPanel();
                  }}
                  disabled={loadingSound}
                  title="Refresh audio devices & apps"
                  aria-label="Refresh audio devices and apps"
                  className="oled-interactive flex h-6 w-6 cursor-pointer items-center justify-center rounded-lg text-white/75 hover:text-white disabled:opacity-40"
                >
                  <RefreshCw className={`h-3 w-3 ${loadingSound ? "animate-spin" : ""}`} />
                </button>
              </div>
            </div>

            {/* Output Devices */}
            <div className="mb-2.5">
              <p className="mb-1 text-[10px] font-semibold uppercase tracking-wider text-white/45">
                Output Device
              </p>
              {audioDevices.length === 0 ? (
                <p className="oled-card rounded-xl px-2.5 py-2 text-[10.5px] text-white/50">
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
                          : "border-white/10 bg-[#111114] text-white/75 hover:border-white/20 hover:bg-[#17171c] hover:text-white"
                      }`}
                    >
                      <div className="flex min-w-0 flex-1 items-center gap-2">
                        {dev.name.toLowerCase().includes("head") ||
                        dev.name.toLowerCase().includes("buds") ||
                        dev.name.toLowerCase().includes("pods") ? (
                          <Headphones
                            className={`h-3.5 w-3.5 shrink-0 ${
                              dev.isDefault ? "text-emerald-300" : "text-white/50"
                            }`}
                          />
                        ) : (
                          <Speaker
                            className={`h-3.5 w-3.5 shrink-0 ${
                              dev.isDefault ? "text-emerald-300" : "text-white/50"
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
            <div className="border-t border-white/10 pt-2">
              <p className="mb-1.5 text-[10px] font-semibold uppercase tracking-wider text-white/45">
                App Volume
              </p>
              {audioSessions.length === 0 ? (
                <p className="oled-card rounded-xl px-2.5 py-3 text-center text-[10.5px] text-white/45">
                  {loadingSound ? "Reading audio sessions..." : "No active app audio streams"}
                </p>
              ) : (
                <div className="pill-scroll max-h-[146px] space-y-1.5 overflow-y-auto pr-0.5">
                  {audioSessions.map((sess) => (
                    <div
                      key={sess.sessionId}
                      className="rounded-xl border border-white/[0.08] bg-[#111114] px-2.5 py-1.5"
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
                            <Speaker className="h-3.5 w-3.5 shrink-0 text-white/55" />
                          )}
                          <span className="truncate text-[11px] font-medium text-white/90">
                            {sess.name}
                          </span>
                        </div>

                        <div className="flex shrink-0 items-center gap-1.5">
                          <span className="text-[10px] text-white/55 tabular-nums">
                            {sess.isMuted ? "Muted" : `${sess.volumePercent}%`}
                          </span>
                          <button
                            type="button"
                            onClick={() =>
                              handleSessionMuteToggle(sess.sessionId, sess.isMuted)
                            }
                            aria-label={`Mute ${sess.name}`}
                            className="flex h-5 w-5 cursor-pointer items-center justify-center rounded-md bg-white/[0.05] text-white/75 transition-colors hover:bg-white/12 hover:text-white"
                          >
                            {sess.isMuted ? (
                              <VolumeX className="h-3 w-3 text-rose-300" />
                            ) : (
                              <Volume2 className="h-3 w-3 text-emerald-300" />
                            )}
                          </button>
                        </div>
                      </div>

                      <ControlCenterSlider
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

            <div className="mt-2 flex items-center justify-between border-t border-white/10 pt-2">
              <span className="text-[10px] text-white/40">
                {audioSessions.length} active {audioSessions.length === 1 ? "app" : "apps"}
              </span>
              <button
                type="button"
                onClick={() => openSettings("ms-settings:sound")}
                className="flex cursor-pointer items-center gap-1 text-[10px] text-white/55 transition-colors hover:text-white"
              >
                <span>Windows Sound Settings</span>
                <ExternalLink className="h-2.5 w-2.5" />
              </button>
            </div>
          </motion.div>
        )}

        {subView === "wifi" && (
          <motion.div
            key="wifi"
            initial={{ opacity: 0, x: 10 }}
            animate={{ opacity: 1, x: 0 }}
            exit={{ opacity: 0, x: 10 }}
            transition={GLASS_SPRING_TRANSITION}
            style={{ willChange: "transform, opacity" }}
          >
            <div className="mb-2 flex items-center justify-between gap-2">
              <div className="flex items-center gap-1.5">
                <button
                  type="button"
                  onClick={() => onChangeSubView("main")}
                  aria-label="Back to Control Center"
                  className="oled-interactive flex h-6 w-6 cursor-pointer items-center justify-center rounded-lg text-white/75 hover:text-white"
                >
                  <ArrowLeft className="h-3.5 w-3.5" />
                </button>
                <span className="font-semibold text-white/95">Wi-Fi</span>
              </div>

              <div className="flex items-center gap-1.5">
                <button
                  type="button"
                  onClick={() => loadWifiList(true)}
                  disabled={loadingWifi || !controls.wifiEnabled}
                  title="Refresh Wi-Fi list"
                  aria-label="Refresh Wi-Fi list"
                  className="oled-interactive flex h-6 w-6 cursor-pointer items-center justify-center rounded-lg text-white/75 hover:text-white disabled:cursor-not-allowed disabled:opacity-40"
                >
                  <RefreshCw className={`h-3 w-3 ${loadingWifi ? "animate-spin" : ""}`} />
                </button>
                <button
                  type="button"
                  onClick={handleToggleWifi}
                  className={`cursor-pointer rounded-full border px-2 py-0.5 text-[10px] font-medium transition-colors ${
                    controls.wifiEnabled
                      ? "border-sky-400/40 bg-sky-500/20 text-sky-200"
                      : "border-white/12 bg-[#141418] text-white/60 hover:text-white"
                  }`}
                >
                  {controls.wifiEnabled ? "On" : "Off"}
                </button>
              </div>
            </div>

            {!controls.wifiEnabled ? (
              <div className="oled-card rounded-xl px-3 py-5 text-center">
                <WifiOff className="mx-auto mb-1.5 h-5 w-5 text-white/35" />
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
                  <p className="py-5 text-center text-[11px] text-white/50">
                    Scanning nearby networks...
                  </p>
                ) : wifiNetworks.length === 0 ? (
                  <p className="py-5 text-center text-[11px] text-white/50">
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
                            : "border-white/10 bg-[#111114] hover:border-white/20 hover:bg-[#17171c]"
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
                                  : "text-white/50"
                            }`}
                          />
                          <div className="min-w-0 flex-1">
                            <div className="flex items-center gap-1">
                              <span className="truncate text-[11px] font-medium text-white/95">
                                {net.ssid}
                              </span>
                              {net.isSecured && (
                                <Lock className="h-2.5 w-2.5 shrink-0 text-white/45" />
                              )}
                            </div>
                            <p className="text-[10px] text-white/50 tabular-nums">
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
                            className="oled-interactive shrink-0 cursor-pointer rounded-md px-2 py-0.5 text-[10px] font-medium text-white/80 hover:text-white disabled:opacity-45"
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

            <div className="mt-2 flex items-center justify-between border-t border-white/10 pt-2">
              <span className="text-[10px] text-white/40">
                {wifiNetworks.length > 0 ? `${wifiNetworks.length} networks` : "WLAN"}
              </span>
              <button
                type="button"
                onClick={() => openSettings("ms-settings:network-wifi")}
                className="flex cursor-pointer items-center gap-1 text-[10px] text-white/55 transition-colors hover:text-white"
              >
                <span>More Settings</span>
                <ExternalLink className="h-2.5 w-2.5" />
              </button>
            </div>
          </motion.div>
        )}

        {subView === "bluetooth" && (
          <motion.div
            key="bluetooth"
            initial={{ opacity: 0, x: 10 }}
            animate={{ opacity: 1, x: 0 }}
            exit={{ opacity: 0, x: 10 }}
            transition={GLASS_SPRING_TRANSITION}
            style={{ willChange: "transform, opacity" }}
          >
            <div className="mb-2 flex items-center justify-between gap-2">
              <div className="flex items-center gap-1.5">
                <button
                  type="button"
                  onClick={() => onChangeSubView("main")}
                  aria-label="Back to Control Center"
                  className="oled-interactive flex h-6 w-6 cursor-pointer items-center justify-center rounded-lg text-white/75 hover:text-white"
                >
                  <ArrowLeft className="h-3.5 w-3.5" />
                </button>
                <span className="font-semibold text-white/95">Bluetooth</span>
              </div>

              <div className="flex items-center gap-1.5">
                <button
                  type="button"
                  onClick={loadBluetoothList}
                  disabled={loadingBt || !controls.bluetoothEnabled}
                  title="Refresh Bluetooth devices"
                  aria-label="Refresh Bluetooth devices"
                  className="oled-interactive flex h-6 w-6 cursor-pointer items-center justify-center rounded-lg text-white/75 hover:text-white disabled:cursor-not-allowed disabled:opacity-40"
                >
                  <RefreshCw className={`h-3 w-3 ${loadingBt ? "animate-spin" : ""}`} />
                </button>
                <button
                  type="button"
                  onClick={handleToggleBluetooth}
                  className={`cursor-pointer rounded-full border px-2 py-0.5 text-[10px] font-medium transition-colors ${
                    controls.bluetoothEnabled
                      ? "border-indigo-400/40 bg-indigo-500/20 text-indigo-200"
                      : "border-white/12 bg-[#141418] text-white/60 hover:text-white"
                  }`}
                >
                  {controls.bluetoothEnabled ? "On" : "Off"}
                </button>
              </div>
            </div>

            {!controls.bluetoothEnabled ? (
              <div className="oled-card rounded-xl px-3 py-5 text-center">
                <BluetoothOff className="mx-auto mb-1.5 h-5 w-5 text-white/35" />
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
                  <p className="py-5 text-center text-[11px] text-white/50">
                    Loading paired devices...
                  </p>
                ) : btDevices.length === 0 ? (
                  <p className="py-5 text-center text-[11px] text-white/50">
                    No paired Bluetooth devices
                  </p>
                ) : (
                  btDevices.map((dev) => (
                    <div
                      key={dev.id}
                      className={`flex items-center justify-between gap-2 rounded-xl border px-2.5 py-2 ${
                        dev.isConnected
                          ? "border-indigo-400/35 bg-[#141522]"
                          : "border-white/10 bg-[#111114]"
                      }`}
                    >
                      <div className="flex min-w-0 flex-1 items-center gap-2">
                        <div className="flex h-7 w-7 shrink-0 items-center justify-center rounded-lg border border-white/10 bg-[#18181b]">
                          <BtDeviceKindGlyph
                            kind={dev.deviceKind}
                            isConnected={dev.isConnected}
                          />
                        </div>
                        <div className="min-w-0">
                          <p className="truncate text-[11px] font-medium text-white/92">
                            {dev.name}
                          </p>
                          <p className="text-[10px] text-white/50">
                            {formatBtKindLabel(dev.deviceKind)}
                            {dev.batteryPercent !== null ? ` • ${dev.batteryPercent}%` : ""}
                          </p>
                        </div>
                      </div>

                      <span
                        className={`shrink-0 rounded-full border px-1.5 py-0.5 text-[9px] font-medium ${
                          dev.isConnected
                            ? "border-emerald-400/35 bg-emerald-500/18 text-emerald-200"
                            : "border-white/10 bg-[#18181b] text-white/50"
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

            <div className="mt-2 flex items-center justify-between border-t border-white/10 pt-2">
              <span className="text-[10px] text-white/40">
                {btDevices.filter((d) => d.isConnected).length} connected
              </span>
              <button
                type="button"
                onClick={() => openSettings("ms-settings:bluetooth")}
                className="flex cursor-pointer items-center gap-1 text-[10px] text-white/55 transition-colors hover:text-white"
              >
                <span>More Settings</span>
                <ExternalLink className="h-2.5 w-2.5" />
              </button>
            </div>
          </motion.div>
        )}

        {subView === "shell" && (
          <motion.div
            key="shell"
            initial={{ opacity: 0, x: 10 }}
            animate={{ opacity: 1, x: 0 }}
            exit={{ opacity: 0, x: 10 }}
            transition={GLASS_SPRING_TRANSITION}
            style={{ willChange: "transform, opacity" }}
          >
            <div className="mb-2.5 flex items-center justify-between gap-2">
              <div className="flex items-center gap-1.5">
                <button
                  type="button"
                  onClick={() => onChangeSubView("main")}
                  aria-label="Back to Control Center"
                  className="oled-interactive flex h-6 w-6 cursor-pointer items-center justify-center rounded-lg text-white/75 hover:text-white"
                >
                  <ArrowLeft className="h-3.5 w-3.5" />
                </button>
                <div className="flex items-center gap-1.5 font-semibold text-white/95">
                  <PanelBottom className="h-3.5 w-3.5 text-emerald-300" />
                  <span>Shell &amp; Taskbar</span>
                </div>
              </div>
              <span
                className={`rounded-full border px-2 py-0.5 text-[9px] font-medium ${
                  taskbarSettings.hideTaskbar
                    ? "border-emerald-400/35 bg-emerald-500/18 text-emerald-200"
                    : "border-white/12 bg-[#141418] text-white/60"
                }`}
              >
                {taskbarSettings.hideTaskbar ? "Active" : "Restored"}
              </span>
            </div>

            {/* Hide Windows Taskbar Toggle */}
            <div className="oled-card mb-2 flex items-center justify-between gap-2.5 rounded-xl p-2.5">
              <div className="min-w-0">
                <p className="text-[11px] font-medium text-white/95">
                  Hide Windows Taskbar
                </p>
                <p className="text-[10px] text-white/50">
                  Native multi-monitor taskbar replacement
                </p>
              </div>
              <button
                type="button"
                role="switch"
                aria-checked={taskbarSettings.hideTaskbar}
                aria-label="Hide Windows Taskbar"
                onClick={() =>
                  onUpdateTaskbarSettings({
                    ...taskbarSettings,
                    hideTaskbar: !taskbarSettings.hideTaskbar,
                  })
                }
                className={`relative h-5 w-9 shrink-0 cursor-pointer rounded-full border transition-colors ${
                  taskbarSettings.hideTaskbar
                    ? "border-emerald-400/50 bg-emerald-500/35"
                    : "border-white/15 bg-[#1b1b21]"
                }`}
              >
                <span
                  className={`block h-3.5 w-3.5 rounded-full transition-transform ${
                    taskbarSettings.hideTaskbar
                      ? "translate-x-4 bg-emerald-300"
                      : "translate-x-0.5 bg-white/65"
                  }`}
                />
              </button>
            </div>

            {/* Custom Keyboard Hook Toggle (Win Search & Alt+Tab) */}
            <div className="oled-card mb-2 flex items-center justify-between gap-2.5 rounded-xl p-2.5">
              <div className="min-w-0">
                <p className="text-[11px] font-medium text-white/95">
                  Custom Win Search &amp; Alt+Tab
                </p>
                <p className="text-[10px] text-white/50">
                  Global Win &amp; Alt+Tab overlay hooks
                </p>
              </div>
              <button
                type="button"
                role="switch"
                aria-checked={taskbarSettings.enableCustomHooks}
                aria-label="Custom Win Search and Alt+Tab"
                onClick={() =>
                  onUpdateTaskbarSettings({
                    ...taskbarSettings,
                    enableCustomHooks: !taskbarSettings.enableCustomHooks,
                  })
                }
                className={`relative h-5 w-9 shrink-0 cursor-pointer rounded-full border transition-colors ${
                  taskbarSettings.enableCustomHooks
                    ? "border-sky-400/50 bg-sky-500/35"
                    : "border-white/15 bg-[#1b1b21]"
                }`}
              >
                <span
                  className={`block h-3.5 w-3.5 rounded-full transition-transform ${
                    taskbarSettings.enableCustomHooks
                      ? "translate-x-4 bg-sky-300"
                      : "translate-x-0.5 bg-white/65"
                  }`}
                />
              </button>
            </div>

            {/* Maximized Behavior Selector */}
            <div className="oled-card mb-2 rounded-xl p-2.5">
              <p className="mb-1.5 text-[11px] font-medium text-white/95">
                Maximized Behavior
              </p>
              <div className="grid grid-cols-3 gap-1 rounded-lg border border-white/10 bg-[#0b0b0e] p-0.5">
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
                          : "border border-transparent text-white/55 hover:text-white/85"
                      }`}
                    >
                      {opt.label}
                    </button>
                  );
                })}
              </div>
              <p className="mt-1.5 text-[10px] leading-snug text-white/50">
                {describeMaximizedBehavior(taskbarSettings.maximizedBehavior)}
              </p>
            </div>

            {/* Emergency Shortcut Info */}
            <div className="mb-2 flex items-center justify-between rounded-xl border border-white/10 bg-[#0d0d10] px-2.5 py-1.5 text-[10px] text-white/55">
              <span>Emergency Restore</span>
              <kbd className="rounded border border-white/14 bg-[#18181e] px-1.5 py-0.5 font-mono text-[9px] text-white/85">
                Ctrl + Alt + Shift + R
              </kbd>
            </div>

            {/* Restore & Quit Button */}
            <button
              type="button"
              onClick={onQuitLimzShell}
              className="flex w-full cursor-pointer items-center justify-center gap-1.5 rounded-xl border border-rose-400/30 bg-[#1a0f13] px-2.5 py-2 text-[11px] font-medium text-rose-200 transition-colors hover:border-rose-400/50 hover:bg-rose-500/20"
            >
              <Power className="h-3.5 w-3.5 text-rose-300" />
              <span>Restore Taskbar &amp; Quit LimzShell</span>
            </button>
          </motion.div>
        )}
      </AnimatePresence>
    </GlassSurface>
  );
}

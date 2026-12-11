import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  Battery,
  BatteryCharging,
  Bell,
  Bluetooth,
  BluetoothOff,
  ExternalLink,
  SlidersHorizontal,
  Sun,
  Volume2,
  VolumeX,
  Wifi,
  WifiOff,
} from "lucide-react";
import { GlassSurface } from "@/components/glass/GlassSurface";
import type { BatteryDevice, QuickControlsState } from "@/types/ipc";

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

  const refresh = () => {
    void invoke<QuickControlsState>("get_quick_controls_state")
      .then((next) => setControls(next))
      .catch(() => {});
  };

  useEffect(() => {
    refresh();
    const timer = window.setInterval(refresh, isOpen ? 2500 : 8000);
    return () => window.clearInterval(timer);
  }, [isOpen]);

  return { controls, setControls, refresh };
}

export function QuickControlsPill({
  controls,
  laptopBattery,
  isOpen,
  onToggle,
  onTriggerQuickSettings,
}: {
  controls: QuickControlsState;
  laptopBattery: BatteryDevice | null;
  isOpen: boolean;
  onToggle: () => void;
  onTriggerQuickSettings: (kind: "quick-settings" | "notifications") => void;
}) {
  return (
    <div className="flex items-center gap-1.5">
      <button
        type="button"
        onClick={onToggle}
        title="Quick Controls — Volume, Brightness, Wi-Fi & Bluetooth"
        className="cursor-pointer outline-none"
      >
        <GlassSurface
          className={`flex h-11 items-center gap-2 px-3 text-[11px] transition ${
            isOpen
              ? "border-emerald-400/45 bg-white/12 text-white"
              : "text-white/85 hover:border-white/25 hover:bg-white/[0.08]"
          }`}
        >
          {controls.wifiConnected ? (
            <Wifi className="h-3.5 w-3.5 text-sky-300" />
          ) : (
            <WifiOff className="h-3.5 w-3.5 text-white/45" />
          )}

          {controls.bluetoothEnabled ? (
            <Bluetooth className="h-3.5 w-3.5 text-indigo-300" />
          ) : (
            <BluetoothOff className="h-3.5 w-3.5 text-white/40" />
          )}

          <span className="h-3 w-px bg-white/15" />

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
              <span className="h-3 w-px bg-white/15" />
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
        onClick={() => onTriggerQuickSettings("quick-settings")}
        onContextMenu={(e) => {
          e.preventDefault();
          onTriggerQuickSettings("notifications");
        }}
        title="Windows Quick Settings (Win+A) • Right-click: Notifications (Win+N)"
        aria-label="Open Windows Quick Settings"
        className="cursor-pointer outline-none"
      >
        <GlassSurface className="flex h-11 w-11 items-center justify-center text-white/80 transition hover:border-white/25 hover:bg-white/[0.08] hover:text-white">
          <Bell className="h-3.5 w-3.5" />
        </GlassSurface>
      </button>
    </div>
  );
}

export function QuickControlsPopover({
  controls,
  onUpdateControls,
}: {
  controls: QuickControlsState;
  onUpdateControls: (updater: (prev: QuickControlsState) => QuickControlsState) => void;
}) {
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

  const handleToggleBluetooth = () => {
    void invoke<boolean>("toggle_bluetooth_radio")
      .then((enabled) => {
        onUpdateControls((prev) => ({ ...prev, bluetoothEnabled: enabled }));
      })
      .catch(() => {
        void invoke("open_windows_settings", { uri: "ms-settings:bluetooth" }).catch(() => {});
      });
  };

  const openSettings = (uri: string) => {
    void invoke("open_windows_settings", { uri }).catch(() => {});
  };

  return (
    <GlassSurface className="w-[276px] rounded-2xl p-3 text-xs">
      <div className="mb-2.5 flex items-center justify-between">
        <div className="flex items-center gap-1.5 font-semibold text-white/95">
          <SlidersHorizontal className="h-3.5 w-3.5 text-emerald-300" />
          <span>Quick Controls</span>
        </div>
        <button
          type="button"
          onClick={() => openSettings("ms-settings:sound")}
          className="text-[10px] text-white/55 transition hover:text-white"
        >
          Sound Settings
        </button>
      </div>

      {/* Volume Slider */}
      <div className="mb-2.5 rounded-xl border border-white/10 bg-white/[0.04] p-2.5">
        <div className="mb-1.5 flex items-center justify-between">
          <button
            type="button"
            onClick={handleToggleMute}
            className="flex items-center gap-1.5 text-[11px] font-medium text-white/90 hover:text-white"
          >
            {controls.isMuted ? (
              <VolumeX className="h-3.5 w-3.5 text-rose-300" />
            ) : (
              <Volume2 className="h-3.5 w-3.5 text-emerald-300" />
            )}
            <span>Volume</span>
          </button>
          <span className="text-[11px] font-semibold text-white/90 tabular-nums">
            {controls.isMuted ? "Muted" : `${controls.volumePercent}%`}
          </span>
        </div>
        <input
          type="range"
          min={0}
          max={100}
          value={controls.volumePercent}
          onChange={(e) => handleVolumeChange(Number(e.target.value))}
          aria-label="Master Volume"
          className="h-1.5 w-full cursor-pointer accent-emerald-400"
        />
      </div>

      {/* Brightness Slider */}
      <div className="mb-2.5 rounded-xl border border-white/10 bg-white/[0.04] p-2.5">
        <div className="mb-1.5 flex items-center justify-between">
          <div className="flex items-center gap-1.5 text-[11px] font-medium text-white/90">
            <Sun className="h-3.5 w-3.5 text-amber-300" />
            <span>Brightness</span>
          </div>
          <span className="text-[11px] font-semibold text-white/80 tabular-nums">
            {controls.brightnessSupported && controls.brightnessPercent !== null
              ? `${controls.brightnessPercent}%`
              : "N/A"}
          </span>
        </div>
        {controls.brightnessSupported && controls.brightnessPercent !== null ? (
          <input
            type="range"
            min={0}
            max={100}
            value={controls.brightnessPercent}
            onChange={(e) => handleBrightnessChange(Number(e.target.value))}
            aria-label="Display Brightness"
            className="h-1.5 w-full cursor-pointer accent-amber-300"
          />
        ) : (
          <p className="text-[10px] text-white/45">
            Hardware brightness control not exposed by this display
          </p>
        )}
      </div>

      {/* Connectivity Cards */}
      <div className="grid grid-cols-2 gap-1.5">
        <button
          type="button"
          onClick={() => openSettings("ms-settings:network-wifi")}
          className={`flex items-center justify-between rounded-xl border px-2.5 py-2 text-left transition ${
            controls.wifiConnected
              ? "border-sky-400/35 bg-sky-500/15 text-white"
              : "border-white/10 bg-white/[0.04] text-white/70 hover:bg-white/10"
          }`}
        >
          <div className="min-w-0">
            <div className="flex items-center gap-1 text-[11px] font-medium">
              {controls.wifiConnected ? (
                <Wifi className="h-3.5 w-3.5 shrink-0 text-sky-300" />
              ) : (
                <WifiOff className="h-3.5 w-3.5 shrink-0 text-white/50" />
              )}
              <span>Network</span>
            </div>
            <p className="mt-0.5 truncate text-[10px] text-white/60">
              {controls.networkLabel}
            </p>
          </div>
          <ExternalLink className="h-3 w-3 shrink-0 text-white/45" />
        </button>

        <div
          className={`flex items-center justify-between rounded-xl border px-2.5 py-2 transition ${
            controls.bluetoothEnabled
              ? "border-indigo-400/35 bg-indigo-500/18 text-white"
              : "border-white/10 bg-white/[0.04] text-white/70"
          }`}
        >
          <button
            type="button"
            onClick={handleToggleBluetooth}
            className="min-w-0 flex-1 text-left"
          >
            <div className="flex items-center gap-1 text-[11px] font-medium">
              {controls.bluetoothEnabled ? (
                <Bluetooth className="h-3.5 w-3.5 shrink-0 text-indigo-300" />
              ) : (
                <BluetoothOff className="h-3.5 w-3.5 shrink-0 text-white/50" />
              )}
              <span>Bluetooth</span>
            </div>
            <p className="mt-0.5 truncate text-[10px] text-white/60">
              {controls.bluetoothEnabled ? "On" : "Off"}
            </p>
          </button>
          <button
            type="button"
            onClick={() => openSettings("ms-settings:bluetooth")}
            title="Open Bluetooth Settings"
            aria-label="Open Bluetooth Settings"
            className="ml-1 rounded p-0.5 text-white/50 transition hover:bg-white/15 hover:text-white"
          >
            <ExternalLink className="h-3 w-3" />
          </button>
        </div>
      </div>
    </GlassSurface>
  );
}

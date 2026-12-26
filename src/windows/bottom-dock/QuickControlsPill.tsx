import { lazy, Suspense, useCallback, useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { resolveShellSpringPresets } from "@/stores/shellCustomization";
import { recordDiagnosticError } from "@/lib/diagnostics";
import {
  SHELL_EVENTS,
  type QuickControlsState,
  type ShellCustomizationConfig,
  type SystemBrightnessEvent,
  type SystemVolumeEvent,
  type TaskbarSettings,
} from "@/types/ipc";
import { ControlCenterPanel } from "./components/right-island/ControlCenterPanel";
import { ShellSettingsPanel } from "./components/right-island/ShellSettingsPanel";
import type { WeatherLocation } from "./dockHelpers";

const loadAudioMixerPanel = () =>
  import("./components/right-island/AudioMixerPanel").then((mod) => ({
    default: mod.AudioMixerPanel,
  }));
const loadWifiPanel = () =>
  import("./components/right-island/WifiPanel").then((mod) => ({
    default: mod.WifiPanel,
  }));
const loadBluetoothPanel = () =>
  import("./components/right-island/BluetoothPanel").then((mod) => ({
    default: mod.BluetoothPanel,
  }));

const AudioMixerPanel = lazy(loadAudioMixerPanel);
const WifiPanel = lazy(loadWifiPanel);
const BluetoothPanel = lazy(loadBluetoothPanel);

export function preloadAudioMixerPanel() {
  void loadAudioMixerPanel();
}

export function preloadWifiPanel() {
  void loadWifiPanel();
}

export function preloadBluetoothPanel() {
  void loadBluetoothPanel();
}

export type ControlsSubView = "main" | "wifi" | "bluetooth" | "sound" | "shell";
export type ShellSettingsSubTab = "general" | "customization";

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
      .catch((err) => recordDiagnosticError("controls.get_state", err));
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
      .then((u) => (active ? unlisteners.push(u) : u()))
      .catch((err) => recordDiagnosticError("controls.listen.volume", err));

    void listen<SystemBrightnessEvent>(SHELL_EVENTS.SYSTEM_BRIGHTNESS_CHANGED, (event) => {
      if (!active) return;
      setControls((prev) => ({
        ...prev,
        brightnessSupported: true,
        brightnessPercent: event.payload.level,
      }));
    })
      .then((u) => (active ? unlisteners.push(u) : u()))
      .catch((err) => recordDiagnosticError("controls.listen.brightness", err));

    return () => {
      active = false;
      for (const u of unlisteners) u();
    };
  }, [paused]);

  return { controls, setControls, refresh };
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
  const [wifiNotice, setWifiNotice] = useState<string | null>(null);
  const [btNotice, setBtNotice] = useState<string | null>(null);

  const springs = resolveShellSpringPresets(customization.animationStyle);

  const handleVolumeChange = (nextPct: number) => {
    onUpdateControls((prev) => ({
      ...prev,
      volumePercent: nextPct,
      isMuted: nextPct === 0 ? prev.isMuted : false,
    }));
    void invoke<number>("set_master_volume", { percent: nextPct }).catch((err) =>
      recordDiagnosticError("controls.set_master_volume", err),
    );
    if (controls.isMuted && nextPct > 0) {
      void invoke<boolean>("set_master_mute", { muted: false }).catch((err) =>
        recordDiagnosticError("controls.set_master_mute", err),
      );
    }
  };

  const handleToggleMute = () => {
    const nextMuted = !controls.isMuted;
    onUpdateControls((prev) => ({ ...prev, isMuted: nextMuted }));
    void invoke<boolean>("set_master_mute", { muted: nextMuted }).catch((err) =>
      recordDiagnosticError("controls.set_master_mute", err),
    );
  };

  const handleBrightnessChange = (nextPct: number) => {
    onUpdateControls((prev) => ({ ...prev, brightnessPercent: nextPct }));
    void invoke<number>("set_brightness", { percent: nextPct }).catch((err) =>
      recordDiagnosticError("controls.set_brightness", err),
    );
  };

  const handleToggleWifi = (onEnabledScan?: () => void) => {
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
            onEnabledScan?.();
          }
        }, 450);
      })
      .catch((err) => {
        setWifiNotice(typeof err === "string" ? err : "Wi-Fi toggle unavailable");
      });
  };

  const handleToggleBluetooth = (onEnabledLoad?: () => void) => {
    setBtNotice(null);
    void invoke<boolean>("toggle_bluetooth_radio")
      .then((enabled) => {
        onUpdateControls((prev) => ({ ...prev, bluetoothEnabled: enabled }));
        window.setTimeout(() => {
          onRefreshControls?.();
          if (enabled && subView === "bluetooth") {
            onEnabledLoad?.();
          }
        }, 400);
      })
      .catch((err) => {
        setBtNotice(typeof err === "string" ? err : "Bluetooth toggle unavailable");
      });
  };

  const openSettings = (uri: string) => {
    void invoke("open_windows_settings", { uri }).catch((err) =>
      recordDiagnosticError("controls.open_windows_settings", err),
    );
  };

  return (
    <div className="p-3.5 text-[13px]">
      {subView === "main" && (
        <ControlCenterPanel
          controls={controls}
          dndEnabled={dndEnabled}
          wifiNotice={wifiNotice}
          btNotice={btNotice}
          indicatorTransition={springs.indicatorTransition}
          onOpenSubView={onChangeSubView}
          onToggleWifi={() => handleToggleWifi()}
          onToggleBluetooth={() => handleToggleBluetooth()}
          onToggleDnd={onToggleDnd}
          onBrightnessChange={handleBrightnessChange}
          onVolumeChange={handleVolumeChange}
          onToggleMute={handleToggleMute}
        />
      )}

      <Suspense fallback={null}>
        {subView === "sound" && (
          <AudioMixerPanel
            controls={controls}
            indicatorTransition={springs.indicatorTransition}
            onBack={() => onChangeSubView("main")}
            onRefreshControls={onRefreshControls}
            onOpenSettings={openSettings}
          />
        )}

        {subView === "wifi" && (
          <WifiPanel
            controls={controls}
            wifiNotice={wifiNotice}
            indicatorTransition={springs.indicatorTransition}
            onSetWifiNotice={setWifiNotice}
            onBack={() => onChangeSubView("main")}
            onToggleWifi={handleToggleWifi}
            onUpdateControls={onUpdateControls}
            onRefreshControls={onRefreshControls}
            onOpenSettings={openSettings}
          />
        )}

        {subView === "bluetooth" && (
          <BluetoothPanel
            controls={controls}
            btNotice={btNotice}
            onSetBtNotice={setBtNotice}
            onBack={() => onChangeSubView("main")}
            onToggleBluetooth={handleToggleBluetooth}
            onOpenSettings={openSettings}
          />
        )}
      </Suspense>

      {subView === "shell" && (
        <ShellSettingsPanel
          taskbarSettings={taskbarSettings}
          customization={customization}
          onBack={() => onChangeSubView("main")}
          onUpdateTaskbarSettings={onUpdateTaskbarSettings}
          onUpdateCustomization={onUpdateCustomization}
          onResetCustomization={onResetCustomization}
          onWeatherLocationResolved={onWeatherLocationResolved}
          onTestPomodoroChime={onTestPomodoroChime}
          onQuitLimzShell={onQuitLimzShell}
        />
      )}
    </div>
  );
}

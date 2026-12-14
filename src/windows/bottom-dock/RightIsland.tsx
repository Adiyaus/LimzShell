import type { RefObject } from "react";
import { motion } from "framer-motion";
import {
  Battery,
  BatteryCharging,
  Bluetooth,
  BluetoothOff,
  Settings,
  Volume2,
  VolumeX,
  Wifi,
  WifiOff,
} from "lucide-react";
import type {
  BatteryDevice,
  QuickControlsState,
  TaskbarSettings,
} from "@/types/ipc";
import {
  ISLAND_MICRO_SPRING,
  ISLAND_MORPH_SPRING,
  MorphingIslandShell,
} from "./MorphingIslandShell";
import { QuickControlsPanel, type ControlsSubView } from "./QuickControlsPill";

export type RightIslandMode =
  | "controls"
  | "wifi"
  | "bluetooth"
  | "sound"
  | "shell"
  | null;

interface RightIslandProps {
  islandRef: RefObject<HTMLDivElement | null>;
  mode: RightIslandMode;
  controls: QuickControlsState;
  laptopBattery: BatteryDevice | null;
  taskbarSettings: TaskbarSettings;
  onSelectMode: (next: RightIslandMode) => void;
  onUpdateControls: (updater: (prev: QuickControlsState) => QuickControlsState) => void;
  onRefreshControls: () => void;
  onUpdateTaskbarSettings: (next: TaskbarSettings) => void;
  onQuitLimzShell: () => void;
  onBoundsChange: () => void;
  onSettled: () => void;
}

function resolveControlsSubView(mode: RightIslandMode): ControlsSubView {
  switch (mode) {
    case "wifi":
    case "bluetooth":
    case "sound":
    case "shell":
      return mode;
    default:
      return "main";
  }
}

export function RightIsland({
  islandRef,
  mode,
  controls,
  laptopBattery,
  taskbarSettings,
  onSelectMode,
  onUpdateControls,
  onRefreshControls,
  onUpdateTaskbarSettings,
  onQuitLimzShell,
  onBoundsChange,
  onSettled,
}: RightIslandProps) {
  const isControlsGroupActive =
    mode === "controls" || mode === "wifi" || mode === "bluetooth" || mode === "sound";

  const expandedWidth =
    mode === "sound"
      ? 340
      : mode === "shell"
        ? 332
        : 326;

  const fallbackExpandedHeight =
    mode === "shell"
      ? 496
      : mode === "sound"
        ? 356
        : 292;

  const handleToggleControlsTrigger = () => {
    if (mode === "controls") {
      onSelectMode(null);
    } else {
      onSelectMode("controls");
    }
  };

  const handleToggleShellTrigger = () => {
    onSelectMode(mode === "shell" ? null : "shell");
  };

  return (
    <MorphingIslandShell
      islandRef={islandRef}
      isExpanded={mode !== null}
      expandedKey={mode ?? "idle"}
      expandedWidth={expandedWidth}
      fallbackExpandedHeight={fallbackExpandedHeight}
      onBoundsChange={onBoundsChange}
      onSettled={onSettled}
      expandedContent={
        mode !== null ? (
          <QuickControlsPanel
            controls={controls}
            taskbarSettings={taskbarSettings}
            subView={resolveControlsSubView(mode)}
            onChangeSubView={(sub) =>
              onSelectMode(sub === "main" ? "controls" : sub)
            }
            onUpdateControls={onUpdateControls}
            onRefreshControls={onRefreshControls}
            onUpdateTaskbarSettings={onUpdateTaskbarSettings}
            onQuitLimzShell={onQuitLimzShell}
          />
        ) : null
      }
      bottomBar={
        <div className="flex items-center gap-1 px-2">
          {/* Quick Controls Trigger */}
          <motion.button
            type="button"
            onClick={handleToggleControlsTrigger}
            whileHover={{ scale: 1.02 }}
            whileTap={{ scale: 0.96 }}
            transition={ISLAND_MICRO_SPRING}
            title="Control Center — Wi-Fi, Bluetooth, Display & Sound"
            className={`relative flex h-9 cursor-pointer items-center gap-2 rounded-full px-2.5 text-[11px] transition-colors outline-none ${
              isControlsGroupActive
                ? "text-white"
                : "text-white/85 hover:bg-white/[0.05] hover:text-white"
            }`}
          >
            {isControlsGroupActive && (
              <motion.span
                layoutId="right-island-active-pill"
                transition={ISLAND_MORPH_SPRING}
                className="absolute inset-0 rounded-full border border-emerald-400/35 bg-white/[0.08]"
              />
            )}

            <span className="relative z-10 flex items-center gap-2">
              {controls.wifiConnected ? (
                <Wifi className="h-3.5 w-3.5 text-sky-300" />
              ) : controls.wifiEnabled ? (
                <Wifi className="h-3.5 w-3.5 text-white/65" />
              ) : (
                <WifiOff className="h-3.5 w-3.5 text-[#8E8E93]" />
              )}

              {controls.bluetoothEnabled ? (
                <Bluetooth className="h-3.5 w-3.5 text-indigo-300" />
              ) : (
                <BluetoothOff className="h-3.5 w-3.5 text-[#8E8E93]" />
              )}

              <span className="h-3 w-px bg-white/14" />

              <span className="flex items-center gap-1 tabular-nums">
                {controls.isMuted ? (
                  <VolumeX className="h-3.5 w-3.5 text-rose-300" />
                ) : (
                  <Volume2 className="h-3.5 w-3.5 text-emerald-300" />
                )}
                <span className="font-medium">
                  {controls.isMuted ? "0%" : `${controls.volumePercent}%`}
                </span>
              </span>

              {laptopBattery && (
                <>
                  <span className="h-3 w-px bg-white/14" />
                  <span className="flex items-center gap-1 tabular-nums">
                    {laptopBattery.isCharging ? (
                      <BatteryCharging className="h-3.5 w-3.5 text-emerald-300" />
                    ) : (
                      <Battery
                        className={`h-3.5 w-3.5 ${
                          laptopBattery.percentage <= 20
                            ? "text-rose-300"
                            : "text-white/85"
                        }`}
                      />
                    )}
                    <span className="font-medium">{laptopBattery.percentage}%</span>
                  </span>
                </>
              )}
            </span>
          </motion.button>

          <span aria-hidden="true" className="h-4 w-px shrink-0 bg-white/10" />

          {/* Shell & Taskbar Settings Trigger */}
          <motion.button
            type="button"
            onClick={handleToggleShellTrigger}
            whileHover={{ scale: 1.05 }}
            whileTap={{ scale: 0.93 }}
            transition={ISLAND_MICRO_SPRING}
            title="Shell & Taskbar Settings"
            aria-label="Shell & Taskbar Settings"
            className={`relative flex h-9 w-9 cursor-pointer items-center justify-center rounded-full transition-colors outline-none ${
              mode === "shell"
                ? "text-white"
                : "text-white/80 hover:bg-white/[0.05] hover:text-white"
            }`}
          >
            {mode === "shell" && (
              <motion.span
                layoutId="right-island-active-pill"
                transition={ISLAND_MORPH_SPRING}
                className="absolute inset-0 rounded-full border border-emerald-400/35 bg-white/[0.08]"
              />
            )}
            <Settings className="relative z-10 h-3.5 w-3.5" />
          </motion.button>
        </div>
      }
    />
  );
}

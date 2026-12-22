import type { RefObject } from "react";
import { motion } from "framer-motion";
import {
  IconBattery,
  IconBatteryCharging,
  IconBluetooth,
  IconBluetoothOff,
  IconMoon,
  IconSettings,
  IconVolumeHigh,
  IconVolumeMute,
  IconWifi,
  IconWifiOff,
} from "@/components/icons/ShellIcons";
import { resolveShellSpringPresets } from "@/stores/shellCustomization";
import type {
  BatteryDevice,
  QuickControlsState,
  ShellCustomizationConfig,
  TaskbarSettings,
} from "@/types/ipc";
import { getBottomDockSizeMetrics } from "./dockHelpers";
import { MorphingIslandShell } from "./MorphingIslandShell";
import { QuickControlsPanel, type ControlsSubView } from "./QuickControlsPill";
import type { WeatherLocation } from "./dockHelpers";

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
  dndEnabled: boolean;
  laptopBattery: BatteryDevice | null;
  taskbarSettings: TaskbarSettings;
  customization: ShellCustomizationConfig;
  onSelectMode: (next: RightIslandMode) => void;
  onUpdateControls: (updater: (prev: QuickControlsState) => QuickControlsState) => void;
  onRefreshControls: () => void;
  onToggleDnd: () => void;
  onUpdateTaskbarSettings: (next: TaskbarSettings) => void;
  onUpdateCustomization: (patch: Partial<ShellCustomizationConfig>) => void;
  onResetCustomization: () => void;
  onWeatherLocationResolved: (loc: WeatherLocation) => void;
  onTestPomodoroChime: () => void;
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
  dndEnabled,
  laptopBattery,
  taskbarSettings,
  customization,
  onSelectMode,
  onUpdateControls,
  onRefreshControls,
  onToggleDnd,
  onUpdateTaskbarSettings,
  onUpdateCustomization,
  onResetCustomization,
  onWeatherLocationResolved,
  onTestPomodoroChime,
  onQuitLimzShell,
  onBoundsChange,
  onSettled,
}: RightIslandProps) {
  const isControlsGroupActive =
    mode === "controls" || mode === "wifi" || mode === "bluetooth" || mode === "sound";
  const sizeMetrics = getBottomDockSizeMetrics(customization.bottomDockSize);
  const springs = resolveShellSpringPresets(customization.animationStyle);

  const expandedWidth =
    mode === "shell"
      ? 372
      : mode === "sound"
        ? 364
        : 352;

  const fallbackExpandedHeight =
    mode === "shell"
      ? 446
      : mode === "sound"
        ? 364
        : 304;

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
      sizePreset={customization.bottomDockSize}
      fullBarAlign="right"
      morphTransition={springs.islandTransition}
      contentRevealTransition={springs.contentTransition}
      onBoundsChange={onBoundsChange}
      onSettled={onSettled}
      expandedContent={
        mode !== null ? (
          <QuickControlsPanel
            controls={controls}
            dndEnabled={dndEnabled}
            taskbarSettings={taskbarSettings}
            customization={customization}
            subView={resolveControlsSubView(mode)}
            onChangeSubView={(sub) =>
              onSelectMode(sub === "main" ? "controls" : sub)
            }
            onUpdateControls={onUpdateControls}
            onRefreshControls={onRefreshControls}
            onToggleDnd={onToggleDnd}
            onUpdateTaskbarSettings={onUpdateTaskbarSettings}
            onUpdateCustomization={onUpdateCustomization}
            onResetCustomization={onResetCustomization}
            onWeatherLocationResolved={onWeatherLocationResolved}
            onTestPomodoroChime={onTestPomodoroChime}
            onQuitLimzShell={onQuitLimzShell}
          />
        ) : null
      }
      bottomBar={
        <div
          style={{
            paddingLeft: sizeMetrics.sideBarPadXPx,
            paddingRight: sizeMetrics.sideBarPadXPx,
          }}
          className="flex items-center gap-1"
        >
          {/* Quick Controls Trigger */}
          <motion.button
            type="button"
            whileTap={{ scale: 0.95 }}
            onClick={handleToggleControlsTrigger}
            title="Control Center · Wi-Fi, Bluetooth, DND, Display & Sound"
            style={{
              height: sizeMetrics.sidePillHeightPx,
              fontSize: sizeMetrics.sideTextPx,
            }}
            className={`ui-transition relative flex items-center gap-2 rounded-[var(--shell-radius-pill)] px-3 ${
              isControlsGroupActive
                ? "text-[var(--shell-text-primary)]"
                : "text-[var(--shell-text-body)] hover:bg-[var(--shell-hover-bg)] hover:text-[var(--shell-text-primary)]"
            }`}
          >
            {isControlsGroupActive && (
              <motion.span
                layoutId="right-island-active-pill"
                transition={springs.indicatorTransition}
                className="surface-selected pointer-events-none absolute inset-0 rounded-[var(--shell-radius-pill)]"
              >
                <span className="active-indicator-h absolute inset-x-3.5 bottom-0" />
              </motion.span>
            )}

            <span className="relative z-10 flex items-center gap-2">
              {controls.wifiConnected ? (
                <IconWifi active={isControlsGroupActive} className="h-[17px] w-[17px] text-[var(--shell-text-primary)]" />
              ) : controls.wifiEnabled ? (
                <IconWifi className="h-[17px] w-[17px] text-[var(--shell-text-secondary)]" />
              ) : (
                <IconWifiOff className="h-[17px] w-[17px] text-[var(--shell-icon-muted)]" />
              )}

              {controls.bluetoothEnabled ? (
                <IconBluetooth active={isControlsGroupActive} className="h-[17px] w-[17px] text-[var(--shell-text-primary)]" />
              ) : (
                <IconBluetoothOff className="h-[17px] w-[17px] text-[var(--shell-icon-muted)]" />
              )}

              {dndEnabled && (
                <IconMoon active className="h-[16px] w-[16px] text-[var(--accent-primary)]" />
              )}

              <span className="h-3.5 w-px bg-[var(--shell-divider-zone)]" aria-hidden="true" />

              <span className="flex items-center gap-1.5 tabular-nums">
                {controls.isMuted ? (
                  <IconVolumeMute active className="h-[17px] w-[17px] text-[var(--semantic-crimson)]" />
                ) : (
                  <IconVolumeHigh className="h-[17px] w-[17px] text-[var(--shell-text-secondary)]" />
                )}
                <span className="font-medium tracking-[-0.015em]">
                  {controls.isMuted ? "0%" : `${controls.volumePercent}%`}
                </span>
              </span>

              {laptopBattery && (
                <>
                  <span className="h-3.5 w-px bg-[var(--shell-divider-zone)]" aria-hidden="true" />
                  <span className="flex items-center gap-1.5 tabular-nums">
                    {laptopBattery.isCharging ? (
                      <IconBatteryCharging active className="h-[17px] w-[17px] text-[var(--semantic-emerald)]" />
                    ) : (
                      <IconBattery
                        active={laptopBattery.percentage <= 20}
                        glowColor="var(--semantic-crimson-border)"
                        className={`h-[17px] w-[17px] ${
                          laptopBattery.percentage <= 20
                            ? "text-[var(--semantic-crimson)]"
                            : "text-[var(--shell-text-secondary)]"
                        }`}
                      />
                    )}
                    <span className="font-medium tracking-[-0.015em]">
                      {laptopBattery.percentage}%
                    </span>
                  </span>
                </>
              )}
            </span>
          </motion.button>

          <span aria-hidden="true" className="h-4 w-px shrink-0 bg-[var(--shell-divider-zone)]" />

          {/* Shell & Taskbar Settings Trigger */}
          <motion.button
            type="button"
            whileTap={{ scale: 0.95 }}
            onClick={handleToggleShellTrigger}
            title="Shell & Taskbar Settings"
            aria-label="Shell & Taskbar Settings"
            style={{
              width: sizeMetrics.sideGearSizePx,
              height: sizeMetrics.sideGearSizePx,
            }}
            className={`ui-transition relative flex items-center justify-center rounded-[var(--shell-radius-pill)] ${
              mode === "shell"
                ? "text-[var(--shell-text-primary)]"
                : "text-[var(--shell-text-secondary)] hover:bg-[var(--shell-hover-bg)] hover:text-[var(--shell-text-primary)]"
            }`}
          >
            {mode === "shell" && (
              <motion.span
                layoutId="right-island-active-pill"
                transition={springs.indicatorTransition}
                className="surface-selected pointer-events-none absolute inset-0 rounded-[var(--shell-radius-pill)]"
              >
                <span className="active-indicator-h absolute inset-x-3 bottom-0" />
              </motion.span>
            )}
            <IconSettings active={mode === "shell"} className="relative z-10 h-[18px] w-[18px]" />
          </motion.button>
        </div>
      }
    />
  );
}

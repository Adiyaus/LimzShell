import type { RefObject } from "react";
import { m } from "framer-motion";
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
import { preloadSettingsGeneralTab } from "./components/right-island/ShellSettingsPanel";
import type { WeatherLocation } from "./dockHelpers";

export type RightIslandMode = "controls" | "wifi" | "bluetooth" | "sound" | "shell" | null;

interface RightIslandProps {
  islandRef: RefObject<HTMLDivElement | null>;
  mode: RightIslandMode;
  controls: QuickControlsState;
  dndEnabled: boolean;
  laptopBattery: BatteryDevice | null;
  taskbarSettings: TaskbarSettings;
  customization: ShellCustomizationConfig;
  unfoldDirection?: "up" | "down";
  horizontalAlign?: "left" | "center" | "right";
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
  unfoldDirection = "up",
  horizontalAlign = "center",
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
  const sizeMetrics = getBottomDockSizeMetrics(
    customization.bottomDockSize,
    customization.bottomDockScalePercent,
    customization.bottomDockLayoutMode,
  );
  const sideTriggerPadXPx = Math.max(6, sizeMetrics.sideBarPadXPx + 2);
  const sideIconPx = Math.max(12, Math.min(16, sizeMetrics.sideTextPx + 2));
  const springs = resolveShellSpringPresets(customization.animationStyle);

  const expandedWidth = mode === "shell" ? 372 : mode === "sound" ? 364 : 352;

  const fallbackExpandedHeight = mode === "shell" ? 446 : mode === "sound" ? 364 : 304;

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
      scalePercent={customization.bottomDockScalePercent}
      fullBarAlign="right"
      unfoldDirection={unfoldDirection}
      horizontalAlign={horizontalAlign}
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
            onChangeSubView={(sub) => onSelectMode(sub === "main" ? "controls" : sub)}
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
          <m.button
            type="button"
            whileTap={{ scale: 0.95 }}
            onClick={handleToggleControlsTrigger}
            title="Control Center · Wi-Fi, Bluetooth, DND, Display & Sound"
            style={{
              height: sizeMetrics.sidePillHeightPx,
              fontSize: sizeMetrics.sideTextPx,
              paddingLeft: sideTriggerPadXPx,
              paddingRight: sideTriggerPadXPx,
            }}
            className={`ui-transition relative flex items-center gap-1.5 rounded-[var(--shell-radius-pill)] ${
              isControlsGroupActive
                ? "text-[var(--shell-text-primary)]"
                : "text-[var(--shell-text-body)] hover:bg-[var(--shell-hover-bg)] hover:text-[var(--shell-text-primary)]"
            }`}
          >
            {isControlsGroupActive && (
              <m.span
                layoutId="right-island-active-pill"
                transition={springs.indicatorTransition}
                className="surface-selected pointer-events-none absolute inset-0 rounded-[var(--shell-radius-pill)]"
              >
                <span className="active-indicator-h absolute inset-x-3 bottom-0" />
              </m.span>
            )}

            <span className="relative z-10 flex items-center gap-1.5">
              {controls.wifiConnected ? (
                <IconWifi
                  active={isControlsGroupActive}
                  style={{ width: sideIconPx, height: sideIconPx }}
                  className="text-[var(--shell-text-primary)]"
                />
              ) : controls.wifiEnabled ? (
                <IconWifi
                  style={{ width: sideIconPx, height: sideIconPx }}
                  className="text-[var(--shell-text-secondary)]"
                />
              ) : (
                <IconWifiOff
                  style={{ width: sideIconPx, height: sideIconPx }}
                  className="text-[var(--shell-icon-muted)]"
                />
              )}

              {controls.bluetoothEnabled ? (
                <IconBluetooth
                  active={isControlsGroupActive}
                  style={{ width: sideIconPx, height: sideIconPx }}
                  className="text-[var(--shell-text-primary)]"
                />
              ) : (
                <IconBluetoothOff
                  style={{ width: sideIconPx, height: sideIconPx }}
                  className="text-[var(--shell-icon-muted)]"
                />
              )}

              {dndEnabled && (
                <IconMoon
                  active
                  style={{
                    width: Math.max(12, sideIconPx - 1),
                    height: Math.max(12, sideIconPx - 1),
                  }}
                  className="text-[var(--accent-primary)]"
                />
              )}

              <span className="h-3.5 w-px bg-[var(--shell-divider-zone)]" aria-hidden="true" />

              <span className="flex items-center gap-1 tabular-nums">
                {controls.isMuted ? (
                  <IconVolumeMute
                    active
                    style={{ width: sideIconPx, height: sideIconPx }}
                    className="text-[var(--semantic-crimson)]"
                  />
                ) : (
                  <IconVolumeHigh
                    style={{ width: sideIconPx, height: sideIconPx }}
                    className="text-[var(--shell-text-secondary)]"
                  />
                )}
                <span className="font-medium tracking-[-0.015em]">
                  {controls.isMuted ? "0%" : `${controls.volumePercent}%`}
                </span>
              </span>

              {laptopBattery && (
                <>
                  <span className="h-3.5 w-px bg-[var(--shell-divider-zone)]" aria-hidden="true" />
                  <span className="flex items-center gap-1 tabular-nums">
                    {laptopBattery.isCharging ? (
                      <IconBatteryCharging
                        active
                        style={{ width: sideIconPx, height: sideIconPx }}
                        className="text-[var(--semantic-emerald)]"
                      />
                    ) : (
                      <IconBattery
                        active={laptopBattery.percentage <= 20}
                        glowColor="var(--semantic-crimson-border)"
                        style={{ width: sideIconPx, height: sideIconPx }}
                        className={
                          laptopBattery.percentage <= 20
                            ? "text-[var(--semantic-crimson)]"
                            : "text-[var(--shell-text-secondary)]"
                        }
                      />
                    )}
                    <span className="font-medium tracking-[-0.015em]">
                      {laptopBattery.percentage}%
                    </span>
                  </span>
                </>
              )}
            </span>
          </m.button>

          <span aria-hidden="true" className="h-4 w-px shrink-0 bg-[var(--shell-divider-zone)]" />

          {/* Shell & Taskbar Settings Trigger */}
          <m.button
            type="button"
            whileTap={{ scale: 0.95 }}
            onPointerEnter={preloadSettingsGeneralTab}
            onFocus={preloadSettingsGeneralTab}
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
              <m.span
                layoutId="right-island-active-pill"
                transition={springs.indicatorTransition}
                className="surface-selected pointer-events-none absolute inset-0 rounded-[var(--shell-radius-pill)]"
              >
                <span className="active-indicator-h absolute inset-x-2.5 bottom-0" />
              </m.span>
            )}
            <IconSettings
              active={mode === "shell"}
              style={{ width: sideIconPx, height: sideIconPx }}
              className="relative z-10"
            />
          </m.button>
        </div>
      }
    />
  );
}

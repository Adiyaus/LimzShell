import type { RefObject } from "react";
import { motion } from "framer-motion";
import {
  IconCloudOff,
  IconCpu,
  IconMemory,
  IconWeatherCloud,
} from "@/components/icons/ShellIcons";
import { resolveShellSpringPresets } from "@/stores/shellCustomization";
import type {
  BottomDockLayoutMode,
  ShellAnimationStyle,
  ShellSizePreset,
  SystemStats,
  WeatherLocationMode,
} from "@/types/ipc";
import { MorphingIslandShell } from "./MorphingIslandShell";
import { SystemMonitorPanel } from "./SystemMonitorPill";
import { WeatherGlyph, WeatherPanel, type WeatherReading } from "./WeatherMiniPill";
import { getBottomDockSizeMetrics, type WeatherConfig } from "./dockHelpers";

export type LeftIslandMode = "system" | "weather" | null;

interface LeftIslandProps {
  islandRef: RefObject<HTMLDivElement | null>;
  mode: LeftIslandMode;
  sizePreset: ShellSizePreset;
  scalePercent?: number;
  layoutMode?: BottomDockLayoutMode;
  animationStyle: ShellAnimationStyle;
  unfoldDirection?: "up" | "down";
  horizontalAlign?: "left" | "center" | "right";
  stats: SystemStats;
  weatherConfig: WeatherConfig;
  weatherLocationMode: WeatherLocationMode;
  weatherManualCity: string;
  weatherReading: WeatherReading | null;
  weatherRefreshing: boolean;
  onToggleMode: (target: Exclude<LeftIslandMode, null>) => void;
  onRefreshWeather: () => void;
  onChangeWeatherConfig: (next: WeatherConfig) => void;
  onChangeWeatherLocationPreference: (mode: WeatherLocationMode, city: string) => void;
  onBoundsChange: () => void;
  onSettled: () => void;
}

export function LeftIsland({
  islandRef,
  mode,
  sizePreset,
  scalePercent = 100,
  layoutMode,
  animationStyle,
  unfoldDirection = "up",
  horizontalAlign = "center",
  stats,
  weatherConfig,
  weatherLocationMode,
  weatherManualCity,
  weatherReading,
  weatherRefreshing,
  onToggleMode,
  onRefreshWeather,
  onChangeWeatherConfig,
  onChangeWeatherLocationPreference,
  onBoundsChange,
  onSettled,
}: LeftIslandProps) {
  const cpuPct = Math.round(stats.cpuUsagePercent);
  const ramPct = Math.round(stats.memoryUsagePercent);
  const sizeMetrics = getBottomDockSizeMetrics(sizePreset, scalePercent, layoutMode);
  const sideTriggerPadXPx = Math.max(6, sizeMetrics.sideBarPadXPx + 2);
  const sideIconPx = Math.max(12, Math.min(16, sizeMetrics.sideTextPx + 2));
  const springs = resolveShellSpringPresets(animationStyle);

  const expandedWidth = mode === "weather" ? 356 : 344;
  const fallbackExpandedHeight = mode === "weather" ? 304 : 336;

  return (
    <MorphingIslandShell
      islandRef={islandRef}
      isExpanded={mode !== null}
      expandedKey={mode ?? "idle"}
      expandedWidth={expandedWidth}
      fallbackExpandedHeight={fallbackExpandedHeight}
      sizePreset={sizePreset}
      scalePercent={scalePercent}
      fullBarAlign="left"
      unfoldDirection={unfoldDirection}
      horizontalAlign={horizontalAlign}
      morphTransition={springs.islandTransition}
      contentRevealTransition={springs.contentTransition}
      onBoundsChange={onBoundsChange}
      onSettled={onSettled}
      expandedContent={
        mode === "system" ? (
          <SystemMonitorPanel stats={stats} />
        ) : mode === "weather" ? (
          <WeatherPanel
            config={weatherConfig}
            locationMode={weatherLocationMode}
            manualCitySetting={weatherManualCity}
            reading={weatherReading}
            refreshing={weatherRefreshing}
            onRefresh={onRefreshWeather}
            onChangeConfig={onChangeWeatherConfig}
            onChangeLocationPreference={onChangeWeatherLocationPreference}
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
          <motion.button
            type="button"
            whileTap={{ scale: 0.95 }}
            onClick={() => onToggleMode("system")}
            title="System Monitor · CPU, RAM & Running Applications"
            style={{
              height: sizeMetrics.sidePillHeightPx,
              fontSize: sizeMetrics.sideTextPx,
              paddingLeft: sideTriggerPadXPx,
              paddingRight: sideTriggerPadXPx,
            }}
            className={`ui-transition relative flex items-center gap-1.5 rounded-[var(--shell-radius-pill)] ${
              mode === "system"
                ? "text-[var(--shell-text-primary)]"
                : "text-[var(--shell-text-body)] hover:bg-[var(--shell-hover-bg)] hover:text-[var(--shell-text-primary)]"
            }`}
          >
            {mode === "system" && (
              <motion.span
                layoutId="left-island-active-pill"
                transition={springs.indicatorTransition}
                className="surface-selected pointer-events-none absolute inset-0 rounded-[var(--shell-radius-pill)]"
              >
                <span className="active-indicator-h absolute inset-x-3 bottom-0" />
              </motion.span>
            )}
            <span className="relative z-10 flex items-center gap-1 tabular-nums">
              <IconCpu
                active={mode === "system"}
                style={{ width: sideIconPx, height: sideIconPx }}
                className={
                  mode === "system"
                    ? "text-[var(--shell-text-primary)]"
                    : "text-[var(--shell-text-secondary)]"
                }
              />
              <span className="font-medium tracking-[-0.015em]">{cpuPct}%</span>
            </span>
            <span className="relative z-10 h-3.5 w-px bg-[var(--shell-divider-zone)]" aria-hidden="true" />
            <span className="relative z-10 flex items-center gap-1 tabular-nums">
              <IconMemory
                active={mode === "system"}
                style={{ width: sideIconPx, height: sideIconPx }}
                className={
                  mode === "system"
                    ? "text-[var(--shell-text-primary)]"
                    : "text-[var(--shell-text-secondary)]"
                }
              />
              <span className="font-medium tracking-[-0.015em]">{ramPct}%</span>
            </span>
          </motion.button>

          <span aria-hidden="true" className="h-4 w-px shrink-0 bg-[var(--shell-divider-zone)]" />

          <motion.button
            type="button"
            whileTap={{ scale: 0.95 }}
            onClick={() => onToggleMode("weather")}
            title={
              weatherConfig.enabled
                ? `Weather in ${weatherConfig.city}`
                : "Weather hidden · click to enable"
            }
            style={{
              height: sizeMetrics.sidePillHeightPx,
              fontSize: sizeMetrics.sideTextPx,
              paddingLeft: sideTriggerPadXPx,
              paddingRight: sideTriggerPadXPx,
            }}
            className={`ui-transition relative flex items-center gap-1.5 rounded-[var(--shell-radius-pill)] ${
              mode === "weather"
                ? "text-[var(--shell-text-primary)]"
                : "text-[var(--shell-text-body)] hover:bg-[var(--shell-hover-bg)] hover:text-[var(--shell-text-primary)]"
            }`}
          >
            {mode === "weather" && (
              <motion.span
                layoutId="left-island-active-pill"
                transition={springs.indicatorTransition}
                className="surface-selected pointer-events-none absolute inset-0 rounded-[var(--shell-radius-pill)]"
              >
                <span className="active-indicator-h absolute inset-x-3 bottom-0" />
              </motion.span>
            )}
            <span className="relative z-10 flex items-center gap-1">
              {!weatherConfig.enabled ? (
                <IconCloudOff
                  style={{ width: sideIconPx, height: sideIconPx }}
                  className="text-[var(--shell-text-secondary)]"
                />
              ) : weatherReading ? (
                <>
                  <WeatherGlyph
                    kind={weatherReading.iconKind}
                    active={mode === "weather"}
                    style={{ width: sideIconPx, height: sideIconPx }}
                  />
                  <span className="font-medium tracking-[-0.015em] tabular-nums">
                    {weatherReading.temperatureC}°C
                  </span>
                </>
              ) : (
                <>
                  <IconWeatherCloud
                    style={{ width: sideIconPx, height: sideIconPx }}
                    className="text-[var(--shell-text-secondary)]"
                  />
                  <span className="text-[var(--shell-text-secondary)] tabular-nums">--°</span>
                </>
              )}
            </span>
          </motion.button>
        </div>
      }
    />
  );
}

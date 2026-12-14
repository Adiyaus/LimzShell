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
  animationStyle: ShellAnimationStyle;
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
  animationStyle,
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
  const sizeMetrics = getBottomDockSizeMetrics(sizePreset);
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
            }}
            className={`ui-transition relative flex items-center gap-2 rounded-full px-3 ${
              mode === "system"
                ? "text-[#F8FAFC]"
                : "text-[#CBD5E1] hover:bg-white/[0.06] hover:text-[#F8FAFC]"
            }`}
          >
            {mode === "system" && (
              <motion.span
                layoutId="left-island-active-pill"
                transition={springs.indicatorTransition}
                className="surface-selected pointer-events-none absolute inset-0 rounded-full"
              >
                <span className="active-indicator-h absolute inset-x-3.5 bottom-0" />
              </motion.span>
            )}
            <span className="relative z-10 flex items-center gap-1.5 tabular-nums">
              <IconCpu
                active={mode === "system"}
                className={`h-[18px] w-[18px] ${
                  mode === "system" ? "text-[#F8FAFC]" : "text-[#949BA8]"
                }`}
              />
              <span className="font-medium tracking-[-0.015em]">{cpuPct}%</span>
            </span>
            <span className="relative z-10 h-3.5 w-px bg-white/[0.09]" aria-hidden="true" />
            <span className="relative z-10 flex items-center gap-1.5 tabular-nums">
              <IconMemory
                active={mode === "system"}
                className={`h-[18px] w-[18px] ${
                  mode === "system" ? "text-[#F8FAFC]" : "text-[#949BA8]"
                }`}
              />
              <span className="font-medium tracking-[-0.015em]">{ramPct}%</span>
            </span>
          </motion.button>

          <span aria-hidden="true" className="h-4 w-px shrink-0 bg-white/[0.09]" />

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
            }}
            className={`ui-transition relative flex items-center gap-1.5 rounded-full px-3 ${
              mode === "weather"
                ? "text-[#F8FAFC]"
                : "text-[#CBD5E1] hover:bg-white/[0.06] hover:text-[#F8FAFC]"
            }`}
          >
            {mode === "weather" && (
              <motion.span
                layoutId="left-island-active-pill"
                transition={springs.indicatorTransition}
                className="surface-selected pointer-events-none absolute inset-0 rounded-full"
              >
                <span className="active-indicator-h absolute inset-x-3.5 bottom-0" />
              </motion.span>
            )}
            <span className="relative z-10 flex items-center gap-1.5">
              {!weatherConfig.enabled ? (
                <IconCloudOff className="h-[18px] w-[18px] text-[#949BA8]" />
              ) : weatherReading ? (
                <>
                  <WeatherGlyph
                    kind={weatherReading.iconKind}
                    active={mode === "weather"}
                    className="h-[18px] w-[18px]"
                  />
                  <span className="font-medium tracking-[-0.015em] tabular-nums">
                    {weatherReading.temperatureC}°C
                  </span>
                </>
              ) : (
                <>
                  <IconWeatherCloud className="h-[18px] w-[18px] text-[#949BA8]" />
                  <span className="text-[#949BA8] tabular-nums">--°</span>
                </>
              )}
            </span>
          </motion.button>
        </div>
      }
    />
  );
}

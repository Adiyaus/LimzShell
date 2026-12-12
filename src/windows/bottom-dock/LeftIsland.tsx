import type { RefObject } from "react";
import { motion } from "framer-motion";
import { Cloud, CloudOff, Cpu, MemoryStick } from "lucide-react";
import type { SystemStats } from "@/types/ipc";
import {
  ISLAND_MICRO_SPRING,
  ISLAND_MORPH_SPRING,
  MorphingIslandShell,
} from "./MorphingIslandShell";
import { SystemMonitorPanel } from "./SystemMonitorPill";
import { WeatherGlyph, WeatherPanel, type WeatherReading } from "./WeatherMiniPill";
import type { WeatherConfig } from "./dockHelpers";

export type LeftIslandMode = "system" | "weather" | null;

interface LeftIslandProps {
  islandRef: RefObject<HTMLDivElement | null>;
  mode: LeftIslandMode;
  stats: SystemStats;
  weatherConfig: WeatherConfig;
  weatherReading: WeatherReading | null;
  weatherRefreshing: boolean;
  onToggleMode: (target: Exclude<LeftIslandMode, null>) => void;
  onRefreshWeather: () => void;
  onChangeWeatherConfig: (next: WeatherConfig) => void;
  onBoundsChange: () => void;
  onSettled: () => void;
}

export function LeftIsland({
  islandRef,
  mode,
  stats,
  weatherConfig,
  weatherReading,
  weatherRefreshing,
  onToggleMode,
  onRefreshWeather,
  onChangeWeatherConfig,
  onBoundsChange,
  onSettled,
}: LeftIslandProps) {
  const cpuPct = Math.round(stats.cpuUsagePercent);
  const ramPct = Math.round(stats.memoryUsagePercent);

  const expandedWidth = mode === "weather" ? 332 : 318;
  const fallbackExpandedHeight = mode === "weather" ? 286 : 318;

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
        mode === "system" ? (
          <SystemMonitorPanel stats={stats} />
        ) : mode === "weather" ? (
          <WeatherPanel
            config={weatherConfig}
            reading={weatherReading}
            refreshing={weatherRefreshing}
            onRefresh={onRefreshWeather}
            onChangeConfig={onChangeWeatherConfig}
          />
        ) : null
      }
      bottomBar={
        <div className="flex items-center gap-1 px-2">
          <motion.button
            type="button"
            onClick={() => onToggleMode("system")}
            whileHover={{ scale: 1.025 }}
            whileTap={{ scale: 0.96 }}
            transition={ISLAND_MICRO_SPRING}
            title="System Monitor — CPU, RAM & Running Applications"
            className={`relative flex h-9 cursor-pointer items-center gap-2 rounded-full px-2.5 text-[11px] transition-colors outline-none ${
              mode === "system"
                ? "text-white"
                : "text-white/85 hover:bg-white/[0.05] hover:text-white"
            }`}
          >
            {mode === "system" && (
              <motion.span
                layoutId="left-island-active-pill"
                transition={ISLAND_MORPH_SPRING}
                className="absolute inset-0 rounded-full border border-sky-400/35 bg-white/[0.08]"
              />
            )}
            <span className="relative z-10 flex items-center gap-1 tabular-nums">
              <Cpu className="h-3.5 w-3.5 text-sky-300" />
              <span className="font-medium">{cpuPct}%</span>
            </span>
            <span className="relative z-10 h-3 w-px bg-white/14" />
            <span className="relative z-10 flex items-center gap-1 tabular-nums">
              <MemoryStick className="h-3.5 w-3.5 text-emerald-300" />
              <span className="font-medium">{ramPct}%</span>
            </span>
          </motion.button>

          <span aria-hidden="true" className="h-4 w-px shrink-0 bg-white/10" />

          <motion.button
            type="button"
            onClick={() => onToggleMode("weather")}
            whileHover={{ scale: 1.025 }}
            whileTap={{ scale: 0.96 }}
            transition={ISLAND_MICRO_SPRING}
            title={
              weatherConfig.enabled
                ? `Weather in ${weatherConfig.city}`
                : "Weather hidden — click to enable"
            }
            className={`relative flex h-9 cursor-pointer items-center gap-1.5 rounded-full px-2.5 text-[11px] transition-colors outline-none ${
              mode === "weather"
                ? "text-white"
                : "text-white/85 hover:bg-white/[0.05] hover:text-white"
            }`}
          >
            {mode === "weather" && (
              <motion.span
                layoutId="left-island-active-pill"
                transition={ISLAND_MORPH_SPRING}
                className="absolute inset-0 rounded-full border border-amber-300/35 bg-white/[0.08]"
              />
            )}
            <span className="relative z-10 flex items-center gap-1.5">
              {!weatherConfig.enabled ? (
                <CloudOff className="h-3.5 w-3.5 text-[#8E8E93]" />
              ) : weatherReading ? (
                <>
                  <WeatherGlyph
                    kind={weatherReading.iconKind}
                    className="h-3.5 w-3.5"
                  />
                  <span className="font-medium tabular-nums">
                    {weatherReading.temperatureC}°C
                  </span>
                </>
              ) : (
                <>
                  <Cloud className="h-3.5 w-3.5 text-[#8E8E93]" />
                  <span className="text-[#8E8E93] tabular-nums">--°</span>
                </>
              )}
            </span>
          </motion.button>
        </div>
      }
    />
  );
}

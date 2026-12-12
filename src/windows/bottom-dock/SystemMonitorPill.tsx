import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Activity, Cpu, MemoryStick } from "lucide-react";
import { GlassSurface } from "@/components/glass/GlassSurface";
import type { SystemStats } from "@/types/ipc";
import { formatUptime } from "./dockHelpers";

const DEFAULT_STATS: SystemStats = {
  cpuUsagePercent: 0,
  memoryUsedMb: 0,
  memoryTotalMb: 0,
  memoryUsagePercent: 0,
  uptimeSecs: 0,
  topProcesses: [],
};

interface SystemMonitorPillProps {
  stats: SystemStats;
  isOpen: boolean;
  onToggle: () => void;
}

export function SystemMonitorPill({ stats, isOpen, onToggle }: SystemMonitorPillProps) {
  const cpuPct = Math.round(stats.cpuUsagePercent);
  const ramPct = Math.round(stats.memoryUsagePercent);

  return (
    <button
      type="button"
      onClick={onToggle}
      title="System Monitor — CPU, RAM & Top Processes"
      className="cursor-pointer outline-none"
    >
      <GlassSurface
        className={`flex h-11 items-center gap-2.5 px-3 text-[11px] transition-colors ${
          isOpen
            ? "border-sky-400/45 bg-[#141418] text-white"
            : "text-white/85 hover:border-white/22 hover:bg-[#111114]"
        }`}
      >
        <div className="flex items-center gap-1 tabular-nums">
          <Cpu className="h-3.5 w-3.5 text-sky-300" />
          <span className="font-medium">{cpuPct}%</span>
        </div>
        <span className="h-3 w-px bg-white/15" />
        <div className="flex items-center gap-1 tabular-nums">
          <MemoryStick className="h-3.5 w-3.5 text-emerald-300" />
          <span className="font-medium">{ramPct}%</span>
        </div>
      </GlassSurface>
    </button>
  );
}

export function SystemMonitorPopover({ stats }: { stats: SystemStats }) {
  const usedGb = (stats.memoryUsedMb / 1024).toFixed(1);
  const totalGb = (stats.memoryTotalMb / 1024).toFixed(1);

  return (
    <GlassSurface className="w-[268px] rounded-2xl p-3 text-xs">
      <div className="mb-2.5 flex items-center justify-between">
        <div className="flex items-center gap-1.5 font-semibold text-white/95">
          <Activity className="h-3.5 w-3.5 text-sky-300" />
          <span>System Monitor</span>
        </div>
        <span className="text-[10px] text-white/55 tabular-nums">
          Up {formatUptime(stats.uptimeSecs)}
        </span>
      </div>

      <div className="space-y-2">
        <div>
          <div className="mb-1 flex justify-between text-[11px] text-white/75 tabular-nums">
            <span>CPU Usage</span>
            <span className="font-medium text-white/95">
              {stats.cpuUsagePercent.toFixed(1)}%
            </span>
          </div>
          <div className="h-1.5 w-full overflow-hidden rounded-full bg-[#18181b]">
            <div
              className="h-full w-full origin-left rounded-full bg-sky-400 transition-transform duration-300 ease-out"
              style={{
                transform: `scaleX(${Math.min(1, Math.max(0, stats.cpuUsagePercent / 100))})`,
                willChange: "transform",
              }}
            />
          </div>
        </div>

        <div>
          <div className="mb-1 flex justify-between text-[11px] text-white/75 tabular-nums">
            <span>Memory</span>
            <span className="font-medium text-white/95">
              {usedGb} / {totalGb} GB ({Math.round(stats.memoryUsagePercent)}%)
            </span>
          </div>
          <div className="h-1.5 w-full overflow-hidden rounded-full bg-[#18181b]">
            <div
              className="h-full w-full origin-left rounded-full bg-emerald-400 transition-transform duration-300 ease-out"
              style={{
                transform: `scaleX(${Math.min(1, Math.max(0, stats.memoryUsagePercent / 100))})`,
                willChange: "transform",
              }}
            />
          </div>
        </div>
      </div>

      <div className="mt-3 border-t border-white/10 pt-2">
        <p className="mb-1.5 text-[10px] font-semibold uppercase tracking-wider text-white/45">
          Top 5 Processes
        </p>
        {stats.topProcesses.length === 0 ? (
          <p className="py-1 text-[11px] text-white/45">Sampling processes...</p>
        ) : (
          <div className="space-y-1">
            {stats.topProcesses.map((proc) => (
              <div
                key={proc.pid}
                className="flex items-center justify-between gap-2 rounded-lg border border-white/[0.06] bg-[#111114] px-2 py-1 text-[11px]"
              >
                <span className="min-w-0 flex-1 truncate text-white/85">
                  {proc.name}
                </span>
                <span className="shrink-0 text-[10px] text-sky-300 tabular-nums">
                  {proc.cpuPercent.toFixed(1)}%
                </span>
                <span className="w-12 shrink-0 text-right text-[10px] text-white/55 tabular-nums">
                  {proc.memoryMb}M
                </span>
              </div>
            ))}
          </div>
        )}
      </div>
    </GlassSurface>
  );
}

export function useSystemStatsPolling(includeProcesses: boolean) {
  const [stats, setStats] = useState<SystemStats>(DEFAULT_STATS);

  useEffect(() => {
    let active = true;
    const poll = () => {
      void invoke<SystemStats>("get_system_stats", { includeProcesses })
        .then((next) => {
          if (active) setStats(next);
        })
        .catch(() => {});
    };
    poll();
    const timer = window.setInterval(poll, includeProcesses ? 2000 : 2800);
    return () => {
      active = false;
      window.clearInterval(timer);
    };
  }, [includeProcesses]);

  return stats;
}

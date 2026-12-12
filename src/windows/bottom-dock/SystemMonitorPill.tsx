import { useEffect, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { Activity, AppWindow, Cpu, ExternalLink, MemoryStick } from "lucide-react";
import { GlassSurface } from "@/components/glass/GlassSurface";
import type { SystemStats } from "@/types/ipc";
import {
  computeAppMemoryBarRatio,
  computeAppMemoryPercent,
  formatMemoryMb,
  formatUptime,
} from "./dockHelpers";

const DEFAULT_STATS: SystemStats = {
  cpuUsagePercent: 0,
  memoryUsedMb: 0,
  memoryTotalMb: 0,
  memoryUsagePercent: 0,
  uptimeSecs: 0,
  topProcesses: [],
  runningApps: [],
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
      title="System Monitor — CPU, RAM & Running Applications"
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
  const maxAppMem = stats.runningApps[0]?.memoryMb ?? 1;

  const handleOpenTaskManager = () => {
    void invoke("open_task_manager").catch(() => {});
  };

  return (
    <GlassSurface className="w-[296px] rounded-2xl p-3 text-xs">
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

      <div className="mt-3 border-t border-white/10 pt-2.5">
        <div className="mb-1.5 flex items-center justify-between">
          <p className="text-[10px] font-semibold uppercase tracking-wider text-white/45">
            Running Applications
          </p>
          <span className="text-[10px] text-white/40 tabular-nums">
            {stats.runningApps.length} open
          </span>
        </div>

        {stats.runningApps.length === 0 ? (
          <p className="py-2 text-center text-[11px] text-white/45">
            Sampling open applications...
          </p>
        ) : (
          <div className="pill-scroll max-h-[168px] space-y-1.5 overflow-y-auto pr-0.5">
            {stats.runningApps.map((app) => {
              const ramSharePct = computeAppMemoryPercent(
                app.memoryMb,
                stats.memoryTotalMb,
              );
              const barRatio = computeAppMemoryBarRatio(app.memoryMb, maxAppMem);
              return (
                <div
                  key={app.appKey}
                  className="rounded-xl border border-white/[0.07] bg-[#111114] px-2.5 py-1.5"
                >
                  <div className="flex items-center justify-between gap-2 text-[11px]">
                    <div className="flex min-w-0 flex-1 items-center gap-2">
                      {app.iconBase64 ? (
                        <img
                          src={app.iconBase64}
                          alt=""
                          draggable={false}
                          className="h-4 w-4 shrink-0 object-contain"
                        />
                      ) : (
                        <AppWindow className="h-4 w-4 shrink-0 text-white/60" />
                      )}
                      <span className="truncate font-medium text-white/90">
                        {app.name}
                      </span>
                      {app.processCount > 1 && (
                        <span className="shrink-0 rounded bg-white/[0.06] px-1 py-0.2 text-[9px] text-white/45 tabular-nums">
                          ×{app.processCount}
                        </span>
                      )}
                    </div>

                    <div className="flex shrink-0 items-center gap-1.5 tabular-nums">
                      <span className="text-[10px] text-white/45">
                        {ramSharePct > 0 ? `${ramSharePct}%` : "<1%"}
                      </span>
                      <span className="w-13 text-right font-semibold text-white/90">
                        {formatMemoryMb(app.memoryMb)}
                      </span>
                    </div>
                  </div>

                  <div className="mt-1 h-1 w-full overflow-hidden rounded-full bg-[#1a1a20]">
                    <div
                      className="h-full w-full origin-left rounded-full bg-gradient-to-r from-sky-400 to-emerald-400 transition-transform duration-300 ease-out"
                      style={{
                        transform: `scaleX(${barRatio})`,
                        willChange: "transform",
                      }}
                    />
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </div>

      <button
        type="button"
        onClick={handleOpenTaskManager}
        className="oled-interactive mt-2.5 flex w-full cursor-pointer items-center justify-center gap-1.5 rounded-xl px-2.5 py-1.5 text-[11px] font-medium text-white/85 transition-colors hover:text-white"
      >
        <ExternalLink className="h-3.5 w-3.5 text-sky-300" />
        <span>Open Task Manager</span>
      </button>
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

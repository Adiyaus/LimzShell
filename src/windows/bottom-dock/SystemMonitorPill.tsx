import { invoke } from "@tauri-apps/api/core";
import { motion } from "framer-motion";
import {
  IconAppWindow,
  IconCpu,
  IconExternalLink,
  IconMemory,
} from "@/components/icons/ShellIcons";
import type { SystemStats } from "@/types/ipc";
import {
  computeAppMemoryBarRatio,
  computeAppMemoryPercent,
  formatMemoryMb,
  formatUptime,
} from "./dockHelpers";

function getLoadFillClass(percent: number): string {
  if (percent >= 88) return "bg-[var(--semantic-crimson)]";
  if (percent >= 70) return "bg-[var(--semantic-amber)]";
  return "bg-[var(--accent-primary)]";
}

export function SystemMonitorPanel({ stats }: { stats: SystemStats }) {
  const usedGb = (stats.memoryUsedMb / 1024).toFixed(1);
  const totalGb = (stats.memoryTotalMb / 1024).toFixed(1);
  const maxAppMem = stats.runningApps[0]?.memoryMb ?? 1;

  const handleOpenTaskManager = () => {
    void invoke("open_task_manager").catch(() => {});
  };

  return (
    <div className="p-3.5 text-[13px]">
      <div className="mb-2.5 flex items-center justify-between gap-2">
        <div className="flex items-baseline gap-2">
          <span className="text-[14px] font-semibold tracking-[-0.015em] text-[var(--shell-text-primary)]">
            System
          </span>
          <span className="text-[12.5px] text-[var(--shell-text-secondary)] tabular-nums">
            Up {formatUptime(stats.uptimeSecs)}
          </span>
        </div>
        <motion.button
          type="button"
          whileTap={{ scale: 0.95 }}
          onClick={handleOpenTaskManager}
          title="Open Windows Task Manager"
          className="ui-transition flex items-center gap-1.5 rounded-[var(--shell-radius-inner)] px-2 py-1 text-[12.5px] font-medium text-[var(--shell-text-secondary)] hover:bg-[var(--shell-hover-bg)] hover:text-[var(--shell-text-primary)]"
        >
          <span>Task Manager</span>
          <IconExternalLink className="h-3.5 w-3.5" />
        </motion.button>
      </div>

      {/* Single-Layer Telemetry Split */}
      <div className="grid grid-cols-2 divide-x divide-[var(--shell-divider)] border-t border-[var(--shell-divider)] py-3">
        <div className="pr-3">
          <div className="flex items-center justify-between gap-1">
            <span className="section-label flex items-center gap-1.5">
              <IconCpu active className="h-[18px] w-[18px] text-[var(--accent-primary)]" />
              <span>CPU</span>
            </span>
            <span className="text-[12px] text-[var(--shell-text-secondary)]">Load</span>
          </div>
          <p className="mt-1.5 text-[20px] leading-none font-semibold tracking-[-0.025em] text-[var(--shell-text-primary)] tabular-nums">
            {stats.cpuUsagePercent.toFixed(1)}%
          </p>
          <div className="recessed-well mt-2.5 h-[3px] w-full overflow-hidden rounded-full">
            <motion.div
              animate={{ scaleX: Math.min(1, Math.max(0, stats.cpuUsagePercent / 100)) }}
              transition={{ type: "spring", stiffness: 280, damping: 30, mass: 0.8 }}
              className={`h-full w-full origin-left rounded-full ${getLoadFillClass(
                stats.cpuUsagePercent,
              )}`}
              style={{ willChange: "transform" }}
            />
          </div>
        </div>

        <div className="pl-3">
          <div className="flex items-center justify-between gap-1">
            <span className="section-label flex items-center gap-1.5">
              <IconMemory active className="h-[18px] w-[18px] text-[var(--accent-primary)]" />
              <span>Memory</span>
            </span>
            <span className="text-[12px] text-[var(--shell-text-secondary)] tabular-nums">
              {usedGb}/{totalGb} GB
            </span>
          </div>
          <p className="mt-1.5 text-[20px] leading-none font-semibold tracking-[-0.025em] text-[var(--shell-text-primary)] tabular-nums">
            {Math.round(stats.memoryUsagePercent)}%
          </p>
          <div className="recessed-well mt-2.5 h-[3px] w-full overflow-hidden rounded-full">
            <motion.div
              animate={{ scaleX: Math.min(1, Math.max(0, stats.memoryUsagePercent / 100)) }}
              transition={{ type: "spring", stiffness: 280, damping: 30, mass: 0.8 }}
              className={`h-full w-full origin-left rounded-full ${getLoadFillClass(
                stats.memoryUsagePercent,
              )}`}
              style={{ willChange: "transform" }}
            />
          </div>
        </div>
      </div>

      <div className="border-t border-[var(--shell-divider)] pt-2.5">
        <div className="mb-1.5 flex items-center justify-between">
          <p className="section-label">Running processes</p>
          <span className="text-[12px] text-[var(--shell-text-secondary)] tabular-nums">
            {stats.runningApps.length} open
          </span>
        </div>

        {stats.runningApps.length === 0 ? (
          <p className="py-4 text-center text-[13px] text-[var(--shell-text-secondary)]">
            Sampling open applications...
          </p>
        ) : (
          <div className="pill-scroll max-h-[168px] divide-y divide-[var(--shell-divider)] overflow-y-auto pr-0.5">
            {stats.runningApps.map((app) => {
              const ramSharePct = computeAppMemoryPercent(
                app.memoryMb,
                stats.memoryTotalMb,
              );
              const barRatio = computeAppMemoryBarRatio(app.memoryMb, maxAppMem);
              return (
                <div
                  key={app.appKey}
                  className="group ui-transition rounded-[var(--shell-radius-sm)] px-2 py-2 hover:bg-[var(--shell-hover-bg)]"
                >
                  <div className="flex items-center justify-between gap-2 text-[13px]">
                    <div className="flex min-w-0 flex-1 items-center gap-2">
                      {app.iconBase64 ? (
                        <img
                          src={app.iconBase64}
                          alt=""
                          width={16}
                          height={16}
                          draggable={false}
                          className="h-4 w-4 shrink-0 object-contain"
                        />
                      ) : (
                        <IconAppWindow className="h-4 w-4 shrink-0 text-[var(--shell-text-secondary)]" />
                      )}
                      <span className="truncate font-medium text-[var(--shell-text-body)] group-hover:text-[var(--shell-text-primary)]">
                        {app.name}
                      </span>
                      {app.processCount > 1 && (
                        <span className="shrink-0 text-[11.5px] text-[var(--shell-text-secondary)] tabular-nums">
                          x{app.processCount}
                        </span>
                      )}
                    </div>

                    <div className="flex shrink-0 items-center gap-1.5 tabular-nums">
                      <span className="text-[12px] text-[var(--shell-text-secondary)]">
                        {ramSharePct > 0 ? `${ramSharePct}%` : "<1%"}
                      </span>
                      <span className="w-15 text-right font-semibold text-[var(--shell-text-primary)]">
                        {formatMemoryMb(app.memoryMb)}
                      </span>
                    </div>
                  </div>

                  <div className="recessed-well mt-1.5 h-[2px] w-full overflow-hidden rounded-full">
                    <motion.div
                      animate={{ scaleX: barRatio }}
                      transition={{ type: "spring", stiffness: 280, damping: 30, mass: 0.8 }}
                      className="h-full w-full origin-left rounded-full bg-[var(--accent-primary)] opacity-80"
                      style={{ willChange: "transform" }}
                    />
                  </div>
                </div>
              );
            })}
          </div>
        )}
      </div>
    </div>
  );
}

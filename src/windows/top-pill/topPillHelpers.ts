import type { BatteryDevice } from "../../types/ipc.ts";

export interface PillToastPayload {
  kind: "bt-connected" | "low-battery" | "emergency-restore" | "pomodoro";
  title: string;
  subtitle: string;
  percentage?: number;
  badgeText?: string;
}

export function createEmergencyRestoreToast(message?: string): PillToastPayload {
  const title = message && message.trim().length > 0 ? message.trim() : "Windows Taskbar Restored";
  return {
    kind: "emergency-restore",
    title,
    subtitle: "Ctrl+Alt+Shift+R • Taskbar visible",
    badgeText: "Restored",
  };
}

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) {
    return "0 B";
  }
  const units = ["B", "KB", "MB", "GB"];
  let value = bytes;
  let unitIndex = 0;
  while (value >= 1024 && unitIndex < units.length - 1) {
    value /= 1024;
    unitIndex++;
  }
  return unitIndex === 0 ? `${Math.round(value)} B` : `${value.toFixed(1)} ${units[unitIndex]}`;
}

export function formatEtaMinutes(minutes: number | null): string | null {
  if (minutes === null || !Number.isFinite(minutes) || minutes <= 0) {
    return null;
  }
  const whole = Math.round(minutes);
  const hours = Math.floor(whole / 60);
  const mins = whole % 60;
  if (hours <= 0) {
    return `${mins}m left`;
  }
  return `${hours}h ${mins}m left`;
}

export function getBatteryColorClass(percentage: number, isCharging: boolean): string {
  if (isCharging) {
    return "bg-emerald-400";
  }
  if (percentage <= 20) {
    return "bg-rose-400";
  }
  if (percentage <= 45) {
    return "bg-amber-400";
  }
  return "bg-emerald-400";
}

export function detectBatteryToastEvent(
  prev: BatteryDevice[],
  next: BatteryDevice[],
  hadInitialSnapshot: boolean,
): PillToastPayload | null {
  if (!hadInitialSnapshot) {
    return null;
  }

  const prevIds = new Set(prev.map((d) => d.id));
  const newlyConnectedBt = next.find(
    (d) => d.source !== "laptop" && d.connected && !prevIds.has(d.id),
  );
  if (newlyConnectedBt) {
    return {
      kind: "bt-connected",
      title: `${newlyConnectedBt.name} Connected`,
      subtitle: `${newlyConnectedBt.percentage}% battery`,
      percentage: newlyConnectedBt.percentage,
    };
  }

  const prevLaptop = prev.find((d) => d.source === "laptop");
  const nextLaptop = next.find((d) => d.source === "laptop");
  if (
    nextLaptop &&
    !nextLaptop.isCharging &&
    nextLaptop.percentage <= 20 &&
    (!prevLaptop || prevLaptop.percentage > 20 || prevLaptop.isCharging)
  ) {
    return {
      kind: "low-battery",
      title: "Low Battery",
      subtitle: `${nextLaptop.percentage}% remaining`,
      percentage: nextLaptop.percentage,
    };
  }

  return null;
}

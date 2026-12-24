import type {
  BatteryDevice,
  DockRect,
  EdgeIndicatorMode,
  FullscreenMode,
  PomodoroPhase,
  ShellSizePreset,
  TopPillLayoutMode,
} from "../../types/ipc.ts";
import {
  TOP_PILL_CANVAS_MAX_WIDTH,
  TOP_PILL_NOTCH_IDLE_EXTRA_CHROME,
  TOP_PILL_NOTCH_WING_WIDTH,
  getTopPillSizeMetrics,
  type PillToastPayload,
} from "./topPillStateMachine.ts";
export type { PillToastPayload } from "./topPillStateMachine.ts";

export const DEFAULT_IDLE_PILL_WIDTH = 198;
export const STANDARD_IDLE_MIN_WIDTH = 186;
export const EXCLUSIVE_POMODORO_MIN_WIDTH = 132;
export const MAX_IDLE_PILL_WIDTH = 452;
export const IDLE_PILL_HORIZONTAL_CHROME = 24; // 11px pad each side + 1px border each side

export const PILL_TABS = ["media", "pomodoro", "stash", "battery", "notifications"] as const;
export type PillTabId = (typeof PILL_TABS)[number];

export const PILL_TAB_TITLES: Record<PillTabId, string> = {
  media: "Media",
  pomodoro: "Pomodoro",
  stash: "Stash",
  battery: "Battery",
  notifications: "Notifications",
};

const WEEKDAY_SHORT = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"] as const;
const MONTH_SHORT = [
  "Jan",
  "Feb",
  "Mar",
  "Apr",
  "May",
  "Jun",
  "Jul",
  "Aug",
  "Sep",
  "Oct",
  "Nov",
  "Dec",
] as const;

export function stepPillTab(current: PillTabId, delta: -1 | 1): PillTabId {
  const idx = PILL_TABS.indexOf(current);
  const base = idx === -1 ? 0 : idx;
  return PILL_TABS[(base + delta + PILL_TABS.length) % PILL_TABS.length];
}

export function computeCarouselDirection(from: PillTabId, to: PillTabId): -1 | 1 {
  const fromIdx = PILL_TABS.indexOf(from);
  const toIdx = PILL_TABS.indexOf(to);
  if (fromIdx === -1 || toIdx === -1) return 1;
  const len = PILL_TABS.length;
  if ((fromIdx + 1) % len === toIdx) return 1;
  if ((fromIdx + len - 1) % len === toIdx) return -1;
  return toIdx >= fromIdx ? 1 : -1;
}

export function formatExpandedHeaderDate(date: Date): string {
  const weekday = WEEKDAY_SHORT[date.getDay()] ?? "Mon";
  const day = String(date.getDate()).padStart(2, "0");
  const month = MONTH_SHORT[date.getMonth()] ?? "Jan";
  return `${weekday} ${day} ${month} ${date.getFullYear()}`;
}

export function formatHeaderTime(date: Date): string {
  return `${String(date.getHours()).padStart(2, "0")}:${String(date.getMinutes()).padStart(2, "0")}`;
}

export function shouldUpdateClockSnapshot(
  prev: Date,
  next: Date,
  includeSubMinute: boolean,
): boolean {
  if (includeSubMinute) {
    return next.getTime() !== prev.getTime();
  }
  return (
    prev.getMinutes() !== next.getMinutes() ||
    prev.getHours() !== next.getHours() ||
    prev.getDate() !== next.getDate() ||
    prev.getMonth() !== next.getMonth() ||
    prev.getFullYear() !== next.getFullYear()
  );
}

export function formatRelativeClipboardTime(timestampMs: number, nowMs: number): string {
  const diffSecs = Math.max(0, Math.floor((nowMs - timestampMs) / 1000));
  if (diffSecs < 60) return "now";
  const mins = Math.floor(diffSecs / 60);
  if (mins < 60) return `${mins}m`;
  const hours = Math.floor(mins / 60);
  if (hours < 24) return `${hours}h`;
  return `${Math.floor(hours / 24)}d`;
}

export function computeIdlePillWidth(
  contentWidth: number,
  isExclusivePomodoro: boolean,
  sizePreset: ShellSizePreset = "default",
  layoutMode: TopPillLayoutMode = "floating",
  scalePercent = 100,
): number {
  const preset = getTopPillSizeMetrics(sizePreset, scalePercent);
  const isNotch = layoutMode === "notch";
  const extraChrome = isNotch ? TOP_PILL_NOTCH_IDLE_EXTRA_CHROME : 0;
  const minWidth =
    (isExclusivePomodoro
      ? preset.exclusivePomodoroMinWidth
      : preset.standardIdleMinWidth) + extraChrome;
  const maxWidth = isNotch
    ? Math.min(
        preset.maxIdleWidth,
        TOP_PILL_CANVAS_MAX_WIDTH - TOP_PILL_NOTCH_WING_WIDTH * 2,
      )
    : preset.maxIdleWidth;
  if (!Number.isFinite(contentWidth) || contentWidth <= 0) {
    return minWidth;
  }
  const withChrome = Math.ceil(contentWidth) + preset.idleHorizontalChrome + extraChrome;
  return Math.max(minWidth, Math.min(maxWidth, withChrome));
}

export function shouldRenderIdleBattery(
  showIdleBattery: boolean,
  laptopBattery: BatteryDevice | null | undefined,
): boolean {
  return Boolean(showIdleBattery && laptopBattery);
}

export function resolveIdleOpenTab(
  currentTab: PillTabId,
  mediaHasSession: boolean,
  pomodoroPhase: PomodoroPhase,
  pomodoroRunning: boolean,
): PillTabId {
  if (pomodoroRunning || (!mediaHasSession && pomodoroPhase !== "idle")) {
    return "pomodoro";
  }
  return currentTab;
}

export interface PillRectInput {
  measuredRect: { left: number; top: number; width: number; height: number } | null;
  viewportWidth: number;
  isExpanded: boolean;
  expandedWidth: number;
  expandedMinHeight: number;
  isDragHovering: boolean;
  dropZoneWidth: number;
  dropZoneHeight: number;
  minWidth?: number;
  minHeight?: number;
  padX?: number;
  padTop?: number;
  padBottom?: number;
  layoutMode?: TopPillLayoutMode;
}

export function computeActivePillInteractiveRect(input: PillRectInput): DockRect {
  const isNotch = input.layoutMode === "notch";
  const padX = input.padX ?? 4;
  const padTop = isNotch ? 0 : (input.padTop ?? 2);
  const padBottom = input.padBottom ?? 6;
  const measured = input.measuredRect;

  let width = measured?.width ?? 0;
  let height = measured?.height ?? 0;
  let left = measured?.left ?? (input.viewportWidth - width) / 2;
  const top = isNotch ? 0 : (measured?.top ?? 2);

  if (input.isDragHovering) {
    width = Math.max(width, input.dropZoneWidth);
    height = Math.max(height, input.dropZoneHeight);
    left = Math.min(left, (input.viewportWidth - width) / 2);
  } else if (input.isExpanded) {
    width = Math.max(width, input.expandedWidth);
    height = Math.max(height, input.expandedMinHeight);
    left = Math.min(left, (input.viewportWidth - width) / 2);
  } else if ((input.minWidth ?? 0) > 0 || (input.minHeight ?? 0) > 0) {
    width = Math.max(width, input.minWidth ?? 0);
    height = Math.max(height, input.minHeight ?? 0);
    left = Math.min(left, (input.viewportWidth - width) / 2);
  }

  return {
    x: Math.max(0, Math.floor(left - padX)),
    y: isNotch ? 0 : Math.max(0, Math.floor(top - padTop)),
    width: Math.ceil(width + padX * 2),
    height: Math.ceil(height + padTop + padBottom),
  };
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

export interface IdleNotificationBadgeState {
  showBadge: boolean;
  showUnreadCount: boolean;
  badgeText: string;
  showPaginationDot: boolean;
}

export function getIdleNotificationBadgeState(
  pillDndEnabled: boolean,
  unreadCount: number,
): IdleNotificationBadgeState {
  const safeUnread =
    Number.isFinite(unreadCount) && unreadCount > 0 ? Math.floor(unreadCount) : 0;
  return {
    showBadge: pillDndEnabled || safeUnread > 0,
    showUnreadCount: safeUnread > 0,
    badgeText: safeUnread > 9 ? "9+" : safeUnread > 0 ? String(safeUnread) : "",
    showPaginationDot: safeUnread > 0,
  };
}

export type IdleBatteryTone = "charging" | "low" | "normal";

export function getIdleBatteryTone(percentage: number, isCharging: boolean): IdleBatteryTone {
  if (isCharging) return "charging";
  if (percentage <= 20) return "low";
  return "normal";
}

export function computeTopPillVisibility(params: {
  fullscreenHidden: boolean;
  fullscreenMode: FullscreenMode;
  edgePeeking: boolean;
  autoHidePillInFullscreen?: boolean;
  idleAutoHide?: boolean;
  edgeIndicatorMode?: EdgeIndicatorMode;
}): {
  isExclusiveGame: boolean;
  isPillVisible: boolean;
  showEdgeIndicator: boolean;
} {
  const isExclusiveGame = params.fullscreenMode === "exclusiveGame";
  if (isExclusiveGame) {
    return {
      isExclusiveGame: true,
      isPillVisible: false,
      showEdgeIndicator: false,
    };
  }
  const autoHideFs = params.autoHidePillInFullscreen ?? true;
  const indicatorMode = params.edgeIndicatorMode ?? "always";
  const hiddenByFullscreen =
    autoHideFs &&
    (params.fullscreenHidden || params.fullscreenMode === "borderlessOrVideo");
  const hiddenByIdle = Boolean(params.idleAutoHide);
  const hidden = hiddenByFullscreen || hiddenByIdle;
  const isPillVisible = !hidden || params.edgePeeking;
  // Never leave a top edge indicator strip over fullscreen games or videos.
  const showEdgeIndicator =
    !hiddenByFullscreen &&
    hiddenByIdle &&
    !params.edgePeeking &&
    indicatorMode === "always";
  return {
    isExclusiveGame: false,
    isPillVisible,
    showEdgeIndicator,
  };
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

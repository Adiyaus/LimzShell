import type {
  CursorPeekDelayMs,
  EdgeIndicatorMode,
  NotificationBannerDurationMs,
  PomodoroChimeVolume,
  ShellAnimationStyle,
  ShellCustomizationConfig,
  ShellSizePreset,
} from "../types/ipc.ts";

export const SHELL_CUSTOMIZATION_STORAGE_KEY = "limzshell:shell-customization:v1";

export const DEFAULT_SHELL_CUSTOMIZATION_CONFIG: Readonly<ShellCustomizationConfig> =
  Object.freeze({
    topPillSize: "default",
    bottomDockSize: "default",
    edgeIndicatorMode: "always",
    autoHidePillInFullscreen: true,
    cursorEdgePeekEnabled: true,
    cursorPeekDelayMs: 280,
    showIdleBattery: true,
    notificationExpandEnabled: true,
    notificationBannerDurationMs: 4500,
    suppressNativeToasts: true,
    hardwareHudEnabled: true,
    pomodoroChimeEnabled: true,
    pomodoroChimeVolume: "medium",
    animationStyle: "smooth",
  });

export function createDefaultShellCustomizationConfig(): ShellCustomizationConfig {
  return { ...DEFAULT_SHELL_CUSTOMIZATION_CONFIG };
}

function isShellSizePreset(val: unknown): val is ShellSizePreset {
  return val === "compact" || val === "default" || val === "large";
}

function isEdgeIndicatorMode(val: unknown): val is EdgeIndicatorMode {
  return val === "off" || val === "maximize-only" || val === "always";
}

function isCursorPeekDelayMs(val: unknown): val is CursorPeekDelayMs {
  return val === 150 || val === 280 || val === 450;
}

function isNotificationBannerDurationMs(
  val: unknown,
): val is NotificationBannerDurationMs {
  return val === 3000 || val === 4500 || val === 7000;
}

function isPomodoroChimeVolume(val: unknown): val is PomodoroChimeVolume {
  return val === "low" || val === "medium" || val === "high";
}

function isShellAnimationStyle(val: unknown): val is ShellAnimationStyle {
  return val === "snappy" || val === "smooth" || val === "reduced";
}

export function normalizeShellCustomizationConfig(
  raw: unknown,
  fallback: ShellCustomizationConfig = DEFAULT_SHELL_CUSTOMIZATION_CONFIG,
): ShellCustomizationConfig {
  if (!raw || typeof raw !== "object") {
    return { ...fallback };
  }
  const obj = raw as Partial<Record<keyof ShellCustomizationConfig, unknown>>;

  return {
    topPillSize: isShellSizePreset(obj.topPillSize)
      ? obj.topPillSize
      : fallback.topPillSize,
    bottomDockSize: isShellSizePreset(obj.bottomDockSize)
      ? obj.bottomDockSize
      : fallback.bottomDockSize,
    edgeIndicatorMode: isEdgeIndicatorMode(obj.edgeIndicatorMode)
      ? obj.edgeIndicatorMode
      : fallback.edgeIndicatorMode,
    autoHidePillInFullscreen:
      typeof obj.autoHidePillInFullscreen === "boolean"
        ? obj.autoHidePillInFullscreen
        : fallback.autoHidePillInFullscreen,
    cursorEdgePeekEnabled:
      typeof obj.cursorEdgePeekEnabled === "boolean"
        ? obj.cursorEdgePeekEnabled
        : fallback.cursorEdgePeekEnabled,
    cursorPeekDelayMs: isCursorPeekDelayMs(obj.cursorPeekDelayMs)
      ? obj.cursorPeekDelayMs
      : fallback.cursorPeekDelayMs,
    showIdleBattery:
      typeof obj.showIdleBattery === "boolean"
        ? obj.showIdleBattery
        : fallback.showIdleBattery,
    notificationExpandEnabled:
      typeof obj.notificationExpandEnabled === "boolean"
        ? obj.notificationExpandEnabled
        : fallback.notificationExpandEnabled,
    notificationBannerDurationMs: isNotificationBannerDurationMs(
      obj.notificationBannerDurationMs,
    )
      ? obj.notificationBannerDurationMs
      : fallback.notificationBannerDurationMs,
    suppressNativeToasts:
      typeof obj.suppressNativeToasts === "boolean"
        ? obj.suppressNativeToasts
        : fallback.suppressNativeToasts,
    hardwareHudEnabled:
      typeof obj.hardwareHudEnabled === "boolean"
        ? obj.hardwareHudEnabled
        : fallback.hardwareHudEnabled,
    pomodoroChimeEnabled:
      typeof obj.pomodoroChimeEnabled === "boolean"
        ? obj.pomodoroChimeEnabled
        : fallback.pomodoroChimeEnabled,
    pomodoroChimeVolume: isPomodoroChimeVolume(obj.pomodoroChimeVolume)
      ? obj.pomodoroChimeVolume
      : fallback.pomodoroChimeVolume,
    animationStyle: isShellAnimationStyle(obj.animationStyle)
      ? obj.animationStyle
      : fallback.animationStyle,
  };
}

export function resetShellCustomizationToDefaults(): ShellCustomizationConfig {
  return createDefaultShellCustomizationConfig();
}

export function isDefaultShellCustomization(
  config: ShellCustomizationConfig,
): boolean {
  const d = DEFAULT_SHELL_CUSTOMIZATION_CONFIG;
  return (
    config.topPillSize === d.topPillSize &&
    config.bottomDockSize === d.bottomDockSize &&
    config.edgeIndicatorMode === d.edgeIndicatorMode &&
    config.autoHidePillInFullscreen === d.autoHidePillInFullscreen &&
    config.cursorEdgePeekEnabled === d.cursorEdgePeekEnabled &&
    config.cursorPeekDelayMs === d.cursorPeekDelayMs &&
    config.showIdleBattery === d.showIdleBattery &&
    config.notificationExpandEnabled === d.notificationExpandEnabled &&
    config.notificationBannerDurationMs === d.notificationBannerDurationMs &&
    config.suppressNativeToasts === d.suppressNativeToasts &&
    config.hardwareHudEnabled === d.hardwareHudEnabled &&
    config.pomodoroChimeEnabled === d.pomodoroChimeEnabled &&
    config.pomodoroChimeVolume === d.pomodoroChimeVolume &&
    config.animationStyle === d.animationStyle
  );
}

export function loadShellCustomizationFromStorage(
  storage?: Pick<Storage, "getItem"> | null,
): ShellCustomizationConfig {
  try {
    const target =
      storage !== undefined
        ? storage
        : typeof window !== "undefined"
          ? window.localStorage
          : null;
    if (!target) {
      return createDefaultShellCustomizationConfig();
    }
    const raw = target.getItem(SHELL_CUSTOMIZATION_STORAGE_KEY);
    if (!raw) {
      return createDefaultShellCustomizationConfig();
    }
    return normalizeShellCustomizationConfig(JSON.parse(raw));
  } catch {
    return createDefaultShellCustomizationConfig();
  }
}

export function saveShellCustomizationToStorage(
  config: ShellCustomizationConfig,
  storage?: Pick<Storage, "setItem"> | null,
): ShellCustomizationConfig {
  const normalized = normalizeShellCustomizationConfig(config);
  try {
    const target =
      storage !== undefined
        ? storage
        : typeof window !== "undefined"
          ? window.localStorage
          : null;
    target?.setItem(SHELL_CUSTOMIZATION_STORAGE_KEY, JSON.stringify(normalized));
  } catch {
    // Ignore storage quota errors
  }
  return normalized;
}

export interface SpringPhysicsParams {
  readonly type: "spring";
  readonly stiffness: number;
  readonly damping: number;
  readonly mass: number;
}

export interface ShellSpringPresetBundle {
  readonly topPillMorph: SpringPhysicsParams;
  readonly islandMorph: SpringPhysicsParams;
  readonly searchMorph: SpringPhysicsParams;
  readonly switcherMorph: SpringPhysicsParams;
  readonly contentReveal: SpringPhysicsParams;
  readonly microButton: SpringPhysicsParams;
  readonly edgeIndicator: SpringPhysicsParams;
  readonly contextMenu: SpringPhysicsParams;
  readonly dockEntry: SpringPhysicsParams;
  readonly dockMagnify: {
    readonly stiffness: number;
    readonly damping: number;
    readonly mass: number;
  };
  readonly dockMagnifyPeakScale: number;
  readonly dockMagnifyNeighborScale: number;
  readonly dockMagnifyPeakLiftPx: number;
  readonly dockMagnifyNeighborLiftPx: number;
}

const SHELL_SPRING_PRESETS: Record<ShellAnimationStyle, ShellSpringPresetBundle> = {
  smooth: {
    topPillMorph: { type: "spring", stiffness: 360, damping: 28, mass: 0.85 },
    islandMorph: { type: "spring", stiffness: 350, damping: 30, mass: 0.85 },
    searchMorph: { type: "spring", stiffness: 360, damping: 30, mass: 0.85 },
    switcherMorph: { type: "spring", stiffness: 400, damping: 32, mass: 0.8 },
    contentReveal: { type: "spring", stiffness: 380, damping: 32, mass: 0.8 },
    microButton: { type: "spring", stiffness: 500, damping: 28, mass: 0.6 },
    edgeIndicator: { type: "spring", stiffness: 420, damping: 32, mass: 0.7 },
    contextMenu: { type: "spring", stiffness: 380, damping: 28, mass: 0.78 },
    dockEntry: { type: "spring", stiffness: 420, damping: 32, mass: 0.8 },
    dockMagnify: { stiffness: 420, damping: 28, mass: 0.55 },
    dockMagnifyPeakScale: 1.16,
    dockMagnifyNeighborScale: 1.06,
    dockMagnifyPeakLiftPx: -3.2,
    dockMagnifyNeighborLiftPx: -1.4,
  },
  snappy: {
    topPillMorph: { type: "spring", stiffness: 540, damping: 36, mass: 0.72 },
    islandMorph: { type: "spring", stiffness: 520, damping: 36, mass: 0.72 },
    searchMorph: { type: "spring", stiffness: 540, damping: 36, mass: 0.72 },
    switcherMorph: { type: "spring", stiffness: 580, damping: 38, mass: 0.68 },
    contentReveal: { type: "spring", stiffness: 540, damping: 38, mass: 0.68 },
    microButton: { type: "spring", stiffness: 640, damping: 34, mass: 0.5 },
    edgeIndicator: { type: "spring", stiffness: 560, damping: 36, mass: 0.6 },
    contextMenu: { type: "spring", stiffness: 540, damping: 34, mass: 0.66 },
    dockEntry: { type: "spring", stiffness: 560, damping: 36, mass: 0.68 },
    dockMagnify: { stiffness: 580, damping: 34, mass: 0.45 },
    dockMagnifyPeakScale: 1.16,
    dockMagnifyNeighborScale: 1.06,
    dockMagnifyPeakLiftPx: -3.2,
    dockMagnifyNeighborLiftPx: -1.4,
  },
  reduced: {
    topPillMorph: { type: "spring", stiffness: 760, damping: 60, mass: 0.58 },
    islandMorph: { type: "spring", stiffness: 760, damping: 60, mass: 0.58 },
    searchMorph: { type: "spring", stiffness: 780, damping: 62, mass: 0.56 },
    switcherMorph: { type: "spring", stiffness: 800, damping: 64, mass: 0.55 },
    contentReveal: { type: "spring", stiffness: 780, damping: 62, mass: 0.55 },
    microButton: { type: "spring", stiffness: 820, damping: 64, mass: 0.5 },
    edgeIndicator: { type: "spring", stiffness: 760, damping: 60, mass: 0.55 },
    contextMenu: { type: "spring", stiffness: 760, damping: 60, mass: 0.55 },
    dockEntry: { type: "spring", stiffness: 760, damping: 60, mass: 0.58 },
    dockMagnify: { stiffness: 760, damping: 62, mass: 0.5 },
    dockMagnifyPeakScale: 1.05,
    dockMagnifyNeighborScale: 1.02,
    dockMagnifyPeakLiftPx: -1.2,
    dockMagnifyNeighborLiftPx: -0.5,
  },
};

export function resolveShellSpringPresets(
  style: ShellAnimationStyle,
): ShellSpringPresetBundle {
  return SHELL_SPRING_PRESETS[style] ?? SHELL_SPRING_PRESETS.smooth;
}

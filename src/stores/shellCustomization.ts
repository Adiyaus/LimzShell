import type {
  AccentColorPreset,
  BottomDockLayoutMode,
  CursorPeekDelayMs,
  EdgeIndicatorMode,
  NotificationBannerDurationMs,
  PomodoroChimeVolume,
  ShellAnimationStyle,
  ShellBorderStyle,
  ShellCustomizationConfig,
  ShellShapeProfile,
  ShellSizePreset,
  SurfaceThemePreset,
  TopPillLayoutMode,
  WeatherLocationMode,
} from "../types/ipc.ts";

export interface AccentColorPresetMeta {
  readonly id: AccentColorPreset;
  readonly label: string;
  readonly swatchHex: string;
}

export const ACCENT_COLOR_PRESETS: ReadonlyArray<AccentColorPresetMeta> = Object.freeze([
  { id: "indigo", label: "Indigo", swatchHex: "#8B9DFF" },
  { id: "emerald", label: "Emerald", swatchHex: "#34D399" },
  { id: "amber", label: "Amber", swatchHex: "#FBBF24" },
  { id: "rose", label: "Rose", swatchHex: "#FB7185" },
  { id: "ice", label: "Ice", swatchHex: "#38BDF8" },
]);

export interface SurfaceThemePresetMeta {
  readonly id: SurfaceThemePreset;
  readonly label: string;
  readonly isLight: boolean;
  readonly previewSurface: string;
  readonly previewBorder: string;
  readonly previewSheen: string;
  readonly previewInk: string;
}

export const SURFACE_THEME_PRESETS: ReadonlyArray<SurfaceThemePresetMeta> = Object.freeze([
  {
    id: "obsidian",
    label: "Obsidian",
    isLight: false,
    previewSurface: "linear-gradient(180deg, #0D0E12 0%, #040507 100%)",
    previewBorder: "rgba(255, 255, 255, 0.14)",
    previewSheen: "linear-gradient(180deg, rgba(255, 255, 255, 0.10) 0%, transparent 55%)",
    previewInk: "#F8FAFC",
  },
  {
    id: "liquid-glass",
    label: "Liquid Glass",
    isLight: false,
    previewSurface: "linear-gradient(180deg, rgba(30, 41, 59, 0.78) 0%, rgba(15, 23, 42, 0.86) 100%)",
    previewBorder: "rgba(255, 255, 255, 0.34)",
    previewSheen:
      "linear-gradient(135deg, rgba(255, 255, 255, 0.34) 0%, rgba(255, 255, 255, 0.06) 44%, transparent 70%)",
    previewInk: "#F8FAFC",
  },
  {
    id: "daylight-glass",
    label: "Daylight",
    isLight: true,
    previewSurface: "linear-gradient(180deg, #F6F8FC 0%, #E2E8F0 100%)",
    previewBorder: "rgba(15, 23, 42, 0.18)",
    previewSheen: "linear-gradient(180deg, rgba(255, 255, 255, 0.92) 0%, transparent 55%)",
    previewInk: "#0F172A",
  },
  {
    id: "cyber-hud",
    label: "Cyber HUD",
    isLight: false,
    previewSurface: "linear-gradient(180deg, #060913 0%, #0B1224 100%)",
    previewBorder: "var(--accent-border)",
    previewSheen:
      "repeating-linear-gradient(90deg, rgba(148, 163, 184, 0.12) 0 1px, transparent 1px 7px)",
    previewInk: "#F8FAFC",
  },
  {
    id: "warm-studio",
    label: "Warm Studio",
    isLight: false,
    previewSurface: "linear-gradient(180deg, #211D1A 0%, #141210 100%)",
    previewBorder: "rgba(237, 228, 211, 0.22)",
    previewSheen: "linear-gradient(180deg, rgba(237, 228, 211, 0.12) 0%, transparent 55%)",
    previewInk: "#EDE4D3",
  },
]);

export const SHELL_SHAPE_PROFILES: ReadonlyArray<{
  readonly id: ShellShapeProfile;
  readonly label: string;
}> = Object.freeze([
  { id: "pill", label: "Pill" },
  { id: "squircle", label: "Squircle" },
  { id: "sharp", label: "Sharp" },
]);

export const SHELL_BORDER_STYLES: ReadonlyArray<{
  readonly id: ShellBorderStyle;
  readonly label: string;
}> = Object.freeze([
  { id: "subtle", label: "Subtle" },
  { id: "crisp", label: "Crisp" },
]);

export const TOP_PILL_LAYOUT_MODES: ReadonlyArray<{
  readonly id: TopPillLayoutMode;
  readonly label: string;
}> = Object.freeze([
  { id: "floating", label: "Floating" },
  { id: "notch", label: "Notch" },
]);

export const BOTTOM_DOCK_LAYOUT_MODES: ReadonlyArray<{
  readonly id: BottomDockLayoutMode;
  readonly label: string;
}> = Object.freeze([
  { id: "floating", label: "Floating" },
  { id: "attached-island", label: "Attached" },
  { id: "full-width-bar", label: "Full Bar" },
  { id: "top-floating-split", label: "Top Split" },
]);

export const SHELL_CUSTOMIZATION_STORAGE_KEY = "limzshell:shell-customization:v1";

export const DEFAULT_SHELL_CUSTOMIZATION_CONFIG: Readonly<ShellCustomizationConfig> =
  Object.freeze({
    topPillSize: "default",
    bottomDockSize: "default",
    topPillScalePercent: 100,
    bottomDockScalePercent: 100,
    edgeIndicatorMode: "always",
    autoHidePillInFullscreen: true,
    topPillIdleAutoHide: false,
    bottomDockIdleAutoHide: false,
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
    weatherLocationMode: "auto",
    weatherManualCity: "",
    targetMonitorId: "primary",
    accentColor: "indigo",
    surfaceTheme: "obsidian",
    shapeProfile: "pill",
    borderStyle: "subtle",
    topPillLayoutMode: "floating",
    bottomDockLayoutMode: "floating",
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

function isWeatherLocationMode(val: unknown): val is WeatherLocationMode {
  return val === "auto" || val === "manual";
}

export function resolveAccentColorPreset(val: unknown): AccentColorPreset {
  if (
    val === "indigo" ||
    val === "emerald" ||
    val === "amber" ||
    val === "rose" ||
    val === "ice"
  ) {
    return val;
  }
  return "indigo";
}

export function resolveSurfaceThemePreset(val: unknown): SurfaceThemePreset {
  if (
    val === "obsidian" ||
    val === "liquid-glass" ||
    val === "daylight-glass" ||
    val === "cyber-hud" ||
    val === "warm-studio"
  ) {
    return val;
  }
  return "obsidian";
}

export function resolveShellShapeProfile(val: unknown): ShellShapeProfile {
  if (val === "pill" || val === "squircle" || val === "sharp") {
    return val;
  }
  return "pill";
}

export function resolveShellBorderStyle(val: unknown): ShellBorderStyle {
  if (val === "subtle" || val === "crisp") {
    return val;
  }
  return "subtle";
}

export function resolveTopPillLayoutMode(val: unknown): TopPillLayoutMode {
  if (val === "floating" || val === "notch") {
    return val;
  }
  return "floating";
}

export function resolveBottomDockLayoutMode(val: unknown): BottomDockLayoutMode {
  if (
    val === "floating" ||
    val === "attached-island" ||
    val === "full-width-bar" ||
    val === "top-floating-split"
  ) {
    return val;
  }
  return "floating";
}

export function resolveShapeBorderRadius(
  shape: ShellShapeProfile,
  defaultPillRadius: number,
  kind: "pill" | "dock" | "panel",
): number {
  const resolved = resolveShellShapeProfile(shape);
  if (resolved === "pill") {
    return defaultPillRadius;
  }
  if (resolved === "squircle") {
    return kind === "pill" ? 14 : 16;
  }
  return kind === "pill" ? 6 : 8;
}

export function applyAccentColorToDocument(
  preset: AccentColorPreset,
  root?: Pick<HTMLElement, "setAttribute"> | null,
): void {
  const target =
    root !== undefined
      ? root
      : typeof document !== "undefined"
        ? document.documentElement
        : null;
  target?.setAttribute("data-accent", resolveAccentColorPreset(preset));
}

export function applyShellAppearanceToDocument(
  config: Pick<
    ShellCustomizationConfig,
    "surfaceTheme" | "shapeProfile" | "borderStyle" | "accentColor"
  > &
    Partial<
      Pick<ShellCustomizationConfig, "topPillLayoutMode" | "bottomDockLayoutMode">
    >,
  root?: Pick<HTMLElement, "setAttribute"> | null,
): void {
  const target =
    root !== undefined
      ? root
      : typeof document !== "undefined"
        ? document.documentElement
        : null;
  if (!target) return;
  target.setAttribute("data-theme", resolveSurfaceThemePreset(config.surfaceTheme));
  target.setAttribute("data-shape", resolveShellShapeProfile(config.shapeProfile));
  target.setAttribute("data-border", resolveShellBorderStyle(config.borderStyle));
  target.setAttribute("data-accent", resolveAccentColorPreset(config.accentColor));
  target.setAttribute(
    "data-pill-layout",
    resolveTopPillLayoutMode(config.topPillLayoutMode),
  );
  target.setAttribute(
    "data-dock-layout",
    resolveBottomDockLayoutMode(config.bottomDockLayoutMode),
  );
}

export const SHELL_SCALE_MIN_PERCENT = 75;
export const SHELL_SCALE_MAX_PERCENT = 115;
export const SHELL_SCALE_STEP_PERCENT = 5;

export function sanitizeShellScalePercent(raw: unknown): number {
  if (typeof raw !== "number" || !Number.isFinite(raw)) {
    return 100;
  }
  const clamped = Math.max(
    SHELL_SCALE_MIN_PERCENT,
    Math.min(SHELL_SCALE_MAX_PERCENT, raw),
  );
  return (
    Math.round(clamped / SHELL_SCALE_STEP_PERCENT) * SHELL_SCALE_STEP_PERCENT
  );
}

export function sanitizeTargetMonitorId(raw: unknown): string {
  if (typeof raw !== "string") return "primary";
  const cleaned = raw
    .replace(/[\u0000-\u001F\u007F]/g, "")
    .trim()
    .slice(0, 128);
  if (!cleaned || cleaned.toLowerCase() === "primary") {
    return "primary";
  }
  return cleaned;
}

export function sanitizeWeatherManualCity(raw: unknown): string {
  if (typeof raw !== "string") return "";
  return raw
    .replace(/[\u0000-\u001F\u007F]/g, " ")
    .replace(/\s+/g, " ")
    .trim()
    .slice(0, 80);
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
    topPillScalePercent:
      obj.topPillScalePercent !== undefined
        ? sanitizeShellScalePercent(obj.topPillScalePercent)
        : fallback.topPillScalePercent,
    bottomDockScalePercent:
      obj.bottomDockScalePercent !== undefined
        ? sanitizeShellScalePercent(obj.bottomDockScalePercent)
        : fallback.bottomDockScalePercent,
    edgeIndicatorMode: isEdgeIndicatorMode(obj.edgeIndicatorMode)
      ? obj.edgeIndicatorMode
      : fallback.edgeIndicatorMode,
    autoHidePillInFullscreen:
      typeof obj.autoHidePillInFullscreen === "boolean"
        ? obj.autoHidePillInFullscreen
        : fallback.autoHidePillInFullscreen,
    topPillIdleAutoHide:
      typeof obj.topPillIdleAutoHide === "boolean"
        ? obj.topPillIdleAutoHide
        : fallback.topPillIdleAutoHide,
    bottomDockIdleAutoHide:
      typeof obj.bottomDockIdleAutoHide === "boolean"
        ? obj.bottomDockIdleAutoHide
        : fallback.bottomDockIdleAutoHide,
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
    weatherLocationMode: isWeatherLocationMode(obj.weatherLocationMode)
      ? obj.weatherLocationMode
      : fallback.weatherLocationMode,
    weatherManualCity:
      typeof obj.weatherManualCity === "string"
        ? sanitizeWeatherManualCity(obj.weatherManualCity)
        : fallback.weatherManualCity,
    targetMonitorId:
      typeof obj.targetMonitorId === "string"
        ? sanitizeTargetMonitorId(obj.targetMonitorId)
        : fallback.targetMonitorId,
    accentColor:
      obj.accentColor !== undefined
        ? resolveAccentColorPreset(obj.accentColor)
        : fallback.accentColor,
    surfaceTheme:
      obj.surfaceTheme !== undefined
        ? resolveSurfaceThemePreset(obj.surfaceTheme)
        : fallback.surfaceTheme,
    shapeProfile:
      obj.shapeProfile !== undefined
        ? resolveShellShapeProfile(obj.shapeProfile)
        : fallback.shapeProfile,
    borderStyle:
      obj.borderStyle !== undefined
        ? resolveShellBorderStyle(obj.borderStyle)
        : fallback.borderStyle,
    topPillLayoutMode:
      obj.topPillLayoutMode !== undefined
        ? resolveTopPillLayoutMode(obj.topPillLayoutMode)
        : fallback.topPillLayoutMode,
    bottomDockLayoutMode:
      obj.bottomDockLayoutMode !== undefined
        ? resolveBottomDockLayoutMode(obj.bottomDockLayoutMode)
        : fallback.bottomDockLayoutMode,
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
    config.topPillScalePercent === d.topPillScalePercent &&
    config.bottomDockScalePercent === d.bottomDockScalePercent &&
    config.edgeIndicatorMode === d.edgeIndicatorMode &&
    config.autoHidePillInFullscreen === d.autoHidePillInFullscreen &&
    config.topPillIdleAutoHide === d.topPillIdleAutoHide &&
    config.bottomDockIdleAutoHide === d.bottomDockIdleAutoHide &&
    config.cursorEdgePeekEnabled === d.cursorEdgePeekEnabled &&
    config.cursorPeekDelayMs === d.cursorPeekDelayMs &&
    config.showIdleBattery === d.showIdleBattery &&
    config.notificationExpandEnabled === d.notificationExpandEnabled &&
    config.notificationBannerDurationMs === d.notificationBannerDurationMs &&
    config.suppressNativeToasts === d.suppressNativeToasts &&
    config.hardwareHudEnabled === d.hardwareHudEnabled &&
    config.pomodoroChimeEnabled === d.pomodoroChimeEnabled &&
    config.pomodoroChimeVolume === d.pomodoroChimeVolume &&
    config.animationStyle === d.animationStyle &&
    config.weatherLocationMode === d.weatherLocationMode &&
    config.weatherManualCity === d.weatherManualCity &&
    config.targetMonitorId === d.targetMonitorId &&
    config.accentColor === d.accentColor &&
    config.surfaceTheme === d.surfaceTheme &&
    config.shapeProfile === d.shapeProfile &&
    config.borderStyle === d.borderStyle &&
    config.topPillLayoutMode === d.topPillLayoutMode &&
    config.bottomDockLayoutMode === d.bottomDockLayoutMode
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

export interface TweenTransitionParams {
  readonly type: "tween";
  readonly duration: number;
  readonly ease: readonly [number, number, number, number];
}

export const COORDINATED_EASE_OUT: readonly [number, number, number, number] = [
  0.22, 1, 0.36, 1,
];

export interface ShellSpringPresetBundle {
  readonly isReduced: boolean;
  readonly topPillMorph: SpringPhysicsParams;
  readonly islandMorph: SpringPhysicsParams;
  readonly searchMorph: SpringPhysicsParams;
  readonly switcherMorph: SpringPhysicsParams;
  readonly contentReveal: SpringPhysicsParams;
  readonly microButton: SpringPhysicsParams;
  readonly edgeIndicator: SpringPhysicsParams;
  readonly contextMenu: SpringPhysicsParams;
  readonly dockEntry: SpringPhysicsParams;
  readonly morphTransition: SpringPhysicsParams | TweenTransitionParams;
  readonly islandTransition: SpringPhysicsParams | TweenTransitionParams;
  readonly searchTransition: SpringPhysicsParams | TweenTransitionParams;
  readonly switcherTransition: SpringPhysicsParams | TweenTransitionParams;
  readonly contentTransition: TweenTransitionParams;
  readonly indicatorTransition: SpringPhysicsParams | TweenTransitionParams;
  readonly progressBarTransition: SpringPhysicsParams | TweenTransitionParams;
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

const REDUCED_TWEEN_120MS: TweenTransitionParams = {
  type: "tween",
  duration: 0.12,
  ease: COORDINATED_EASE_OUT,
};

const SHELL_SPRING_PRESETS: Record<ShellAnimationStyle, ShellSpringPresetBundle> = {
  smooth: {
    isReduced: false,
    topPillMorph: { type: "spring", stiffness: 360, damping: 30, mass: 0.85 },
    islandMorph: { type: "spring", stiffness: 360, damping: 30, mass: 0.85 },
    searchMorph: { type: "spring", stiffness: 360, damping: 30, mass: 0.85 },
    switcherMorph: { type: "spring", stiffness: 380, damping: 30, mass: 0.82 },
    contentReveal: { type: "spring", stiffness: 360, damping: 30, mass: 0.85 },
    microButton: { type: "spring", stiffness: 460, damping: 28, mass: 0.65 },
    edgeIndicator: { type: "spring", stiffness: 400, damping: 30, mass: 0.75 },
    contextMenu: { type: "spring", stiffness: 360, damping: 29, mass: 0.8 },
    dockEntry: { type: "spring", stiffness: 380, damping: 30, mass: 0.85 },
    morphTransition: { type: "spring", stiffness: 360, damping: 30, mass: 0.85 },
    islandTransition: { type: "spring", stiffness: 360, damping: 30, mass: 0.85 },
    searchTransition: { type: "spring", stiffness: 360, damping: 30, mass: 0.85 },
    switcherTransition: { type: "spring", stiffness: 380, damping: 30, mass: 0.82 },
    contentTransition: { type: "tween", duration: 0.16, ease: COORDINATED_EASE_OUT },
    indicatorTransition: { type: "spring", stiffness: 420, damping: 32, mass: 0.72 },
    progressBarTransition: { type: "spring", stiffness: 320, damping: 30, mass: 0.75 },
    dockMagnify: { stiffness: 400, damping: 28, mass: 0.6 },
    dockMagnifyPeakScale: 1.06,
    dockMagnifyNeighborScale: 1.02,
    dockMagnifyPeakLiftPx: -1.0,
    dockMagnifyNeighborLiftPx: -0.4,
  },
  snappy: {
    isReduced: false,
    topPillMorph: { type: "spring", stiffness: 480, damping: 34, mass: 0.75 },
    islandMorph: { type: "spring", stiffness: 480, damping: 34, mass: 0.75 },
    searchMorph: { type: "spring", stiffness: 480, damping: 34, mass: 0.75 },
    switcherMorph: { type: "spring", stiffness: 520, damping: 36, mass: 0.7 },
    contentReveal: { type: "spring", stiffness: 480, damping: 34, mass: 0.75 },
    microButton: { type: "spring", stiffness: 580, damping: 32, mass: 0.55 },
    edgeIndicator: { type: "spring", stiffness: 520, damping: 34, mass: 0.65 },
    contextMenu: { type: "spring", stiffness: 480, damping: 32, mass: 0.7 },
    dockEntry: { type: "spring", stiffness: 500, damping: 34, mass: 0.72 },
    morphTransition: { type: "spring", stiffness: 480, damping: 34, mass: 0.75 },
    islandTransition: { type: "spring", stiffness: 480, damping: 34, mass: 0.75 },
    searchTransition: { type: "spring", stiffness: 480, damping: 34, mass: 0.75 },
    switcherTransition: { type: "spring", stiffness: 520, damping: 36, mass: 0.7 },
    contentTransition: { type: "tween", duration: 0.13, ease: COORDINATED_EASE_OUT },
    indicatorTransition: { type: "spring", stiffness: 520, damping: 35, mass: 0.65 },
    progressBarTransition: { type: "spring", stiffness: 440, damping: 34, mass: 0.65 },
    dockMagnify: { stiffness: 540, damping: 32, mass: 0.5 },
    dockMagnifyPeakScale: 1.06,
    dockMagnifyNeighborScale: 1.02,
    dockMagnifyPeakLiftPx: -1.0,
    dockMagnifyNeighborLiftPx: -0.4,
  },
  reduced: {
    isReduced: true,
    topPillMorph: { type: "spring", stiffness: 900, damping: 65, mass: 0.4 },
    islandMorph: { type: "spring", stiffness: 900, damping: 65, mass: 0.4 },
    searchMorph: { type: "spring", stiffness: 900, damping: 65, mass: 0.4 },
    switcherMorph: { type: "spring", stiffness: 920, damping: 66, mass: 0.4 },
    contentReveal: { type: "spring", stiffness: 900, damping: 65, mass: 0.4 },
    microButton: { type: "spring", stiffness: 920, damping: 66, mass: 0.4 },
    edgeIndicator: { type: "spring", stiffness: 900, damping: 65, mass: 0.4 },
    contextMenu: { type: "spring", stiffness: 900, damping: 65, mass: 0.4 },
    dockEntry: { type: "spring", stiffness: 900, damping: 65, mass: 0.4 },
    morphTransition: REDUCED_TWEEN_120MS,
    islandTransition: REDUCED_TWEEN_120MS,
    searchTransition: REDUCED_TWEEN_120MS,
    switcherTransition: REDUCED_TWEEN_120MS,
    contentTransition: REDUCED_TWEEN_120MS,
    indicatorTransition: REDUCED_TWEEN_120MS,
    progressBarTransition: REDUCED_TWEEN_120MS,
    dockMagnify: { stiffness: 820, damping: 64, mass: 0.45 },
    dockMagnifyPeakScale: 1.02,
    dockMagnifyNeighborScale: 1.0,
    dockMagnifyPeakLiftPx: 0,
    dockMagnifyNeighborLiftPx: 0,
  },
};

export function resolveShellSpringPresets(
  style: ShellAnimationStyle,
): ShellSpringPresetBundle {
  return SHELL_SPRING_PRESETS[style] ?? SHELL_SPRING_PRESETS.smooth;
}

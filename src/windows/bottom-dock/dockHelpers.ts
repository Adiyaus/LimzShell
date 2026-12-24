import type {
  BottomDockLayoutMode,
  DockRect,
  EdgeIndicatorMode,
  FullscreenMode,
  InstalledApp,
  LocationSource,
  MaximizedDockBehavior,
  PinnedAppConfig,
  RunningApp,
  ShellShapeProfile,
  ShellSizePreset,
} from "../../types/ipc.ts";
import { resolveShapeBorderRadius } from "../../stores/shellCustomization.ts";

export const BOTTOM_DOCK_CANVAS_MAX_WIDTH = 1380;
export const BOTTOM_DOCK_CANVAS_MAX_HEIGHT = 560;
export const BOTTOM_DOCK_ATTACHED_WING_WIDTH = 18;
export const BOTTOM_DOCK_ATTACHED_WING_HEIGHT = 16;

export function shouldRenderAttachedDockWings(
  layoutMode: BottomDockLayoutMode,
): boolean {
  return layoutMode === "attached-island";
}

export function computeTopSplitAppsMaxWidth(params: {
  viewportWidth: number;
  leftIslandWidth: number;
  pillWidth: number;
  rightIslandWidth: number;
  rowGapPx: number;
  edgePadPx?: number;
}): number {
  const safeViewport = Number.isFinite(params.viewportWidth)
    ? params.viewportWidth
    : 1380;
  const safeLeft = Number.isFinite(params.leftIslandWidth)
    ? Math.max(0, params.leftIslandWidth)
    : 176;
  const safePill = Number.isFinite(params.pillWidth)
    ? Math.max(120, params.pillWidth)
    : 220;
  const safeRight = Number.isFinite(params.rightIslandWidth)
    ? Math.max(0, params.rightIslandWidth)
    : 182;
  const safeGap = Number.isFinite(params.rowGapPx)
    ? Math.max(4, params.rowGapPx)
    : 8;
  const edgePad = Number.isFinite(params.edgePadPx)
    ? Math.max(0, params.edgePadPx!)
    : 12;
  return Math.max(
    0,
    Math.floor(
      safeViewport - safeLeft - safePill - safeRight - safeGap * 3 - edgePad * 2,
    ),
  );
}

export function computeBottomDockMaxCenterWidth(params: {
  viewportWidth: number;
  leftReserveWidth: number;
  rightReserveWidth: number;
  layoutMode: BottomDockLayoutMode;
}): number {
  const wingReserve = shouldRenderAttachedDockWings(params.layoutMode)
    ? BOTTOM_DOCK_ATTACHED_WING_WIDTH * 6
    : 0;
  return Math.max(
    480,
    Math.min(
      1040,
      params.viewportWidth -
        params.leftReserveWidth -
        params.rightReserveWidth -
        56 -
        wingReserve,
    ),
  );
}

export const PINNED_APPS_STORAGE_KEY = "limzshell:pinned-apps:v1";
const LEGACY_WEATHER_CONFIG_STORAGE_KEY = "limzshell:weather-config:v1";
export const WEATHER_CONFIG_STORAGE_KEY = "limzshell_weather_loc_v2";

export const DEFAULT_PINNED_APPS: PinnedAppConfig[] = [
  {
    id: "pin-explorer",
    appKey: "explorer",
    name: "File Explorer",
    launchPath: "explorer.exe",
  },
  {
    id: "pin-powershell",
    appKey: "powershell",
    name: "PowerShell",
    launchPath: "powershell.exe",
  },
  {
    id: "pin-notepad",
    appKey: "notepad",
    name: "Notepad",
    launchPath: "notepad.exe",
  },
];

export const MAXIMIZED_BEHAVIOR_OPTIONS: Array<{
  value: MaximizedDockBehavior;
  label: string;
  hint: string;
}> = [
  {
    value: "autohide",
    label: "Auto-Hide",
    hint: "Hide dock on maximized apps; touch bottom edge to reveal.",
  },
  {
    value: "workarea",
    label: "Reserve Space",
    hint: "Keep maximized windows neatly above the dock capsule.",
  },
  {
    value: "float",
    label: "Always Float",
    hint: "Dock floats above maximized windows without shifting layout.",
  },
];

export function describeMaximizedBehavior(behavior: MaximizedDockBehavior): string {
  return (
    MAXIMIZED_BEHAVIOR_OPTIONS.find((opt) => opt.value === behavior)?.hint ??
    MAXIMIZED_BEHAVIOR_OPTIONS[0].hint
  );
}

export interface WeatherConfig {
  enabled: boolean;
  city: string;
  latitude: number;
  longitude: number;
  source?: LocationSource;
  updatedAtMs?: number;
}

export interface WeatherLocation {
  city: string;
  latitude: number;
  longitude: number;
  source?: LocationSource;
}

export interface HourlyForecastSlot {
  timeIso: string;
  hourLabel: string;
  temperatureC: number;
  weatherCode: number;
  precipitationProbability: number;
  iconKind: WeatherIconKind;
}

export const DEFAULT_WEATHER_CONFIG: WeatherConfig = {
  enabled: true,
  city: "Jakarta",
  latitude: -6.2088,
  longitude: 106.8456,
};

function sanitizeLocation(
  cityRaw: unknown,
  regionRaw: unknown,
  latRaw: unknown,
  lonRaw: unknown,
): WeatherLocation | null {
  const lat = typeof latRaw === "number" ? latRaw : Number(latRaw);
  const lon = typeof lonRaw === "number" ? lonRaw : Number(lonRaw);
  if (!Number.isFinite(lat) || !Number.isFinite(lon)) return null;
  if (lat < -90 || lat > 90 || lon < -180 || lon > 180) return null;

  const city = typeof cityRaw === "string" ? cityRaw.trim() : "";
  const region = typeof regionRaw === "string" ? regionRaw.trim() : "";
  const resolvedCity = city || region;
  if (!resolvedCity) return null;

  return {
    city: resolvedCity,
    latitude: lat,
    longitude: lon,
  };
}

export function parseIpWhoLocation(raw: unknown): WeatherLocation | null {
  if (!raw || typeof raw !== "object") return null;
  const obj = raw as Record<string, unknown>;
  if (obj.success === false) return null;
  return sanitizeLocation(obj.city, obj.region, obj.latitude, obj.longitude);
}

export function parseGeoJsLocation(raw: unknown): WeatherLocation | null {
  if (!raw || typeof raw !== "object") return null;
  const obj = raw as Record<string, unknown>;
  return sanitizeLocation(obj.city, obj.region, obj.latitude, obj.longitude);
}

export function parseOpenMeteoGeocodingResult(raw: unknown): WeatherLocation | null {
  if (!raw || typeof raw !== "object") return null;
  const obj = raw as { results?: unknown };
  if (!Array.isArray(obj.results) || obj.results.length === 0) return null;
  const first = obj.results[0];
  if (!first || typeof first !== "object") return null;
  const item = first as Record<string, unknown>;
  const loc = sanitizeLocation(item.name, item.admin1, item.latitude, item.longitude);
  return loc ? { ...loc, source: "manual" } : null;
}

function toLocalHourIsoPrefix(nowMs: number): string {
  const d = new Date(nowMs);
  const yyyy = d.getFullYear();
  const mm = String(d.getMonth() + 1).padStart(2, "0");
  const dd = String(d.getDate()).padStart(2, "0");
  const hh = String(d.getHours()).padStart(2, "0");
  return `${yyyy}-${mm}-${dd}T${hh}:00`;
}

export function extractUpcomingHourlyWeather(
  hourly: unknown,
  nowMs: number,
  count = 6,
): HourlyForecastSlot[] {
  if (!hourly || typeof hourly !== "object") return [];
  const data = hourly as {
    time?: unknown;
    temperature_2m?: unknown;
    weather_code?: unknown;
    precipitation_probability?: unknown;
  };
  if (
    !Array.isArray(data.time) ||
    !Array.isArray(data.temperature_2m) ||
    !Array.isArray(data.weather_code)
  ) {
    return [];
  }

  const probs = Array.isArray(data.precipitation_probability)
    ? data.precipitation_probability
    : [];
  const cutoffIso = toLocalHourIsoPrefix(nowMs);
  const slots: HourlyForecastSlot[] = [];

  for (let i = 0; i < data.time.length && slots.length < count; i++) {
    const timeIso = data.time[i];
    const tempRaw = data.temperature_2m[i];
    const codeRaw = data.weather_code[i];
    if (
      typeof timeIso !== "string" ||
      typeof tempRaw !== "number" ||
      !Number.isFinite(tempRaw) ||
      typeof codeRaw !== "number"
    ) {
      continue;
    }
    if (timeIso < cutoffIso) {
      continue;
    }

    const hourPart = timeIso.slice(11, 16);
    const hourNum = Number.parseInt(timeIso.slice(11, 13), 10);
    const isDay = Number.isFinite(hourNum) ? hourNum >= 6 && hourNum < 18 : true;
    const mapped = mapWeatherCode(codeRaw, isDay);
    const probRaw = probs[i];
    const precipProb =
      typeof probRaw === "number" && Number.isFinite(probRaw)
        ? Math.max(0, Math.min(100, Math.round(probRaw)))
        : 0;

    slots.push({
      timeIso,
      hourLabel: hourPart || timeIso,
      temperatureC: Math.round(tempRaw),
      weatherCode: codeRaw,
      precipitationProbability: precipProb,
      iconKind: mapped.iconKind,
    });
  }

  return slots;
}

export type CenterIslandMode = "idle" | "preview" | "search" | "switcher";

export function computeBottomDockVisibility(params: {
  fullscreenHidden: boolean;
  fullscreenMode: FullscreenMode;
  autoHidden: boolean;
  edgePeeking: boolean;
  alertPeekOnly?: boolean;
  overlayOpen?: boolean;
  edgeIndicatorMode?: EdgeIndicatorMode;
}): {
  isExclusiveGame: boolean;
  isDockVisible: boolean;
  isAlertPeekOnly: boolean;
  showEdgeIndicator: boolean;
} {
  const isExclusiveGame = params.fullscreenMode === "exclusiveGame";
  if (isExclusiveGame) {
    return {
      isExclusiveGame: true,
      isDockVisible: false,
      isAlertPeekOnly: false,
      showEdgeIndicator: false,
    };
  }
  const isBorderlessFullscreen =
    params.fullscreenHidden || params.fullscreenMode === "borderlessOrVideo";
  const hidden = isBorderlessFullscreen || params.autoHidden;
  const isDockVisible = !hidden || params.edgePeeking || Boolean(params.overlayOpen);
  const isAlertPeekOnly = Boolean(
    params.alertPeekOnly && params.edgePeeking && hidden && !params.overlayOpen,
  );
  const indicatorMode = params.edgeIndicatorMode ?? "always";
  const indicatorAllowed =
    indicatorMode === "always" ||
    (indicatorMode === "maximize-only" &&
      params.autoHidden &&
      !isBorderlessFullscreen);
  const showEdgeIndicator =
    hidden && !params.edgePeeking && !params.overlayOpen && indicatorAllowed;
  return {
    isExclusiveGame: false,
    isDockVisible,
    isAlertPeekOnly,
    showEdgeIndicator,
  };
}

export const ISLAND_IDLE_HEIGHT = 50;
export const ISLAND_IDLE_RADIUS = 25;
export const ISLAND_EXPANDED_RADIUS = 20;

export interface BottomDockSizeMetrics {
  readonly islandIdleHeight: number;
  readonly islandIdleRadius: number;
  readonly islandExpandedRadius: number;
  readonly dockButtonSizePx: number;
  readonly dockIconSizePx: number;
  readonly dockGapPx: number;
  readonly dockPadXPx: number;
  readonly sidePillHeightPx: number;
  readonly sideGearSizePx: number;
  readonly sideBarPadXPx: number;
  readonly sideTextPx: number;
  readonly islandRowGapPx: number;
}

const BOTTOM_DOCK_SIZE_PRESETS: Record<ShellSizePreset, BottomDockSizeMetrics> = {
  compact: {
    islandIdleHeight: 44,
    islandIdleRadius: 22,
    islandExpandedRadius: 18,
    dockButtonSizePx: 32,
    dockIconSizePx: 22,
    dockGapPx: 4,
    dockPadXPx: 8,
    sidePillHeightPx: 30,
    sideGearSizePx: 30,
    sideBarPadXPx: 6,
    sideTextPx: 11,
    islandRowGapPx: 10,
  },
  default: {
    islandIdleHeight: ISLAND_IDLE_HEIGHT,
    islandIdleRadius: ISLAND_IDLE_RADIUS,
    islandExpandedRadius: ISLAND_EXPANDED_RADIUS,
    dockButtonSizePx: 36,
    dockIconSizePx: 25,
    dockGapPx: 5,
    dockPadXPx: 10,
    sidePillHeightPx: 34,
    sideGearSizePx: 34,
    sideBarPadXPx: 8,
    sideTextPx: 12,
    islandRowGapPx: 12,
  },
  large: {
    islandIdleHeight: 56,
    islandIdleRadius: 28,
    islandExpandedRadius: 22,
    dockButtonSizePx: 42,
    dockIconSizePx: 29,
    dockGapPx: 6,
    dockPadXPx: 12,
    sidePillHeightPx: 40,
    sideGearSizePx: 40,
    sideBarPadXPx: 10,
    sideTextPx: 13,
    islandRowGapPx: 14,
  },
};

const TOP_SPLIT_SIZE_PRESETS: Record<ShellSizePreset, BottomDockSizeMetrics> = {
  compact: {
    islandIdleHeight: 34,
    islandIdleRadius: 17,
    islandExpandedRadius: 18,
    dockButtonSizePx: 28,
    dockIconSizePx: 20,
    dockGapPx: 3,
    dockPadXPx: 6,
    sidePillHeightPx: 26,
    sideGearSizePx: 26,
    sideBarPadXPx: 5,
    sideTextPx: 11,
    islandRowGapPx: 6,
  },
  default: {
    islandIdleHeight: 38,
    islandIdleRadius: 19,
    islandExpandedRadius: 20,
    dockButtonSizePx: 32,
    dockIconSizePx: 22,
    dockGapPx: 4,
    dockPadXPx: 8,
    sidePillHeightPx: 30,
    sideGearSizePx: 30,
    sideBarPadXPx: 6,
    sideTextPx: 12,
    islandRowGapPx: 8,
  },
  large: {
    islandIdleHeight: 42,
    islandIdleRadius: 21,
    islandExpandedRadius: 22,
    dockButtonSizePx: 36,
    dockIconSizePx: 25,
    dockGapPx: 5,
    dockPadXPx: 10,
    sidePillHeightPx: 34,
    sideGearSizePx: 34,
    sideBarPadXPx: 8,
    sideTextPx: 13,
    islandRowGapPx: 10,
  },
};

export function getBottomDockSizeMetrics(
  preset: ShellSizePreset = "default",
  scalePercent = 100,
  layoutMode?: BottomDockLayoutMode,
): BottomDockSizeMetrics {
  const isTopSplit = layoutMode === "top-floating-split";
  const table = isTopSplit ? TOP_SPLIT_SIZE_PRESETS : BOTTOM_DOCK_SIZE_PRESETS;
  const base = table[preset] ?? table.default;
  const clampedScale = Math.max(
    75,
    Math.min(115, Number.isFinite(scalePercent) ? scalePercent : 100),
  );
  if (clampedScale === 100) {
    return base;
  }
  const factor = clampedScale / 100;
  const heightFloor = isTopSplit ? 28 : 36;
  const iconFloor = isTopSplit ? 16 : 18;
  const buttonFloor = isTopSplit ? 24 : iconFloor + 6;
  const sideFloor = isTopSplit ? 22 : 24;
  const rowGapFloor = isTopSplit ? 4 : 8;
  const islandIdleHeight = Math.max(
    heightFloor,
    Math.round(base.islandIdleHeight * factor),
  );
  const dockIconSizePx = Math.max(iconFloor, Math.round(base.dockIconSizePx * factor));
  const dockButtonSizePx = Math.max(
    buttonFloor,
    dockIconSizePx + 6,
    Math.round(base.dockButtonSizePx * factor),
  );
  const sidePillHeightPx = Math.max(
    sideFloor,
    Math.round(base.sidePillHeightPx * factor),
  );
  const sideGearSizePx = Math.max(
    sideFloor,
    Math.round(base.sideGearSizePx * factor),
  );
  return {
    islandIdleHeight,
    islandIdleRadius: Math.round(islandIdleHeight / 2),
    islandExpandedRadius: Math.max(14, Math.round(base.islandExpandedRadius * factor)),
    dockButtonSizePx,
    dockIconSizePx,
    dockGapPx: Math.max(2, Math.round(base.dockGapPx * factor)),
    dockPadXPx: Math.max(5, Math.round(base.dockPadXPx * factor)),
    sidePillHeightPx,
    sideGearSizePx,
    sideBarPadXPx: Math.max(4, Math.round(base.sideBarPadXPx * factor)),
    sideTextPx: Math.max(10, Math.round(base.sideTextPx * factor)),
    islandRowGapPx: Math.max(rowGapFloor, Math.round(base.islandRowGapPx * factor)),
  };
}

export interface IslandTargetMetrics {
  width: number;
  height: number;
  borderRadius: number;
  borderTopLeftRadius: number;
  borderTopRightRadius: number;
  borderBottomLeftRadius: number;
  borderBottomRightRadius: number;
}

export function computeIslandTargetMetrics(params: {
  isExpanded: boolean;
  idleWidth: number;
  idleHeight?: number;
  expandedMinWidth: number;
  expandedContentHeight: number;
  idleRadius?: number;
  expandedRadius?: number;
  shapeProfile?: ShellShapeProfile;
  layoutMode?: BottomDockLayoutMode;
}): IslandTargetMetrics {
  const shape = params.shapeProfile ?? "pill";
  const layoutMode = params.layoutMode ?? "floating";
  const minIdleH = layoutMode === "top-floating-split" ? 28 : 36;
  const idleH = Math.max(minIdleH, Math.round(params.idleHeight ?? ISLAND_IDLE_HEIGHT));
  const idleW = Math.max(
    48,
    Math.ceil(Number.isFinite(params.idleWidth) ? params.idleWidth : 120),
  );
  const idleR = resolveShapeBorderRadius(
    shape,
    params.idleRadius ?? ISLAND_IDLE_RADIUS,
    "dock",
  );
  const expandedR = resolveShapeBorderRadius(
    shape,
    params.expandedRadius ?? ISLAND_EXPANDED_RADIUS,
    "panel",
  );

  const buildCorners = (radius: number) => {
    if (layoutMode === "full-width-bar") {
      return {
        borderRadius: 0,
        borderTopLeftRadius: 0,
        borderTopRightRadius: 0,
        borderBottomLeftRadius: 0,
        borderBottomRightRadius: 0,
      };
    }
    if (layoutMode === "attached-island") {
      return {
        borderRadius: radius,
        borderTopLeftRadius: radius,
        borderTopRightRadius: radius,
        borderBottomLeftRadius: 0,
        borderBottomRightRadius: 0,
      };
    }
    return {
      borderRadius: radius,
      borderTopLeftRadius: radius,
      borderTopRightRadius: radius,
      borderBottomLeftRadius: radius,
      borderBottomRightRadius: radius,
    };
  };

  if (!params.isExpanded) {
    const restingRadius = layoutMode === "attached-island" ? expandedR : idleR;
    return { width: idleW, height: idleH, ...buildCorners(restingRadius) };
  }

  const expW = Math.max(
    idleW,
    Math.ceil(
      Number.isFinite(params.expandedMinWidth) ? params.expandedMinWidth : idleW,
    ),
  );
  const expContentH = Math.max(
    0,
    Math.ceil(
      Number.isFinite(params.expandedContentHeight)
        ? params.expandedContentHeight
        : 0,
    ),
  );

  return {
    width: expW,
    height: idleH + expContentH,
    ...buildCorners(expandedR),
  };
}

export interface RawHitTestRect {
  left: number;
  top: number;
  width: number;
  height: number;
  padX?: number;
  padTop?: number;
  padBottom?: number;
}

export function computeBottomDockHitTestRects(params: {
  layoutMode: BottomDockLayoutMode;
  viewportWidth: number;
  viewportHeight: number;
  barHeight: number;
  islandRects: ReadonlyArray<RawHitTestRect>;
  overlayRects?: ReadonlyArray<RawHitTestRect>;
}): DockRect[] {
  const result: DockRect[] = [];
  const vpW = Math.max(1, Math.ceil(params.viewportWidth));
  const vpH = Math.max(1, Math.ceil(params.viewportHeight));

  const pushPadded = (
    r: RawHitTestRect,
    extendToBottom: boolean,
    extendToTop = false,
  ) => {
    if (r.width <= 0 || r.height <= 0) return;
    const padX = r.padX ?? 2;
    const padTop = r.padTop ?? 2;
    const padBottom = r.padBottom ?? 3;
    const x = Math.max(0, Math.floor(r.left - padX));
    const y = extendToTop ? 0 : Math.max(0, Math.floor(r.top - padTop));
    const width = Math.ceil(r.width + padX * 2);
    const baseHeight = extendToTop
      ? Math.ceil(r.top + r.height + padBottom)
      : Math.ceil(r.height + padTop + padBottom);
    const height = extendToBottom ? Math.max(baseHeight, vpH - y) : baseHeight;
    result.push({ x, y, width, height });
  };

  if (params.layoutMode === "full-width-bar") {
    const safeBarH = Math.max(36, Math.ceil(params.barHeight));
    const barY = Math.max(0, vpH - safeBarH);
    result.push({
      x: 0,
      y: barY,
      width: vpW,
      height: vpH - barY,
    });
    for (const overlay of params.overlayRects ?? []) {
      pushPadded(
        {
          ...overlay,
          padX: overlay.padX ?? 4,
          padTop: overlay.padTop ?? 4,
          padBottom: overlay.padBottom ?? 4,
        },
        false,
      );
    }
    return result;
  }

  const flushBottom = params.layoutMode === "attached-island";
  const flushTop = params.layoutMode === "top-floating-split";
  for (const island of params.islandRects) {
    pushPadded(island, flushBottom, flushTop);
  }
  for (const overlay of params.overlayRects ?? []) {
    pushPadded(
      {
        ...overlay,
        padX: overlay.padX ?? 4,
        padTop: overlay.padTop ?? 4,
        padBottom: overlay.padBottom ?? 4,
      },
      false,
    );
  }
  return result;
}

export interface DockDisplayItem {
  key: string;
  appKey: string;
  name: string;
  launchPath: string;
  args?: string;
  hwnd: number | null;
  iconBase64: string | null;
  isPinned: boolean;
  isRunning: boolean;
  isFocused: boolean;
  isMinimized: boolean;
  windowCount: number;
  windows: RunningApp[];
}

export const PREVIEW_CARD_SINGLE_WIDTH = 248;
export const PREVIEW_CARD_MULTI_WIDTH = 204;
export const PREVIEW_CARD_GAP = 8;
export const PREVIEW_MAX_WINDOWS = 4;

export function computePreviewCardWidth(windowCount: number): number {
  const count = Math.max(1, Math.min(PREVIEW_MAX_WINDOWS, Math.floor(windowCount)));
  if (count === 1) {
    return PREVIEW_CARD_SINGLE_WIDTH;
  }
  return count * PREVIEW_CARD_MULTI_WIDTH + (count - 1) * PREVIEW_CARD_GAP;
}

export function clampPreviewOffsetX(
  anchorCenterX: number,
  cardWidth: number,
  containerWidth: number,
  pad = 4,
): number {
  if (cardWidth + pad * 2 > containerWidth) {
    return Math.round((containerWidth - cardWidth) / 2);
  }
  const centered = Math.round(anchorCenterX - cardWidth / 2);
  const maxLeft = Math.floor(containerWidth - cardWidth - pad);
  return Math.max(pad, Math.min(maxLeft, centered));
}

export function collectPreviewHwnds(item: DockDisplayItem): number[] {
  const seen = new Set<number>();
  const hwnds: number[] = [];
  for (const win of item.windows) {
    if (win.hwnd !== 0 && !seen.has(win.hwnd)) {
      seen.add(win.hwnd);
      hwnds.push(win.hwnd);
      if (hwnds.length >= PREVIEW_MAX_WINDOWS) {
        return hwnds;
      }
    }
  }
  if (hwnds.length === 0 && item.hwnd !== null && item.hwnd !== 0) {
    hwnds.push(item.hwnd);
  }
  return hwnds;
}

export type WeatherIconKind = "sun" | "moon" | "cloud" | "rain" | "snow" | "storm";

interface UwpPackageIdentity {
  pkgName: string;
  publisherId: string;
}

function extractUwpPackageIdentity(launchPath: string): UwpPackageIdentity | null {
  const lower = launchPath.trim().toLowerCase();
  if (!lower.startsWith("shell:appsfolder\\")) return null;
  const aumid = lower.slice("shell:appsfolder\\".length);
  const bangIdx = aumid.indexOf("!");
  if (bangIdx <= 0) return null;
  const family = aumid.slice(0, bangIdx);
  const underscoreIdx = family.lastIndexOf("_");
  if (underscoreIdx <= 0 || underscoreIdx === family.length - 1) return null;
  return {
    pkgName: family.slice(0, underscoreIdx),
    publisherId: family.slice(underscoreIdx + 1),
  };
}

function matchesUwpPackageExe(win: RunningApp, identity: UwpPackageIdentity): boolean {
  const exe = win.executablePath?.toLowerCase();
  if (!exe) return false;
  return (
    exe.includes(`\\windowsapps\\${identity.pkgName}_`) &&
    exe.includes(`__${identity.publisherId}\\`)
  );
}

export function buildDockItems(
  pinned: PinnedAppConfig[],
  running: RunningApp[],
): {
  pinnedItems: DockDisplayItem[];
  runningUnpinnedItems: DockDisplayItem[];
} {
  const runningByKey = new Map<string, RunningApp[]>();
  for (const win of running) {
    const k = win.appKey.toLowerCase();
    const bucket = runningByKey.get(k);
    if (bucket) {
      bucket.push(win);
    } else {
      runningByKey.set(k, [win]);
    }
  }

  const claimedHwnds = new Set<number>();

  const pinnedItems: DockDisplayItem[] = pinned.map((pin) => {
    let matches = runningByKey.get(pin.appKey.toLowerCase()) ?? [];
    if (matches.length === 0) {
      const uwpPkg = extractUwpPackageIdentity(pin.launchPath);
      if (uwpPkg) {
        matches = running.filter((win) => matchesUwpPackageExe(win, uwpPkg));
      }
    }
    for (const m of matches) {
      claimedHwnds.add(m.hwnd);
    }
    const primary =
      matches.find((m) => m.isFocused) ??
      matches.find((m) => !m.isMinimized) ??
      matches[0] ??
      null;
    const orderedWindows = primary
      ? [primary, ...matches.filter((m) => m.hwnd !== primary.hwnd)]
      : [];

    return {
      key: `pin:${pin.id}`,
      appKey: pin.appKey,
      name: primary?.title ? `${pin.name} · ${primary.title}` : pin.name,
      launchPath: pin.launchPath.toLowerCase().startsWith("shell:appsfolder\\")
        ? pin.launchPath
        : (primary?.executablePath ?? pin.launchPath),
      args: pin.args,
      hwnd: primary ? primary.hwnd : null,
      iconBase64: primary?.iconBase64 ?? null,
      isPinned: true,
      isRunning: matches.length > 0,
      isFocused: matches.some((m) => m.isFocused),
      isMinimized: matches.length > 0 && matches.every((m) => m.isMinimized),
      windowCount: matches.length,
      windows: orderedWindows,
    };
  });

  const runningUnpinnedItems: DockDisplayItem[] = running
    .filter((win) => !claimedHwnds.has(win.hwnd))
    .map((win) => ({
      key: `win:${win.hwnd}`,
      appKey: win.appKey,
      name: win.title || win.processName,
      launchPath: win.executablePath ?? win.processName,
      hwnd: win.hwnd,
      iconBase64: win.iconBase64,
      isPinned: false,
      isRunning: true,
      isFocused: win.isFocused,
      isMinimized: win.isMinimized,
      windowCount: 1,
      windows: [win],
    }));

  return { pinnedItems, runningUnpinnedItems };
}

export function deriveAppKeyFromLaunchPath(launchPath: string, fallbackName = "app"): string {
  const trimmed = launchPath.trim();
  const lower = trimmed.toLowerCase();
  if (lower.startsWith("shell:appsfolder\\")) {
    const aumid = trimmed.slice("shell:appsfolder\\".length).trim();
    const bangIdx = aumid.indexOf("!");
    if (bangIdx > 0) {
      const pkg = aumid.slice(0, bangIdx);
      const appId = aumid.slice(bangIdx + 1).trim();
      if (
        appId &&
        appId.toLowerCase() !== "app" &&
        appId.toLowerCase() !== "application" &&
        !appId.includes(".")
      ) {
        return appId.toLowerCase().replace(/\.exe$/i, "");
      }
      const pkgBase = pkg.split("_")[0] ?? pkg;
      const pkgTail = pkgBase.split(".").pop() ?? pkgBase;
      if (pkgTail) return pkgTail.toLowerCase();
    }
    return (aumid || fallbackName).toLowerCase();
  }
  const base = trimmed.split(/[\\/]/).pop() ?? trimmed;
  const stripped = base.toLowerCase().replace(/\.exe$/i, "");
  return stripped || fallbackName.toLowerCase().replace(/\s+/g, "-");
}

export function derivePinFromInstalledApp(app: InstalledApp): PinnedAppConfig {
  const appKey = deriveAppKeyFromLaunchPath(app.launchPath, app.name);
  return {
    id: `pin-${appKey}`,
    appKey,
    name: app.name.trim() || appKey,
    launchPath: app.launchPath,
    ...(app.args ? { args: app.args } : {}),
  };
}

function sameLaunchTarget(a: Pick<PinnedAppConfig, "launchPath" | "args">, b: Pick<PinnedAppConfig, "launchPath" | "args">): boolean {
  return (
    a.launchPath.trim().toLowerCase() === b.launchPath.trim().toLowerCase() &&
    (a.args ?? "").trim().toLowerCase() === (b.args ?? "").trim().toLowerCase()
  );
}

export function isInstalledAppPinned(
  pinned: readonly PinnedAppConfig[],
  app: InstalledApp,
): boolean {
  const candidate = derivePinFromInstalledApp(app);
  const targetKey = candidate.appKey.toLowerCase();
  return pinned.some(
    (p) => p.appKey.toLowerCase() === targetKey || sameLaunchTarget(p, candidate),
  );
}

export function toggleInstalledAppPin(
  pinned: PinnedAppConfig[],
  app: InstalledApp,
): PinnedAppConfig[] {
  const candidate = derivePinFromInstalledApp(app);
  const targetKey = candidate.appKey.toLowerCase();
  const exists = pinned.some(
    (p) => p.appKey.toLowerCase() === targetKey || sameLaunchTarget(p, candidate),
  );
  if (exists) {
    return pinned.filter(
      (p) => p.appKey.toLowerCase() !== targetKey && !sameLaunchTarget(p, candidate),
    );
  }
  return [...pinned, candidate];
}

export function togglePinnedApp(
  pinned: PinnedAppConfig[],
  candidate: PinnedAppConfig,
): PinnedAppConfig[] {
  const targetKey = candidate.appKey.toLowerCase();
  const exists = pinned.some((p) => p.appKey.toLowerCase() === targetKey);
  if (exists) {
    return pinned.filter((p) => p.appKey.toLowerCase() !== targetKey);
  }
  return [...pinned, candidate];
}

export function reorderPinnedApps<T>(
  list: readonly T[],
  fromIndex: number,
  toIndex: number,
): T[] {
  if (
    !Number.isInteger(fromIndex) ||
    !Number.isInteger(toIndex) ||
    fromIndex < 0 ||
    toIndex < 0 ||
    fromIndex >= list.length ||
    toIndex >= list.length ||
    fromIndex === toIndex
  ) {
    return [...list];
  }
  const next = [...list];
  const [moved] = next.splice(fromIndex, 1);
  next.splice(toIndex, 0, moved);
  return next;
}

export function getPinnedAppIndex(
  list: readonly PinnedAppConfig[],
  targetKeyOrId: string,
): number {
  const needle = targetKeyOrId.trim().toLowerCase();
  if (!needle) return -1;
  return list.findIndex(
    (p) => p.appKey.toLowerCase() === needle || p.id.toLowerCase() === needle,
  );
}

export function movePinnedAppLeft(
  list: readonly PinnedAppConfig[],
  targetKeyOrId: string,
): PinnedAppConfig[] {
  const idx = getPinnedAppIndex(list, targetKeyOrId);
  if (idx <= 0) return [...list];
  return reorderPinnedApps(list, idx, idx - 1);
}

export function movePinnedAppRight(
  list: readonly PinnedAppConfig[],
  targetKeyOrId: string,
): PinnedAppConfig[] {
  const idx = getPinnedAppIndex(list, targetKeyOrId);
  if (idx < 0 || idx >= list.length - 1) return [...list];
  return reorderPinnedApps(list, idx, idx + 1);
}

export function computeDragTargetIndex(
  slotCenters: readonly number[],
  fromIndex: number,
  dragCenterX: number,
): number {
  if (slotCenters.length <= 1 || fromIndex < 0 || fromIndex >= slotCenters.length) {
    return Math.max(0, fromIndex);
  }
  let bestIdx = fromIndex;
  let bestDist = Number.POSITIVE_INFINITY;
  for (let i = 0; i < slotCenters.length; i += 1) {
    const dist = Math.abs(dragCenterX - slotCenters[i]);
    if (dist < bestDist) {
      bestDist = dist;
      bestIdx = i;
    }
  }
  return bestIdx;
}

export function isDefaultOrEmptyPins(
  pinned: PinnedAppConfig[],
  hasStoredKey: boolean,
): boolean {
  if (!hasStoredKey || pinned.length === 0) {
    return true;
  }
  if (pinned.length !== DEFAULT_PINNED_APPS.length) {
    return false;
  }
  return pinned.every(
    (item, idx) =>
      item.appKey.toLowerCase() === DEFAULT_PINNED_APPS[idx].appKey.toLowerCase() &&
      item.launchPath.toLowerCase() === DEFAULT_PINNED_APPS[idx].launchPath.toLowerCase(),
  );
}

export function mergeSyncedWindowsPins(
  existing: PinnedAppConfig[],
  windowsPins: PinnedAppConfig[],
  replaceDefaults: boolean,
): PinnedAppConfig[] {
  if (windowsPins.length === 0) {
    return existing;
  }
  if (replaceDefaults) {
    return windowsPins;
  }

  const seenKeys = new Set(existing.map((p) => p.appKey.toLowerCase()));
  const seenPaths = new Set(existing.map((p) => p.launchPath.toLowerCase()));
  const merged = [...existing];

  for (const pin of windowsPins) {
    const k = pin.appKey.toLowerCase();
    const lp = pin.launchPath.toLowerCase();
    if (!seenKeys.has(k) && !seenPaths.has(lp)) {
      seenKeys.add(k);
      seenPaths.add(lp);
      merged.push(pin);
    }
  }
  return merged;
}

export function mapWeatherCode(
  code: number,
  isDay: boolean,
): { label: string; iconKind: WeatherIconKind } {
  if (code === 0) {
    return { label: "Clear", iconKind: isDay ? "sun" : "moon" };
  }
  if (code >= 1 && code <= 3) {
    return { label: "Cloudy", iconKind: "cloud" };
  }
  if (code === 45 || code === 48) {
    return { label: "Fog", iconKind: "cloud" };
  }
  if ((code >= 51 && code <= 67) || (code >= 80 && code <= 82)) {
    return { label: "Rain", iconKind: "rain" };
  }
  if ((code >= 71 && code <= 77) || code === 85 || code === 86) {
    return { label: "Snow", iconKind: "snow" };
  }
  if (code >= 95) {
    return { label: "Storm", iconKind: "storm" };
  }
  return { label: "Fair", iconKind: isDay ? "sun" : "moon" };
}

export function formatMemoryMb(memoryMb: number): string {
  if (!Number.isFinite(memoryMb) || memoryMb <= 0) {
    return "0 MB";
  }
  if (memoryMb >= 1024) {
    return `${(memoryMb / 1024).toFixed(1)} GB`;
  }
  return `${Math.round(memoryMb)} MB`;
}

export function computeAppMemoryPercent(memoryMb: number, totalMemoryMb: number): number {
  if (!Number.isFinite(memoryMb) || !Number.isFinite(totalMemoryMb) || totalMemoryMb <= 0) {
    return 0;
  }
  return Math.max(0, Math.min(100, Math.round((memoryMb / totalMemoryMb) * 100)));
}

export function computeAppMemoryBarRatio(memoryMb: number, maxAppMemoryMb: number): number {
  if (!Number.isFinite(memoryMb) || !Number.isFinite(maxAppMemoryMb) || maxAppMemoryMb <= 0) {
    return 0;
  }
  if (memoryMb <= 0) return 0;
  return Math.max(0.05, Math.min(1, memoryMb / maxAppMemoryMb));
}

export function formatNotificationRelativeTime(timestampMs: number, nowMs: number): string {
  if (!Number.isFinite(timestampMs) || timestampMs <= 0) {
    return "now";
  }
  const diffSecs = Math.max(0, Math.floor((nowMs - timestampMs) / 1000));
  if (diffSecs < 60) return "now";
  const mins = Math.floor(diffSecs / 60);
  if (mins < 60) return `${mins}m ago`;
  const hours = Math.floor(mins / 60);
  if (hours < 24) return `${hours}h ago`;
  const days = Math.floor(hours / 24);
  return `${days}d ago`;
}

export function formatUptime(secs: number): string {
  if (!Number.isFinite(secs) || secs <= 0) {
    return "0m";
  }
  const totalMins = Math.floor(secs / 60);
  const days = Math.floor(totalMins / (60 * 24));
  const hours = Math.floor((totalMins % (60 * 24)) / 60);
  const mins = totalMins % 60;
  if (days > 0) {
    return `${days}d ${hours}h`;
  }
  if (hours > 0) {
    return `${hours}h ${mins}m`;
  }
  return `${mins}m`;
}

export function hasStoredPinnedApps(): boolean {
  try {
    return window.localStorage.getItem(PINNED_APPS_STORAGE_KEY) !== null;
  } catch {
    return false;
  }
}

export function normalizePinnedApps(raw: unknown): PinnedAppConfig[] | null {
  if (!Array.isArray(raw)) return null;
  const seenKeys = new Set<string>();
  const normalized: PinnedAppConfig[] = [];

  for (const item of raw) {
    if (!item || typeof item !== "object") continue;
    const obj = item as Partial<PinnedAppConfig>;
    const launchPath = typeof obj.launchPath === "string" ? obj.launchPath.trim() : "";
    if (!launchPath) continue;

    const rawAppKey = typeof obj.appKey === "string" ? obj.appKey.trim() : "";
    const appKey = rawAppKey || deriveAppKeyFromLaunchPath(launchPath);
    const dedupKey = appKey.toLowerCase();
    if (!dedupKey || seenKeys.has(dedupKey)) continue;
    seenKeys.add(dedupKey);

    const rawId = typeof obj.id === "string" ? obj.id.trim() : "";
    const rawName = typeof obj.name === "string" ? obj.name.trim() : "";
    const args = typeof obj.args === "string" && obj.args.trim() ? obj.args.trim() : undefined;

    normalized.push({
      id: rawId || `pin-${dedupKey}`,
      appKey,
      name: rawName || appKey,
      launchPath,
      ...(args ? { args } : {}),
    });
  }

  return normalized;
}

export function loadPinnedApps(): PinnedAppConfig[] {
  try {
    const raw = window.localStorage.getItem(PINNED_APPS_STORAGE_KEY);
    if (!raw) return DEFAULT_PINNED_APPS;
    const parsed = JSON.parse(raw);
    return normalizePinnedApps(parsed) ?? DEFAULT_PINNED_APPS;
  } catch {
    return DEFAULT_PINNED_APPS;
  }
}

export function savePinnedApps(items: PinnedAppConfig[]): void {
  try {
    const compact = items.map(({ id, appKey, name, launchPath, args }) => ({
      id,
      appKey,
      name,
      launchPath,
      ...(args ? { args } : {}),
    }));
    window.localStorage.setItem(PINNED_APPS_STORAGE_KEY, JSON.stringify(compact));
  } catch {
    // Ignore storage quota errors
  }
}

export function hasStoredWeatherConfig(): boolean {
  try {
    return window.localStorage.getItem(WEATHER_CONFIG_STORAGE_KEY) !== null;
  } catch {
    return false;
  }
}

export function loadWeatherConfig(): WeatherConfig {
  try {
    window.localStorage.removeItem(LEGACY_WEATHER_CONFIG_STORAGE_KEY);
    const raw = window.localStorage.getItem(WEATHER_CONFIG_STORAGE_KEY);
    if (!raw) return DEFAULT_WEATHER_CONFIG;
    const parsed = JSON.parse(raw) as Partial<WeatherConfig>;
    if (
      typeof parsed.enabled === "boolean" &&
      typeof parsed.city === "string" &&
      typeof parsed.latitude === "number" &&
      typeof parsed.longitude === "number"
    ) {
      const source =
        parsed.source === "windows_location" ||
        parsed.source === "ip" ||
        parsed.source === "manual"
          ? parsed.source
          : undefined;
      return {
        enabled: parsed.enabled,
        city: parsed.city,
        latitude: parsed.latitude,
        longitude: parsed.longitude,
        ...(source ? { source } : {}),
        ...(typeof parsed.updatedAtMs === "number" ? { updatedAtMs: parsed.updatedAtMs } : {}),
      };
    }
    return DEFAULT_WEATHER_CONFIG;
  } catch {
    return DEFAULT_WEATHER_CONFIG;
  }
}

export function saveWeatherConfig(config: WeatherConfig): void {
  try {
    window.localStorage.setItem(WEATHER_CONFIG_STORAGE_KEY, JSON.stringify(config));
  } catch {
    // Ignore storage quota errors
  }
}

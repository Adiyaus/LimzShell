import type {
  DockRect,
  MaximizedDockBehavior,
  PinnedAppConfig,
  RunningApp,
} from "../../types/ipc.ts";

export const PINNED_APPS_STORAGE_KEY = "limzshell:pinned-apps:v1";
export const WEATHER_CONFIG_STORAGE_KEY = "limzshell:weather-config:v1";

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
}

export const DEFAULT_WEATHER_CONFIG: WeatherConfig = {
  enabled: true,
  city: "Jakarta",
  latitude: -6.2088,
  longitude: 106.8456,
};

export const WEATHER_CITY_PRESETS: Array<{
  city: string;
  latitude: number;
  longitude: number;
}> = [
  { city: "Jakarta", latitude: -6.2088, longitude: 106.8456 },
  { city: "Bandung", latitude: -6.9175, longitude: 107.6191 },
  { city: "Surabaya", latitude: -7.2575, longitude: 112.7521 },
  { city: "Singapore", latitude: 1.3521, longitude: 103.8198 },
  { city: "Tokyo", latitude: 35.6762, longitude: 139.6503 },
];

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

export function computeLayoutViewportShift(
  currentWidth: number,
  currentHeight: number,
  targetWidth: number,
  targetHeight: number,
): { shiftX: number; shiftY: number } {
  const rawShiftX = (targetWidth - currentWidth) / 2;
  const rawShiftY = targetHeight - currentHeight;
  return {
    shiftX: Math.abs(rawShiftX) <= 1.5 ? 0 : rawShiftX,
    shiftY: Math.abs(rawShiftY) <= 1.5 ? 0 : rawShiftY,
  };
}

export interface RectLike {
  left: number;
  top: number;
  right: number;
  bottom: number;
  width: number;
  height: number;
}

export function computeHoverPreviewInteractiveRects(params: {
  rowRect: RectLike;
  centerRect: RectLike | null;
  previewRect: RectLike | null;
  anchorCenterX: number;
  windowCount: number;
  shiftX: number;
  shiftY: number;
}): DockRect[] {
  const {
    rowRect,
    centerRect,
    previewRect,
    anchorCenterX,
    windowCount,
    shiftX,
    shiftY,
  } = params;

  const rects: DockRect[] = [];
  const cardWidth = computePreviewCardWidth(windowCount);
  const offsetX = clampPreviewOffsetX(anchorCenterX, cardWidth, rowRect.width);
  const cardHeight =
    previewRect && previewRect.height > 40 ? previewRect.height : 176;
  const targetLeft = rowRect.left + offsetX + shiftX;
  const targetTop = rowRect.bottom - 48 - cardHeight + shiftY;

  rects.push({
    x: Math.max(0, targetLeft - 4),
    y: Math.max(0, targetTop - 4),
    width: cardWidth + 8,
    height: cardHeight + 8,
  });

  if (previewRect && previewRect.width > 0 && previewRect.height > 0) {
    rects.push({
      x: Math.max(0, previewRect.left + shiftX - 4),
      y: Math.max(0, previewRect.top + shiftY - 4),
      width: previewRect.width + 8,
      height: previewRect.height + 8,
    });
  }

  const centerLeft = (centerRect?.left ?? targetLeft) + shiftX;
  const centerRight = (centerRect?.right ?? targetLeft + cardWidth) + shiftX;
  const previewLeft = previewRect ? previewRect.left + shiftX : targetLeft;
  const previewRight = previewRect ? previewRect.right + shiftX : targetLeft + cardWidth;

  const bridgeLeft = Math.max(0, Math.min(centerLeft, targetLeft, previewLeft) - 4);
  const bridgeRight = Math.max(centerRight, targetLeft + cardWidth, previewRight) + 4;
  const bridgeTop = Math.max(0, rowRect.bottom - 48 - 18 + shiftY);
  const bridgeBottom = (centerRect?.top ?? rowRect.bottom - 48) + shiftY + 8;

  if (bridgeRight > bridgeLeft && bridgeBottom > bridgeTop) {
    rects.push({
      x: bridgeLeft,
      y: bridgeTop,
      width: bridgeRight - bridgeLeft,
      height: bridgeBottom - bridgeTop,
    });
  }

  return rects;
}

export type WeatherIconKind = "sun" | "moon" | "cloud" | "rain" | "snow" | "storm";

export function buildDockItems(
  pinned: PinnedAppConfig[],
  running: RunningApp[],
): {
  pinnedItems: DockDisplayItem[];
  runningUnpinnedItems: DockDisplayItem[];
} {
  const pinnedKeys = new Set(pinned.map((p) => p.appKey.toLowerCase()));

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

  const pinnedItems: DockDisplayItem[] = pinned.map((pin) => {
    const matches = runningByKey.get(pin.appKey.toLowerCase()) ?? [];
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
      name: primary?.title ? `${pin.name} — ${primary.title}` : pin.name,
      launchPath: primary?.executablePath ?? pin.launchPath,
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
    .filter((win) => !pinnedKeys.has(win.appKey.toLowerCase()))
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

export function loadPinnedApps(): PinnedAppConfig[] {
  try {
    const raw = window.localStorage.getItem(PINNED_APPS_STORAGE_KEY);
    if (!raw) return DEFAULT_PINNED_APPS;
    const parsed = JSON.parse(raw);
    if (!Array.isArray(parsed)) return DEFAULT_PINNED_APPS;
    return parsed.filter(
      (item): item is PinnedAppConfig =>
        Boolean(item && typeof item.id === "string" && typeof item.appKey === "string" && typeof item.launchPath === "string"),
    );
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

export function loadWeatherConfig(): WeatherConfig {
  try {
    const raw = window.localStorage.getItem(WEATHER_CONFIG_STORAGE_KEY);
    if (!raw) return DEFAULT_WEATHER_CONFIG;
    const parsed = JSON.parse(raw) as Partial<WeatherConfig>;
    if (
      typeof parsed.enabled === "boolean" &&
      typeof parsed.city === "string" &&
      typeof parsed.latitude === "number" &&
      typeof parsed.longitude === "number"
    ) {
      return {
        enabled: parsed.enabled,
        city: parsed.city,
        latitude: parsed.latitude,
        longitude: parsed.longitude,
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

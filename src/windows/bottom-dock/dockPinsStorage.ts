import type { LocationSource, MaximizedDockBehavior, PinnedAppConfig } from "../../types/ipc.ts";
import { deriveAppKeyFromLaunchPath } from "./dockWindowGrouping.ts";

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

export type WeatherIconKind = "sun" | "moon" | "cloud" | "rain" | "snow" | "storm";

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

  const probs = Array.isArray(data.precipitation_probability) ? data.precipitation_probability : [];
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

export function isDefaultOrEmptyPins(pinned: PinnedAppConfig[], hasStoredKey: boolean): boolean {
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
        parsed.source === "windows_location" || parsed.source === "ip" || parsed.source === "manual"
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

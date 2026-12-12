import { useCallback, useEffect, useState } from "react";
import {
  Cloud,
  CloudLightning,
  CloudOff,
  CloudRain,
  CloudSnow,
  Droplets,
  MapPin,
  Moon,
  RefreshCw,
  Sun,
} from "lucide-react";
import { GlassSurface } from "@/components/glass/GlassSurface";
import {
  extractUpcomingHourlyWeather,
  hasStoredWeatherConfig,
  mapWeatherCode,
  parseGeoJsLocation,
  parseIpWhoLocation,
  type HourlyForecastSlot,
  type WeatherConfig,
  type WeatherIconKind,
  type WeatherLocation,
} from "./dockHelpers";

export interface WeatherReading {
  temperatureC: number;
  label: string;
  iconKind: WeatherIconKind;
  hourly: HourlyForecastSlot[];
}

const LOCATION_CACHE_TTL_MS = 30 * 60 * 1000;
const GEO_TIMEOUT_MS = 3500;

async function fetchJsonWithTimeout(url: string, timeoutMs: number): Promise<unknown> {
  const controller = new AbortController();
  const timer = window.setTimeout(() => controller.abort(), timeoutMs);
  try {
    const res = await fetch(url, { signal: controller.signal });
    if (!res.ok) return null;
    return (await res.json()) as unknown;
  } catch {
    return null;
  } finally {
    window.clearTimeout(timer);
  }
}

export async function detectIpWeatherLocation(): Promise<WeatherLocation | null> {
  const ipWhoRaw = await fetchJsonWithTimeout("https://ipwho.is/", GEO_TIMEOUT_MS);
  const ipWho = parseIpWhoLocation(ipWhoRaw);
  if (ipWho) return ipWho;

  const geoJsRaw = await fetchJsonWithTimeout(
    "https://get.geojs.io/v1/ip/geo.json",
    GEO_TIMEOUT_MS,
  );
  return parseGeoJsLocation(geoJsRaw);
}

export function useOpenMeteoWeather(
  config: WeatherConfig,
  onLocationDetected: (loc: WeatherLocation) => void,
): {
  reading: WeatherReading | null;
  refreshing: boolean;
  refreshAll: () => void;
} {
  const [reading, setReading] = useState<WeatherReading | null>(null);
  const [refreshing, setRefreshing] = useState(false);

  const fetchForecast = useCallback(
    async (lat: number, lon: number, isActive?: () => boolean) => {
      try {
        const url = `https://api.open-meteo.com/v1/forecast?latitude=${encodeURIComponent(
          lat,
        )}&longitude=${encodeURIComponent(
          lon,
        )}&current=temperature_2m,weather_code,is_day&hourly=temperature_2m,weather_code,precipitation_probability&timezone=auto&forecast_days=2`;
        const json = (await fetchJsonWithTimeout(url, 6000)) as {
          current?: {
            temperature_2m?: number;
            weather_code?: number;
            is_day?: number;
          };
          hourly?: unknown;
        } | null;
        if (!json || (isActive && !isActive())) return;

        const temp = json.current?.temperature_2m;
        const code = json.current?.weather_code ?? 0;
        const isDay = (json.current?.is_day ?? 1) === 1;
        const hourly = extractUpcomingHourlyWeather(json.hourly, Date.now(), 6);

        if (typeof temp === "number") {
          const mapped = mapWeatherCode(code, isDay);
          setReading({
            temperatureC: Math.round(temp),
            label: mapped.label,
            iconKind: mapped.iconKind,
            hourly,
          });
        }
      } catch {
        // Offline / blocked silently ignored
      }
    },
    [],
  );

  // Auto-detect location on startup when cache is absent or stale
  useEffect(() => {
    if (!config.enabled) return;
    const isStale =
      !hasStoredWeatherConfig() ||
      !config.updatedAtMs ||
      Date.now() - config.updatedAtMs > LOCATION_CACHE_TTL_MS;
    if (!isStale) return;

    let active = true;
    void detectIpWeatherLocation().then((loc) => {
      if (active && loc) {
        onLocationDetected(loc);
      }
    });
    return () => {
      active = false;
    };
  }, [config.enabled, config.updatedAtMs, onLocationDetected]);

  // Fetch weather immediately from cached/detected coordinates and refresh every 15 min
  useEffect(() => {
    if (!config.enabled) return;

    let active = true;
    const run = () => {
      void fetchForecast(config.latitude, config.longitude, () => active);
    };
    run();
    const timer = window.setInterval(run, 15 * 60 * 1000);
    return () => {
      active = false;
      window.clearInterval(timer);
    };
  }, [config.enabled, config.latitude, config.longitude, fetchForecast]);

  const refreshAll = useCallback(() => {
    if (refreshing) return;
    setRefreshing(true);
    void (async () => {
      try {
        const loc = await detectIpWeatherLocation();
        if (loc) {
          onLocationDetected(loc);
          await fetchForecast(loc.latitude, loc.longitude);
        } else {
          await fetchForecast(config.latitude, config.longitude);
        }
      } finally {
        setRefreshing(false);
      }
    })();
  }, [config.latitude, config.longitude, fetchForecast, onLocationDetected, refreshing]);

  return {
    reading: config.enabled ? reading : null,
    refreshing,
    refreshAll,
  };
}

function WeatherGlyph({ kind, className }: { kind: WeatherIconKind; className?: string }) {
  switch (kind) {
    case "sun":
      return <Sun className={`text-amber-300 ${className ?? ""}`} />;
    case "moon":
      return <Moon className={`text-indigo-200 ${className ?? ""}`} />;
    case "rain":
      return <CloudRain className={`text-sky-300 ${className ?? ""}`} />;
    case "snow":
      return <CloudSnow className={`text-cyan-200 ${className ?? ""}`} />;
    case "storm":
      return <CloudLightning className={`text-amber-200 ${className ?? ""}`} />;
    default:
      return <Cloud className={`text-white/80 ${className ?? ""}`} />;
  }
}

export function WeatherMiniPill({
  config,
  reading,
  isOpen,
  onToggle,
}: {
  config: WeatherConfig;
  reading: WeatherReading | null;
  isOpen: boolean;
  onToggle: () => void;
}) {
  return (
    <button
      type="button"
      onClick={onToggle}
      title={config.enabled ? `Weather in ${config.city}` : "Weather hidden — click to enable"}
      className="cursor-pointer outline-none"
    >
      <GlassSurface
        className={`flex h-11 items-center gap-1.5 px-2.5 text-[11px] transition-colors ${
          isOpen
            ? "border-amber-300/45 bg-[#141418] text-white"
            : "text-white/85 hover:border-white/22 hover:bg-[#111114]"
        }`}
      >
        {!config.enabled ? (
          <CloudOff className="h-3.5 w-3.5 text-white/45" />
        ) : reading ? (
          <>
            <WeatherGlyph kind={reading.iconKind} className="h-3.5 w-3.5" />
            <span className="font-medium tabular-nums">{reading.temperatureC}°C</span>
          </>
        ) : (
          <>
            <Cloud className="h-3.5 w-3.5 text-white/55" />
            <span className="text-white/55 tabular-nums">--°</span>
          </>
        )}
      </GlassSurface>
    </button>
  );
}

export function WeatherPopover({
  config,
  reading,
  refreshing,
  onRefresh,
  onChangeConfig,
}: {
  config: WeatherConfig;
  reading: WeatherReading | null;
  refreshing: boolean;
  onRefresh: () => void;
  onChangeConfig: (next: WeatherConfig) => void;
}) {
  return (
    <GlassSurface className="w-[316px] rounded-2xl p-3 text-xs">
      <div className="mb-2.5 flex items-center justify-between gap-2">
        <div className="flex min-w-0 items-center gap-1.5 font-semibold text-white/95">
          <MapPin className="h-3.5 w-3.5 shrink-0 text-amber-300" />
          <span className="truncate">{config.city}</span>
        </div>

        <div className="flex shrink-0 items-center gap-1.5">
          <button
            type="button"
            onClick={onRefresh}
            disabled={refreshing}
            title="Detect location & refresh weather"
            aria-label="Detect location and refresh weather"
            className="oled-interactive flex h-6 w-6 cursor-pointer items-center justify-center rounded-lg text-white/75 hover:text-white disabled:opacity-45"
          >
            <RefreshCw className={`h-3 w-3 ${refreshing ? "animate-spin" : ""}`} />
          </button>
          <button
            type="button"
            onClick={() => onChangeConfig({ ...config, enabled: !config.enabled })}
            className={`cursor-pointer rounded-full border px-2 py-0.5 text-[10px] font-medium transition-colors ${
              config.enabled
                ? "border-emerald-400/35 bg-[#102019] text-emerald-200"
                : "border-white/12 bg-[#141418] text-white/60"
            }`}
          >
            {config.enabled ? "On" : "Off"}
          </button>
        </div>
      </div>

      {config.enabled ? (
        <>
          <div className="oled-card mb-2.5 flex items-center justify-between rounded-xl px-3 py-2.5">
            <div>
              <p className="text-xl font-semibold leading-tight text-white tabular-nums">
                {reading ? `${reading.temperatureC}°C` : "--°C"}
              </p>
              <p className="text-[10.5px] text-white/55">
                {reading ? reading.label : "Connecting Open-Meteo..."}
              </p>
            </div>
            {reading ? (
              <WeatherGlyph kind={reading.iconKind} className="h-8 w-8" />
            ) : (
              <Cloud className="h-8 w-8 text-white/40" />
            )}
          </div>

          <div className="border-t border-white/10 pt-2">
            <p className="mb-1.5 text-[10px] font-semibold uppercase tracking-wider text-white/45">
              Hourly Forecast
            </p>
            {reading && reading.hourly.length > 0 ? (
              <div className="grid grid-cols-6 gap-1">
                {reading.hourly.map((slot) => (
                  <div
                    key={slot.timeIso}
                    className="flex flex-col items-center rounded-xl border border-white/[0.07] bg-[#111114] px-1 py-1.5 text-center"
                  >
                    <span className="text-[9.5px] text-white/55 tabular-nums">
                      {slot.hourLabel}
                    </span>
                    <WeatherGlyph kind={slot.iconKind} className="my-1.5 h-4 w-4" />
                    <span className="text-[11px] font-semibold text-white/95 tabular-nums">
                      {slot.temperatureC}°
                    </span>
                    <span className="mt-0.5 flex h-3 items-center justify-center gap-0.5 text-[9px] text-sky-300 tabular-nums">
                      {slot.precipitationProbability > 0 ? (
                        <>
                          <Droplets className="h-2.5 w-2.5 text-sky-400" />
                          <span>{slot.precipitationProbability}%</span>
                        </>
                      ) : (
                        <span className="text-white/25">—</span>
                      )}
                    </span>
                  </div>
                ))}
              </div>
            ) : (
              <p className="py-2 text-center text-[10.5px] text-white/45">
                Loading hourly forecast...
              </p>
            )}
          </div>
        </>
      ) : (
        <p className="oled-card rounded-xl px-3 py-4 text-center text-[11px] text-white/50">
          Weather widget disabled
        </p>
      )}
    </GlassSurface>
  );
}

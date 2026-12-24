import {
  useCallback,
  useEffect,
  useRef,
  useState,
  type CSSProperties,
  type FormEvent,
} from "react";
import { invoke } from "@tauri-apps/api/core";
import { motion } from "framer-motion";
import {
  IconCheck,
  IconDroplets,
  IconMapPin,
  IconPencil,
  IconRefresh,
  IconSun,
  IconWeatherCloud,
  IconWeatherMoon,
  IconWeatherRain,
  IconWeatherSnow,
  IconWeatherStorm,
  IconX,
} from "@/components/icons/ShellIcons";
import type { AccurateLocation, WeatherLocationMode } from "@/types/ipc";
import { PillSwitch } from "./MorphingIslandShell";
import {
  extractUpcomingHourlyWeather,
  hasStoredWeatherConfig,
  mapWeatherCode,
  parseGeoJsLocation,
  parseIpWhoLocation,
  parseOpenMeteoGeocodingResult,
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
    const res = await fetch(url, { signal: controller.signal, cache: "no-store" });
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
  if (ipWho) return { ...ipWho, source: "ip" };

  const geoJsRaw = await fetchJsonWithTimeout(
    "https://get.geojs.io/v1/ip/geo.json",
    GEO_TIMEOUT_MS,
  );
  const geoJs = parseGeoJsLocation(geoJsRaw);
  return geoJs ? { ...geoJs, source: "ip" } : null;
}

export async function geocodeManualCityOpenMeteo(
  city: string,
): Promise<WeatherLocation | null> {
  const trimmed = city.trim();
  if (!trimmed) return null;
  const url = `https://geocoding-api.open-meteo.com/v1/search?name=${encodeURIComponent(
    trimmed,
  )}&count=1&language=en&format=json`;
  const raw = await fetchJsonWithTimeout(url, 5000);
  return parseOpenMeteoGeocodingResult(raw);
}

export async function resolveManualWeatherLocation(
  city: string,
): Promise<WeatherLocation | null> {
  const trimmed = city.trim();
  if (!trimmed) return null;

  if ("__TAURI_INTERNALS__" in window) {
    try {
      const loc = await invoke<AccurateLocation>("get_accurate_location", {
        mode: "manual",
        manualCity: trimmed,
      });
      if (
        loc &&
        typeof loc.city === "string" &&
        loc.city.trim().length > 0 &&
        Number.isFinite(loc.latitude) &&
        Number.isFinite(loc.longitude)
      ) {
        return {
          city: loc.city.trim(),
          latitude: loc.latitude,
          longitude: loc.longitude,
          source: "manual",
        };
      }
      return null;
    } catch {
      return null;
    }
  }

  return geocodeManualCityOpenMeteo(trimmed);
}

export async function detectAccurateWeatherLocation(
  mode: WeatherLocationMode = "auto",
  manualCity = "",
): Promise<WeatherLocation | null> {
  if (mode === "manual") {
    return resolveManualWeatherLocation(manualCity);
  }

  try {
    const loc = await invoke<AccurateLocation>("get_accurate_location", {
      mode: "auto",
      manualCity: null,
    });
    if (
      loc &&
      typeof loc.city === "string" &&
      loc.city.trim().length > 0 &&
      Number.isFinite(loc.latitude) &&
      Number.isFinite(loc.longitude)
    ) {
      return {
        city: loc.city.trim(),
        latitude: loc.latitude,
        longitude: loc.longitude,
        source:
          loc.source === "windows_location"
            ? "windows_location"
            : loc.source === "manual"
              ? "manual"
              : "ip",
      };
    }
  } catch {
    if ("__TAURI_INTERNALS__" in window) {
      return null;
    }
  }
  return detectIpWeatherLocation();
}

export function useOpenMeteoWeather(
  config: WeatherConfig,
  locationMode: WeatherLocationMode,
  manualCity: string,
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

  // Resolve location according to mode (`auto` WinRT/IP vs `manual` Open-Meteo city geocoding only)
  useEffect(() => {
    if (!config.enabled) return;

    if (locationMode === "manual") {
      const trimmedCity = manualCity.trim();
      if (!trimmedCity) return;
      const alreadyMatched =
        config.source === "manual" &&
        config.city.trim().toLowerCase() === trimmedCity.toLowerCase();
      if (alreadyMatched) return;

      let active = true;
      void resolveManualWeatherLocation(trimmedCity).then((loc) => {
        if (active && loc) {
          onLocationDetected(loc);
        }
      });
      return () => {
        active = false;
      };
    }

    const isStale =
      !hasStoredWeatherConfig() ||
      config.source === "manual" ||
      !config.updatedAtMs ||
      Date.now() - config.updatedAtMs > LOCATION_CACHE_TTL_MS;
    if (!isStale) return;

    let active = true;
    void detectAccurateWeatherLocation("auto").then((loc) => {
      if (active && loc) {
        onLocationDetected(loc);
      }
    });
    return () => {
      active = false;
    };
  }, [
    config.city,
    config.enabled,
    config.source,
    config.updatedAtMs,
    locationMode,
    manualCity,
    onLocationDetected,
  ]);

  const manualCityMissing =
    locationMode === "manual" &&
    manualCity.trim().length === 0 &&
    config.source !== "manual";

  // Fetch weather immediately from cached/detected coordinates and refresh every 15 min
  useEffect(() => {
    if (!config.enabled) return;
    if (manualCityMissing) {
      setReading(null);
      return;
    }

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
  }, [config.enabled, config.latitude, config.longitude, fetchForecast, manualCityMissing]);

  const refreshAll = useCallback(() => {
    if (refreshing) return;
    setRefreshing(true);
    void (async () => {
      try {
        if (locationMode === "manual") {
          const targetCity =
            manualCity.trim() || (config.source === "manual" ? config.city.trim() : "");
          if (!targetCity) {
            return;
          }
          if (
            config.source !== "manual" ||
            config.city.trim().toLowerCase() !== targetCity.toLowerCase()
          ) {
            const loc = await resolveManualWeatherLocation(targetCity);
            if (loc) {
              onLocationDetected(loc);
              await fetchForecast(loc.latitude, loc.longitude);
              return;
            }
          }
          await fetchForecast(config.latitude, config.longitude);
          return;
        }

        const loc = await detectAccurateWeatherLocation("auto");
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
  }, [
    config.city,
    config.latitude,
    config.longitude,
    config.source,
    fetchForecast,
    locationMode,
    manualCity,
    onLocationDetected,
    refreshing,
  ]);

  return {
    reading: config.enabled && !manualCityMissing ? reading : null,
    refreshing,
    refreshAll,
  };
}

export function WeatherGlyph({
  kind,
  className,
  style,
  active = false,
}: {
  kind: WeatherIconKind;
  className?: string;
  style?: CSSProperties;
  active?: boolean;
}) {
  switch (kind) {
    case "sun":
      return (
        <IconSun
          active={active}
          glowColor="var(--semantic-amber-border)"
          style={style}
          className={`text-[var(--semantic-amber)] ${className ?? ""}`}
        />
      );
    case "moon":
      return (
        <IconWeatherMoon
          active={active}
          style={style}
          className={`text-[var(--shell-text-body)] ${className ?? ""}`}
        />
      );
    case "rain":
      return (
        <IconWeatherRain
          active={active}
          style={style}
          className={`text-[var(--shell-text-body)] ${className ?? ""}`}
        />
      );
    case "snow":
      return (
        <IconWeatherSnow
          active={active}
          style={style}
          className={`text-[var(--shell-text-body)] ${className ?? ""}`}
        />
      );
    case "storm":
      return (
        <IconWeatherStorm
          active={active}
          glowColor="var(--semantic-amber-border)"
          style={style}
          className={`text-[var(--semantic-amber)] ${className ?? ""}`}
        />
      );
    default:
      return (
        <IconWeatherCloud
          active={active}
          style={style}
          className={`text-[var(--shell-text-secondary)] ${className ?? ""}`}
        />
      );
  }
}

export function WeatherPanel({
  config,
  locationMode,
  manualCitySetting,
  reading,
  refreshing,
  onRefresh,
  onChangeConfig,
  onChangeLocationPreference,
}: {
  config: WeatherConfig;
  locationMode: WeatherLocationMode;
  manualCitySetting: string;
  reading: WeatherReading | null;
  refreshing: boolean;
  onRefresh: () => void;
  onChangeConfig: (next: WeatherConfig) => void;
  onChangeLocationPreference?: (mode: WeatherLocationMode, city: string) => void;
}) {
  const [editingCity, setEditingCity] = useState(false);
  const [cityInput, setCityInput] = useState("");
  const [searchingCity, setSearchingCity] = useState(false);
  const [cityError, setCityError] = useState<string | null>(null);
  const cityInputRef = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    if (editingCity) {
      cityInputRef.current?.focus();
      cityInputRef.current?.select();
    }
  }, [editingCity]);

  const startCityEdit = () => {
    setCityInput(
      locationMode === "manual" && manualCitySetting.trim()
        ? manualCitySetting
        : config.city,
    );
    setCityError(null);
    setEditingCity(true);
  };

  const cancelCityEdit = () => {
    setEditingCity(false);
    setCityError(null);
  };

  const handleSubmitCity = async (e: FormEvent) => {
    e.preventDefault();
    const trimmed = cityInput.trim();
    if (!trimmed || searchingCity) return;

    setSearchingCity(true);
    setCityError(null);
    try {
      const loc = await resolveManualWeatherLocation(trimmed);
      if (!loc) {
        setCityError("City not found");
        return;
      }
      onChangeConfig({
        ...config,
        city: loc.city,
        latitude: loc.latitude,
        longitude: loc.longitude,
        source: "manual",
        updatedAtMs: Date.now(),
      });
      onChangeLocationPreference?.("manual", loc.city);
      setEditingCity(false);
    } finally {
      setSearchingCity(false);
    }
  };

  const handleUseAutoLocation = () => {
    setEditingCity(false);
    setCityError(null);
    onChangeLocationPreference?.("auto", manualCitySetting);
  };

  const manualCityMissing =
    locationMode === "manual" &&
    manualCitySetting.trim().length === 0 &&
    config.source !== "manual";

  const sourceHint =
    locationMode === "manual" || config.source === "manual"
      ? "Manual"
      : config.source === "windows_location"
        ? "WinRT"
        : config.source === "ip"
          ? "IP"
          : "Auto";

  return (
    <div className="p-3.5 text-[13px]">
      <div className="mb-2.5 flex items-center justify-between gap-2">
        {editingCity ? (
          <form
            onSubmit={(e) => {
              void handleSubmitCity(e);
            }}
            className="flex min-w-0 flex-1 items-center gap-1.5"
          >
            <input
              ref={cityInputRef}
              type="text"
              value={cityInput}
              onChange={(e) => {
                setCityInput(e.target.value);
                if (cityError) setCityError(null);
              }}
              onKeyDown={(e) => {
                if (e.key === "Escape") {
                  e.preventDefault();
                  e.stopPropagation();
                  cancelCityEdit();
                }
              }}
              placeholder="City name..."
              aria-label="Manual city name"
              className="recessed-well h-7.5 min-w-0 flex-1 rounded-[var(--shell-radius-pill)] px-3 text-[13px] font-medium text-[var(--shell-text-primary)] outline-none placeholder:text-[var(--shell-text-secondary)] focus-visible:ring-1 focus-visible:ring-[var(--accent-ring)]"
            />
            <motion.button
              type="submit"
              whileTap={{ scale: 0.95 }}
              disabled={searchingCity || cityInput.trim().length === 0}
              title="Pin city"
              aria-label="Pin city"
              className="ui-transition flex h-7 w-7 shrink-0 items-center justify-center rounded-[var(--shell-radius-inner)] text-[var(--semantic-emerald)] hover:bg-[var(--shell-hover-bg)] disabled:opacity-40"
            >
              <IconCheck className="h-4 w-4" />
            </motion.button>
            <motion.button
              type="button"
              whileTap={{ scale: 0.95 }}
              onClick={handleUseAutoLocation}
              title="Revert to automatic location detection"
              className="ui-transition h-7 shrink-0 rounded-[var(--shell-radius-inner)] px-2 text-[12px] font-medium text-[var(--shell-text-secondary)] hover:bg-[var(--shell-hover-bg)] hover:text-[var(--shell-text-primary)]"
            >
              Auto
            </motion.button>
            <motion.button
              type="button"
              whileTap={{ scale: 0.95 }}
              onClick={cancelCityEdit}
              title="Cancel"
              aria-label="Cancel city edit"
              className="ui-transition flex h-7 w-7 shrink-0 items-center justify-center rounded-[var(--shell-radius-inner)] text-[var(--shell-text-secondary)] hover:bg-[var(--shell-hover-bg)] hover:text-[var(--shell-text-primary)]"
            >
              <IconX className="h-4 w-4" />
            </motion.button>
          </form>
        ) : (
          <button
            type="button"
            onClick={startCityEdit}
            title={`${config.city} (${sourceHint}) · click to change city`}
            className="group ui-transition flex min-w-0 items-center gap-1.5 rounded-[var(--shell-radius-inner)] px-1.5 py-0.5 text-left text-[14px] font-semibold tracking-[-0.015em] text-[var(--shell-text-primary)] hover:bg-[var(--shell-hover-bg)]"
          >
            <IconMapPin
              active={config.source === "manual"}
              glowColor="var(--semantic-amber-border)"
              className={`h-[18px] w-[18px] shrink-0 ${
                config.source === "manual"
                  ? "text-[var(--semantic-amber)]"
                  : "text-[var(--shell-text-secondary)]"
              }`}
            />
            <span className="truncate">
              {manualCityMissing ? "Set city..." : config.city}
            </span>
            <IconPencil className="h-3.5 w-3.5 shrink-0 text-[var(--shell-text-secondary)] opacity-0 transition-opacity duration-150 group-hover:opacity-100 group-focus-visible:opacity-100" />
          </button>
        )}

        {!editingCity && (
          <div className="flex shrink-0 items-center gap-2">
            <motion.button
              type="button"
              whileTap={{ scale: 0.95 }}
              onClick={onRefresh}
              disabled={refreshing}
              title="Detect location & refresh weather"
              aria-label="Detect location and refresh weather"
              className="ui-transition flex h-7 w-7 items-center justify-center rounded-[var(--shell-radius-inner)] text-[var(--shell-text-secondary)] hover:bg-[var(--shell-hover-bg)] hover:text-[var(--shell-text-primary)] disabled:opacity-45"
            >
              <IconRefresh className={`h-4 w-4 ${refreshing ? "animate-spin" : ""}`} />
            </motion.button>
            <PillSwitch
              checked={config.enabled}
              onToggle={() => onChangeConfig({ ...config, enabled: !config.enabled })}
              ariaLabel="Toggle weather widget"
            />
          </div>
        )}
      </div>

      {editingCity && cityError && (
        <p className="mb-2 text-[12px] text-[var(--semantic-crimson)]">{cityError}</p>
      )}

      {config.enabled ? (
        <div className="border-t border-[var(--shell-divider)]">
          <div className="flex items-center justify-between py-3">
            <div>
              <p className="text-[26px] leading-none font-semibold tracking-[-0.03em] text-[var(--shell-text-primary)] tabular-nums">
                {reading ? `${reading.temperatureC}°` : "--°"}
              </p>
              <p className="mt-1.5 text-[13px] text-[var(--shell-text-secondary)]">
                {manualCityMissing
                  ? "Manual city not set"
                  : reading
                    ? reading.label
                    : "Fetching forecast..."}
              </p>
            </div>
            {reading ? (
              <WeatherGlyph kind={reading.iconKind} active className="h-8 w-8" />
            ) : (
              <IconWeatherCloud className="h-8 w-8 text-[var(--shell-text-secondary)]" />
            )}
          </div>

          <div className="border-t border-[var(--shell-divider)] pt-2.5">
            <p className="section-label mb-1.5">Hourly</p>
            {reading && reading.hourly.length > 0 ? (
              <div className="grid grid-cols-6 gap-1">
                {reading.hourly.map((slot) => (
                  <div
                    key={slot.timeIso}
                    className="ui-transition flex flex-col items-center rounded-[var(--shell-radius-sm)] py-1.5 text-center hover:bg-[var(--shell-hover-bg)]"
                  >
                    <span className="text-[11px] text-[var(--shell-text-secondary)] tabular-nums">
                      {slot.hourLabel}
                    </span>
                    <WeatherGlyph kind={slot.iconKind} className="my-1.5 h-[18px] w-[18px]" />
                    <span className="text-[13px] font-semibold text-[var(--shell-text-primary)] tabular-nums">
                      {slot.temperatureC}°
                    </span>
                    <span className="mt-0.5 flex h-3.5 items-center justify-center gap-0.5 text-[10.5px] text-[var(--accent-primary)] tabular-nums">
                      {slot.precipitationProbability > 0 ? (
                        <>
                          <IconDroplets className="h-2.5 w-2.5" />
                          <span>{slot.precipitationProbability}%</span>
                        </>
                      ) : (
                        <span className="text-[var(--shell-text-muted)]">·</span>
                      )}
                    </span>
                  </div>
                ))}
              </div>
            ) : (
              <p className="py-3 text-center text-[13px] text-[var(--shell-text-secondary)]">
                {manualCityMissing
                  ? "Enter a city above or in Shell Settings"
                  : "Loading hourly forecast..."}
              </p>
            )}
          </div>
        </div>
      ) : (
        <p className="border-t border-[var(--shell-divider)] py-5 text-center text-[13px] text-[var(--shell-text-secondary)]">
          Weather widget disabled
        </p>
      )}
    </div>
  );
}

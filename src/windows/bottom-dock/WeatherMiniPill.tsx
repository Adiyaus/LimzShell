import { useEffect, useState, type FormEvent } from "react";
import {
  Cloud,
  CloudLightning,
  CloudOff,
  CloudRain,
  CloudSnow,
  MapPin,
  Moon,
  Search,
  Sun,
} from "lucide-react";
import { GlassSurface } from "@/components/glass/GlassSurface";
import {
  WEATHER_CITY_PRESETS,
  mapWeatherCode,
  type WeatherConfig,
  type WeatherIconKind,
} from "./dockHelpers";

export interface WeatherReading {
  temperatureC: number;
  label: string;
  iconKind: WeatherIconKind;
}

export function useOpenMeteoWeather(config: WeatherConfig): WeatherReading | null {
  const [reading, setReading] = useState<WeatherReading | null>(null);

  useEffect(() => {
    if (!config.enabled) {
      return;
    }

    let active = true;
    const fetchWeather = async () => {
      try {
        const url = `https://api.open-meteo.com/v1/forecast?latitude=${encodeURIComponent(
          config.latitude,
        )}&longitude=${encodeURIComponent(
          config.longitude,
        )}&current=temperature_2m,weather_code,is_day`;
        const res = await fetch(url);
        if (!res.ok) return;
        const json = (await res.json()) as {
          current?: {
            temperature_2m?: number;
            weather_code?: number;
            is_day?: number;
          };
        };
        const temp = json.current?.temperature_2m;
        const code = json.current?.weather_code ?? 0;
        const isDay = (json.current?.is_day ?? 1) === 1;
        if (typeof temp === "number" && active) {
          const mapped = mapWeatherCode(code, isDay);
          setReading({
            temperatureC: Math.round(temp),
            label: mapped.label,
            iconKind: mapped.iconKind,
          });
        }
      } catch {
        // Offline / blocked silently ignored
      }
    };

    void fetchWeather();
    const timer = window.setInterval(() => {
      void fetchWeather();
    }, 15 * 60 * 1000);

    return () => {
      active = false;
      window.clearInterval(timer);
    };
  }, [config.enabled, config.latitude, config.longitude]);

  return config.enabled ? reading : null;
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
        className={`flex h-11 items-center gap-1.5 px-2.5 text-[11px] transition ${
          isOpen
            ? "border-amber-300/45 bg-white/12 text-white"
            : "text-white/85 hover:border-white/25 hover:bg-white/[0.08]"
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
  onChangeConfig,
}: {
  config: WeatherConfig;
  reading: WeatherReading | null;
  onChangeConfig: (next: WeatherConfig) => void;
}) {
  const [query, setQuery] = useState("");
  const [searching, setSearching] = useState(false);

  const handleSearchCity = async (e: FormEvent) => {
    e.preventDefault();
    const trimmed = query.trim();
    if (!trimmed) return;
    setSearching(true);
    try {
      const res = await fetch(
        `https://geocoding-api.open-meteo.com/v1/search?name=${encodeURIComponent(
          trimmed,
        )}&count=1&language=en&format=json`,
      );
      if (res.ok) {
        const data = (await res.json()) as {
          results?: Array<{ name: string; latitude: number; longitude: number }>;
        };
        const hit = data.results?.[0];
        if (hit) {
          onChangeConfig({
            enabled: true,
            city: hit.name,
            latitude: hit.latitude,
            longitude: hit.longitude,
          });
          setQuery("");
        }
      }
    } catch {
      // Ignore network errors
    } finally {
      setSearching(false);
    }
  };

  return (
    <GlassSurface className="w-[258px] rounded-2xl p-3 text-xs">
      <div className="mb-2.5 flex items-center justify-between">
        <div className="flex items-center gap-1.5 font-semibold text-white/95">
          <MapPin className="h-3.5 w-3.5 text-amber-300" />
          <span className="truncate">{config.city}</span>
        </div>
        <button
          type="button"
          onClick={() => onChangeConfig({ ...config, enabled: !config.enabled })}
          className={`rounded-full border px-2 py-0.5 text-[10px] font-medium transition ${
            config.enabled
              ? "border-emerald-400/35 bg-emerald-500/18 text-emerald-200"
              : "border-white/15 bg-white/6 text-white/60"
          }`}
        >
          {config.enabled ? "On" : "Off"}
        </button>
      </div>

      {config.enabled && (
        <div className="mb-2.5 flex items-center justify-between rounded-xl border border-white/10 bg-white/[0.04] px-3 py-2">
          <div>
            <p className="text-lg font-semibold text-white tabular-nums">
              {reading ? `${reading.temperatureC}°C` : "--°C"}
            </p>
            <p className="text-[10px] text-white/55">
              {reading ? reading.label : "Connecting Open-Meteo..."}
            </p>
          </div>
          {reading ? (
            <WeatherGlyph kind={reading.iconKind} className="h-7 w-7" />
          ) : (
            <Cloud className="h-7 w-7 text-white/40" />
          )}
        </div>
      )}

      <form onSubmit={(e) => void handleSearchCity(e)} className="mb-2 flex gap-1">
        <input
          type="text"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          placeholder="Search city..."
          className="h-7 min-w-0 flex-1 rounded-lg border border-white/14 bg-white/6 px-2 text-[11px] text-white placeholder:text-white/35 focus:border-white/35 focus:outline-none"
        />
        <button
          type="submit"
          disabled={searching}
          aria-label="Search city"
          className="flex h-7 w-7 items-center justify-center rounded-lg border border-white/12 bg-white/10 text-white/80 transition hover:bg-white/20 disabled:opacity-45"
        >
          <Search className="h-3.5 w-3.5" />
        </button>
      </form>

      <div className="flex flex-wrap gap-1">
        {WEATHER_CITY_PRESETS.map((preset) => (
          <button
            key={preset.city}
            type="button"
            onClick={() =>
              onChangeConfig({
                enabled: true,
                city: preset.city,
                latitude: preset.latitude,
                longitude: preset.longitude,
              })
            }
            className={`rounded-lg border px-2 py-0.5 text-[10px] transition ${
              config.city === preset.city && config.enabled
                ? "border-amber-300/40 bg-amber-400/18 text-amber-100"
                : "border-white/10 bg-white/5 text-white/65 hover:bg-white/12 hover:text-white"
            }`}
          >
            {preset.city}
          </button>
        ))}
      </div>
    </GlassSurface>
  );
}

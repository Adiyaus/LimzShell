import { useEffect, useState, type FormEvent } from "react";
import { invoke } from "@tauri-apps/api/core";
import { motion, type Transition } from "framer-motion";
import { IconCheck, IconCopy, IconPower } from "@/components/icons/ShellIcons";
import { formatCombinedDiagnostics, recordDiagnosticError } from "@/lib/diagnostics";
import type {
  MaximizedDockBehavior,
  ShellCustomizationConfig,
  TaskbarSettings,
  WeatherLocationMode,
} from "@/types/ipc";
import { PillSwitch } from "../../MorphingIslandShell";
import { resolveManualWeatherLocation } from "../../WeatherMiniPill";
import {
  MAXIMIZED_BEHAVIOR_OPTIONS,
  describeMaximizedBehavior,
  type WeatherLocation,
} from "../../dockHelpers";
import { SegmentedPills } from "./SegmentedPills";

const WEATHER_LOCATION_MODE_OPTIONS: ReadonlyArray<{
  value: WeatherLocationMode;
  label: string;
}> = [
  { value: "auto", label: "Auto" },
  { value: "manual", label: "Manual" },
];

interface SettingsGeneralTabProps {
  taskbarSettings: TaskbarSettings;
  customization: ShellCustomizationConfig;
  indicatorTransition: Transition;
  contentTransition: Transition;
  onUpdateTaskbarSettings: (next: TaskbarSettings) => void;
  onUpdateCustomization: (patch: Partial<ShellCustomizationConfig>) => void;
  onWeatherLocationResolved?: (loc: WeatherLocation) => void;
  onQuitLimzShell: () => void;
}

export function SettingsGeneralTab({
  taskbarSettings,
  customization,
  indicatorTransition,
  contentTransition,
  onUpdateTaskbarSettings,
  onUpdateCustomization,
  onWeatherLocationResolved,
  onQuitLimzShell,
}: SettingsGeneralTabProps) {
  const [autostartEnabled, setAutostartEnabled] = useState(false);
  const [loadingAutostart, setLoadingAutostart] = useState(false);
  const [autostartNotice, setAutostartNotice] = useState<string | null>(null);
  const [manualCityDraft, setManualCityDraft] = useState(customization.weatherManualCity);
  const [savingWeatherCity, setSavingWeatherCity] = useState(false);
  const [diagStatus, setDiagStatus] = useState<"idle" | "loading" | "copied" | "error">("idle");
  const [weatherCityNotice, setWeatherCityNotice] = useState<{
    tone: "ok" | "error";
    text: string;
  } | null>(null);

  useEffect(() => {
    setManualCityDraft(customization.weatherManualCity);
  }, [customization.weatherManualCity]);

  useEffect(() => {
    let active = true;
    setAutostartNotice(null);
    setLoadingAutostart(true);
    void invoke<boolean>("get_autostart_enabled")
      .then((enabled) => {
        if (active) setAutostartEnabled(enabled);
      })
      .catch((err) => {
        if (!active) return;
        setAutostartEnabled(false);
        setAutostartNotice(
          typeof err === "string" ? err : "Unable to verify Windows Startup status",
        );
      })
      .finally(() => {
        if (active) setLoadingAutostart(false);
      });
    return () => {
      active = false;
    };
  }, []);

  const handleToggleAutostart = () => {
    if (loadingAutostart) return;
    const prev = autostartEnabled;
    const next = !prev;
    setAutostartEnabled(next);
    setAutostartNotice(null);
    setLoadingAutostart(true);
    void invoke<boolean>("set_autostart_enabled", { enabled: next })
      .then((confirmed) => setAutostartEnabled(confirmed))
      .catch((err) => {
        setAutostartEnabled(prev);
        setAutostartNotice(
          typeof err === "string" ? err : "Failed to update Windows Startup",
        );
      })
      .finally(() => setLoadingAutostart(false));
  };

  const handleWeatherLocationModeChange = (weatherLocationMode: WeatherLocationMode) => {
    setWeatherCityNotice(null);
    onUpdateCustomization({ weatherLocationMode });
  };

  const handleApplyManualWeatherCity = async (e: FormEvent) => {
    e.preventDefault();
    const trimmed = manualCityDraft.trim();
    if (!trimmed) {
      setWeatherCityNotice({ tone: "error", text: "Enter a city name" });
      return;
    }
    if (savingWeatherCity) return;

    setSavingWeatherCity(true);
    setWeatherCityNotice(null);
    try {
      const loc = await resolveManualWeatherLocation(trimmed);
      if (!loc) {
        setWeatherCityNotice({ tone: "error", text: "City not found" });
        return;
      }
      setManualCityDraft(loc.city);
      onUpdateCustomization({
        weatherLocationMode: "manual",
        weatherManualCity: loc.city,
      });
      onWeatherLocationResolved?.(loc);
      setWeatherCityNotice({ tone: "ok", text: `Pinned to ${loc.city}` });
    } finally {
      setSavingWeatherCity(false);
    }
  };

  const handleCopyDiagnostics = async () => {
    if (diagStatus === "loading") return;
    setDiagStatus("loading");
    try {
      const backendReport = await invoke<string>("get_diagnostics_report");
      const combined = formatCombinedDiagnostics(backendReport);
      try {
        await navigator.clipboard.writeText(combined);
      } catch {
        await invoke("copy_search_result", { text: combined });
      }
      setDiagStatus("copied");
      window.setTimeout(() => setDiagStatus("idle"), 2000);
    } catch (err) {
      recordDiagnosticError("settings.copy_diagnostics", err);
      setDiagStatus("error");
      window.setTimeout(() => setDiagStatus("idle"), 2500);
    }
  };

  return (
    <motion.div
      key="shell-tab-general"
      initial={{ opacity: 0, scale: 0.97, y: 3 }}
      animate={{ opacity: 1, scale: 1, y: 0 }}
      exit={{ opacity: 0, scale: 0.98, y: 2 }}
      transition={contentTransition}
      className="pill-scroll max-h-[346px] divide-y divide-white/[0.065] overflow-y-auto pr-0.5"
    >
      <div className="flex items-center justify-between gap-2.5 py-2.5">
        <div className="min-w-0">
          <p className="text-[13.5px] font-medium text-[#F8FAFC]">
            Hide Windows Taskbar
          </p>
          <p className="text-[12px] text-[#949BA8]">
            Multi-monitor replacement
          </p>
        </div>
        <PillSwitch
          checked={taskbarSettings.hideTaskbar}
          ariaLabel="Hide Windows Taskbar"
          onToggle={() =>
            onUpdateTaskbarSettings({
              ...taskbarSettings,
              hideTaskbar: !taskbarSettings.hideTaskbar,
            })
          }
        />
      </div>

      <div className="flex items-center justify-between gap-2.5 py-2.5">
        <div className="min-w-0">
          <p className="text-[13.5px] font-medium text-[#F8FAFC]">
            Custom Win Search &amp; Alt+Tab
          </p>
          <p className="text-[12px] text-[#949BA8]">
            Keyboard hook overlays
          </p>
        </div>
        <PillSwitch
          checked={taskbarSettings.enableCustomHooks}
          ariaLabel="Custom Win Search and Alt+Tab"
          onToggle={() =>
            onUpdateTaskbarSettings({
              ...taskbarSettings,
              enableCustomHooks: !taskbarSettings.enableCustomHooks,
            })
          }
        />
      </div>

      <div className="flex items-center justify-between gap-2.5 py-2.5">
        <div className="min-w-0">
          <p className="text-[13.5px] font-medium text-[#F8FAFC]">
            Launch at Windows Startup
          </p>
          <p className="text-[12px] text-[#949BA8]">
            Auto-start on sign-in
          </p>
        </div>
        <PillSwitch
          checked={autostartEnabled}
          ariaLabel="Launch at Windows Startup"
          onToggle={handleToggleAutostart}
        />
      </div>

      <div className="py-2.5">
        <p className="mb-2 text-[13.5px] font-medium text-[#F8FAFC]">
          Maximized Taskbar Mode
        </p>
        <SegmentedPills
          ariaLabel="Maximized Taskbar Mode"
          indicatorTransition={indicatorTransition}
          options={MAXIMIZED_BEHAVIOR_OPTIONS.map((opt) => ({
            value: opt.value as MaximizedDockBehavior,
            label: opt.label,
          }))}
          value={taskbarSettings.maximizedBehavior}
          onChange={(maximizedBehavior) =>
            onUpdateTaskbarSettings({
              ...taskbarSettings,
              maximizedBehavior,
            })
          }
        />
        <p className="mt-2 text-[12px] leading-snug text-[#949BA8]">
          {describeMaximizedBehavior(taskbarSettings.maximizedBehavior)}
        </p>
      </div>

      <div className="py-2.5">
        <div className="mb-2 flex items-center justify-between gap-2">
          <p className="text-[13.5px] font-medium text-[#F8FAFC]">
            Weather Location
          </p>
          <span className="text-[12px] text-[#949BA8]">
            {customization.weatherLocationMode === "manual"
              ? customization.weatherManualCity.trim()
                ? "Manual"
                : "City needed"
              : "Auto"}
          </span>
        </div>
        <SegmentedPills
          ariaLabel="Weather Location Mode"
          indicatorTransition={indicatorTransition}
          options={WEATHER_LOCATION_MODE_OPTIONS}
          value={customization.weatherLocationMode}
          onChange={handleWeatherLocationModeChange}
        />
        <p className="mt-2 text-[12px] leading-snug text-[#949BA8]">
          {customization.weatherLocationMode === "manual"
            ? "Queries Open-Meteo by city only; skips location lookup."
            : "Uses Windows Location / IP lookup and reverse geocoding."}
        </p>

        {customization.weatherLocationMode === "manual" && (
          <form
            onSubmit={(e) => {
              void handleApplyManualWeatherCity(e);
            }}
            className="mt-2.5 space-y-1.5"
          >
            <div className="flex items-center gap-1.5">
              <label htmlFor="shell-weather-manual-city" className="sr-only">
                Manual weather city
              </label>
              <input
                id="shell-weather-manual-city"
                type="text"
                value={manualCityDraft}
                onChange={(e) => {
                  setManualCityDraft(e.target.value);
                  if (weatherCityNotice) setWeatherCityNotice(null);
                }}
                placeholder="Enter city (e.g. Bandung)"
                className="recessed-well h-8 min-w-0 flex-1 rounded-full px-3 text-[13px] font-medium text-[#F8FAFC] outline-none placeholder:text-[#646B78] focus-visible:ring-1 focus-visible:ring-[#8B9DFF]/70"
              />
              <motion.button
                type="submit"
                whileTap={{ scale: 0.95 }}
                disabled={savingWeatherCity || manualCityDraft.trim().length === 0}
                className="oled-interactive h-8 shrink-0 rounded-full px-3 text-[12.5px] font-medium text-[#F8FAFC] disabled:opacity-40"
              >
                {savingWeatherCity ? "..." : "Apply"}
              </motion.button>
            </div>
            {weatherCityNotice ? (
              <p
                className={`text-[12px] ${
                  weatherCityNotice.tone === "error"
                    ? "text-[#F87171]"
                    : "text-[#34D399]"
                }`}
              >
                {weatherCityNotice.text}
              </p>
            ) : customization.weatherManualCity.trim().length === 0 ? (
              <p className="text-[12px] text-[#FBBF24]">
                Enter a city name to fetch manual weather.
              </p>
            ) : null}
          </form>
        )}
      </div>

      {autostartNotice && (
        <p className="py-2 text-[12px] text-[#FBBF24]">{autostartNotice}</p>
      )}

      <div className="space-y-2.5 pt-2.5">
        <div className="flex items-center justify-between text-[12px] text-[#949BA8]">
          <span>Emergency Restore</span>
          <kbd className="recessed-well rounded-[6px] px-2 py-0.5 font-mono text-[11px] text-[#CBD5E1]">
            Ctrl + Alt + Shift + R
          </kbd>
        </div>

        <motion.button
          type="button"
          whileTap={{ scale: 0.96 }}
          disabled={diagStatus === "loading"}
          onClick={() => {
            void handleCopyDiagnostics();
          }}
          className={`oled-interactive flex w-full items-center justify-center gap-2 rounded-[10px] px-3 py-2 text-[13px] font-medium disabled:opacity-50 ${
            diagStatus === "copied"
              ? "text-[#34D399]"
              : diagStatus === "error"
                ? "text-[#F87171]"
                : "text-[#CBD5E1] hover:text-[#F8FAFC]"
          }`}
        >
          {diagStatus === "copied" ? (
            <>
              <IconCheck className="h-4 w-4" />
              <span>Copied!</span>
            </>
          ) : (
            <>
              <IconCopy className="h-4 w-4" />
              <span>
                {diagStatus === "loading"
                  ? "Collecting Diagnostics..."
                  : diagStatus === "error"
                    ? "Failed to Copy Diagnostics"
                    : "Copy Diagnostics"}
              </span>
            </>
          )}
        </motion.button>

        <motion.button
          type="button"
          whileTap={{ scale: 0.96 }}
          onClick={onQuitLimzShell}
          className="oled-interactive flex w-full items-center justify-center gap-2 rounded-[10px] px-3 py-2 text-[13px] font-medium text-[#F87171] hover:bg-[#F87171]/12"
        >
          <IconPower className="h-4 w-4" />
          <span>Restore Taskbar &amp; Quit LimzShell</span>
        </motion.button>
      </div>
    </motion.div>
  );
}

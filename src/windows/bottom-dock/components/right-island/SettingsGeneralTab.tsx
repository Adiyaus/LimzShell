import { useEffect, useState, type FormEvent } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { motion, type Transition } from "framer-motion";
import { IconCheck, IconCopy, IconPower, IconRefresh } from "@/components/icons/ShellIcons";
import { formatCombinedDiagnostics, recordDiagnosticError } from "@/lib/diagnostics";
import { useShellStore } from "@/stores/useShellStore";
import {
  SHELL_EVENTS,
  type AppUpdateInfo,
  type AppUpdateProgressEvent,
  type MaximizedDockBehavior,
  type ShellCustomizationConfig,
  type TaskbarSettings,
  type WeatherLocationMode,
} from "@/types/ipc";
import { PillSwitch } from "../../MorphingIslandShell";
import { resolveManualWeatherLocation } from "../../WeatherMiniPill";
import {
  MAXIMIZED_BEHAVIOR_OPTIONS,
  describeMaximizedBehavior,
  type WeatherLocation,
} from "../../dockHelpers";
import {
  clampUpdatePercent,
  describeUpdateProgress,
  formatReleaseDate,
  formatVersionTag,
  summarizeReleaseNotes,
} from "../../updaterHelpers";
import { SegmentedPills } from "./SegmentedPills";

type UpdateUiPhase =
  | "idle"
  | "checking"
  | "upToDate"
  | "available"
  | "downloading"
  | "verifying"
  | "installing"
  | "error";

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
  const availableUpdate = useShellStore((s) => s.availableUpdate);
  const setAvailableUpdate = useShellStore((s) => s.setAvailableUpdate);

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
  const [appVersion, setAppVersion] = useState("1.4.0");
  const [updatePhase, setUpdatePhase] = useState<UpdateUiPhase>(
    availableUpdate?.available ? "available" : "idle",
  );
  const [updateInfo, setUpdateInfo] = useState<AppUpdateInfo | null>(availableUpdate);
  const [updateProgress, setUpdateProgress] = useState<AppUpdateProgressEvent | null>(null);
  const [updateError, setUpdateError] = useState<string | null>(null);

  useEffect(() => {
    setManualCityDraft(customization.weatherManualCity);
  }, [customization.weatherManualCity]);

  useEffect(() => {
    if (availableUpdate?.available && updatePhase === "idle") {
      setUpdateInfo(availableUpdate);
      setUpdatePhase("available");
    }
  }, [availableUpdate, updatePhase]);

  useEffect(() => {
    let active = true;
    void invoke<string>("get_app_version")
      .then((version) => {
        if (active && version.trim()) {
          setAppVersion(version.trim());
        }
      })
      .catch(() => {});
    return () => {
      active = false;
    };
  }, []);

  useEffect(() => {
    let disposed = false;
    let unlistenFn: (() => void) | null = null;
    void listen<AppUpdateProgressEvent>(SHELL_EVENTS.APP_UPDATE_PROGRESS, (event) => {
      if (disposed) return;
      const payload = event.payload;
      setUpdateProgress(payload);
      if (payload.stage === "downloading") {
        setUpdatePhase("downloading");
      } else if (payload.stage === "verifying") {
        setUpdatePhase("verifying");
      } else if (payload.stage === "installing") {
        setUpdatePhase("installing");
      } else if (payload.stage === "error") {
        setUpdateError(payload.message ?? "Update failed.");
        setUpdatePhase("error");
      }
    }).then((unlisten) => {
      if (disposed) {
        unlisten();
      } else {
        unlistenFn = unlisten;
      }
    });
    return () => {
      disposed = true;
      unlistenFn?.();
    };
  }, []);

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

  const isUpdateBusy =
    updatePhase === "checking" ||
    updatePhase === "downloading" ||
    updatePhase === "verifying" ||
    updatePhase === "installing";

  const handleCheckForUpdates = async () => {
    if (isUpdateBusy) return;
    setUpdatePhase("checking");
    setUpdateError(null);
    setUpdateProgress(null);
    try {
      const info = await invoke<AppUpdateInfo>("check_for_app_update");
      setUpdateInfo(info);
      if (info.currentVersion.trim()) {
        setAppVersion(info.currentVersion.trim());
      }
      if (info.available) {
        setAvailableUpdate(info);
        setUpdatePhase("available");
      } else {
        setAvailableUpdate(null);
        setUpdatePhase("upToDate");
      }
    } catch (err) {
      recordDiagnosticError("settings.check_for_updates", err);
      setUpdateError(
        typeof err === "string" && err.trim()
          ? err
          : "Unable to check for updates right now.",
      );
      setUpdatePhase("error");
    }
  };

  const handleInstallUpdate = async () => {
    if (isUpdateBusy) return;
    setUpdatePhase("downloading");
    setUpdateError(null);
    setUpdateProgress({
      stage: "downloading",
      downloadedBytes: 0,
      totalBytes: null,
      percent: 0,
      message: null,
    });
    try {
      await invoke("install_app_update");
    } catch (err) {
      recordDiagnosticError("settings.install_app_update", err);
      setUpdateError(
        typeof err === "string" && err.trim()
          ? err
          : "Unable to install the update.",
      );
      setUpdatePhase("error");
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
      className="pill-scroll max-h-[346px] divide-y divide-[var(--shell-divider)] overflow-y-auto pr-0.5"
    >
      <div className="flex items-center justify-between gap-2.5 py-2.5">
        <div className="min-w-0">
          <p className="text-[13.5px] font-medium text-[var(--shell-text-primary)]">
            Hide Windows Taskbar
          </p>
          <p className="text-[12px] text-[var(--shell-text-secondary)]">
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
          <p className="text-[13.5px] font-medium text-[var(--shell-text-primary)]">
            Custom Win Search &amp; Alt+Tab
          </p>
          <p className="text-[12px] text-[var(--shell-text-secondary)]">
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
          <p className="text-[13.5px] font-medium text-[var(--shell-text-primary)]">
            Launch at Windows Startup
          </p>
          <p className="text-[12px] text-[var(--shell-text-secondary)]">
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
        <p className="mb-2 text-[13.5px] font-medium text-[var(--shell-text-primary)]">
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
        <p className="mt-2 text-[12px] leading-snug text-[var(--shell-text-secondary)]">
          {describeMaximizedBehavior(taskbarSettings.maximizedBehavior)}
        </p>
      </div>

      <div className="py-2.5">
        <div className="mb-2 flex items-center justify-between gap-2">
          <p className="text-[13.5px] font-medium text-[var(--shell-text-primary)]">
            Weather Location
          </p>
          <span className="text-[12px] text-[var(--shell-text-secondary)]">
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
        <p className="mt-2 text-[12px] leading-snug text-[var(--shell-text-secondary)]">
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
                className="recessed-well h-8 min-w-0 flex-1 rounded-[var(--shell-radius-pill)] px-3 text-[13px] font-medium text-[var(--shell-text-primary)] outline-none placeholder:text-[var(--shell-text-muted)] focus-visible:ring-1 focus-visible:ring-[var(--accent-ring)]"
              />
              <motion.button
                type="submit"
                whileTap={{ scale: 0.95 }}
                disabled={savingWeatherCity || manualCityDraft.trim().length === 0}
                className="oled-interactive h-8 shrink-0 rounded-[var(--shell-radius-pill)] px-3 text-[12.5px] font-medium text-[var(--shell-text-primary)] disabled:opacity-40"
              >
                {savingWeatherCity ? "..." : "Apply"}
              </motion.button>
            </div>
            {weatherCityNotice ? (
              <p
                className={`text-[12px] ${
                  weatherCityNotice.tone === "error"
                    ? "text-[var(--semantic-crimson)]"
                    : "text-[var(--semantic-emerald)]"
                }`}
              >
                {weatherCityNotice.text}
              </p>
            ) : customization.weatherManualCity.trim().length === 0 ? (
              <p className="text-[12px] text-[var(--semantic-amber)]">
                Enter a city name to fetch manual weather.
              </p>
            ) : null}
          </form>
        )}
      </div>

      {autostartNotice && (
        <p className="py-2 text-[12px] text-[var(--semantic-amber)]">{autostartNotice}</p>
      )}

      <div className="space-y-2 py-2.5">
        <div className="flex items-center justify-between gap-2">
          <p className="text-[13.5px] font-medium text-[var(--shell-text-primary)]">Updates</p>
          <span className="tabular-nums text-[12px] font-medium text-[var(--shell-text-secondary)]">
            {formatVersionTag(appVersion, "1.4.0")}
          </span>
        </div>

        {updatePhase === "idle" && (
          <p className="text-[12px] leading-snug text-[var(--shell-text-secondary)]">
            Check GitHub Releases for signed updates.
          </p>
        )}

        {updatePhase === "upToDate" && (
          <p className="text-[12px] leading-snug text-[var(--semantic-emerald)]">
            You are up to date ({formatVersionTag(appVersion, "1.4.0")}).
          </p>
        )}

        {updatePhase === "available" && updateInfo && (
          <div className="space-y-1.5">
            <div className="flex items-center justify-between gap-2 text-[12px]">
              <span className="font-medium text-[var(--accent-primary)] tabular-nums">
                {formatVersionTag(updateInfo.latestVersion, appVersion)} available
              </span>
              {formatReleaseDate(updateInfo.releaseDate) && (
                <span className="tabular-nums text-[var(--shell-text-secondary)]">
                  {formatReleaseDate(updateInfo.releaseDate)}
                </span>
              )}
            </div>
            {summarizeReleaseNotes(updateInfo.releaseNotes, 140) && (
              <p className="line-clamp-2 text-[12px] leading-snug text-[var(--shell-text-body)]">
                {summarizeReleaseNotes(updateInfo.releaseNotes, 140)}
              </p>
            )}
            <p className="text-[11.5px] leading-snug text-[var(--shell-text-secondary)]">
              LimzShell will restart automatically after installing.
            </p>
          </div>
        )}

        {(updatePhase === "downloading" ||
          updatePhase === "verifying" ||
          updatePhase === "installing") && (
          <div className="space-y-1.5">
            <div className="flex items-center justify-between gap-2 text-[12px]">
              <span className="text-[var(--shell-text-body)]">
                {describeUpdateProgress(updateProgress)}
              </span>
              {updatePhase === "downloading" &&
                clampUpdatePercent(updateProgress?.percent) !== null && (
                  <span className="tabular-nums font-medium text-[var(--accent-primary)]">
                    {clampUpdatePercent(updateProgress?.percent)}%
                  </span>
                )}
            </div>
            <div
              className="recessed-well h-1.5 w-full overflow-hidden rounded-full"
              role="progressbar"
              aria-label="Update download progress"
              aria-valuemin={0}
              aria-valuemax={100}
              aria-valuenow={
                updatePhase === "verifying" || updatePhase === "installing"
                  ? 100
                  : (clampUpdatePercent(updateProgress?.percent) ?? 0)
              }
            >
              <div
                className="h-full rounded-full bg-[var(--accent-primary)] transition-[width] duration-150 ease-out"
                style={{
                  width: `${
                    updatePhase === "verifying" || updatePhase === "installing"
                      ? 100
                      : (clampUpdatePercent(updateProgress?.percent) ?? 12)
                  }%`,
                }}
              />
            </div>
            <p className="text-[11.5px] leading-snug text-[var(--shell-text-secondary)]">
              LimzShell will restart automatically once ready.
            </p>
          </div>
        )}

        {updatePhase === "error" && (
          <p className="text-[12px] leading-snug text-[var(--semantic-crimson)]">
            {updateError ?? "Unable to check for updates."}
          </p>
        )}

        <div className="flex items-center gap-1.5 pt-0.5">
          {updatePhase === "available" ? (
            <>
              <motion.button
                type="button"
                whileTap={{ scale: 0.96 }}
                disabled={isUpdateBusy}
                onClick={() => {
                  void handleInstallUpdate();
                }}
                className="ui-transition flex flex-1 cursor-pointer items-center justify-center rounded-[var(--shell-radius-sm)] border border-[var(--accent-border)] bg-[var(--accent-soft)] px-3 py-1.5 text-[12.5px] font-medium text-[var(--shell-text-primary)] hover:brightness-110 focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-[var(--accent-ring)] disabled:cursor-not-allowed disabled:opacity-45"
              >
                Download &amp; Install
              </motion.button>
              <motion.button
                type="button"
                whileTap={{ scale: 0.95 }}
                disabled={isUpdateBusy}
                aria-label="Recheck for updates"
                title="Recheck"
                onClick={() => {
                  void handleCheckForUpdates();
                }}
                className="oled-interactive flex h-8 w-8 shrink-0 cursor-pointer items-center justify-center rounded-[var(--shell-radius-sm)] text-[var(--shell-text-secondary)] hover:text-[var(--shell-text-primary)] disabled:cursor-not-allowed disabled:opacity-45"
              >
                <IconRefresh className="h-3.5 w-3.5" />
              </motion.button>
            </>
          ) : (
            <motion.button
              type="button"
              whileTap={{ scale: 0.96 }}
              disabled={isUpdateBusy}
              onClick={() => {
                void handleCheckForUpdates();
              }}
              className="oled-interactive flex w-full cursor-pointer items-center justify-center gap-1.5 rounded-[var(--shell-radius-sm)] px-3 py-1.5 text-[12.5px] font-medium text-[var(--shell-text-body)] hover:text-[var(--shell-text-primary)] disabled:cursor-not-allowed disabled:opacity-45"
            >
              <IconRefresh
                className={`h-3.5 w-3.5 ${
                  updatePhase === "checking"
                    ? "animate-spin motion-reduce:animate-none"
                    : ""
                }`}
              />
              <span>
                {updatePhase === "checking"
                  ? "Checking..."
                  : updatePhase === "downloading" ||
                      updatePhase === "verifying" ||
                      updatePhase === "installing"
                    ? "Updating..."
                    : updatePhase === "error"
                      ? "Retry Update Check"
                      : "Check for Updates"}
              </span>
            </motion.button>
          )}
        </div>
      </div>

      <div className="space-y-2.5 pt-2.5">
        <div className="flex items-center justify-between text-[12px] text-[var(--shell-text-secondary)]">
          <span>Emergency Restore</span>
          <kbd className="recessed-well rounded-[var(--shell-radius-inner)] px-2 py-0.5 font-mono text-[11px] text-[var(--shell-text-body)]">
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
          className={`oled-interactive flex w-full items-center justify-center gap-2 rounded-[var(--shell-radius-sm)] px-3 py-2 text-[13px] font-medium disabled:opacity-50 ${
            diagStatus === "copied"
              ? "text-[var(--semantic-emerald)]"
              : diagStatus === "error"
                ? "text-[var(--semantic-crimson)]"
                : "text-[var(--shell-text-body)] hover:text-[var(--shell-text-primary)]"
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
          className="oled-interactive flex w-full cursor-pointer items-center justify-center gap-2 rounded-[var(--shell-radius-sm)] border border-transparent px-3 py-2 text-[13px] font-medium text-[var(--semantic-crimson)] hover:border-[var(--semantic-crimson-border)] hover:bg-[var(--semantic-crimson-soft)] focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-[var(--semantic-crimson-border)]"
        >
          <IconPower className="h-4 w-4" />
          <span>Restore Taskbar &amp; Quit LimzShell</span>
        </motion.button>
      </div>
    </motion.div>
  );
}

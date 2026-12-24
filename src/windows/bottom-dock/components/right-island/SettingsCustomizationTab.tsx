import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { motion, type Transition } from "framer-motion";
import {
  IconBellRing,
  IconCheck,
  IconRefresh,
  IconReset,
} from "@/components/icons/ShellIcons";
import {
  ACCENT_COLOR_PRESETS,
  BOTTOM_DOCK_LAYOUT_MODES,
  SHELL_BORDER_STYLES,
  SHELL_SCALE_MAX_PERCENT,
  SHELL_SCALE_MIN_PERCENT,
  SHELL_SCALE_STEP_PERCENT,
  SHELL_SHAPE_PROFILES,
  SURFACE_THEME_PRESETS,
  TOP_PILL_LAYOUT_MODES,
  isDefaultShellCustomization,
} from "@/stores/shellCustomization";
import type {
  BottomDockLayoutMode,
  CursorPeekDelayMs,
  EdgeIndicatorMode,
  MonitorInfo,
  NotificationBannerDurationMs,
  PomodoroChimeVolume,
  ShellAnimationStyle,
  ShellBorderStyle,
  ShellCustomizationConfig,
  ShellShapeProfile,
  ShellSizePreset,
  TopPillLayoutMode,
} from "@/types/ipc";
import { OledSlider, PillSwitch } from "../../MorphingIslandShell";
import { SegmentedPills } from "./SegmentedPills";

const SHAPE_PROFILE_OPTIONS: ReadonlyArray<{ value: ShellShapeProfile; label: string }> =
  SHELL_SHAPE_PROFILES.map((s) => ({ value: s.id, label: s.label }));

const BORDER_STYLE_OPTIONS: ReadonlyArray<{ value: ShellBorderStyle; label: string }> =
  SHELL_BORDER_STYLES.map((b) => ({ value: b.id, label: b.label }));

const TOP_PILL_LAYOUT_OPTIONS: ReadonlyArray<{ value: TopPillLayoutMode; label: string }> =
  TOP_PILL_LAYOUT_MODES.map((m) => ({ value: m.id, label: m.label }));

const BOTTOM_DOCK_LAYOUT_OPTIONS: ReadonlyArray<{
  value: BottomDockLayoutMode;
  label: string;
}> = BOTTOM_DOCK_LAYOUT_MODES.map((m) => ({ value: m.id, label: m.label }));

const SIZE_PRESET_OPTIONS: ReadonlyArray<{ value: ShellSizePreset; label: string }> = [
  { value: "compact", label: "Compact" },
  { value: "default", label: "Default" },
  { value: "large", label: "Large" },
];

const EDGE_INDICATOR_OPTIONS: ReadonlyArray<{
  value: EdgeIndicatorMode;
  label: string;
}> = [
  { value: "off", label: "Off" },
  { value: "maximize-only", label: "Max Only" },
  { value: "always", label: "Always" },
];

const PEEK_DELAY_OPTIONS: ReadonlyArray<{
  value: CursorPeekDelayMs;
  label: string;
}> = [
  { value: 150, label: "150ms" },
  { value: 280, label: "280ms" },
  { value: 450, label: "450ms" },
];

const BANNER_DURATION_OPTIONS: ReadonlyArray<{
  value: NotificationBannerDurationMs;
  label: string;
}> = [
  { value: 3000, label: "3s" },
  { value: 4500, label: "4.5s" },
  { value: 7000, label: "7s" },
];

const CHIME_VOLUME_OPTIONS: ReadonlyArray<{
  value: PomodoroChimeVolume;
  label: string;
}> = [
  { value: "low", label: "Low" },
  { value: "medium", label: "Medium" },
  { value: "high", label: "High" },
];

const ANIMATION_STYLE_OPTIONS: ReadonlyArray<{
  value: ShellAnimationStyle;
  label: string;
}> = [
  { value: "snappy", label: "Snappy" },
  { value: "smooth", label: "Smooth" },
  { value: "reduced", label: "Reduced" },
];

interface SettingsCustomizationTabProps {
  customization: ShellCustomizationConfig;
  indicatorTransition: Transition;
  contentTransition: Transition;
  onUpdateCustomization: (patch: Partial<ShellCustomizationConfig>) => void;
  onResetCustomization: () => void;
  onTestPomodoroChime: () => void;
}

export function SettingsCustomizationTab({
  customization,
  indicatorTransition,
  contentTransition,
  onUpdateCustomization,
  onResetCustomization,
  onTestPomodoroChime,
}: SettingsCustomizationTabProps) {
  const [resetConfirmed, setResetConfirmed] = useState(false);
  const [monitors, setMonitors] = useState<MonitorInfo[]>([]);
  const [monitorsLoading, setMonitorsLoading] = useState(true);
  const [monitorsError, setMonitorsError] = useState(false);
  const resetTimerRef = useRef<number | null>(null);
  const mountedRef = useRef(true);

  const loadMonitors = useCallback(async () => {
    setMonitorsLoading(true);
    setMonitorsError(false);
    try {
      const list = await invoke<MonitorInfo[]>("list_available_monitors");
      if (mountedRef.current) {
        setMonitors(Array.isArray(list) ? list : []);
      }
    } catch {
      if (mountedRef.current) {
        setMonitorsError(true);
      }
    } finally {
      if (mountedRef.current) {
        setMonitorsLoading(false);
      }
    }
  }, []);

  useEffect(() => {
    mountedRef.current = true;
    void loadMonitors();
    return () => {
      mountedRef.current = false;
      if (resetTimerRef.current !== null) {
        window.clearTimeout(resetTimerRef.current);
      }
    };
  }, [loadMonitors]);

  const savedTargetDisconnected =
    !monitorsLoading &&
    !monitorsError &&
    customization.targetMonitorId !== "primary" &&
    !monitors.some((m) => m.id === customization.targetMonitorId);

  const activeThemeLabel =
    SURFACE_THEME_PRESETS.find((t) => t.id === customization.surfaceTheme)?.label ??
    "Obsidian";
  const isTopSplit = customization.bottomDockLayoutMode === "top-floating-split";
  const syncedIdleHide =
    customization.topPillIdleAutoHide || customization.bottomDockIdleAutoHide;

  return (
    <motion.div
      key="shell-tab-customization"
      initial={{ opacity: 0, scale: 0.97, y: 3 }}
      animate={{ opacity: 1, scale: 1, y: 0 }}
      exit={{ opacity: 0, scale: 0.98, y: 2 }}
      transition={contentTransition}
      className="pill-scroll max-h-[346px] divide-y divide-[var(--shell-divider)] overflow-y-auto pr-1"
    >
      <div className="space-y-3 pb-3">
        <p className="section-label">Surface &amp; style</p>

        <div>
          <div className="mb-1.5 flex items-center justify-between">
            <span className="text-[13.5px] font-medium text-[var(--shell-text-body)]">
              Surface Theme
            </span>
            <span className="text-[12px] text-[var(--shell-text-secondary)]">
              {activeThemeLabel}
            </span>
          </div>
          <div
            role="group"
            aria-label="Surface Theme Presets"
            className="grid grid-cols-3 gap-1.5"
          >
            {SURFACE_THEME_PRESETS.map((theme) => {
              const selected = customization.surfaceTheme === theme.id;
              return (
                <motion.button
                  key={theme.id}
                  type="button"
                  whileTap={{ scale: 0.96 }}
                  aria-pressed={selected}
                  aria-label={`${theme.label} surface theme`}
                  title={theme.label}
                  onClick={() => onUpdateCustomization({ surfaceTheme: theme.id })}
                  className={`ui-transition flex flex-col items-stretch gap-1 rounded-[var(--shell-radius-sm)] p-1.5 text-left ${
                    selected
                      ? "surface-selected text-[var(--shell-text-primary)] ring-1 ring-[var(--accent-primary)]"
                      : "text-[var(--shell-text-secondary)] hover:bg-[var(--shell-hover-bg)] hover:text-[var(--shell-text-body)]"
                  }`}
                >
                  <span
                    aria-hidden="true"
                    className="relative flex h-6 w-full items-center justify-between overflow-hidden rounded-[6px] px-2"
                    style={{
                      background: `${theme.previewSheen}, ${theme.previewSurface}`,
                      border: `1px solid ${theme.previewBorder}`,
                    }}
                  >
                    <span
                      className="h-[3px] w-7 rounded-full opacity-90"
                      style={{ backgroundColor: theme.previewInk }}
                    />
                    <span
                      className="h-1.5 w-1.5 rounded-full"
                      style={{ backgroundColor: "var(--accent-primary)" }}
                    />
                  </span>
                  <span className="truncate px-0.5 text-[11px] leading-tight font-medium">
                    {theme.label}
                  </span>
                </motion.button>
              );
            })}
          </div>
        </div>

        <div>
          <div className="mb-1.5 flex items-center justify-between">
            <span className="text-[13.5px] font-medium text-[var(--shell-text-body)]">
              Shape Profile
            </span>
            <span className="text-[12px] text-[var(--shell-text-secondary)] capitalize">
              {customization.shapeProfile}
            </span>
          </div>
          <SegmentedPills
            ariaLabel="Shape Profile"
            indicatorTransition={indicatorTransition}
            options={SHAPE_PROFILE_OPTIONS}
            value={customization.shapeProfile}
            onChange={(shapeProfile) => onUpdateCustomization({ shapeProfile })}
          />
        </div>

        <div>
          <div className="mb-1.5 flex items-center justify-between">
            <span className="text-[13.5px] font-medium text-[var(--shell-text-body)]">
              Border Style
            </span>
            <span className="text-[12px] text-[var(--shell-text-secondary)] capitalize">
              {customization.borderStyle}
            </span>
          </div>
          <SegmentedPills
            ariaLabel="Border Style"
            indicatorTransition={indicatorTransition}
            options={BORDER_STYLE_OPTIONS}
            value={customization.borderStyle}
            onChange={(borderStyle) => onUpdateCustomization({ borderStyle })}
          />
        </div>

        <div>
          <div className="mb-1.5 flex items-center justify-between">
            <span className="text-[13.5px] font-medium text-[var(--shell-text-body)]">
              Top Pill Layout
            </span>
            <span className="text-[12px] text-[var(--shell-text-secondary)]">
              {TOP_PILL_LAYOUT_OPTIONS.find((o) => o.value === customization.topPillLayoutMode)
                ?.label ?? "Floating"}
            </span>
          </div>
          <SegmentedPills
            ariaLabel="Top Pill Layout"
            indicatorTransition={indicatorTransition}
            options={TOP_PILL_LAYOUT_OPTIONS}
            value={customization.topPillLayoutMode}
            onChange={(topPillLayoutMode) =>
              onUpdateCustomization({ topPillLayoutMode })
            }
          />
        </div>

        <div>
          <div className="mb-1.5 flex items-center justify-between">
            <span className="text-[13.5px] font-medium text-[var(--shell-text-body)]">
              Bottom Dock Layout
            </span>
            <span className="text-[12px] text-[var(--shell-text-secondary)]">
              {BOTTOM_DOCK_LAYOUT_OPTIONS.find(
                (o) => o.value === customization.bottomDockLayoutMode,
              )?.label ?? "Floating"}
            </span>
          </div>
          <SegmentedPills
            ariaLabel="Bottom Dock Layout"
            indicatorTransition={indicatorTransition}
            options={BOTTOM_DOCK_LAYOUT_OPTIONS}
            value={customization.bottomDockLayoutMode}
            onChange={(bottomDockLayoutMode) => {
              if (bottomDockLayoutMode === "top-floating-split") {
                const syncedIdleHide =
                  customization.topPillIdleAutoHide ||
                  customization.bottomDockIdleAutoHide;
                onUpdateCustomization({
                  bottomDockLayoutMode,
                  topPillIdleAutoHide: syncedIdleHide,
                  bottomDockIdleAutoHide: syncedIdleHide,
                });
              } else {
                onUpdateCustomization({ bottomDockLayoutMode });
              }
            }}
          />
        </div>

        <div>
          <div className="mb-1.5 flex items-center justify-between">
            <span className="text-[13.5px] font-medium text-[var(--shell-text-body)]">
              Accent Color
            </span>
            <span className="text-[12px] text-[var(--shell-text-secondary)] capitalize">
              {customization.accentColor}
            </span>
          </div>
          <div
            role="group"
            aria-label="Accent Color Presets"
            className="grid grid-cols-5 gap-1.5"
          >
            {ACCENT_COLOR_PRESETS.map((preset) => {
              const selected = customization.accentColor === preset.id;
              return (
                <motion.button
                  key={preset.id}
                  type="button"
                  whileTap={{ scale: 0.95 }}
                  aria-pressed={selected}
                  aria-label={`${preset.label} accent color`}
                  title={preset.label}
                  onClick={() =>
                    onUpdateCustomization({ accentColor: preset.id })
                  }
                  className={`ui-transition flex flex-col items-center justify-center gap-1 rounded-[var(--shell-radius-sm)] py-1.5 text-[11px] font-medium ${
                    selected
                      ? "bg-[var(--shell-active-bg)] text-[var(--shell-text-primary)] ring-1 ring-[var(--accent-primary)]"
                      : "text-[var(--shell-text-secondary)] hover:bg-[var(--shell-hover-bg)] hover:text-[var(--shell-text-body)]"
                  }`}
                >
                  <span
                    aria-hidden="true"
                    className={`h-3.5 w-3.5 rounded-full transition-transform duration-150 ${
                      selected
                        ? "scale-110 ring-2 ring-[var(--shell-text-primary)] ring-offset-1 ring-offset-[var(--shell-ring-offset)]"
                        : ""
                    }`}
                    style={{ backgroundColor: preset.swatchHex }}
                  />
                  <span>{preset.label}</span>
                </motion.button>
              );
            })}
          </div>
        </div>
      </div>

      <div className="space-y-2.5 py-3">
        <p className="section-label">Display &amp; sizing</p>

        <div>
          <div className="mb-1.5 flex items-center justify-between gap-2">
            <label
              htmlFor="target-display-select"
              className="text-[13.5px] font-medium text-[var(--shell-text-body)]"
            >
              Target Display
            </label>
            <motion.button
              type="button"
              whileTap={{ scale: 0.95 }}
              disabled={monitorsLoading}
              onClick={() => {
                void loadMonitors();
              }}
              aria-label="Refresh displays"
              title="Refresh displays"
              className="ui-transition flex h-6 w-6 items-center justify-center rounded-[var(--shell-radius-inner)] text-[var(--shell-text-secondary)] hover:bg-[var(--shell-hover-bg)] hover:text-[var(--shell-text-primary)] disabled:opacity-45"
            >
              <IconRefresh
                aria-hidden="true"
                className={`h-3.5 w-3.5 ${monitorsLoading ? "animate-spin" : ""}`}
              />
            </motion.button>
          </div>
          <select
            id="target-display-select"
            aria-label="Target Display"
            value={customization.targetMonitorId}
            onChange={(event) =>
              onUpdateCustomization({ targetMonitorId: event.target.value })
            }
            className="recessed-well ui-transition w-full min-w-0 truncate rounded-[var(--shell-radius-sm)] border border-[var(--shell-border)] px-2.5 py-1.5 text-[12.5px] font-medium text-[var(--shell-text-primary)] hover:border-[var(--shell-border-strong)]"
          >
            <option
              value="primary"
              className="bg-[var(--shell-option-bg)] text-[var(--shell-text-primary)]"
            >
              Primary (Auto)
            </option>
            {savedTargetDisconnected && (
              <option
                value={customization.targetMonitorId}
                className="bg-[var(--shell-option-bg)] text-[var(--semantic-amber)]"
              >
                Saved Display (Disconnected)
              </option>
            )}
            {monitors.map((monitor) => (
              <option
                key={monitor.id}
                value={monitor.id}
                className="bg-[var(--shell-option-bg)] text-[var(--shell-text-primary)]"
              >
                {monitor.name} · {monitor.width}x{monitor.height}
                {monitor.isPrimary ? " (Primary)" : ""}
              </option>
            ))}
          </select>
          {savedTargetDisconnected && (
            <p className="mt-1 text-[11.5px] font-medium text-[var(--semantic-amber)]">
              Disconnected (using Primary)
            </p>
          )}
          {monitorsError && (
            <p className="mt-1 text-[11.5px] text-[var(--shell-text-secondary)]">
              Could not read displays. Click refresh to retry.
            </p>
          )}
        </div>

        <div>
          <div className="mb-1.5 flex items-center justify-between">
            <span className="text-[13.5px] font-medium text-[var(--shell-text-body)]">
              Top Pill Size
            </span>
            <span className="text-[12px] text-[var(--shell-text-secondary)] capitalize">
              {isTopSplit ? customization.bottomDockSize : customization.topPillSize}
            </span>
          </div>
          {isTopSplit && (
            <p className="mb-1.5 text-[11px] text-[var(--shell-text-secondary)]">
              Unified with Top Split row size and scale.
            </p>
          )}
          <SegmentedPills
            ariaLabel="Top Pill Size"
            indicatorTransition={indicatorTransition}
            options={SIZE_PRESET_OPTIONS}
            value={isTopSplit ? customization.bottomDockSize : customization.topPillSize}
            onChange={(topPillSize) =>
              onUpdateCustomization(
                isTopSplit
                  ? { topPillSize, bottomDockSize: topPillSize }
                  : { topPillSize },
              )
            }
          />
          <div className="mt-2 space-y-1.5">
            <div className="flex items-center justify-between gap-2">
              <span className="text-[12px] font-medium text-[var(--shell-text-secondary)]">
                Manual Scale
              </span>
              <div className="flex items-center gap-1.5">
                {(isTopSplit
                  ? customization.bottomDockScalePercent
                  : customization.topPillScalePercent) !== 100 && (
                  <button
                    type="button"
                    aria-label="Reset Top Pill scale to 100%"
                    onClick={() =>
                      onUpdateCustomization(
                        isTopSplit
                          ? { topPillScalePercent: 100, bottomDockScalePercent: 100 }
                          : { topPillScalePercent: 100 },
                      )
                    }
                    className="ui-transition cursor-pointer rounded-[var(--shell-radius-inner)] px-1.5 py-0.5 text-[11px] font-medium text-[var(--accent-primary)] tabular-nums hover:bg-[var(--shell-hover-bg)]"
                  >
                    100%
                  </button>
                )}
                <span className="text-[12px] font-medium text-[var(--shell-text-primary)] tabular-nums">
                  {isTopSplit
                    ? customization.bottomDockScalePercent
                    : customization.topPillScalePercent}
                  %
                </span>
              </div>
            </div>
            <OledSlider
              compact
              min={SHELL_SCALE_MIN_PERCENT}
              max={SHELL_SCALE_MAX_PERCENT}
              step={SHELL_SCALE_STEP_PERCENT}
              value={
                isTopSplit
                  ? customization.bottomDockScalePercent
                  : customization.topPillScalePercent
              }
              ariaLabel="Top Pill Manual Scale"
              accentClass="bg-[var(--accent-primary)]"
              onChange={(topPillScalePercent) =>
                onUpdateCustomization(
                  isTopSplit
                    ? {
                        topPillScalePercent,
                        bottomDockScalePercent: topPillScalePercent,
                      }
                    : { topPillScalePercent },
                )
              }
            />
          </div>
        </div>

        <div>
          <div className="mb-1.5 flex items-center justify-between">
            <span className="text-[13.5px] font-medium text-[var(--shell-text-body)]">
              {isTopSplit ? "Top Split Row Size" : "Bottom Dock Size"}
            </span>
            <span className="text-[12px] text-[var(--shell-text-secondary)] capitalize">
              {customization.bottomDockSize}
            </span>
          </div>
          <SegmentedPills
            ariaLabel="Bottom Dock Size"
            indicatorTransition={indicatorTransition}
            options={SIZE_PRESET_OPTIONS}
            value={customization.bottomDockSize}
            onChange={(bottomDockSize) =>
              onUpdateCustomization(
                isTopSplit
                  ? { bottomDockSize, topPillSize: bottomDockSize }
                  : { bottomDockSize },
              )
            }
          />
          <div className="mt-2 space-y-1.5">
            <div className="flex items-center justify-between gap-2">
              <span className="text-[12px] font-medium text-[var(--shell-text-secondary)]">
                Manual Scale
              </span>
              <div className="flex items-center gap-1.5">
                {customization.bottomDockScalePercent !== 100 && (
                  <button
                    type="button"
                    aria-label="Reset Bottom Dock scale to 100%"
                    onClick={() =>
                      onUpdateCustomization(
                        isTopSplit
                          ? { bottomDockScalePercent: 100, topPillScalePercent: 100 }
                          : { bottomDockScalePercent: 100 },
                      )
                    }
                    className="ui-transition cursor-pointer rounded-[var(--shell-radius-inner)] px-1.5 py-0.5 text-[11px] font-medium text-[var(--accent-primary)] tabular-nums hover:bg-[var(--shell-hover-bg)]"
                  >
                    100%
                  </button>
                )}
                <span className="text-[12px] font-medium text-[var(--shell-text-primary)] tabular-nums">
                  {customization.bottomDockScalePercent}%
                </span>
              </div>
            </div>
            <OledSlider
              compact
              min={SHELL_SCALE_MIN_PERCENT}
              max={SHELL_SCALE_MAX_PERCENT}
              step={SHELL_SCALE_STEP_PERCENT}
              value={customization.bottomDockScalePercent}
              ariaLabel="Bottom Dock Manual Scale"
              accentClass="bg-[var(--accent-primary)]"
              onChange={(bottomDockScalePercent) =>
                onUpdateCustomization(
                  isTopSplit
                    ? {
                        bottomDockScalePercent,
                        topPillScalePercent: bottomDockScalePercent,
                      }
                    : { bottomDockScalePercent },
                )
              }
            />
          </div>
        </div>

        <div className="flex items-center justify-between gap-2 pt-0.5">
          <div className="min-w-0">
            <span className="block text-[13.5px] font-medium text-[var(--shell-text-body)]">
              Show Battery in Idle Pill
            </span>
            {isTopSplit && (
              <span className="block text-[11px] text-[var(--shell-text-secondary)]">
                Turn off to avoid repeating Right Island battery
              </span>
            )}
          </div>
          <PillSwitch
            checked={customization.showIdleBattery}
            ariaLabel="Show Battery in Idle Pill"
            onToggle={() =>
              onUpdateCustomization({
                showIdleBattery: !customization.showIdleBattery,
              })
            }
          />
        </div>
      </div>

      <div className="space-y-2.5 py-3">
        <p className="section-label">Fullscreen &amp; edge behavior</p>

        <div>
          <p className="mb-1.5 text-[13.5px] font-medium text-[var(--shell-text-body)]">
            Edge Indicator Line
          </p>
          <SegmentedPills
            ariaLabel="Edge Indicator Mode"
            indicatorTransition={indicatorTransition}
            options={EDGE_INDICATOR_OPTIONS}
            value={customization.edgeIndicatorMode}
            onChange={(edgeIndicatorMode) =>
              onUpdateCustomization({ edgeIndicatorMode })
            }
          />
        </div>

        <div className="flex items-center justify-between gap-2">
          <span className="text-[13.5px] font-medium text-[var(--shell-text-body)]">
            Auto-Hide Pill in Fullscreen
          </span>
          <PillSwitch
            checked={customization.autoHidePillInFullscreen}
            ariaLabel="Auto-Hide Top Pill in Fullscreen"
            onToggle={() =>
              onUpdateCustomization({
                autoHidePillInFullscreen: !customization.autoHidePillInFullscreen,
              })
            }
          />
        </div>

        <div className="flex items-center justify-between gap-2">
          <div className="min-w-0">
            <span className="block text-[13.5px] font-medium text-[var(--shell-text-body)]">
              Auto-Hide Top Pill When Idle
            </span>
            {isTopSplit && (
              <span className="block text-[11px] text-[var(--shell-text-secondary)]">
                Synced in Top Split mode
              </span>
            )}
          </div>
          <PillSwitch
            checked={isTopSplit ? syncedIdleHide : customization.topPillIdleAutoHide}
            ariaLabel="Auto-Hide Top Pill When Idle"
            onToggle={() =>
              onUpdateCustomization(
                isTopSplit
                  ? {
                      topPillIdleAutoHide: !syncedIdleHide,
                      bottomDockIdleAutoHide: !syncedIdleHide,
                    }
                  : { topPillIdleAutoHide: !customization.topPillIdleAutoHide },
              )
            }
          />
        </div>

        <div className="flex items-center justify-between gap-2">
          <div className="min-w-0">
            <span className="block text-[13.5px] font-medium text-[var(--shell-text-body)]">
              Auto-Hide Bottom Dock When Idle
            </span>
            {isTopSplit && (
              <span className="block text-[11px] text-[var(--shell-text-secondary)]">
                Synced in Top Split mode
              </span>
            )}
          </div>
          <PillSwitch
            checked={
              isTopSplit ? syncedIdleHide : customization.bottomDockIdleAutoHide
            }
            ariaLabel="Auto-Hide Bottom Dock When Idle"
            onToggle={() =>
              onUpdateCustomization(
                isTopSplit
                  ? {
                      topPillIdleAutoHide: !syncedIdleHide,
                      bottomDockIdleAutoHide: !syncedIdleHide,
                    }
                  : { bottomDockIdleAutoHide: !customization.bottomDockIdleAutoHide },
              )
            }
          />
        </div>

        <div className="flex items-center justify-between gap-2">
          <span className="text-[13.5px] font-medium text-[var(--shell-text-body)]">
            Cursor Edge Peek
          </span>
          <PillSwitch
            checked={customization.cursorEdgePeekEnabled}
            ariaLabel="Cursor Edge Peek"
            onToggle={() =>
              onUpdateCustomization({
                cursorEdgePeekEnabled: !customization.cursorEdgePeekEnabled,
              })
            }
          />
        </div>

        <div>
          <p className="mb-1.5 text-[12.5px] font-medium text-[var(--shell-text-secondary)]">
            Edge Peek Delay
          </p>
          <SegmentedPills
            ariaLabel="Edge Peek Delay"
            indicatorTransition={indicatorTransition}
            options={PEEK_DELAY_OPTIONS}
            value={customization.cursorPeekDelayMs}
            disabled={!customization.cursorEdgePeekEnabled}
            onChange={(cursorPeekDelayMs) =>
              onUpdateCustomization({ cursorPeekDelayMs })
            }
          />
        </div>
      </div>

      <div className="space-y-2.5 py-3">
        <p className="section-label">Top Pill alerts &amp; HUD</p>

        <div className="flex items-center justify-between gap-2">
          <span className="text-[13.5px] font-medium text-[var(--shell-text-body)]">
            Expand Incoming Notifications
          </span>
          <PillSwitch
            checked={customization.notificationExpandEnabled}
            ariaLabel="Expand Incoming Notifications"
            onToggle={() =>
              onUpdateCustomization({
                notificationExpandEnabled: !customization.notificationExpandEnabled,
              })
            }
          />
        </div>

        <div>
          <p className="mb-1.5 text-[12.5px] font-medium text-[var(--shell-text-secondary)]">
            Banner Duration
          </p>
          <SegmentedPills
            ariaLabel="Notification Banner Duration"
            indicatorTransition={indicatorTransition}
            options={BANNER_DURATION_OPTIONS}
            value={customization.notificationBannerDurationMs}
            disabled={!customization.notificationExpandEnabled}
            onChange={(notificationBannerDurationMs) =>
              onUpdateCustomization({ notificationBannerDurationMs })
            }
          />
        </div>

        <div className="flex items-center justify-between gap-2">
          <span className="text-[13.5px] font-medium text-[var(--shell-text-body)]">
            Suppress Windows Toast Popups
          </span>
          <PillSwitch
            checked={customization.suppressNativeToasts}
            ariaLabel="Suppress Windows Toast Popups"
            onToggle={() =>
              onUpdateCustomization({
                suppressNativeToasts: !customization.suppressNativeToasts,
              })
            }
          />
        </div>

        <div className="flex items-center justify-between gap-2">
          <span className="text-[13.5px] font-medium text-[var(--shell-text-body)]">
            Volume &amp; Brightness HUD
          </span>
          <PillSwitch
            checked={customization.hardwareHudEnabled}
            ariaLabel="Volume and Brightness HUD"
            onToggle={() =>
              onUpdateCustomization({
                hardwareHudEnabled: !customization.hardwareHudEnabled,
              })
            }
          />
        </div>
      </div>

      <div className="space-y-2.5 py-3">
        <p className="section-label">Pomodoro chime &amp; motion</p>

        <div className="flex items-center justify-between gap-2">
          <span className="text-[13.5px] font-medium text-[var(--shell-text-body)]">
            Pomodoro Completion Chime
          </span>
          <PillSwitch
            checked={customization.pomodoroChimeEnabled}
            ariaLabel="Pomodoro Completion Chime"
            onToggle={() =>
              onUpdateCustomization({
                pomodoroChimeEnabled: !customization.pomodoroChimeEnabled,
              })
            }
          />
        </div>

        <div>
          <div className="mb-1.5 flex items-center justify-between gap-2">
            <span className="text-[12.5px] font-medium text-[var(--shell-text-secondary)]">
              Chime Volume
            </span>
            <motion.button
              type="button"
              whileTap={{ scale: 0.95 }}
              onClick={onTestPomodoroChime}
              className="ui-transition flex items-center gap-1 rounded-[var(--shell-radius-inner)] px-2 py-0.5 text-[12px] font-medium text-[var(--shell-text-body)] hover:bg-[var(--shell-hover-bg)] hover:text-[var(--shell-text-primary)]"
            >
              <IconBellRing active className="h-3.5 w-3.5 text-[var(--semantic-emerald)]" />
              <span>Test Chime</span>
            </motion.button>
          </div>
          <SegmentedPills
            ariaLabel="Pomodoro Chime Volume"
            indicatorTransition={indicatorTransition}
            options={CHIME_VOLUME_OPTIONS}
            value={customization.pomodoroChimeVolume}
            disabled={!customization.pomodoroChimeEnabled}
            onChange={(pomodoroChimeVolume) =>
              onUpdateCustomization({ pomodoroChimeVolume })
            }
          />
        </div>

        <div>
          <p className="mb-1.5 text-[13.5px] font-medium text-[var(--shell-text-body)]">
            Motion Feel
          </p>
          <SegmentedPills
            ariaLabel="Motion Feel"
            indicatorTransition={indicatorTransition}
            options={ANIMATION_STYLE_OPTIONS}
            value={customization.animationStyle}
            onChange={(animationStyle) =>
              onUpdateCustomization({ animationStyle })
            }
          />
        </div>
      </div>

      <div className="pt-3">
        <motion.button
          type="button"
          whileTap={{ scale: 0.96 }}
          onClick={() => {
            onResetCustomization();
            setResetConfirmed(true);
            if (resetTimerRef.current !== null) {
              window.clearTimeout(resetTimerRef.current);
            }
            resetTimerRef.current = window.setTimeout(() => {
              resetTimerRef.current = null;
              setResetConfirmed(false);
            }, 1500);
          }}
          className={`ui-transition flex w-full items-center justify-center gap-2 rounded-[var(--shell-radius-sm)] px-3 py-2 text-[13px] font-medium ${
            resetConfirmed
              ? "bg-[var(--semantic-emerald-soft)] text-[var(--semantic-emerald)]"
              : isDefaultShellCustomization(customization)
                ? "text-[var(--shell-text-secondary)] hover:bg-[var(--shell-hover-bg)] hover:text-[var(--shell-text-primary)]"
                : "oled-interactive text-[var(--shell-text-primary)]"
          }`}
        >
          {resetConfirmed ? (
            <>
              <IconCheck className="h-4 w-4 text-[var(--semantic-emerald)]" />
              <span>Customization Reset to Defaults</span>
            </>
          ) : (
            <>
              <IconReset className="h-4 w-4" />
              <span>Reset Customization to Defaults</span>
            </>
          )}
        </motion.button>
      </div>
    </motion.div>
  );
}

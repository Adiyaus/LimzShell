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
  isDefaultShellCustomization,
} from "@/stores/shellCustomization";
import type {
  CursorPeekDelayMs,
  EdgeIndicatorMode,
  MonitorInfo,
  NotificationBannerDurationMs,
  PomodoroChimeVolume,
  ShellAnimationStyle,
  ShellCustomizationConfig,
  ShellSizePreset,
} from "@/types/ipc";
import { PillSwitch } from "../../MorphingIslandShell";
import { SegmentedPills } from "./SegmentedPills";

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

  return (
    <motion.div
      key="shell-tab-customization"
      initial={{ opacity: 0, scale: 0.97, y: 3 }}
      animate={{ opacity: 1, scale: 1, y: 0 }}
      exit={{ opacity: 0, scale: 0.98, y: 2 }}
      transition={contentTransition}
      className="pill-scroll max-h-[346px] divide-y divide-white/[0.065] overflow-y-auto pr-1"
    >
      <div className="space-y-2.5 pb-3">
        <p className="section-label">Appearance &amp; sizing</p>

        <div>
          <div className="mb-1.5 flex items-center justify-between">
            <span className="text-[13.5px] font-medium text-[#CBD5E1]">
              Accent Color
            </span>
            <span className="text-[12px] text-[#949BA8] capitalize">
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
                  className={`ui-transition flex flex-col items-center justify-center gap-1 rounded-[10px] py-1.5 text-[11px] font-medium ${
                    selected
                      ? "bg-white/[0.08] text-[#F8FAFC] ring-1 ring-[var(--accent-primary)]"
                      : "text-[#949BA8] hover:bg-white/[0.05] hover:text-[#CBD5E1]"
                  }`}
                >
                  <span
                    aria-hidden="true"
                    className={`h-3.5 w-3.5 rounded-full transition-transform duration-150 ${
                      selected ? "scale-110 ring-2 ring-white/80 ring-offset-1 ring-offset-[#07080B]" : ""
                    }`}
                    style={{ backgroundColor: preset.swatchHex }}
                  />
                  <span>{preset.label}</span>
                </motion.button>
              );
            })}
          </div>
        </div>

        <div>
          <div className="mb-1.5 flex items-center justify-between gap-2">
            <label
              htmlFor="target-display-select"
              className="text-[13.5px] font-medium text-[#CBD5E1]"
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
              className="ui-transition flex h-6 w-6 items-center justify-center rounded-[7px] text-[#949BA8] hover:bg-white/[0.06] hover:text-[#F8FAFC] disabled:opacity-45"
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
            className="recessed-well ui-transition w-full min-w-0 truncate rounded-[10px] border border-white/[0.08] px-2.5 py-1.5 text-[12.5px] font-medium text-[#F8FAFC] hover:border-white/[0.15]"
          >
            <option value="primary" className="bg-[#07080B] text-[#F8FAFC]">
              Primary (Auto)
            </option>
            {savedTargetDisconnected && (
              <option
                value={customization.targetMonitorId}
                className="bg-[#07080B] text-[#FBBF24]"
              >
                Saved Display (Disconnected)
              </option>
            )}
            {monitors.map((monitor) => (
              <option
                key={monitor.id}
                value={monitor.id}
                className="bg-[#07080B] text-[#F8FAFC]"
              >
                {monitor.name} · {monitor.width}x{monitor.height}
                {monitor.isPrimary ? " (Primary)" : ""}
              </option>
            ))}
          </select>
          {savedTargetDisconnected && (
            <p className="mt-1 text-[11.5px] font-medium text-[#FBBF24]">
              Disconnected (using Primary)
            </p>
          )}
          {monitorsError && (
            <p className="mt-1 text-[11.5px] text-[#949BA8]">
              Could not read displays. Click refresh to retry.
            </p>
          )}
        </div>

        <div>
          <div className="mb-1.5 flex items-center justify-between">
            <span className="text-[13.5px] font-medium text-[#CBD5E1]">
              Top Pill Size
            </span>
            <span className="text-[12px] text-[#949BA8] capitalize">
              {customization.topPillSize}
            </span>
          </div>
          <SegmentedPills
            ariaLabel="Top Pill Size"
            indicatorTransition={indicatorTransition}
            options={SIZE_PRESET_OPTIONS}
            value={customization.topPillSize}
            onChange={(topPillSize) => onUpdateCustomization({ topPillSize })}
          />
        </div>

        <div>
          <div className="mb-1.5 flex items-center justify-between">
            <span className="text-[13.5px] font-medium text-[#CBD5E1]">
              Bottom Dock Size
            </span>
            <span className="text-[12px] text-[#949BA8] capitalize">
              {customization.bottomDockSize}
            </span>
          </div>
          <SegmentedPills
            ariaLabel="Bottom Dock Size"
            indicatorTransition={indicatorTransition}
            options={SIZE_PRESET_OPTIONS}
            value={customization.bottomDockSize}
            onChange={(bottomDockSize) => onUpdateCustomization({ bottomDockSize })}
          />
        </div>

        <div className="flex items-center justify-between gap-2 pt-0.5">
          <span className="text-[13.5px] font-medium text-[#CBD5E1]">
            Show Battery in Idle Pill
          </span>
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
          <p className="mb-1.5 text-[13.5px] font-medium text-[#CBD5E1]">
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
          <span className="text-[13.5px] font-medium text-[#CBD5E1]">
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
          <span className="text-[13.5px] font-medium text-[#CBD5E1]">
            Auto-Hide Top Pill When Idle
          </span>
          <PillSwitch
            checked={customization.topPillIdleAutoHide}
            ariaLabel="Auto-Hide Top Pill When Idle"
            onToggle={() =>
              onUpdateCustomization({
                topPillIdleAutoHide: !customization.topPillIdleAutoHide,
              })
            }
          />
        </div>

        <div className="flex items-center justify-between gap-2">
          <span className="text-[13.5px] font-medium text-[#CBD5E1]">
            Auto-Hide Bottom Dock When Idle
          </span>
          <PillSwitch
            checked={customization.bottomDockIdleAutoHide}
            ariaLabel="Auto-Hide Bottom Dock When Idle"
            onToggle={() =>
              onUpdateCustomization({
                bottomDockIdleAutoHide: !customization.bottomDockIdleAutoHide,
              })
            }
          />
        </div>

        <div className="flex items-center justify-between gap-2">
          <span className="text-[13.5px] font-medium text-[#CBD5E1]">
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
          <p className="mb-1.5 text-[12.5px] font-medium text-[#949BA8]">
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
          <span className="text-[13.5px] font-medium text-[#CBD5E1]">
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
          <p className="mb-1.5 text-[12.5px] font-medium text-[#949BA8]">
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
          <span className="text-[13.5px] font-medium text-[#CBD5E1]">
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
          <span className="text-[13.5px] font-medium text-[#CBD5E1]">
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
          <span className="text-[13.5px] font-medium text-[#CBD5E1]">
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
            <span className="text-[12.5px] font-medium text-[#949BA8]">
              Chime Volume
            </span>
            <motion.button
              type="button"
              whileTap={{ scale: 0.95 }}
              onClick={onTestPomodoroChime}
              className="ui-transition flex items-center gap-1 rounded-[8px] px-2 py-0.5 text-[12px] font-medium text-[#CBD5E1] hover:bg-white/[0.06] hover:text-[#F8FAFC]"
            >
              <IconBellRing active className="h-3.5 w-3.5 text-[#34D399]" />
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
          <p className="mb-1.5 text-[13.5px] font-medium text-[#CBD5E1]">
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
          className={`ui-transition flex w-full items-center justify-center gap-2 rounded-[10px] px-3 py-2 text-[13px] font-medium ${
            resetConfirmed
              ? "bg-[#34D399]/15 text-[#34D399]"
              : isDefaultShellCustomization(customization)
                ? "text-[#949BA8] hover:bg-white/[0.06] hover:text-[#F8FAFC]"
                : "oled-interactive text-[#F8FAFC]"
          }`}
        >
          {resetConfirmed ? (
            <>
              <IconCheck className="h-4 w-4 text-[#34D399]" />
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

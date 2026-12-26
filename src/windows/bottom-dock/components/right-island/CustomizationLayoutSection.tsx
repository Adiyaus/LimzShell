import { m, type Transition } from "framer-motion";
import { IconRefresh } from "@/components/icons/ShellIcons";
import { BOTTOM_DOCK_LAYOUT_MODES, TOP_PILL_LAYOUT_MODES } from "@/stores/shellCustomization";
import type {
  BottomDockLayoutMode,
  MonitorInfo,
  ShellCustomizationConfig,
  TopPillLayoutMode,
} from "@/types/ipc";
import { SegmentedPills } from "./SegmentedPills";

const TOP_PILL_LAYOUT_OPTIONS: ReadonlyArray<{ value: TopPillLayoutMode; label: string }> =
  TOP_PILL_LAYOUT_MODES.map((mode) => ({ value: mode.id, label: mode.label }));

const BOTTOM_DOCK_LAYOUT_OPTIONS: ReadonlyArray<{
  value: BottomDockLayoutMode;
  label: string;
}> = BOTTOM_DOCK_LAYOUT_MODES.map((mode) => ({ value: mode.id, label: mode.label }));

interface CustomizationLayoutSectionProps {
  customization: ShellCustomizationConfig;
  indicatorTransition: Transition;
  monitors: MonitorInfo[];
  monitorsLoading: boolean;
  monitorsError: boolean;
  savedTargetDisconnected: boolean;
  onRefreshMonitors: () => void;
  onUpdateCustomization: (patch: Partial<ShellCustomizationConfig>) => void;
}

export function CustomizationLayoutSection({
  customization,
  indicatorTransition,
  monitors,
  monitorsLoading,
  monitorsError,
  savedTargetDisconnected,
  onRefreshMonitors,
  onUpdateCustomization,
}: CustomizationLayoutSectionProps) {
  return (
    <div className="space-y-3 py-3">
      <p className="section-label">Layout &amp; display</p>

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
          onChange={(topPillLayoutMode) => onUpdateCustomization({ topPillLayoutMode })}
        />
      </div>

      <div>
        <div className="mb-1.5 flex items-center justify-between">
          <span className="text-[13.5px] font-medium text-[var(--shell-text-body)]">
            Bottom Dock Layout
          </span>
          <span className="text-[12px] text-[var(--shell-text-secondary)]">
            {BOTTOM_DOCK_LAYOUT_OPTIONS.find((o) => o.value === customization.bottomDockLayoutMode)
              ?.label ?? "Floating"}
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
                customization.topPillIdleAutoHide || customization.bottomDockIdleAutoHide;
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
        <div className="mb-1.5 flex items-center justify-between gap-2">
          <label
            htmlFor="target-display-select"
            className="text-[13.5px] font-medium text-[var(--shell-text-body)]"
          >
            Target Display
          </label>
          <m.button
            type="button"
            whileTap={{ scale: 0.95 }}
            disabled={monitorsLoading}
            onClick={onRefreshMonitors}
            aria-label="Refresh displays"
            title="Refresh displays"
            className="ui-transition flex h-6 w-6 items-center justify-center rounded-[var(--shell-radius-inner)] text-[var(--shell-text-secondary)] hover:bg-[var(--shell-hover-bg)] hover:text-[var(--shell-text-primary)] disabled:opacity-45"
          >
            <IconRefresh
              aria-hidden="true"
              className={`h-3.5 w-3.5 ${monitorsLoading ? "animate-spin" : ""}`}
            />
          </m.button>
        </div>
        <select
          id="target-display-select"
          aria-label="Target Display"
          value={customization.targetMonitorId}
          onChange={(event) => onUpdateCustomization({ targetMonitorId: event.target.value })}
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
    </div>
  );
}

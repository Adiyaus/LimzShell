import type { Transition } from "framer-motion";
import {
  SHELL_SCALE_MAX_PERCENT,
  SHELL_SCALE_MIN_PERCENT,
  SHELL_SCALE_STEP_PERCENT,
} from "@/stores/shellCustomization";
import type { ShellCustomizationConfig, ShellSizePreset } from "@/types/ipc";
import { OledSlider, PillSwitch } from "../../MorphingIslandShell";
import { SegmentedPills } from "./SegmentedPills";

const SIZE_PRESET_OPTIONS: ReadonlyArray<{ value: ShellSizePreset; label: string }> = [
  { value: "compact", label: "Compact" },
  { value: "default", label: "Default" },
  { value: "large", label: "Large" },
];

interface CustomizationScalingSectionProps {
  customization: ShellCustomizationConfig;
  indicatorTransition: Transition;
  isTopSplit: boolean;
  onUpdateCustomization: (patch: Partial<ShellCustomizationConfig>) => void;
}

export function CustomizationScalingSection({
  customization,
  indicatorTransition,
  isTopSplit,
  onUpdateCustomization,
}: CustomizationScalingSectionProps) {
  const pillScale = isTopSplit
    ? customization.bottomDockScalePercent
    : customization.topPillScalePercent;

  return (
    <div className="space-y-2.5 py-3">
      <p className="section-label">Sizing &amp; scale</p>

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
              isTopSplit ? { topPillSize, bottomDockSize: topPillSize } : { topPillSize },
            )
          }
        />
        <div className="mt-2 space-y-1.5">
          <div className="flex items-center justify-between gap-2">
            <span className="text-[12px] font-medium text-[var(--shell-text-secondary)]">
              Manual Scale
            </span>
            <div className="flex items-center gap-1.5">
              {pillScale !== 100 && (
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
                {pillScale}%
              </span>
            </div>
          </div>
          <OledSlider
            compact
            min={SHELL_SCALE_MIN_PERCENT}
            max={SHELL_SCALE_MAX_PERCENT}
            step={SHELL_SCALE_STEP_PERCENT}
            value={pillScale}
            ariaLabel="Top Pill Manual Scale"
            accentClass="bg-[var(--accent-primary)]"
            onChange={(topPillScalePercent) =>
              onUpdateCustomization(
                isTopSplit
                  ? { topPillScalePercent, bottomDockScalePercent: topPillScalePercent }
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
              isTopSplit ? { bottomDockSize, topPillSize: bottomDockSize } : { bottomDockSize },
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
                  ? { bottomDockScalePercent, topPillScalePercent: bottomDockScalePercent }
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
            onUpdateCustomization({ showIdleBattery: !customization.showIdleBattery })
          }
        />
      </div>
    </div>
  );
}

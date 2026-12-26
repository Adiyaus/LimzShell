import { m, type Transition } from "framer-motion";
import { IconBellRing, IconCheck, IconReset } from "@/components/icons/ShellIcons";
import { isDefaultShellCustomization } from "@/stores/shellCustomization";
import type {
  CursorPeekDelayMs,
  EdgeIndicatorMode,
  NotificationBannerDurationMs,
  PomodoroChimeVolume,
  ShellAnimationStyle,
  ShellCustomizationConfig,
} from "@/types/ipc";
import { PillSwitch } from "../../MorphingIslandShell";
import { SegmentedPills } from "./SegmentedPills";

const EDGE_INDICATOR_OPTIONS: ReadonlyArray<{ value: EdgeIndicatorMode; label: string }> = [
  { value: "off", label: "Off" },
  { value: "maximize-only", label: "Max Only" },
  { value: "always", label: "Always" },
];

const PEEK_DELAY_OPTIONS: ReadonlyArray<{ value: CursorPeekDelayMs; label: string }> = [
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

const CHIME_VOLUME_OPTIONS: ReadonlyArray<{ value: PomodoroChimeVolume; label: string }> = [
  { value: "low", label: "Low" },
  { value: "medium", label: "Medium" },
  { value: "high", label: "High" },
];

const ANIMATION_STYLE_OPTIONS: ReadonlyArray<{ value: ShellAnimationStyle; label: string }> = [
  { value: "snappy", label: "Snappy" },
  { value: "smooth", label: "Smooth" },
  { value: "reduced", label: "Reduced" },
];

interface CustomizationBehaviorSectionProps {
  customization: ShellCustomizationConfig;
  indicatorTransition: Transition;
  isTopSplit: boolean;
  resetConfirmed: boolean;
  onUpdateCustomization: (patch: Partial<ShellCustomizationConfig>) => void;
  onTestPomodoroChime: () => void;
  onTriggerReset: () => void;
}

export function CustomizationBehaviorSection({
  customization,
  indicatorTransition,
  isTopSplit,
  resetConfirmed,
  onUpdateCustomization,
  onTestPomodoroChime,
  onTriggerReset,
}: CustomizationBehaviorSectionProps) {
  const syncedIdleHide = customization.topPillIdleAutoHide || customization.bottomDockIdleAutoHide;

  return (
    <>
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
            onChange={(edgeIndicatorMode) => onUpdateCustomization({ edgeIndicatorMode })}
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
            checked={isTopSplit ? syncedIdleHide : customization.bottomDockIdleAutoHide}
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
            onChange={(cursorPeekDelayMs) => onUpdateCustomization({ cursorPeekDelayMs })}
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
            <m.button
              type="button"
              whileTap={{ scale: 0.95 }}
              onClick={onTestPomodoroChime}
              className="ui-transition flex items-center gap-1 rounded-[var(--shell-radius-inner)] px-2 py-0.5 text-[12px] font-medium text-[var(--shell-text-body)] hover:bg-[var(--shell-hover-bg)] hover:text-[var(--shell-text-primary)]"
            >
              <IconBellRing active className="h-3.5 w-3.5 text-[var(--semantic-emerald)]" />
              <span>Test Chime</span>
            </m.button>
          </div>
          <SegmentedPills
            ariaLabel="Pomodoro Chime Volume"
            indicatorTransition={indicatorTransition}
            options={CHIME_VOLUME_OPTIONS}
            value={customization.pomodoroChimeVolume}
            disabled={!customization.pomodoroChimeEnabled}
            onChange={(pomodoroChimeVolume) => onUpdateCustomization({ pomodoroChimeVolume })}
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
            onChange={(animationStyle) => onUpdateCustomization({ animationStyle })}
          />
        </div>
      </div>

      <div className="pt-3">
        <m.button
          type="button"
          whileTap={{ scale: 0.96 }}
          onClick={onTriggerReset}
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
        </m.button>
      </div>
    </>
  );
}

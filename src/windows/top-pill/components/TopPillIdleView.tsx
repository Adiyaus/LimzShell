import type { RefObject } from "react";
import { AnimatePresence, motion, type Transition } from "framer-motion";
import {
  IconBell,
  IconBellOff,
  IconCoffee,
  IconFolderArchive,
  IconMediaDisc,
  IconTimer,
  IconZap,
} from "@/components/icons/ShellIcons";
import type {
  BatteryDevice,
  MediaState,
  PomodoroPhase,
  PomodoroState,
  PrivacyIndicatorState,
  ShellSizePreset,
} from "@/types/ipc";
import { formatPrivacyTooltip } from "../../bottom-dock/audioPrivacyHelpers";
import { buildMediaTrackKey } from "../mediaSeekHelpers";
import { computeProgressRatio, formatDurationSecs } from "../pomodoro";
import {
  formatHeaderTime,
  getIdleBatteryTone,
  getIdleNotificationBadgeState,
  shouldRenderIdleBattery,
} from "../topPillHelpers";
import type { PillToastPayload, TopPillResolvedMode } from "../topPillStateMachine";
import { TopPillSystemToastStrip } from "./TopPillHudBanner";

function formatIdleDate(date: Date): string {
  return date.toLocaleDateString("en-GB", {
    weekday: "short",
    day: "2-digit",
    month: "short",
  });
}

export function AudioVisualizerBars({ active }: { active: boolean }) {
  const heights = [0.45, 0.95, 0.65, 0.85];
  return (
    <span className="flex h-4 items-end gap-[2.5px]" aria-hidden="true">
      {heights.map((base, idx) =>
        active ? (
          <motion.span
            key={idx}
            className="h-4 w-[2.5px] origin-bottom rounded-full bg-[var(--accent-primary)]"
            style={{ willChange: "transform" }}
            animate={{ scaleY: [0.3, base, 0.42, 1, 0.3] }}
            transition={{
              duration: 1.05,
              repeat: Number.POSITIVE_INFINITY,
              ease: "easeInOut",
              delay: idx * 0.14,
            }}
          />
        ) : (
          <span
            key={idx}
            className="h-4 w-[2.5px] origin-bottom rounded-full bg-[var(--shell-icon-muted)]"
            style={{ transform: `scaleY(${0.3 + idx * 0.08})` }}
          />
        ),
      )}
    </span>
  );
}

function IdleBatteryGlyph({
  percentage,
  isCharging,
  sizePreset = "default",
}: {
  percentage: number;
  isCharging: boolean;
  sizePreset?: ShellSizePreset;
}) {
  const clamped = Math.min(100, Math.max(0, Math.round(percentage)));
  const tone = getIdleBatteryTone(clamped, isCharging);
  const fillWidth = Math.max(1.4, (clamped / 100) * 11.4);
  const fillColor =
    tone === "charging"
      ? "var(--semantic-emerald)"
      : tone === "low"
        ? "var(--semantic-crimson)"
        : "var(--shell-text-primary)";
  const textColor =
    tone === "charging"
      ? "text-[var(--semantic-emerald)]"
      : tone === "low"
        ? "text-[var(--semantic-crimson)]"
        : "text-[var(--shell-text-primary)]";
  const svgSizeClass =
    sizePreset === "compact"
      ? "h-[11px] w-[17px]"
      : sizePreset === "large"
        ? "h-[13px] w-[21px]"
        : "h-[12px] w-[19px]";
  const labelSizeClass =
    sizePreset === "compact"
      ? "text-[11.5px]"
      : sizePreset === "large"
        ? "text-[14px]"
        : "text-[13px]";

  return (
    <span
      className={`inline-flex items-center gap-1.5 ${textColor}`}
      title={`Battery ${clamped}%${isCharging ? " (Charging)" : ""}`}
    >
      <svg
        className={`${svgSizeClass} shrink-0`}
        viewBox="0 0 19 12"
        fill="none"
        aria-hidden="true"
      >
        <rect
          x="0.8"
          y="1.2"
          width="15"
          height="9.6"
          rx="2.4"
          fill="currentColor"
          fillOpacity="0.12"
          stroke="currentColor"
          strokeOpacity="0.54"
          strokeWidth="1.25"
        />
        <rect
          x="2.6"
          y="3.1"
          width={fillWidth}
          height="5.8"
          rx="1.1"
          fill={fillColor}
        />
        <path
          d="M16.7 4C17.5 4 18 4.55 18 6C18 7.45 17.5 8 16.7 8V4Z"
          fill="currentColor"
          fillOpacity="0.54"
        />
      </svg>
      {isCharging && (
        <IconZap
          active
          glowColor="var(--semantic-emerald-border)"
          className="-ml-0.5 h-3 w-3 shrink-0 text-[var(--semantic-emerald)]"
        />
      )}
      <span className={`${labelSizeClass} leading-none font-semibold tracking-[-0.015em] tabular-nums`}>
        {clamped}%
      </span>
    </span>
  );
}

function MiniProgressRing({
  ratio,
  phase,
}: {
  ratio: number;
  phase: PomodoroPhase;
}) {
  const radius = 6.5;
  const circumference = 2 * Math.PI * radius;
  const offset = circumference * (1 - Math.min(1, Math.max(0, ratio)));
  const isBreak = phase === "shortBreak" || phase === "longBreak";
  const accentColor = isBreak ? "var(--semantic-amber)" : "var(--semantic-emerald)";

  return (
    <span className="relative flex h-[17px] w-[17px] shrink-0 items-center justify-center">
      <svg className="h-[17px] w-[17px] -rotate-90" viewBox="0 0 18 18" aria-hidden="true">
        <circle
          cx="9"
          cy="9"
          r={radius}
          fill="none"
          stroke="var(--shell-ring-track)"
          strokeWidth="2"
        />
        <circle
          cx="9"
          cy="9"
          r={radius}
          fill="none"
          stroke={accentColor}
          strokeWidth="2"
          strokeLinecap="round"
          strokeDasharray={circumference}
          strokeDashoffset={offset}
        />
      </svg>
    </span>
  );
}

interface TopPillIdleViewProps {
  idleRowRef: RefObject<HTMLDivElement | null>;
  systemToastRef: RefObject<HTMLDivElement | null>;
  now: Date;
  resolvedMode: TopPillResolvedMode;
  isPillVisible: boolean;
  topPillSize: ShellSizePreset;
  showIdleBattery: boolean;
  media: MediaState;
  pomodoro: PomodoroState;
  stashCount: number;
  laptopBattery: BatteryDevice | undefined;
  caffeineActive: boolean;
  privacyStatus: PrivacyIndicatorState;
  unreadCount: number;
  pillDndEnabled: boolean;
  systemToast: PillToastPayload | null;
  contentTransition: Transition;
  onIdleClick: () => void;
  onOpenNotificationsTab: () => void;
}

export function TopPillIdleView({
  idleRowRef,
  systemToastRef,
  now,
  resolvedMode,
  isPillVisible,
  topPillSize,
  showIdleBattery,
  media,
  pomodoro,
  stashCount,
  laptopBattery,
  caffeineActive,
  privacyStatus,
  unreadCount,
  pillDndEnabled,
  systemToast,
  contentTransition,
  onIdleClick,
  onOpenNotificationsTab,
}: TopPillIdleViewProps) {
  const showIdleMedia = media.hasSession && media.isPlaying;
  const showIdlePomodoro = pomodoro.phase !== "idle";
  const showIdleBatteryGlyph = shouldRenderIdleBattery(showIdleBattery, laptopBattery);
  const isExclusivePomodoro = pomodoro.isRunning;

  const idleInnerRowHeightClass =
    topPillSize === "compact"
      ? "h-[24px]"
      : topPillSize === "large"
        ? "h-[32px]"
        : "h-[28px]";
  const idleGapClass =
    topPillSize === "compact"
      ? "gap-2"
      : topPillSize === "large"
        ? "gap-3"
        : "gap-2.5";
  const idleTimeClass =
    topPillSize === "compact"
      ? "text-[13px]"
      : topPillSize === "large"
        ? "text-[16px]"
        : "text-[14px]";
  const idleDateClass =
    topPillSize === "compact"
      ? "text-[11.5px]"
      : topPillSize === "large"
        ? "text-[14px]"
        : "text-[13px]";

  const pomodoroRatio = computeProgressRatio(pomodoro.remainingSecs, pomodoro.totalSecs);
  const idleNotifBadge = getIdleNotificationBadgeState(pillDndEnabled, unreadCount);
  const hasPrivacyIndicator = privacyStatus.cameraActive || privacyStatus.micActive;
  const privacyTooltip = hasPrivacyIndicator ? formatPrivacyTooltip(privacyStatus) : "";
  const hasIdleMiddleZone =
    showIdleMedia ||
    showIdlePomodoro ||
    stashCount > 0 ||
    caffeineActive ||
    hasPrivacyIndicator ||
    idleNotifBadge.showBadge;
  const hasIdleBatteryZone = showIdleBatteryGlyph && Boolean(laptopBattery);

  return (
    <>
      <div
        ref={idleRowRef}
        role="button"
        tabIndex={0}
        aria-label="Expand Top Pill"
        onClick={onIdleClick}
        onKeyDown={(e) => {
          if (e.target === e.currentTarget && (e.key === "Enter" || e.key === " ")) {
            e.preventDefault();
            onIdleClick();
          }
        }}
        className={`inline-flex ${idleInnerRowHeightClass} w-max shrink-0 cursor-pointer items-center justify-center whitespace-nowrap`}
      >
        <motion.div
          key={isExclusivePomodoro ? "pomo-exclusive" : "idle-standard"}
          initial={{ opacity: 0, scale: 0.96 }}
          animate={{ opacity: 1, scale: 1 }}
          transition={contentTransition}
          className={`inline-flex items-center justify-center ${idleGapClass}`}
        >
          {isExclusivePomodoro ? (
            <div className="inline-flex items-center gap-2">
              <MiniProgressRing ratio={pomodoroRatio} phase={pomodoro.phase} />
              <IconTimer className="h-[17px] w-[17px] shrink-0 text-[var(--shell-text-secondary)]" />
              <span className={`${idleTimeClass} leading-none font-semibold tracking-[-0.015em] text-[var(--shell-text-primary)] tabular-nums`}>
                {formatDurationSecs(pomodoro.remainingSecs)}
              </span>
            </div>
          ) : (
            <>
              <div className="flex items-baseline gap-2">
                <span
                  className={`${idleTimeClass} leading-none font-semibold tracking-[-0.015em] text-[var(--shell-text-primary)] tabular-nums`}
                  style={{ textBox: "trim-both cap alphabetic" }}
                >
                  {formatHeaderTime(now)}
                </span>
                <span
                  className={`${idleDateClass} leading-none font-normal text-[var(--shell-text-secondary)] tabular-nums`}
                  style={{ textBox: "trim-both cap alphabetic" }}
                >
                  {formatIdleDate(now)}
                </span>
              </div>

              {hasIdleMiddleZone && (
                <>
                  <span className="h-3.5 w-px shrink-0 bg-[var(--shell-divider-zone)]" aria-hidden="true" />
                  <div className="flex items-center gap-2.5">
                    {showIdleMedia && (
                      <div className="flex items-center gap-2">
                        <div className="h-5 w-5 shrink-0 overflow-hidden rounded-full bg-[var(--shell-well-solid)] ring-1 ring-[var(--shell-border)]">
                          {media.thumbnailBase64 ? (
                            <img
                              key={buildMediaTrackKey(media)}
                              src={media.thumbnailBase64}
                              alt={media.title || "Track art"}
                              width={20}
                              height={20}
                              className="h-full w-full object-cover"
                              draggable={false}
                            />
                          ) : (
                            <div className="flex h-full w-full items-center justify-center text-[var(--accent-primary)]">
                              <IconMediaDisc active className="h-4 w-4" />
                            </div>
                          )}
                        </div>
                        <AudioVisualizerBars active={showIdleMedia && isPillVisible} />
                      </div>
                    )}

                    {showIdlePomodoro && (
                      <div className="flex items-center gap-1.5">
                        <MiniProgressRing ratio={pomodoroRatio} phase={pomodoro.phase} />
                        <span className="text-[13px] font-medium text-[var(--shell-text-body)] tabular-nums">
                          {formatDurationSecs(pomodoro.remainingSecs)}
                        </span>
                      </div>
                    )}

                    {stashCount > 0 && (
                      <span className="flex items-center gap-1 text-[12.5px] font-medium text-[var(--shell-text-body)] tabular-nums">
                        <IconFolderArchive className="h-4 w-4 text-[var(--shell-text-secondary)]" />
                        {stashCount}
                      </span>
                    )}

                    {caffeineActive && (
                      <span
                        title="Keep Awake Active"
                        aria-label="Keep Awake Active"
                        className="flex items-center text-[var(--accent-primary)]"
                      >
                        <IconCoffee active className="h-3.5 w-3.5" />
                      </span>
                    )}

                    {hasPrivacyIndicator && (
                      <span
                        title={privacyTooltip}
                        aria-label={privacyTooltip}
                        className="inline-flex items-center gap-1"
                      >
                        {privacyStatus.cameraActive && (
                          <span
                            aria-hidden="true"
                            className="h-[7px] w-[7px] rounded-full bg-[var(--semantic-emerald)]"
                          />
                        )}
                        {privacyStatus.micActive && (
                          <span
                            aria-hidden="true"
                            className={
                              privacyStatus.micMuted
                                ? "h-[7px] w-[7px] rounded-full border-[1.5px] border-[var(--semantic-crimson)] bg-[var(--shell-ring-offset)]"
                                : "h-[7px] w-[7px] rounded-full bg-[var(--semantic-orange)]"
                            }
                          />
                        )}
                      </span>
                    )}

                    {idleNotifBadge.showBadge && (
                      <motion.button
                        type="button"
                        whileTap={{ scale: 0.95 }}
                        onClick={(e) => {
                          e.stopPropagation();
                          onOpenNotificationsTab();
                        }}
                        title={
                          pillDndEnabled
                            ? idleNotifBadge.showUnreadCount
                              ? `Do Not Disturb · ${unreadCount} unread`
                              : "Do Not Disturb · Open Notifications"
                            : `${unreadCount} unread notifications`
                        }
                        aria-label="Open Notifications"
                        className="ui-transition flex items-center gap-1 text-[12.5px] font-medium text-[var(--shell-text-primary)] tabular-nums hover:text-[var(--accent-primary)]"
                      >
                        {pillDndEnabled ? (
                          <IconBellOff
                            active
                            glowColor="var(--semantic-amber-border)"
                            className="h-4 w-4 text-[var(--semantic-amber)]"
                          />
                        ) : (
                          <IconBell active className="h-4 w-4 text-[var(--accent-primary)]" />
                        )}
                        {idleNotifBadge.showUnreadCount && (
                          <span>{idleNotifBadge.badgeText}</span>
                        )}
                      </motion.button>
                    )}
                  </div>
                </>
              )}

              {hasIdleBatteryZone && laptopBattery && (
                <>
                  <span className="h-3.5 w-px shrink-0 bg-[var(--shell-divider-zone)]" aria-hidden="true" />
                  <IdleBatteryGlyph
                    percentage={laptopBattery.percentage}
                    isCharging={laptopBattery.isCharging}
                    sizePreset={topPillSize}
                  />
                </>
              )}
            </>
          )}
        </motion.div>
      </div>

      <AnimatePresence>
        {resolvedMode === "systemToast" && systemToast && (
          <TopPillSystemToastStrip
            toastRef={systemToastRef}
            systemToast={systemToast}
            contentTransition={contentTransition}
          />
        )}
      </AnimatePresence>
    </>
  );
}

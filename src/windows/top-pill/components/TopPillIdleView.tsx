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
import {
  getTopPillSizeMetrics,
  type PillToastPayload,
  type TopPillResolvedMode,
} from "../topPillStateMachine";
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
  svgWidthPx,
  svgHeightPx,
  fontSizePx,
}: {
  percentage: number;
  isCharging: boolean;
  svgWidthPx: number;
  svgHeightPx: number;
  fontSizePx: number;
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

  return (
    <span
      className={`inline-flex items-center gap-1 ${textColor}`}
      title={`Battery ${clamped}%${isCharging ? " (Charging)" : ""}`}
    >
      <svg
        style={{ width: svgWidthPx, height: svgHeightPx }}
        className="shrink-0"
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
          style={{ width: Math.max(10, fontSizePx - 1), height: Math.max(10, fontSizePx - 1) }}
          className="-ml-0.5 shrink-0 text-[var(--semantic-emerald)]"
        />
      )}
      <span
        style={{ fontSize: fontSizePx }}
        className="leading-none font-semibold tracking-[-0.015em] tabular-nums"
      >
        {clamped}%
      </span>
    </span>
  );
}

function MiniProgressRing({
  ratio,
  phase,
  sizePx = 15,
}: {
  ratio: number;
  phase: PomodoroPhase;
  sizePx?: number;
}) {
  const radius = 6.5;
  const circumference = 2 * Math.PI * radius;
  const offset = circumference * (1 - Math.min(1, Math.max(0, ratio)));
  const isBreak = phase === "shortBreak" || phase === "longBreak";
  const accentColor = isBreak ? "var(--semantic-amber)" : "var(--semantic-emerald)";

  return (
    <span
      style={{ width: sizePx, height: sizePx }}
      className="relative flex shrink-0 items-center justify-center"
    >
      <svg
        style={{ width: sizePx, height: sizePx }}
        className="-rotate-90"
        viewBox="0 0 18 18"
        aria-hidden="true"
      >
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
  topPillScalePercent?: number;
  forcedIdleHeightPx?: number;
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
  topPillScalePercent = 100,
  forcedIdleHeightPx,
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

  const pillMetrics = getTopPillSizeMetrics(topPillSize, topPillScalePercent);
  const effectiveIdleHeight =
    forcedIdleHeightPx !== undefined && Number.isFinite(forcedIdleHeightPx) && forcedIdleHeightPx > 0
      ? Math.max(24, Math.round(forcedIdleHeightPx))
      : pillMetrics.idleHeight;
  const idleInnerRowHeightPx = Math.max(18, effectiveIdleHeight - 8);
  const idleGapPx = Math.max(6, Math.round(effectiveIdleHeight * 0.24));
  const timeFontPx = Math.max(11, Math.round(effectiveIdleHeight * 0.37));
  const dateFontPx = Math.max(10, Math.round(effectiveIdleHeight * 0.33));
  const iconPx = Math.max(12, Math.round(effectiveIdleHeight * 0.42));
  const artPx = Math.max(15, Math.min(22, Math.round(effectiveIdleHeight * 0.54)));
  const batSvgHeightPx = Math.max(9, Math.round(effectiveIdleHeight * 0.31));
  const batSvgWidthPx = Math.round((batSvgHeightPx * 19) / 12);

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
        style={{ height: idleInnerRowHeightPx }}
        className="inline-flex w-max shrink-0 cursor-pointer items-center justify-center whitespace-nowrap"
      >
        <motion.div
          key={isExclusivePomodoro ? "pomo-exclusive" : "idle-standard"}
          initial={{ opacity: 0, scale: 0.96 }}
          animate={{ opacity: 1, scale: 1 }}
          transition={contentTransition}
          style={{ gap: idleGapPx }}
          className="inline-flex items-center justify-center"
        >
          {isExclusivePomodoro ? (
            <div className="inline-flex items-center gap-1.5">
              <MiniProgressRing
                ratio={pomodoroRatio}
                phase={pomodoro.phase}
                sizePx={iconPx}
              />
              <IconTimer
                style={{ width: iconPx, height: iconPx }}
                className="shrink-0 text-[var(--shell-text-secondary)]"
              />
              <span
                style={{ fontSize: timeFontPx }}
                className="leading-none font-semibold tracking-[-0.015em] text-[var(--shell-text-primary)] tabular-nums"
              >
                {formatDurationSecs(pomodoro.remainingSecs)}
              </span>
            </div>
          ) : (
            <>
              <div className="flex items-baseline gap-1.5">
                <span
                  className="leading-none font-semibold tracking-[-0.015em] text-[var(--shell-text-primary)] tabular-nums"
                  style={{ fontSize: timeFontPx, textBox: "trim-both cap alphabetic" }}
                >
                  {formatHeaderTime(now)}
                </span>
                <span
                  className="leading-none font-normal text-[var(--shell-text-secondary)] tabular-nums"
                  style={{ fontSize: dateFontPx, textBox: "trim-both cap alphabetic" }}
                >
                  {formatIdleDate(now)}
                </span>
              </div>

              {hasIdleMiddleZone && (
                <>
                  <span className="h-3.5 w-px shrink-0 bg-[var(--shell-divider-zone)]" aria-hidden="true" />
                  <div style={{ gap: Math.max(6, idleGapPx) }} className="flex items-center">
                    {showIdleMedia && (
                      <div className="flex items-center gap-1.5">
                        <div
                          style={{ width: artPx, height: artPx }}
                          className="shrink-0 overflow-hidden rounded-full bg-[var(--shell-well-solid)] ring-1 ring-[var(--shell-border)]"
                        >
                          {media.thumbnailBase64 ? (
                            <img
                              key={buildMediaTrackKey(media)}
                              src={media.thumbnailBase64}
                              alt={media.title || "Track art"}
                              width={artPx}
                              height={artPx}
                              className="h-full w-full object-cover"
                              draggable={false}
                            />
                          ) : (
                            <div className="flex h-full w-full items-center justify-center text-[var(--accent-primary)]">
                              <IconMediaDisc
                                active
                                style={{ width: iconPx - 2, height: iconPx - 2 }}
                              />
                            </div>
                          )}
                        </div>
                        <AudioVisualizerBars active={showIdleMedia && isPillVisible} />
                      </div>
                    )}

                    {showIdlePomodoro && (
                      <div className="flex items-center gap-1.5">
                        <MiniProgressRing
                          ratio={pomodoroRatio}
                          phase={pomodoro.phase}
                          sizePx={iconPx}
                        />
                        <span
                          style={{ fontSize: dateFontPx }}
                          className="font-medium text-[var(--shell-text-body)] tabular-nums"
                        >
                          {formatDurationSecs(pomodoro.remainingSecs)}
                        </span>
                      </div>
                    )}

                    {stashCount > 0 && (
                      <span
                        style={{ fontSize: dateFontPx }}
                        className="flex items-center gap-1 font-medium text-[var(--shell-text-body)] tabular-nums"
                      >
                        <IconFolderArchive
                          style={{ width: iconPx, height: iconPx }}
                          className="text-[var(--shell-text-secondary)]"
                        />
                        {stashCount}
                      </span>
                    )}

                    {caffeineActive && (
                      <span
                        title="Keep Awake Active"
                        aria-label="Keep Awake Active"
                        className="flex items-center text-[var(--accent-primary)]"
                      >
                        <IconCoffee
                          active
                          style={{ width: iconPx - 1, height: iconPx - 1 }}
                        />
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
                        style={{ fontSize: dateFontPx }}
                        className="ui-transition flex items-center gap-1 font-medium text-[var(--shell-text-primary)] tabular-nums hover:text-[var(--accent-primary)]"
                      >
                        {pillDndEnabled ? (
                          <IconBellOff
                            active
                            glowColor="var(--semantic-amber-border)"
                            style={{ width: iconPx, height: iconPx }}
                            className="text-[var(--semantic-amber)]"
                          />
                        ) : (
                          <IconBell
                            active
                            style={{ width: iconPx, height: iconPx }}
                            className="text-[var(--accent-primary)]"
                          />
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
                    svgWidthPx={batSvgWidthPx}
                    svgHeightPx={batSvgHeightPx}
                    fontSizePx={dateFontPx}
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

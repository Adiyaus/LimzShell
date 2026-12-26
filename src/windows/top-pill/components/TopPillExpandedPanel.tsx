import { lazy, Suspense } from "react";
import { AnimatePresence, m, type Transition } from "framer-motion";
import { useShallow } from "zustand/react/shallow";
import { ShellErrorBoundary } from "@/components/ShellErrorBoundary";
import { IconChevronUp, IconZap } from "@/components/icons/ShellIcons";
import { useShellStore } from "@/stores/useShellStore";
import type { NotificationsState, PomodoroPhase, ShellSizePreset } from "@/types/ipc";
import {
  clearAllClipboardHistory,
  clearAllStashItems,
  copyClipboardHistoryItem,
  copyStashItemToClipboard,
  deleteClipboardHistoryItem,
  invokeDropzoneProcessImages,
  invokeDropzoneRevealPath,
  invokeDropzoneZipFiles,
  invokeMediaAction,
  invokeSeekMediaPosition,
  openStashItemInOs,
  removeStashItemById,
  togglePinClipboardHistoryItem,
} from "../topPillActions";
import {
  PILL_TABS,
  PILL_TAB_TITLES,
  formatExpandedHeaderDate,
  formatHeaderTime,
  type PillTabId,
} from "../topPillHelpers";
import { MediaView } from "./MediaView";
import type { StashSubTab } from "./StashView";
import { AudioVisualizerBars } from "./TopPillIdleView";

const loadPomodoroView = () =>
  import("./PomodoroView").then((mod) => ({ default: mod.PomodoroView }));
const loadStashView = () => import("./StashView").then((mod) => ({ default: mod.StashView }));
const loadBatteryView = () => import("./BatteryView").then((mod) => ({ default: mod.BatteryView }));
const loadNotificationsView = () =>
  import("./NotificationsView").then((mod) => ({ default: mod.NotificationsView }));

const PomodoroView = lazy(loadPomodoroView);
const StashView = lazy(loadStashView);
const BatteryView = lazy(loadBatteryView);
const NotificationsView = lazy(loadNotificationsView);

export function preloadTopPillTab(tab: PillTabId) {
  if (tab === "pomodoro") void loadPomodoroView();
  else if (tab === "stash") void loadStashView();
  else if (tab === "battery") void loadBatteryView();
  else if (tab === "notifications") void loadNotificationsView();
}

const CAROUSEL_VARIANTS = {
  enter: (direction: number) => ({
    x: direction >= 0 ? 28 : -28,
    opacity: 0,
    scale: 0.96,
  }),
  center: {
    x: 0,
    opacity: 1,
    scale: 1,
  },
  exit: (direction: number) => ({
    x: direction >= 0 ? -28 : 28,
    opacity: 0,
    scale: 0.97,
  }),
};

function MiniBatteryRing({ percentage, isCharging }: { percentage: number; isCharging: boolean }) {
  const clamped = Math.min(100, Math.max(0, percentage));
  const radius = 7.2;
  const circumference = 2 * Math.PI * radius;
  const offset = circumference * (1 - clamped / 100);
  const strokeColor = isCharging
    ? "var(--semantic-emerald)"
    : clamped <= 20
      ? "var(--semantic-crimson)"
      : clamped <= 45
        ? "var(--semantic-amber)"
        : "var(--semantic-emerald)";

  return (
    <span
      className="relative flex h-[18px] w-[18px] shrink-0 items-center justify-center"
      title={`Battery ${clamped}%${isCharging ? " (Charging)" : ""}`}
    >
      <svg className="h-[18px] w-[18px] -rotate-90" viewBox="0 0 20 20" aria-hidden="true">
        <circle
          cx="10"
          cy="10"
          r={radius}
          fill="none"
          stroke="var(--shell-ring-track)"
          strokeWidth="2"
        />
        <circle
          cx="10"
          cy="10"
          r={radius}
          fill="none"
          stroke={strokeColor}
          strokeWidth="2"
          strokeLinecap="round"
          strokeDasharray={circumference}
          strokeDashoffset={offset}
          style={{
            transition: "stroke-dashoffset 280ms cubic-bezier(0.22, 1, 0.36, 1)",
          }}
        />
      </svg>
      {isCharging ? (
        <IconZap className="absolute h-2.5 w-2.5 text-[var(--semantic-emerald)]" />
      ) : (
        <span
          className="absolute h-1.5 w-1.5 rounded-full"
          style={{ backgroundColor: strokeColor }}
          aria-hidden="true"
        />
      )}
    </span>
  );
}

interface TopPillExpandedPanelProps {
  now: Date;
  topPillSize: ShellSizePreset;
  slideDirection: -1 | 1;
  stashSubTab: StashSubTab;
  isPillVisible: boolean;
  showPaginationDot: boolean;
  notificationsState: NotificationsState;
  contentTransition: Transition;
  indicatorTransition: Transition;
  onSelectTab: (tab: PillTabId) => void;
  onStepCarousel: (delta: -1 | 1) => void;
  onCollapse: () => void;
  onStashSubTabChange: (sub: StashSubTab) => void;
  onSelectPreset: (phase: Exclude<PomodoroPhase, "idle">, minutes: number) => void;
  onTogglePomodoro: () => void;
  onResetPomodoro: () => void;
  onStartDragOut: (path: string) => void;
  onRefreshBatteries: () => void;
  onToggleDnd: () => void;
  onDismissNotification: (id: string) => void;
  onClearAllNotifications: () => void;
}

export function TopPillExpandedPanel({
  now,
  topPillSize,
  slideDirection,
  stashSubTab,
  isPillVisible,
  showPaginationDot,
  notificationsState,
  contentTransition,
  indicatorTransition,
  onSelectTab,
  onStepCarousel,
  onCollapse,
  onStashSubTabChange,
  onSelectPreset,
  onTogglePomodoro,
  onResetPomodoro,
  onStartDragOut,
  onRefreshBatteries,
  onToggleDnd,
  onDismissNotification,
  onClearAllNotifications,
}: TopPillExpandedPanelProps) {
  const { activePillTab, media, pomodoro, stashItems, clipboardItems, batteryDevices } =
    useShellStore(
      useShallow((s) => ({
        activePillTab: s.activePillTab,
        media: s.media,
        pomodoro: s.pomodoro,
        stashItems: s.stashItems,
        clipboardItems: s.clipboardItems,
        batteryDevices: s.batteryDevices,
      })),
    );
  const setMedia = useShellStore.getState().setMedia;

  const laptopBat = batteryDevices.find((d) => d.source === "laptop");
  const showIdleMedia = media.hasSession && media.isPlaying;

  const expandedHeaderPadClass =
    topPillSize === "compact"
      ? "px-3 pt-2.5 pb-1.5"
      : topPillSize === "large"
        ? "px-4 pt-3 pb-1.5"
        : "px-3.5 pt-3 pb-1.5";
  const expandedBodyPadClass =
    topPillSize === "compact"
      ? "px-3 pb-2.5"
      : topPillSize === "large"
        ? "px-4 pb-3"
        : "px-3.5 pb-3";

  return (
    <>
      <div className={`flex items-center justify-between gap-2 ${expandedHeaderPadClass}`}>
        <div className="flex items-center gap-2">
          <m.button
            type="button"
            whileTap={{ scale: 0.95 }}
            onPointerEnter={() => preloadTopPillTab("battery")}
            onFocus={() => preloadTopPillTab("battery")}
            onClick={() => onSelectTab("battery")}
            className="ui-transition flex items-center"
            aria-label="Open Battery view"
            title="Battery"
          >
            <MiniBatteryRing
              percentage={laptopBat?.percentage ?? 100}
              isCharging={laptopBat?.isCharging ?? false}
            />
          </m.button>
          <div className="flex items-center gap-2">
            <span className="text-[14px] font-semibold tracking-[-0.015em] text-[var(--shell-text-primary)] tabular-nums">
              {formatHeaderTime(now)}
            </span>
            <span className="text-[12.5px] font-normal text-[var(--shell-text-secondary)] tabular-nums">
              {formatExpandedHeaderDate(now)}
            </span>
          </div>
        </div>

        <div className="flex items-center gap-2.5">
          <m.button
            type="button"
            whileTap={{ scale: 0.95 }}
            onClick={() => onSelectTab("media")}
            className="ui-transition flex items-center justify-end py-0.5"
            aria-label="Open Media view"
            title={media.hasSession ? media.title || "Media" : "Media"}
          >
            <AudioVisualizerBars active={showIdleMedia && isPillVisible} />
          </m.button>
          <m.button
            type="button"
            whileTap={{ scale: 0.95 }}
            onClick={onCollapse}
            aria-label="Collapse Top Pill"
            title="Collapse"
            className="ui-transition flex h-6 w-6 items-center justify-center rounded-[var(--shell-radius-inner)] text-[var(--shell-text-secondary)] hover:bg-[var(--shell-hover-bg)] hover:text-[var(--shell-text-primary)]"
          >
            <IconChevronUp className="h-4 w-4" />
          </m.button>
        </div>
      </div>

      <div className="px-3.5 pb-2">
        <div
          role="tablist"
          aria-label="Top Pill sections"
          onKeyDown={(e) => {
            if (e.key === "ArrowLeft") {
              e.preventDefault();
              onStepCarousel(-1);
            } else if (e.key === "ArrowRight") {
              e.preventDefault();
              onStepCarousel(1);
            }
          }}
          className="grid grid-cols-5 border-b border-[var(--shell-divider)]"
        >
          {PILL_TABS.map((tab) => {
            const isActive = activePillTab === tab;
            const hasUnreadDot = tab === "notifications" && showPaginationDot && !isActive;
            const shortLabel = tab === "notifications" ? "Alerts" : PILL_TAB_TITLES[tab];

            return (
              <m.button
                key={tab}
                type="button"
                role="tab"
                whileTap={{ scale: 0.95 }}
                aria-selected={isActive}
                aria-label={PILL_TAB_TITLES[tab]}
                title={PILL_TAB_TITLES[tab]}
                onPointerEnter={() => preloadTopPillTab(tab)}
                onFocus={() => preloadTopPillTab(tab)}
                onClick={() => onSelectTab(tab)}
                className={`ui-transition relative flex h-8 items-center justify-center gap-1 px-1 text-[13px] font-medium ${
                  isActive
                    ? "text-[var(--shell-text-primary)]"
                    : "text-[var(--shell-text-secondary)] hover:text-[var(--shell-text-body)]"
                }`}
              >
                <span className="truncate">{shortLabel}</span>
                {hasUnreadDot && (
                  <span
                    aria-hidden="true"
                    className="h-1.5 w-1.5 shrink-0 rounded-full bg-[var(--accent-primary)]"
                  />
                )}
                {isActive && (
                  <m.span
                    layoutId="pill-segmented-active"
                    transition={indicatorTransition}
                    className="active-indicator-h pointer-events-none absolute inset-x-3 bottom-0"
                  />
                )}
              </m.button>
            );
          })}
        </div>
      </div>

      <div className={`relative overflow-hidden ${expandedBodyPadClass}`}>
        <AnimatePresence mode="popLayout" initial={false} custom={slideDirection}>
          <m.div
            key={activePillTab}
            custom={slideDirection}
            variants={CAROUSEL_VARIANTS}
            initial="enter"
            animate="center"
            exit="exit"
            transition={contentTransition}
            style={{ willChange: "transform, opacity" }}
            className="w-full"
          >
            {activePillTab === "media" && (
              <ShellErrorBoundary surfaceName="Media Tab" variant="panel">
                <MediaView
                  media={media}
                  onPlayPause={() => invokeMediaAction("media_play_pause", setMedia)}
                  onNext={() => invokeMediaAction("media_next", setMedia)}
                  onPrevious={() => invokeMediaAction("media_previous", setMedia)}
                  onSeek={invokeSeekMediaPosition}
                />
              </ShellErrorBoundary>
            )}
            <Suspense fallback={null}>
              {activePillTab === "pomodoro" && (
                <ShellErrorBoundary surfaceName="Pomodoro Tab" variant="panel">
                  <PomodoroView
                    pomodoro={pomodoro}
                    onSelectPreset={onSelectPreset}
                    onToggleRun={onTogglePomodoro}
                    onReset={onResetPomodoro}
                  />
                </ShellErrorBoundary>
              )}
              {activePillTab === "stash" && (
                <ShellErrorBoundary surfaceName="Stash Tab" variant="panel">
                  <StashView
                    activeSubTab={stashSubTab}
                    onSubTabChange={onStashSubTabChange}
                    items={stashItems}
                    clipboardItems={clipboardItems}
                    nowMs={now.getTime()}
                    onOpenItem={openStashItemInOs}
                    onCopyItem={copyStashItemToClipboard}
                    onRemoveItem={removeStashItemById}
                    onClearAll={clearAllStashItems}
                    onStartDragOut={onStartDragOut}
                    onZipFiles={invokeDropzoneZipFiles}
                    onProcessImages={invokeDropzoneProcessImages}
                    onRevealPath={invokeDropzoneRevealPath}
                    onCopyClipboardItem={copyClipboardHistoryItem}
                    onTogglePinClipboardItem={togglePinClipboardHistoryItem}
                    onDeleteClipboardItem={deleteClipboardHistoryItem}
                    onClearClipboardHistory={clearAllClipboardHistory}
                  />
                </ShellErrorBoundary>
              )}
              {activePillTab === "battery" && (
                <ShellErrorBoundary surfaceName="Battery Tab" variant="panel">
                  <BatteryView devices={batteryDevices} onRefresh={onRefreshBatteries} />
                </ShellErrorBoundary>
              )}
              {activePillTab === "notifications" && (
                <ShellErrorBoundary surfaceName="Notifications Tab" variant="panel">
                  <NotificationsView
                    state={notificationsState}
                    nowMs={now.getTime()}
                    onToggleDnd={onToggleDnd}
                    onDismiss={onDismissNotification}
                    onClearAll={onClearAllNotifications}
                  />
                </ShellErrorBoundary>
              )}
            </Suspense>
          </m.div>
        </AnimatePresence>
      </div>
    </>
  );
}

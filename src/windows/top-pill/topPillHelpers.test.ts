import assert from "node:assert/strict";
import test from "node:test";
import type { BatteryDevice } from "../../types/ipc.ts";
import {
  computeActivePillInteractiveRect,
  computeCarouselDirection,
  computeIdlePillWidth,
  computeTopPillVisibility,
  createEmergencyRestoreToast,
  detectBatteryToastEvent,
  formatBytes,
  formatEtaMinutes,
  formatExpandedHeaderDate,
  formatHeaderTime,
  formatRelativeClipboardTime,
  getBatteryColorClass,
  getIdleBatteryTone,
  getIdleNotificationBadgeState,
  MAX_IDLE_PILL_WIDTH,
  PILL_TAB_TITLES,
  PILL_TABS,
  resolveIdleOpenTab,
  shouldRenderIdleBattery,
  shouldUpdateClockSnapshot,
  stepPillTab,
} from "./topPillHelpers.ts";

function makeDevice(overrides: Partial<BatteryDevice>): BatteryDevice {
  return {
    id: "dev-1",
    name: "Device",
    percentage: 80,
    isCharging: false,
    source: "bluetoothLe",
    estimatedMinutesRemaining: null,
    connected: true,
    ...overrides,
  };
}

test("formatBytes formats byte sizes concisely", () => {
  assert.equal(formatBytes(0), "0 B");
  assert.equal(formatBytes(512), "512 B");
  assert.equal(formatBytes(2048), "2.0 KB");
  assert.equal(formatBytes(3 * 1024 * 1024 + 512 * 1024), "3.5 MB");
});

test("formatEtaMinutes formats remaining battery time cleanly", () => {
  assert.equal(formatEtaMinutes(null), null);
  assert.equal(formatEtaMinutes(45), "45m left");
  assert.equal(formatEtaMinutes(135), "2h 15m left");
});

test("detectBatteryToastEvent announces newly connected Bluetooth device after initial snapshot", () => {
  const laptop = makeDevice({
    id: "laptop-primary",
    name: "This PC",
    source: "laptop",
    percentage: 75,
  });
  const buds = makeDevice({ id: "bt-1", name: "Sony XM5", percentage: 85 });

  assert.equal(detectBatteryToastEvent([], [laptop, buds], false), null);

  const toast = detectBatteryToastEvent([laptop], [laptop, buds], true);
  assert.deepEqual(toast, {
    kind: "bt-connected",
    title: "Sony XM5 Connected",
    subtitle: "85% battery",
    percentage: 85,
  });
});

test("detectBatteryToastEvent announces laptop crossing to <= 20% while discharging", () => {
  const prev = [
    makeDevice({ id: "laptop-primary", source: "laptop", percentage: 21, isCharging: false }),
  ];
  const nextLow = [
    makeDevice({ id: "laptop-primary", source: "laptop", percentage: 20, isCharging: false }),
  ];
  const nextCharging = [
    makeDevice({ id: "laptop-primary", source: "laptop", percentage: 18, isCharging: true }),
  ];

  assert.deepEqual(detectBatteryToastEvent(prev, nextLow, true), {
    kind: "low-battery",
    title: "Low Battery",
    subtitle: "20% remaining",
    percentage: 20,
  });
  assert.equal(detectBatteryToastEvent(prev, nextCharging, true), null);
});

test("getBatteryColorClass distinguishes charging, low, and healthy levels", () => {
  assert.equal(getBatteryColorClass(15, true), "bg-emerald-400");
  assert.equal(getBatteryColorClass(15, false), "bg-rose-400");
  assert.equal(getBatteryColorClass(35, false), "bg-amber-400");
  assert.equal(getBatteryColorClass(85, false), "bg-emerald-400");
});

test("createEmergencyRestoreToast builds emergency restore pill toast payload", () => {
  assert.deepEqual(createEmergencyRestoreToast(), {
    kind: "emergency-restore",
    title: "Windows Taskbar Restored",
    subtitle: "Ctrl+Alt+Shift+R • Taskbar visible",
    badgeText: "Restored",
  });
  assert.equal(createEmergencyRestoreToast("Custom Restore").title, "Custom Restore");
});

test("carousel helpers wrap tabs cleanly and preserve directional slide polarity", () => {
  assert.deepEqual([...PILL_TABS], ["media", "pomodoro", "stash", "battery", "notifications"]);
  assert.equal(PILL_TAB_TITLES.pomodoro, "Pomodoro");
  assert.equal(PILL_TAB_TITLES.notifications, "Notifications");
  assert.equal(stepPillTab("media", -1), "notifications");
  assert.equal(stepPillTab("notifications", 1), "media");
  assert.equal(stepPillTab("pomodoro", 1), "stash");

  assert.equal(computeCarouselDirection("media", "pomodoro"), 1);
  assert.equal(computeCarouselDirection("stash", "media"), -1);
  assert.equal(computeCarouselDirection("notifications", "media"), 1);
  assert.equal(computeCarouselDirection("media", "notifications"), -1);
});

test("formatExpandedHeaderDate and formatHeaderTime render exact Top Pill timestamp", () => {
  const sample = new Date(2026, 11, 12, 19, 33, 5); // Sat 12 Dec 2026 19:33
  assert.equal(formatExpandedHeaderDate(sample), "Sat 12 Dec 2026");
  assert.equal(formatHeaderTime(sample), "19:33");
});

test("formatRelativeClipboardTime formats short relative ages cleanly", () => {
  const now = 1_000_000;
  assert.equal(formatRelativeClipboardTime(now - 15_000, now), "now");
  assert.equal(formatRelativeClipboardTime(now - 5 * 60_000, now), "5m");
  assert.equal(formatRelativeClipboardTime(now - 3 * 3_600_000, now), "3h");
});

test("computeActivePillInteractiveRect expands immediately on open and stays tight when idle", () => {
  const idle = computeActivePillInteractiveRect({
    measuredRect: { left: 138, top: 2, width: 200, height: 34 },
    viewportWidth: 476,
    isExpanded: false,
    expandedWidth: 428,
    expandedMinHeight: 196,
    isDragHovering: false,
    dropZoneWidth: 316,
    dropZoneHeight: 92,
  });
  assert.deepEqual(idle, { x: 134, y: 0, width: 208, height: 42 });

  const expanding = computeActivePillInteractiveRect({
    measuredRect: { left: 138, top: 2, width: 200, height: 34 },
    viewportWidth: 476,
    isExpanded: true,
    expandedWidth: 428,
    expandedMinHeight: 196,
    isDragHovering: false,
    dropZoneWidth: 316,
    dropZoneHeight: 92,
  });
  assert.equal(expanding.x, 20);
  assert.equal(expanding.width, 436);
  assert.equal(expanding.height, 204);

  const alertCard = computeActivePillInteractiveRect({
    measuredRect: { left: 138, top: 2, width: 200, height: 34 },
    viewportWidth: 476,
    isExpanded: false,
    expandedWidth: 432,
    expandedMinHeight: 200,
    isDragHovering: false,
    dropZoneWidth: 316,
    dropZoneHeight: 92,
    minWidth: 344,
    minHeight: 86,
  });
  assert.equal(alertCard.x, 62);
  assert.equal(alertCard.width, 352);
  assert.equal(alertCard.height, 94);
});

test("computeIdlePillWidth computes compact symmetric numeric widths for standard and exclusive pomodoro modes", () => {
  assert.equal(computeIdlePillWidth(0, false), 186);
  assert.equal(computeIdlePillWidth(Number.NaN, true), 132);
  assert.equal(computeIdlePillWidth(84, true), 132);
  assert.equal(computeIdlePillWidth(140, true), 164);
  assert.equal(computeIdlePillWidth(150, false), 186);
  assert.equal(computeIdlePillWidth(220, false), 244);
  assert.equal(computeIdlePillWidth(430, false), MAX_IDLE_PILL_WIDTH);
  assert.equal(computeIdlePillWidth(480, false), MAX_IDLE_PILL_WIDTH);
  assert.ok(MAX_IDLE_PILL_WIDTH < 476);
});

test("computeTopPillVisibility handles normal, borderless peek/indicator, and exclusive game", () => {
  assert.deepEqual(
    computeTopPillVisibility({
      fullscreenHidden: false,
      fullscreenMode: "none",
      edgePeeking: false,
    }),
    { isExclusiveGame: false, isPillVisible: true, showEdgeIndicator: false },
  );
  assert.deepEqual(
    computeTopPillVisibility({
      fullscreenHidden: true,
      fullscreenMode: "borderlessOrVideo",
      edgePeeking: false,
    }),
    { isExclusiveGame: false, isPillVisible: false, showEdgeIndicator: false },
  );
  assert.deepEqual(
    computeTopPillVisibility({
      fullscreenHidden: false,
      fullscreenMode: "none",
      edgePeeking: false,
      idleAutoHide: true,
      edgeIndicatorMode: "always",
    }),
    { isExclusiveGame: false, isPillVisible: false, showEdgeIndicator: true },
  );
  assert.deepEqual(
    computeTopPillVisibility({
      fullscreenHidden: false,
      fullscreenMode: "none",
      edgePeeking: true,
      idleAutoHide: true,
      edgeIndicatorMode: "always",
    }),
    { isExclusiveGame: false, isPillVisible: true, showEdgeIndicator: false },
  );
  assert.deepEqual(
    computeTopPillVisibility({
      fullscreenHidden: true,
      fullscreenMode: "borderlessOrVideo",
      edgePeeking: true,
    }),
    { isExclusiveGame: false, isPillVisible: true, showEdgeIndicator: false },
  );
  assert.deepEqual(
    computeTopPillVisibility({
      fullscreenHidden: true,
      fullscreenMode: "exclusiveGame",
      edgePeeking: true,
    }),
    { isExclusiveGame: true, isPillVisible: false, showEdgeIndicator: false },
  );
});

test("getIdleBatteryTone classifies charging, low <= 20%, and normal", () => {
  assert.equal(getIdleBatteryTone(15, true), "charging");
  assert.equal(getIdleBatteryTone(20, false), "low");
  assert.equal(getIdleBatteryTone(21, false), "normal");
  assert.equal(getIdleBatteryTone(84, false), "normal");
});

test("resolveIdleOpenTab prioritizes pomodoro when running even if media session exists", () => {
  assert.equal(resolveIdleOpenTab("media", true, "focus", true), "pomodoro");
  assert.equal(resolveIdleOpenTab("stash", true, "shortBreak", true), "pomodoro");
  assert.equal(resolveIdleOpenTab("media", false, "focus", false), "pomodoro");
  assert.equal(resolveIdleOpenTab("stash", true, "focus", false), "stash");
  assert.equal(resolveIdleOpenTab("battery", false, "idle", false), "battery");
});

test("shouldUpdateClockSnapshot updates only on minute change unless sub-minute precision is needed", () => {
  const t0 = new Date(2026, 11, 12, 19, 33, 5);
  const sameMinute = new Date(2026, 11, 12, 19, 33, 25);
  const nextMinute = new Date(2026, 11, 12, 19, 34, 0);

  assert.equal(shouldUpdateClockSnapshot(t0, sameMinute, false), false);
  assert.equal(shouldUpdateClockSnapshot(t0, nextMinute, false), true);
  assert.equal(shouldUpdateClockSnapshot(t0, sameMinute, true), true);
});

test("getIdleNotificationBadgeState keeps unread count and pagination dot visible when pillDndEnabled=true", () => {
  assert.deepEqual(getIdleNotificationBadgeState(false, 0), {
    showBadge: false,
    showUnreadCount: false,
    badgeText: "",
    showPaginationDot: false,
  });
  assert.deepEqual(getIdleNotificationBadgeState(false, 4), {
    showBadge: true,
    showUnreadCount: true,
    badgeText: "4",
    showPaginationDot: true,
  });
  assert.deepEqual(getIdleNotificationBadgeState(true, 0), {
    showBadge: true,
    showUnreadCount: false,
    badgeText: "",
    showPaginationDot: false,
  });
  assert.deepEqual(getIdleNotificationBadgeState(true, 3), {
    showBadge: true,
    showUnreadCount: true,
    badgeText: "3",
    showPaginationDot: true,
  });
  assert.deepEqual(getIdleNotificationBadgeState(true, 14), {
    showBadge: true,
    showUnreadCount: true,
    badgeText: "9+",
    showPaginationDot: true,
  });
});

test("shouldRenderIdleBattery respects showIdleBattery customization toggle and laptop presence", () => {
  const laptop = makeDevice({ id: "laptop-primary", source: "laptop", percentage: 82 });
  assert.equal(shouldRenderIdleBattery(true, laptop), true);
  assert.equal(shouldRenderIdleBattery(false, laptop), false);
  assert.equal(shouldRenderIdleBattery(true, undefined), false);
  assert.equal(shouldRenderIdleBattery(false, null), false);
});

test("computeIdlePillWidth scales compact, default, and large presets within 476px canvas", () => {
  assert.equal(computeIdlePillWidth(130, false, "compact"), 164);
  assert.equal(computeIdlePillWidth(140, false, "default"), 186);
  assert.equal(computeIdlePillWidth(140, false, "large"), 210);

  assert.equal(computeIdlePillWidth(70, true, "compact"), 118);
  assert.equal(computeIdlePillWidth(70, true, "default"), 132);
  assert.equal(computeIdlePillWidth(70, true, "large"), 148);

  // Manual scalePercent scales idle chrome & minimum widths safely
  assert.equal(computeIdlePillWidth(0, false, "default", "floating", 75), 140);
  assert.equal(computeIdlePillWidth(0, false, "default", "floating", 115), 214);

  assert.ok(computeIdlePillWidth(500, false, "compact", "floating", 115) < 476);
  assert.ok(computeIdlePillWidth(500, false, "default", "floating", 115) < 476);
  assert.ok(computeIdlePillWidth(500, false, "large", "floating", 115) < 476);
});

test("computeTopPillVisibility respects autoHidePillInFullscreen and edgeIndicatorMode while keeping exclusiveGame hidden", () => {
  // autoHidePillInFullscreen=false keeps pill visible during borderless/video fullscreen
  assert.deepEqual(
    computeTopPillVisibility({
      fullscreenHidden: true,
      fullscreenMode: "borderlessOrVideo",
      edgePeeking: false,
      autoHidePillInFullscreen: false,
      edgeIndicatorMode: "always",
    }),
    { isExclusiveGame: false, isPillVisible: true, showEdgeIndicator: false },
  );

  // Exclusive D3D game always hides pill regardless of autoHidePillInFullscreen
  assert.deepEqual(
    computeTopPillVisibility({
      fullscreenHidden: true,
      fullscreenMode: "exclusiveGame",
      edgePeeking: false,
      autoHidePillInFullscreen: false,
      edgeIndicatorMode: "always",
    }),
    { isExclusiveGame: true, isPillVisible: false, showEdgeIndicator: false },
  );

  // Idle auto-hide with edgeIndicatorMode="off" leaves no top indicator line.
  assert.deepEqual(
    computeTopPillVisibility({
      fullscreenHidden: false,
      fullscreenMode: "none",
      edgePeeking: false,
      idleAutoHide: true,
      edgeIndicatorMode: "off",
    }),
    { isExclusiveGame: false, isPillVisible: false, showEdgeIndicator: false },
  );
  // edgeIndicatorMode="maximize-only" and "off" hide top fullscreen edge line.
  assert.deepEqual(
    computeTopPillVisibility({
      fullscreenHidden: true,
      fullscreenMode: "borderlessOrVideo",
      edgePeeking: false,
      autoHidePillInFullscreen: true,
      edgeIndicatorMode: "maximize-only",
    }),
    { isExclusiveGame: false, isPillVisible: false, showEdgeIndicator: false },
  );
  assert.deepEqual(
    computeTopPillVisibility({
      fullscreenHidden: true,
      fullscreenMode: "borderlessOrVideo",
      edgePeeking: false,
      autoHidePillInFullscreen: true,
      edgeIndicatorMode: "off",
    }),
    { isExclusiveGame: false, isPillVisible: false, showEdgeIndicator: false },
  );
});

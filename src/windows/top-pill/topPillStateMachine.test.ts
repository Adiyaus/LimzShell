import assert from "node:assert/strict";
import test from "node:test";
import { buildEdgeConcaveWingPaths } from "../../components/edgeConcaveWingGeometry.ts";
import type { ShellNotification, ShellSizePreset } from "../../types/ipc.ts";
import { computeActivePillInteractiveRect, computeIdlePillWidth } from "./topPillHelpers.ts";
import {
  INITIAL_TOP_PILL_MACHINE_STATE,
  TOP_PILL_CANVAS_MAX_HEIGHT,
  TOP_PILL_CANVAS_MAX_WIDTH,
  TOP_PILL_EXPANDED_MAX_HEIGHT,
  TOP_PILL_EXPANDED_WIDTH,
  TOP_PILL_HUD_HEIGHT,
  TOP_PILL_HUD_WIDTH,
  TOP_PILL_IDLE_HEIGHT,
  TOP_PILL_POMODORO_ALERT_HEIGHT,
  TOP_PILL_POMODORO_ALERT_WIDTH,
  computeTopPillMorphMetrics,
  getTopPillSizeMetrics,
  reduceTopPillState,
  resolveTopPillMode,
  shouldAutoOpenOnIdleHover,
  type TopPillResolvedMode,
} from "./topPillStateMachine.ts";

function makeNotification(id = "notif-1"): ShellNotification {
  return {
    id,
    appName: "Discord",
    title: "New Message",
    body: "Ready for Sprint 2 verification",
    timestampMs: 1_765_540_000_000,
    source: "windows",
    isRead: false,
  };
}

test("Priority 1 (ManualExpanded) is never disrupted by HardwareHud or IncomingNotification", () => {
  let state = reduceTopPillState(INITIAL_TOP_PILL_MACHINE_STATE, {
    type: "OPEN_MANUAL",
  });
  assert.equal(resolveTopPillMode(state), "manualExpanded");

  state = reduceTopPillState(state, {
    type: "RECEIVE_HARDWARE_HUD",
    hud: { kind: "volume", level: 64, muted: false, seq: 1 },
    dockControlsOpen: false,
  });
  assert.equal(resolveTopPillMode(state), "manualExpanded");
  assert.equal(state.hardwareHud, null);

  state = reduceTopPillState(state, {
    type: "RECEIVE_INCOMING_NOTIFICATION",
    notification: makeNotification("n-1"),
    pillDndEnabled: false,
  });
  assert.equal(resolveTopPillMode(state), "manualExpanded");
  assert.equal(state.incomingNotification, null);
});

test("Priority 2 (PomodoroAlert) stays expanded across HUD/notifications and preserves across fullscreen hide until resolved", () => {
  let state = reduceTopPillState(INITIAL_TOP_PILL_MACHINE_STATE, {
    type: "RECEIVE_INCOMING_NOTIFICATION",
    notification: makeNotification("n-pre"),
    pillDndEnabled: false,
  });
  assert.equal(resolveTopPillMode(state), "incomingNotification");

  // PomodoroAlert preempts IncomingNotification
  state = reduceTopPillState(state, {
    type: "TRIGGER_POMODORO_ALERT",
    alert: { finishedPhase: "focus", completedSessions: 1, triggeredAtMs: 1000 },
  });
  assert.equal(resolveTopPillMode(state), "pomodoroAlert");
  assert.equal(state.incomingNotification, null);
  assert.equal(shouldAutoOpenOnIdleHover("pomodoroAlert"), false);

  // Volume HUD and incoming notifications do not overwrite PomodoroAlert
  state = reduceTopPillState(state, {
    type: "RECEIVE_HARDWARE_HUD",
    hud: { kind: "brightness", level: 80, muted: false, seq: 2 },
    dockControlsOpen: false,
  });
  state = reduceTopPillState(state, {
    type: "RECEIVE_INCOMING_NOTIFICATION",
    notification: makeNotification("n-during"),
    pillDndEnabled: false,
  });
  assert.equal(resolveTopPillMode(state), "pomodoroAlert");

  // Fullscreen hide collapses manualExpanded but keeps PomodoroAlert armed until resolved
  state = reduceTopPillState(state, { type: "FULLSCREEN_HIDDEN" });
  assert.equal(resolveTopPillMode(state), "pomodoroAlert");

  state = reduceTopPillState(state, { type: "RESOLVE_POMODORO_ALERT" });
  assert.equal(resolveTopPillMode(state), "idle");
});

test("PomodoroAlert armed while ManualExpanded becomes visible once ManualExpanded closes", () => {
  let state = reduceTopPillState(INITIAL_TOP_PILL_MACHINE_STATE, {
    type: "OPEN_MANUAL",
  });
  state = reduceTopPillState(state, {
    type: "TRIGGER_POMODORO_ALERT",
    alert: { finishedPhase: "shortBreak", completedSessions: 2, triggeredAtMs: 2000 },
  });
  assert.equal(resolveTopPillMode(state), "manualExpanded");

  state = reduceTopPillState(state, { type: "CLOSE_MANUAL" });
  assert.equal(resolveTopPillMode(state), "pomodoroAlert");
});

test("Priority 3 (IncomingNotification) preempts Priority 4 (HardwareHud) and respects pillDndEnabled", () => {
  let state = reduceTopPillState(INITIAL_TOP_PILL_MACHINE_STATE, {
    type: "RECEIVE_HARDWARE_HUD",
    hud: { kind: "volume", level: 42, muted: false, seq: 1 },
    dockControlsOpen: false,
  });
  assert.equal(resolveTopPillMode(state), "hardwareHud");

  // pillDndEnabled=true from idle keeps pill idle without morphing incoming banner
  const idleDndState = reduceTopPillState(INITIAL_TOP_PILL_MACHINE_STATE, {
    type: "RECEIVE_INCOMING_NOTIFICATION",
    notification: makeNotification("n-dnd-idle"),
    pillDndEnabled: true,
  });
  assert.equal(resolveTopPillMode(idleDndState), "idle");
  assert.equal(idleDndState.incomingNotification, null);

  // pillDndEnabled=true blocks popup banner while preserving active HardwareHud
  const dndState = reduceTopPillState(state, {
    type: "RECEIVE_INCOMING_NOTIFICATION",
    notification: makeNotification("n-dnd"),
    pillDndEnabled: true,
  });
  assert.equal(resolveTopPillMode(dndState), "hardwareHud");
  assert.equal(dndState.incomingNotification, null);

  // Non-DND (pillDndEnabled=false) incoming notification expands banner & preempts HUD
  state = reduceTopPillState(state, {
    type: "RECEIVE_INCOMING_NOTIFICATION",
    notification: makeNotification("n-live"),
    pillDndEnabled: false,
  });
  assert.equal(resolveTopPillMode(state), "incomingNotification");
  assert.equal(state.incomingNotification?.id, "n-live");
  assert.equal(state.hardwareHud, null);

  // Subsequent HUD cannot clobber active IncomingNotification
  state = reduceTopPillState(state, {
    type: "RECEIVE_HARDWARE_HUD",
    hud: { kind: "volume", level: 50, muted: false, seq: 2 },
    dockControlsOpen: false,
  });
  assert.equal(resolveTopPillMode(state), "incomingNotification");

  state = reduceTopPillState(state, {
    type: "DISMISS_INCOMING_NOTIFICATION",
    id: "n-live",
  });
  assert.equal(resolveTopPillMode(state), "idle");
});

test("SystemToast respects pillDndEnabled except emergency-restore override", () => {
  const btToast = {
    kind: "bt-connected" as const,
    title: "Sony XM5 Connected",
    subtitle: "85% battery",
    percentage: 85,
  };
  const suppressed = reduceTopPillState(INITIAL_TOP_PILL_MACHINE_STATE, {
    type: "RECEIVE_SYSTEM_TOAST",
    toast: btToast,
    pillDndEnabled: true,
  });
  assert.equal(resolveTopPillMode(suppressed), "idle");
  assert.equal(suppressed.systemToast, null);

  const visible = reduceTopPillState(INITIAL_TOP_PILL_MACHINE_STATE, {
    type: "RECEIVE_SYSTEM_TOAST",
    toast: btToast,
    pillDndEnabled: false,
  });
  assert.equal(resolveTopPillMode(visible), "systemToast");
  assert.equal(visible.systemToast?.title, "Sony XM5 Connected");

  const emergency = reduceTopPillState(INITIAL_TOP_PILL_MACHINE_STATE, {
    type: "RECEIVE_SYSTEM_TOAST",
    toast: {
      kind: "emergency-restore",
      title: "Windows Taskbar Restored",
      subtitle: "Ctrl+Alt+Shift+R",
      badgeText: "Restored",
    },
    pillDndEnabled: true,
  });
  assert.equal(resolveTopPillMode(emergency), "systemToast");
});

test("HardwareHud ignores events when dock Control Center is open and expires only on matching sequence", () => {
  let state = reduceTopPillState(INITIAL_TOP_PILL_MACHINE_STATE, {
    type: "RECEIVE_HARDWARE_HUD",
    hud: { kind: "volume", level: 70, muted: false, seq: 1 },
    dockControlsOpen: true,
  });
  assert.equal(resolveTopPillMode(state), "idle");

  state = reduceTopPillState(state, {
    type: "RECEIVE_HARDWARE_HUD",
    hud: { kind: "volume", level: 70, muted: false, seq: 2 },
    dockControlsOpen: false,
  });
  state = reduceTopPillState(state, {
    type: "RECEIVE_HARDWARE_HUD",
    hud: { kind: "volume", level: 76, muted: false, seq: 3 },
    dockControlsOpen: false,
  });
  assert.equal(resolveTopPillMode(state), "hardwareHud");
  assert.equal(state.hardwareHud?.level, 76);

  // Stale timer expiry (seq 2) must not clear newer seq 3
  state = reduceTopPillState(state, { type: "EXPIRE_HARDWARE_HUD", seq: 2 });
  assert.equal(resolveTopPillMode(state), "hardwareHud");

  state = reduceTopPillState(state, { type: "EXPIRE_HARDWARE_HUD", seq: 3 });
  assert.equal(resolveTopPillMode(state), "idle");
});

test("computeTopPillMorphMetrics produces strictly numeric dimensions inside 476x276 canvas", () => {
  const idle = computeTopPillMorphMetrics({
    mode: "idle",
    idleWidth: 220,
    measuredExpandedHeight: 200,
    measuredNotifHeight: 92,
    measuredToastHeight: 86,
  });
  assert.deepEqual(idle, {
    width: 220,
    height: TOP_PILL_IDLE_HEIGHT,
    borderRadius: 17,
    borderTopLeftRadius: 17,
    borderTopRightRadius: 17,
    borderBottomLeftRadius: 17,
    borderBottomRightRadius: 17,
  });

  const hud = computeTopPillMorphMetrics({
    mode: "hardwareHud",
    idleWidth: 220,
    measuredExpandedHeight: 200,
    measuredNotifHeight: 92,
    measuredToastHeight: 86,
  });
  assert.deepEqual(hud, {
    width: TOP_PILL_HUD_WIDTH,
    height: TOP_PILL_HUD_HEIGHT,
    borderRadius: 24,
    borderTopLeftRadius: 24,
    borderTopRightRadius: 24,
    borderBottomLeftRadius: 24,
    borderBottomRightRadius: 24,
  });

  const pomo = computeTopPillMorphMetrics({
    mode: "pomodoroAlert",
    idleWidth: 220,
    measuredExpandedHeight: 200,
    measuredNotifHeight: 92,
    measuredToastHeight: 86,
  });
  assert.deepEqual(pomo, {
    width: TOP_PILL_POMODORO_ALERT_WIDTH,
    height: TOP_PILL_POMODORO_ALERT_HEIGHT,
    borderRadius: 24,
    borderTopLeftRadius: 24,
    borderTopRightRadius: 24,
    borderBottomLeftRadius: 24,
    borderBottomRightRadius: 24,
  });

  const expanded = computeTopPillMorphMetrics({
    mode: "manualExpanded",
    idleWidth: 220,
    measuredExpandedHeight: 320,
    measuredNotifHeight: 92,
    measuredToastHeight: 86,
  });
  assert.deepEqual(expanded, {
    width: TOP_PILL_EXPANDED_WIDTH,
    height: TOP_PILL_EXPANDED_MAX_HEIGHT,
    borderRadius: 28,
    borderTopLeftRadius: 28,
    borderTopRightRadius: 28,
    borderBottomLeftRadius: 28,
    borderBottomRightRadius: 28,
  });
  assert.ok(expanded.width < 476 && expanded.height < 276);
});

test("computeTopPillMorphMetrics keeps compact, default, and large presets strictly inside 476x276 across every mode", () => {
  const presets: ShellSizePreset[] = ["compact", "default", "large"];
  const modes: TopPillResolvedMode[] = [
    "idle",
    "dragDrop",
    "manualExpanded",
    "pomodoroAlert",
    "incomingNotification",
    "systemToast",
    "hardwareHud",
  ];
  const measuredHeights = [0, 80, 210, 420];

  for (const preset of presets) {
    const sizeMetrics = getTopPillSizeMetrics(preset);
    const maxIdleW = computeIdlePillWidth(600, false, preset);
    assert.ok(maxIdleW <= TOP_PILL_CANVAS_MAX_WIDTH);

    for (const mode of modes) {
      for (const measured of measuredHeights) {
        const metrics = computeTopPillMorphMetrics({
          mode,
          idleWidth: maxIdleW,
          measuredExpandedHeight: measured,
          measuredNotifHeight: measured,
          measuredToastHeight: measured,
          sizePreset: preset,
        });

        assert.equal(typeof metrics.width, "number");
        assert.equal(typeof metrics.height, "number");
        assert.equal(typeof metrics.borderRadius, "number");
        assert.ok(Number.isFinite(metrics.width) && metrics.width > 0);
        assert.ok(Number.isFinite(metrics.height) && metrics.height > 0);
        assert.ok(
          metrics.width <= TOP_PILL_CANVAS_MAX_WIDTH,
          `${preset}/${mode} width ${metrics.width} exceeded 476`,
        );
        assert.ok(
          metrics.height <= TOP_PILL_CANVAS_MAX_HEIGHT,
          `${preset}/${mode} height ${metrics.height} exceeded 276`,
        );

        // Verify hit-tested interactive rect (including padX=4, padTop=2, padBottom=6 & top=4) stays inside 476x276
        const left = (TOP_PILL_CANVAS_MAX_WIDTH - metrics.width) / 2;
        const hitRect = computeActivePillInteractiveRect({
          measuredRect: {
            left,
            top: 4,
            width: metrics.width,
            height: metrics.height,
          },
          viewportWidth: TOP_PILL_CANVAS_MAX_WIDTH,
          isExpanded: mode === "manualExpanded",
          expandedWidth: sizeMetrics.expandedWidth,
          expandedMinHeight: Math.max(sizeMetrics.expandedMinHeight, metrics.height),
          isDragHovering: mode === "dragDrop",
          dropZoneWidth: sizeMetrics.dropZoneWidth,
          dropZoneHeight: sizeMetrics.dropZoneHeight,
          minWidth: mode !== "idle" ? metrics.width : 0,
          minHeight: mode !== "idle" ? metrics.height : 0,
        });
        assert.ok(
          hitRect.x >= 0 && hitRect.x + hitRect.width <= TOP_PILL_CANVAS_MAX_WIDTH,
          `${preset}/${mode} hitRect width ${hitRect.x + hitRect.width} exceeded 476`,
        );
        assert.ok(
          hitRect.y >= 0 && hitRect.y + hitRect.height <= TOP_PILL_CANVAS_MAX_HEIGHT,
          `${preset}/${mode} hitRect height ${hitRect.y + hitRect.height} exceeded 276`,
        );
      }
    }
  }
});

test("reduceTopPillState suppresses banner/HUD expansion when notificationExpandEnabled=false or hardwareHudEnabled=false", () => {
  // hardwareHudEnabled=false keeps pill idle on volume & brightness keys
  const hudBlocked = reduceTopPillState(INITIAL_TOP_PILL_MACHINE_STATE, {
    type: "RECEIVE_HARDWARE_HUD",
    hud: { kind: "volume", level: 55, muted: false, seq: 1 },
    dockControlsOpen: false,
    hardwareHudEnabled: false,
  });
  assert.equal(resolveTopPillMode(hudBlocked), "idle");
  assert.equal(hudBlocked.hardwareHud, null);

  // notificationExpandEnabled=false keeps pill idle (or preserves active HUD) even when DND is off
  const notifBlockedFromIdle = reduceTopPillState(INITIAL_TOP_PILL_MACHINE_STATE, {
    type: "RECEIVE_INCOMING_NOTIFICATION",
    notification: makeNotification("n-no-expand"),
    pillDndEnabled: false,
    notificationExpandEnabled: false,
  });
  assert.equal(resolveTopPillMode(notifBlockedFromIdle), "idle");
  assert.equal(notifBlockedFromIdle.incomingNotification, null);

  const activeHud = reduceTopPillState(INITIAL_TOP_PILL_MACHINE_STATE, {
    type: "RECEIVE_HARDWARE_HUD",
    hud: { kind: "brightness", level: 72, muted: false, seq: 2 },
    dockControlsOpen: false,
    hardwareHudEnabled: true,
  });
  assert.equal(resolveTopPillMode(activeHud), "hardwareHud");

  const notifBlockedDuringHud = reduceTopPillState(activeHud, {
    type: "RECEIVE_INCOMING_NOTIFICATION",
    notification: makeNotification("n-no-expand-hud"),
    pillDndEnabled: false,
    notificationExpandEnabled: false,
  });
  assert.equal(resolveTopPillMode(notifBlockedDuringHud), "hardwareHud");
  assert.equal(notifBlockedDuringHud.incomingNotification, null);
});

test("HardwareHud shows mic mute confirmation even when dock Control Center is open", () => {
  const micMuted = reduceTopPillState(INITIAL_TOP_PILL_MACHINE_STATE, {
    type: "RECEIVE_HARDWARE_HUD",
    hud: { kind: "mic", level: 0, muted: true, seq: 5 },
    dockControlsOpen: true,
    hardwareHudEnabled: true,
  });
  assert.equal(resolveTopPillMode(micMuted), "hardwareHud");
  assert.equal(micMuted.hardwareHud?.kind, "mic");
  assert.equal(micMuted.hardwareHud?.muted, true);

  const micBlockedWhenDisabled = reduceTopPillState(INITIAL_TOP_PILL_MACHINE_STATE, {
    type: "RECEIVE_HARDWARE_HUD",
    hud: { kind: "mic", level: 100, muted: false, seq: 6 },
    dockControlsOpen: true,
    hardwareHudEnabled: false,
  });
  assert.equal(resolveTopPillMode(micBlockedWhenDisabled), "idle");
});

test("computeTopPillMorphMetrics and computeActivePillInteractiveRect support Notch per-corner radii, wing width cap, and y=0 flush hit-test", () => {
  const notchIdle = computeTopPillMorphMetrics({
    mode: "idle",
    idleWidth: 220,
    measuredExpandedHeight: 220,
    measuredNotifHeight: 96,
    measuredToastHeight: 92,
    shapeProfile: "squircle",
    layoutMode: "notch",
  });
  assert.equal(notchIdle.borderTopLeftRadius, 0);
  assert.equal(notchIdle.borderTopRightRadius, 0);
  assert.equal(notchIdle.borderBottomLeftRadius, 14);
  assert.equal(notchIdle.borderBottomRightRadius, 14);

  // Large expanded in Notch mode caps width to 436 so 20px left/right Bezier wings stay strictly inside 476px canvas.
  const notchLargeExpanded = computeTopPillMorphMetrics({
    mode: "manualExpanded",
    idleWidth: 240,
    measuredExpandedHeight: 240,
    measuredNotifHeight: 96,
    measuredToastHeight: 92,
    sizePreset: "large",
    shapeProfile: "sharp",
    layoutMode: "notch",
  });
  assert.equal(notchLargeExpanded.width, TOP_PILL_CANVAS_MAX_WIDTH - 40);
  assert.equal(notchLargeExpanded.borderTopLeftRadius, 0);
  assert.equal(notchLargeExpanded.borderTopRightRadius, 0);
  assert.equal(notchLargeExpanded.borderBottomLeftRadius, 8);
  assert.equal(notchLargeExpanded.borderBottomRightRadius, 8);

  // Notch idle width accommodates full content + extra horizontal chrome without clipping,
  // and keeps wingHeight (16) + bottomRadius <= idleHeight across all presets.
  for (const preset of ["compact", "default", "large"] as const) {
    const idleW = computeIdlePillWidth(310, false, preset, "notch");
    assert.ok(
      idleW >= 310 + getTopPillSizeMetrics(preset).idleHorizontalChrome + 8,
      `${preset} notch idle width ${idleW} too tight for 310px content`,
    );
    const morph = computeTopPillMorphMetrics({
      mode: "idle",
      idleWidth: idleW,
      measuredExpandedHeight: 220,
      measuredNotifHeight: 96,
      measuredToastHeight: 92,
      sizePreset: preset,
      shapeProfile: "pill",
      layoutMode: "notch",
    });
    assert.equal(morph.width, idleW);
    assert.ok(morph.width + 40 <= TOP_PILL_CANVAS_MAX_WIDTH);
    assert.ok(
      16 + morph.borderBottomLeftRadius <= morph.height,
      `${preset} notch bottom radius ${morph.borderBottomLeftRadius} + 16px wing exceeded height ${morph.height}`,
    );
  }

  // Notch hit-test rect starts flush at y=0 (Fitts's Law zero top dead-zone).
  const notchHitRect = computeActivePillInteractiveRect({
    measuredRect: { left: 128, top: 0, width: 220, height: 40 },
    viewportWidth: TOP_PILL_CANVAS_MAX_WIDTH,
    isExpanded: false,
    expandedWidth: 454,
    expandedMinHeight: 210,
    isDragHovering: false,
    dropZoneWidth: 348,
    dropZoneHeight: 96,
    layoutMode: "notch",
  });
  assert.equal(notchHitRect.y, 0);
  assert.ok(notchHitRect.height >= 40);
});

test("getTopPillSizeMetrics applies calibrated presets, manual scaling, and idleHeight >= 24 safety floor", () => {
  assert.equal(getTopPillSizeMetrics("compact").idleHeight, 28);
  assert.equal(getTopPillSizeMetrics("compact").idleRadius, 14);
  assert.equal(getTopPillSizeMetrics("compact").idleHorizontalChrome, 20);
  assert.equal(getTopPillSizeMetrics("default").idleHeight, 34);
  assert.equal(getTopPillSizeMetrics("default").idleRadius, 17);
  assert.equal(getTopPillSizeMetrics("default").idleHorizontalChrome, 24);
  assert.equal(getTopPillSizeMetrics("large").idleHeight, 40);
  assert.equal(getTopPillSizeMetrics("large").idleRadius, 20);
  assert.equal(getTopPillSizeMetrics("large").idleHorizontalChrome, 28);

  const minScaled = getTopPillSizeMetrics("compact", 75);
  assert.equal(minScaled.idleHeight, 24);
  assert.equal(minScaled.idleRadius, 12);
  assert.deepEqual(getTopPillSizeMetrics("compact", 40), minScaled);

  const maxScaled = getTopPillSizeMetrics("large", 115);
  assert.equal(maxScaled.idleHeight, 46);
  assert.equal(maxScaled.idleRadius, 23);
  assert.deepEqual(getTopPillSizeMetrics("large", 160), maxScaled);

  const scaledMorph = computeTopPillMorphMetrics({
    mode: "idle",
    idleWidth: 200,
    measuredExpandedHeight: 220,
    measuredNotifHeight: 96,
    measuredToastHeight: 92,
    sizePreset: "large",
    scalePercent: 115,
  });
  assert.equal(scaledMorph.height, 46);
  assert.equal(scaledMorph.borderRadius, 23);
});

test("buildEdgeConcaveWingPaths generates tangent-continuous cubic Bezier flare paths for all four edge orientations", () => {
  for (const pos of ["top-left", "top-right", "bottom-left", "bottom-right"] as const) {
    const { fillPath, strokePath } = buildEdgeConcaveWingPaths(pos, 20, 16);
    assert.ok(fillPath.includes(" C "), `${pos} fillPath must use cubic Bezier C`);
    assert.ok(strokePath.includes(" C "), `${pos} strokePath must use cubic Bezier C`);
    assert.ok(!fillPath.includes(" A "), `${pos} fillPath must not use sharp quarter-circle arc`);
    assert.ok(strokePath.includes(".5"), `${pos} strokePath must be sub-pixel aligned`);
  }
});

test("computeTopPillMorphMetrics locks idle height and radius to forcedIdleHeightPx for unified top-split row", () => {
  const unifiedCompact = computeTopPillMorphMetrics({
    mode: "idle",
    idleWidth: 204,
    measuredExpandedHeight: 220,
    measuredNotifHeight: 96,
    measuredToastHeight: 92,
    sizePreset: "compact",
    scalePercent: 100,
    shapeProfile: "pill",
    layoutMode: "floating",
    forcedIdleHeightPx: 34,
  });
  assert.equal(unifiedCompact.height, 34);
  assert.equal(unifiedCompact.borderRadius, 17);
  assert.equal(unifiedCompact.borderTopLeftRadius, 17);

  const unifiedDefault = computeTopPillMorphMetrics({
    mode: "idle",
    idleWidth: 210,
    measuredExpandedHeight: 220,
    measuredNotifHeight: 96,
    measuredToastHeight: 92,
    sizePreset: "default",
    scalePercent: 100,
    shapeProfile: "pill",
    layoutMode: "notch",
    forcedIdleHeightPx: 38,
  });
  // Embedded top-split disables notch flat top corners when forcedIdleHeightPx is used in floating layout
  assert.equal(unifiedDefault.height, 38);
  assert.equal(unifiedDefault.borderRadius, 19);
});

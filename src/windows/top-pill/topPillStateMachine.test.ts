import assert from "node:assert/strict";
import test from "node:test";
import type { ShellNotification } from "../../types/ipc.ts";
import {
  INITIAL_TOP_PILL_MACHINE_STATE,
  TOP_PILL_EXPANDED_MAX_HEIGHT,
  TOP_PILL_EXPANDED_WIDTH,
  TOP_PILL_HUD_HEIGHT,
  TOP_PILL_HUD_WIDTH,
  TOP_PILL_IDLE_HEIGHT,
  TOP_PILL_POMODORO_ALERT_HEIGHT,
  TOP_PILL_POMODORO_ALERT_WIDTH,
  computeTopPillMorphMetrics,
  reduceTopPillState,
  resolveTopPillMode,
  shouldAutoOpenOnIdleHover,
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
  assert.deepEqual(idle, { width: 220, height: TOP_PILL_IDLE_HEIGHT, borderRadius: 18 });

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
    borderRadius: 22,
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
  });
  assert.ok(expanded.width < 476 && expanded.height < 276);
});

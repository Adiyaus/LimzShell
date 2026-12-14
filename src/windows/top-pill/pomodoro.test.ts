import assert from "node:assert/strict";
import test from "node:test";
import {
  POMODORO_PRESETS,
  clampCustomMinutes,
  computeProgressRatio,
  computeRemainingFromEnd,
  formatDurationSecs,
  getPomodoroChimeGainMultiplier,
  resolveNextPomodoroSession,
} from "./pomodoro.ts";

test("POMODORO_PRESETS exposes standard 25m / 5m / 15m presets", () => {
  assert.equal(POMODORO_PRESETS.focus.minutes, 25);
  assert.equal(POMODORO_PRESETS.shortBreak.minutes, 5);
  assert.equal(POMODORO_PRESETS.longBreak.minutes, 15);
});

test("formatDurationSecs formats MM:SS cleanly and handles invalid values", () => {
  assert.equal(formatDurationSecs(1500), "25:00");
  assert.equal(formatDurationSecs(65), "01:05");
  assert.equal(formatDurationSecs(0), "00:00");
  assert.equal(formatDurationSecs(-5), "00:00");
  assert.equal(formatDurationSecs(Number.NaN), "00:00");
});

test("clampCustomMinutes validates and bounds custom minute entries", () => {
  assert.equal(clampCustomMinutes("45"), 45);
  assert.equal(clampCustomMinutes("0"), 1);
  assert.equal(clampCustomMinutes("-10"), 1);
  assert.equal(clampCustomMinutes("999"), 180);
  assert.equal(clampCustomMinutes("12.8"), 13);
  assert.equal(clampCustomMinutes(""), null);
  assert.equal(clampCustomMinutes("abc"), null);
});

test("computeProgressRatio and computeRemainingFromEnd track countdown accuracy", () => {
  assert.equal(computeProgressRatio(1500, 1500), 0);
  assert.equal(computeProgressRatio(750, 1500), 0.5);
  assert.equal(computeProgressRatio(0, 1500), 1);
  assert.equal(computeProgressRatio(0, 0), 0);

  assert.equal(computeRemainingFromEnd(10_500, 10_000), 1);
  assert.equal(computeRemainingFromEnd(10_000, 10_000), 0);
  assert.equal(computeRemainingFromEnd(9_000, 10_000), 0);
});

test("resolveNextPomodoroSession transitions cleanly between focus and break phases", () => {
  assert.deepEqual(resolveNextPomodoroSession("focus", 1), {
    nextPhase: "shortBreak",
    minutes: 5,
    actionLabel: "Start Break",
  });
  assert.deepEqual(resolveNextPomodoroSession("focus", 4), {
    nextPhase: "longBreak",
    minutes: 15,
    actionLabel: "Start Break",
  });
  assert.deepEqual(resolveNextPomodoroSession("shortBreak", 2), {
    nextPhase: "focus",
    minutes: 25,
    actionLabel: "Start Focus",
  });
  assert.deepEqual(resolveNextPomodoroSession("longBreak", 4), {
    nextPhase: "focus",
    minutes: 25,
    actionLabel: "Start Focus",
  });
});

test("getPomodoroChimeGainMultiplier maps low, medium, and high volume presets", () => {
  const low = getPomodoroChimeGainMultiplier("low");
  const med = getPomodoroChimeGainMultiplier("medium");
  const high = getPomodoroChimeGainMultiplier("high");
  assert.ok(low > 0 && low < med);
  assert.equal(med, 1.0);
  assert.ok(high > med && high <= 2.0);
});

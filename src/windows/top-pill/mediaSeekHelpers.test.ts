import assert from "node:assert/strict";
import test from "node:test";
import {
  clampSeekMs,
  computeSeekProgressRatio,
  isMediaSeekable,
  pointerClientXToSeekMs,
  stepSeekMsByKey,
} from "./mediaSeekHelpers.ts";

test("isMediaSeekable returns true only when session is active, canSeek is true, and durationMs > 0", () => {
  assert.equal(isMediaSeekable({ hasSession: true, canSeek: true, durationMs: 180_000 }), true);
  assert.equal(isMediaSeekable({ hasSession: false, canSeek: true, durationMs: 180_000 }), false);
  assert.equal(isMediaSeekable({ hasSession: true, canSeek: false, durationMs: 180_000 }), false);
  assert.equal(isMediaSeekable({ hasSession: true, canSeek: true, durationMs: 0 }), false);
  assert.equal(isMediaSeekable({ hasSession: true, canSeek: true, durationMs: -5 }), false);
});

test("clampSeekMs clamps to [0, durationMs] and handles non-finite or zero duration", () => {
  assert.equal(clampSeekMs(30_000, 180_000), 30_000);
  assert.equal(clampSeekMs(-500, 180_000), 0);
  assert.equal(clampSeekMs(999_000, 180_000), 180_000);
  assert.equal(clampSeekMs(Number.NaN, 180_000), 0);
  assert.equal(clampSeekMs(15_000, 0), 0);
});

test("pointerClientXToSeekMs maps pointer X inside bar rect and clamps edges", () => {
  assert.equal(pointerClientXToSeekMs(150, 100, 200, 100_000), 25_000);
  assert.equal(pointerClientXToSeekMs(50, 100, 200, 100_000), 0);
  assert.equal(pointerClientXToSeekMs(400, 100, 200, 100_000), 100_000);
  assert.equal(pointerClientXToSeekMs(150, 100, 0, 100_000), 0);
});

test("stepSeekMsByKey handles ArrowLeft/ArrowRight (+/-5s), Home, End, and ignores others", () => {
  assert.equal(stepSeekMsByKey("ArrowRight", 10_000, 60_000), 15_000);
  assert.equal(stepSeekMsByKey("ArrowLeft", 10_000, 60_000), 5_000);
  assert.equal(stepSeekMsByKey("ArrowLeft", 2_000, 60_000), 0);
  assert.equal(stepSeekMsByKey("ArrowRight", 58_000, 60_000), 60_000);
  assert.equal(stepSeekMsByKey("Home", 30_000, 60_000), 0);
  assert.equal(stepSeekMsByKey("End", 30_000, 60_000), 60_000);
  assert.equal(stepSeekMsByKey("Enter", 30_000, 60_000), null);
});

test("computeSeekProgressRatio returns clamped [0, 1] ratio", () => {
  assert.equal(computeSeekProgressRatio(45_000, 180_000), 0.25);
  assert.equal(computeSeekProgressRatio(0, 180_000), 0);
  assert.equal(computeSeekProgressRatio(200_000, 180_000), 1);
  assert.equal(computeSeekProgressRatio(10_000, 0), 0);
});

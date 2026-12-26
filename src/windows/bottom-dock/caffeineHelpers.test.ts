import assert from "node:assert/strict";
import test from "node:test";
import { CAFFEINE_PRESET_OPTIONS, formatCaffeineCountdown } from "./caffeineHelpers.ts";

test("CAFFEINE_PRESET_OPTIONS exposes Off, 30m, 1h, 2h, and Indefinite in order", () => {
  assert.deepEqual(
    CAFFEINE_PRESET_OPTIONS.map((opt) => opt.value),
    ["off", "m30", "h1", "h2", "indefinite"],
  );
  assert.deepEqual(
    CAFFEINE_PRESET_OPTIONS.map((opt) => opt.label),
    ["Off", "30m", "1h", "2h", "∞"],
  );
});

test("formatCaffeineCountdown formats timed, indefinite, expired, and off states cleanly", () => {
  const now = 1_700_000_000_000;
  assert.equal(
    formatCaffeineCountdown({ active: false, preset: "off", expiresAtMs: null }, now),
    null,
  );
  assert.equal(
    formatCaffeineCountdown({ active: true, preset: "indefinite", expiresAtMs: null }, now),
    "∞",
  );
  assert.equal(
    formatCaffeineCountdown(
      { active: true, preset: "m30", expiresAtMs: now + 29 * 60_000 + 30_000 },
      now,
    ),
    "30m",
  );
  assert.equal(
    formatCaffeineCountdown({ active: true, preset: "h2", expiresAtMs: now + 75 * 60_000 }, now),
    "1h 15m",
  );
  assert.equal(
    formatCaffeineCountdown({ active: true, preset: "m30", expiresAtMs: now + 25_000 }, now),
    "<1m",
  );
  assert.equal(
    formatCaffeineCountdown({ active: true, preset: "m30", expiresAtMs: now - 1000 }, now),
    null,
  );
});

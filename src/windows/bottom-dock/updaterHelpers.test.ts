import test from "node:test";
import assert from "node:assert/strict";
import {
  clampUpdatePercent,
  describeUpdateProgress,
  formatReleaseDate,
  formatVersionTag,
  summarizeReleaseNotes,
} from "./updaterHelpers.ts";

test("clampUpdatePercent clamps out-of-range values and handles nullish", () => {
  assert.equal(clampUpdatePercent(null), null);
  assert.equal(clampUpdatePercent(undefined), null);
  assert.equal(clampUpdatePercent(Number.NaN), null);
  assert.equal(clampUpdatePercent(-12), 0);
  assert.equal(clampUpdatePercent(0), 0);
  assert.equal(clampUpdatePercent(42.6), 43);
  assert.equal(clampUpdatePercent(100), 100);
  assert.equal(clampUpdatePercent(180), 100);
});

test("formatVersionTag normalizes leading v prefix and falls back cleanly", () => {
  assert.equal(formatVersionTag("1.4.0"), "v1.4.0");
  assert.equal(formatVersionTag("v1.4.0"), "v1.4.0");
  assert.equal(formatVersionTag("  V2.0.1 "), "v2.0.1");
  assert.equal(formatVersionTag("", "1.4.0"), "v1.4.0");
  assert.equal(formatVersionTag(null, "1.4.0"), "v1.4.0");
});

test("formatReleaseDate parses valid ISO timestamps and ignores invalid dates", () => {
  assert.equal(formatReleaseDate(null), null);
  assert.equal(formatReleaseDate(""), null);
  assert.equal(formatReleaseDate("not-a-date"), null);

  const formatted = formatReleaseDate("2026-12-21T06:00:00Z");
  assert.ok(formatted !== null && formatted.includes("2026"));
});

test("summarizeReleaseNotes strips extra whitespace and truncates cleanly", () => {
  assert.equal(summarizeReleaseNotes(null), null);
  assert.equal(summarizeReleaseNotes("   \n\t  "), null);
  assert.equal(
    summarizeReleaseNotes("  Added auto-updater.\n\nImproved stability.  "),
    "Added auto-updater. Improved stability.",
  );

  const longText = "a".repeat(220);
  const summary = summarizeReleaseNotes(longText, 80);
  assert.ok(summary !== null);
  assert.ok(summary.length <= 80);
  assert.ok(summary.endsWith("..."));
});

test("describeUpdateProgress formats stage messages clearly", () => {
  assert.equal(describeUpdateProgress(null), "Preparing update...");
  assert.equal(
    describeUpdateProgress({
      stage: "downloading",
      downloadedBytes: 512,
      totalBytes: 1024,
      percent: 50,
      message: null,
    }),
    "Downloading update... 50%",
  );
  assert.equal(
    describeUpdateProgress({
      stage: "downloading",
      downloadedBytes: 512,
      totalBytes: null,
      percent: null,
      message: null,
    }),
    "Downloading update...",
  );
  assert.equal(
    describeUpdateProgress({
      stage: "verifying",
      downloadedBytes: 1024,
      totalBytes: 1024,
      percent: 100,
      message: null,
    }),
    "Verifying signature...",
  );
  assert.equal(
    describeUpdateProgress({
      stage: "installing",
      downloadedBytes: 1024,
      totalBytes: 1024,
      percent: 100,
      message: null,
    }),
    "Installing update and restarting...",
  );
  assert.equal(
    describeUpdateProgress({
      stage: "error",
      downloadedBytes: 0,
      totalBytes: null,
      percent: null,
      message: "Network offline",
    }),
    "Network offline",
  );
});

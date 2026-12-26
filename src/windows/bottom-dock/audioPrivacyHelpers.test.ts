import assert from "node:assert/strict";
import test from "node:test";
import type {
  AudioSessionVolume,
  MicrophoneStatus,
  PrivacyIndicatorState,
} from "../../types/ipc.ts";
import {
  formatActivePrivacySummary,
  formatMicStatusLabel,
  formatPrivacyTooltip,
  mergePolledAudioSessions,
  type OptimisticSessionOverride,
} from "./audioPrivacyHelpers.ts";

function makeSession(overrides: Partial<AudioSessionVolume>): AudioSessionVolume {
  return {
    sessionId: "spotify",
    pid: 1234,
    appKey: "spotify",
    name: "Spotify",
    iconBase64: null,
    volumePercent: 60,
    isMuted: false,
    isSystemSounds: false,
    ...overrides,
  };
}

test("mergePolledAudioSessions preserves recent optimistic slider edits and expires stale ones", () => {
  const polled = [
    makeSession({ sessionId: "spotify", volumePercent: 60, isMuted: false }),
    makeSession({
      sessionId: "discord",
      appKey: "discord",
      name: "Discord",
      volumePercent: 80,
      isMuted: false,
    }),
  ];
  const now = 10_000;
  const overrides: Record<string, OptimisticSessionOverride> = {
    spotify: { volumePercent: 35, isMuted: false, updatedAtMs: now - 400 },
    discord: { volumePercent: 20, isMuted: true, updatedAtMs: now - 2_000 },
  };

  const merged = mergePolledAudioSessions(polled, overrides, now, 1200);
  assert.equal(merged[0]?.volumePercent, 35);
  assert.equal(merged[0]?.isMuted, false);
  // Expired override (> 1200ms) yields to fresh polled value
  assert.equal(merged[1]?.volumePercent, 80);
  assert.equal(merged[1]?.isMuted, false);
});

test("formatPrivacyTooltip describes active camera, mic, and muted mic apps cleanly", () => {
  const idle: PrivacyIndicatorState = {
    micActive: false,
    cameraActive: false,
    micApps: [],
    cameraApps: [],
    micMuted: false,
  };
  assert.equal(formatPrivacyTooltip(idle), "");

  assert.equal(
    formatPrivacyTooltip({
      micActive: true,
      cameraActive: true,
      micApps: ["Discord"],
      cameraApps: ["OBS"],
      micMuted: false,
    }),
    "Camera: OBS · Mic: Discord",
  );

  assert.equal(
    formatPrivacyTooltip({
      micActive: true,
      cameraActive: false,
      micApps: ["Discord", "Chrome"],
      cameraApps: [],
      micMuted: true,
    }),
    "Mic (Muted): Discord, Chrome",
  );
});

test("formatActivePrivacySummary returns null when idle and compact summary when active", () => {
  assert.equal(
    formatActivePrivacySummary({
      micActive: false,
      cameraActive: false,
      micApps: [],
      cameraApps: [],
      micMuted: false,
    }),
    null,
  );
  assert.equal(
    formatActivePrivacySummary({
      micActive: false,
      cameraActive: true,
      micApps: [],
      cameraApps: ["Windows Camera"],
      micMuted: false,
    }),
    "Camera: Windows Camera",
  );
});

test("formatMicStatusLabel formats unavailable, muted, and live mic states", () => {
  const unavailable: MicrophoneStatus = { available: false, muted: false, deviceName: null };
  const muted: MicrophoneStatus = { available: true, muted: true, deviceName: "Blue Yeti" };
  const live: MicrophoneStatus = { available: true, muted: false, deviceName: "Blue Yeti" };

  assert.equal(formatMicStatusLabel(unavailable), "No Mic");
  assert.equal(formatMicStatusLabel(muted), "Muted");
  assert.equal(formatMicStatusLabel(live), "Live");
});

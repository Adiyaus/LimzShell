import assert from "node:assert/strict";
import test from "node:test";
import type { BatteryDevice } from "../../types/ipc.ts";
import {
  createEmergencyRestoreToast,
  detectBatteryToastEvent,
  formatBytes,
  formatEtaMinutes,
  getBatteryColorClass,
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
  const laptop = makeDevice({ id: "laptop-primary", name: "This PC", source: "laptop", percentage: 75 });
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
  const prev = [makeDevice({ id: "laptop-primary", source: "laptop", percentage: 21, isCharging: false })];
  const nextLow = [makeDevice({ id: "laptop-primary", source: "laptop", percentage: 20, isCharging: false })];
  const nextCharging = [makeDevice({ id: "laptop-primary", source: "laptop", percentage: 18, isCharging: true })];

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
  assert.equal(
    createEmergencyRestoreToast("Custom Restore").title,
    "Custom Restore",
  );
});

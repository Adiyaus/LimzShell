import assert from "node:assert/strict";
import test from "node:test";
import type { PinnedAppConfig, RunningApp } from "../../types/ipc.ts";
import {
  buildDockItems,
  formatUptime,
  mapWeatherCode,
  togglePinnedApp,
} from "./dockHelpers.ts";

function makeRunning(overrides: Partial<RunningApp>): RunningApp {
  return {
    hwnd: 100,
    title: "App Window",
    processName: "app.exe",
    executablePath: "C:\\app.exe",
    iconBase64: null,
    isMinimized: false,
    isFocused: false,
    appKey: "app",
    ...overrides,
  };
}

test("buildDockItems merges running windows into pinned slots and separates unpinned running apps", () => {
  const pinned: PinnedAppConfig[] = [
    { id: "pin-exp", appKey: "explorer", name: "Explorer", launchPath: "explorer.exe" },
    { id: "pin-note", appKey: "notepad", name: "Notepad", launchPath: "notepad.exe" },
  ];
  const running: RunningApp[] = [
    makeRunning({ hwnd: 1, appKey: "explorer", title: "Documents", isFocused: true }),
    makeRunning({ hwnd: 2, appKey: "code", title: "LimzShell - VS Code", processName: "Code.exe" }),
  ];

  const { pinnedItems, runningUnpinnedItems } = buildDockItems(pinned, running);
  assert.equal(pinnedItems.length, 2);
  assert.equal(pinnedItems[0].isRunning, true);
  assert.equal(pinnedItems[0].isFocused, true);
  assert.equal(pinnedItems[0].hwnd, 1);
  assert.equal(pinnedItems[1].isRunning, false);
  assert.equal(pinnedItems[1].hwnd, null);

  assert.equal(runningUnpinnedItems.length, 1);
  assert.equal(runningUnpinnedItems[0].appKey, "code");
  assert.equal(runningUnpinnedItems[0].hwnd, 2);
});

test("togglePinnedApp adds or removes pinned entries by appKey", () => {
  const initial: PinnedAppConfig[] = [
    { id: "pin-exp", appKey: "explorer", name: "Explorer", launchPath: "explorer.exe" },
  ];
  const codePin: PinnedAppConfig = {
    id: "pin-code",
    appKey: "code",
    name: "VS Code",
    launchPath: "C:\\Code.exe",
  };

  const added = togglePinnedApp(initial, codePin);
  assert.equal(added.length, 2);
  assert.equal(added[1].appKey, "code");

  const removed = togglePinnedApp(added, codePin);
  assert.equal(removed.length, 1);
  assert.equal(removed[0].appKey, "explorer");
});

test("mapWeatherCode maps WMO codes to readable conditions", () => {
  assert.deepEqual(mapWeatherCode(0, true), { label: "Clear", iconKind: "sun" });
  assert.deepEqual(mapWeatherCode(0, false), { label: "Clear", iconKind: "moon" });
  assert.deepEqual(mapWeatherCode(63, true), { label: "Rain", iconKind: "rain" });
  assert.deepEqual(mapWeatherCode(95, true), { label: "Storm", iconKind: "storm" });
});

test("formatUptime formats seconds into compact hours/days", () => {
  assert.equal(formatUptime(45), "0m");
  assert.equal(formatUptime(3900), "1h 5m");
  assert.equal(formatUptime(90000), "1d 1h");
});

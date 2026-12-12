import assert from "node:assert/strict";
import test from "node:test";
import type { PinnedAppConfig, RunningApp } from "../../types/ipc.ts";
import {
  buildDockItems,
  clampPreviewOffsetX,
  collectPreviewHwnds,
  computeHoverPreviewInteractiveRects,
  computeLayoutViewportShift,
  computePreviewCardWidth,
  describeMaximizedBehavior,
  formatUptime,
  isDefaultOrEmptyPins,
  MAXIMIZED_BEHAVIOR_OPTIONS,
  mapWeatherCode,
  mergeSyncedWindowsPins,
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

test("isDefaultOrEmptyPins detects first-run empty or default pin sets", () => {
  assert.equal(isDefaultOrEmptyPins([], true), true);
  assert.equal(
    isDefaultOrEmptyPins(
      [{ id: "custom", appKey: "code", name: "Code", launchPath: "C:\\Code.exe" }],
      false,
    ),
    true,
  );
  assert.equal(
    isDefaultOrEmptyPins(
      [{ id: "custom", appKey: "code", name: "Code", launchPath: "C:\\Code.exe" }],
      true,
    ),
    false,
  );
});

test("mergeSyncedWindowsPins replaces defaults on first run and preserves custom pins on manual sync", () => {
  const custom: PinnedAppConfig[] = [
    { id: "pin-custom", appKey: "obsidian", name: "Obsidian", launchPath: "C:\\Obsidian.exe" },
    { id: "pin-code", appKey: "code", name: "VS Code", launchPath: "C:\\Code.exe" },
  ];
  const windowsPins: PinnedAppConfig[] = [
    { id: "win-code", appKey: "code", name: "Visual Studio Code", launchPath: "C:\\Code.exe" },
    { id: "win-chrome", appKey: "chrome", name: "Google Chrome", launchPath: "C:\\chrome.exe" },
  ];

  // First run replaces defaults with Windows pins
  const initial = mergeSyncedWindowsPins(custom, windowsPins, true);
  assert.equal(initial.length, 2);
  assert.equal(initial[0].appKey, "code");
  assert.equal(initial[1].appKey, "chrome");

  // Manual sync keeps existing custom pins and appends only missing Windows pins
  const synced = mergeSyncedWindowsPins(custom, windowsPins, false);
  assert.equal(synced.length, 3);
  assert.equal(synced[0].appKey, "obsidian");
  assert.equal(synced[1].appKey, "code");
  assert.equal(synced[2].appKey, "chrome");

  // Empty Windows pin list never wipes existing pins
  const unchanged = mergeSyncedWindowsPins(custom, [], true);
  assert.equal(unchanged.length, 2);
});

test("buildDockItems attaches matched running windows list for multi-window previews", () => {
  const pinned: PinnedAppConfig[] = [
    { id: "pin-chrome", appKey: "chrome", name: "Chrome", launchPath: "chrome.exe" },
  ];
  const running: RunningApp[] = [
    makeRunning({ hwnd: 10, appKey: "chrome", title: "Docs", isMinimized: true }),
    makeRunning({ hwnd: 11, appKey: "chrome", title: "GitHub", isFocused: true }),
  ];

  const { pinnedItems } = buildDockItems(pinned, running);
  assert.equal(pinnedItems[0].windows.length, 2);
  assert.equal(pinnedItems[0].windows[0].hwnd, 11);
  assert.equal(pinnedItems[0].windows[1].hwnd, 10);
});

test("clampPreviewOffsetX centers card over icon and clamps within container bounds", () => {
  assert.equal(computePreviewCardWidth(1), 248);
  assert.equal(computePreviewCardWidth(2), 416);
  assert.equal(computePreviewCardWidth(6), 840);

  assert.equal(clampPreviewOffsetX(300, 248, 700), 176);
  assert.equal(clampPreviewOffsetX(40, 248, 700), 4);
  assert.equal(clampPreviewOffsetX(690, 248, 700), 448);
  assert.equal(clampPreviewOffsetX(190, 416, 380), -18);
});

test("collectPreviewHwnds deduplicates and caps active window handles", () => {
  const item = {
    key: "pin:chrome",
    appKey: "chrome",
    name: "Chrome",
    launchPath: "chrome.exe",
    hwnd: 11,
    iconBase64: null,
    isPinned: true,
    isRunning: true,
    isFocused: true,
    isMinimized: false,
    windowCount: 5,
    windows: [
      makeRunning({ hwnd: 11 }),
      makeRunning({ hwnd: 11 }),
      makeRunning({ hwnd: 12 }),
      makeRunning({ hwnd: 13 }),
      makeRunning({ hwnd: 14 }),
      makeRunning({ hwnd: 15 }),
    ],
  };
  assert.deepEqual(collectPreviewHwnds(item), [11, 12, 13, 14]);
});

test("computeLayoutViewportShift aligns coordinates across window height/width transitions", () => {
  assert.deepEqual(computeLayoutViewportShift(640, 120, 640, 280), {
    shiftX: 0,
    shiftY: 160,
  });
  assert.deepEqual(computeLayoutViewportShift(640, 280, 880, 280), {
    shiftX: 120,
    shiftY: 0,
  });
  // Sub-pixel DPI rounding jitter stays 0
  assert.deepEqual(computeLayoutViewportShift(640.8, 280, 640, 280), {
    shiftX: 0,
    shiftY: 0,
  });
});

test("computeHoverPreviewInteractiveRects includes target destination and hover bridge", () => {
  const rects = computeHoverPreviewInteractiveRects({
    rowRect: { left: 16, top: 64, right: 656, bottom: 112, width: 640, height: 48 },
    centerRect: { left: 180, top: 64, right: 480, bottom: 112, width: 300, height: 48 },
    previewRect: { left: 200, top: -110, right: 448, bottom: 64, width: 248, height: 174 },
    anchorCenterX: 430,
    windowCount: 1,
    shiftX: 0,
    shiftY: 160,
  });
  assert.equal(rects.length, 3);
  // Target card rect sits in the 280px-tall viewport (positive y, shifted by +160)
  assert.ok(rects[0].y > 0);
  // Bridge spans vertically across the seam between centerRect top (224) and card bottom
  const bridge = rects[2];
  assert.ok(bridge.y < 224 && bridge.y + bridge.height > 224);
});

test("MAXIMIZED_BEHAVIOR_OPTIONS exposes the three shell dock modes with hints", () => {
  assert.deepEqual(
    MAXIMIZED_BEHAVIOR_OPTIONS.map((opt) => opt.value),
    ["autohide", "workarea", "float"],
  );
  assert.ok(describeMaximizedBehavior("autohide").toLowerCase().includes("bottom"));
  assert.ok(describeMaximizedBehavior("workarea").toLowerCase().includes("above"));
  assert.ok(describeMaximizedBehavior("float").toLowerCase().includes("float"));
});

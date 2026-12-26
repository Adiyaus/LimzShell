import assert from "node:assert/strict";
import test from "node:test";
import {
  DEFAULT_SHELL_CUSTOMIZATION_CONFIG,
  SHELL_CUSTOMIZATION_STORAGE_KEY,
  applyShellAppearanceToDocument,
  isDefaultShellCustomization,
  loadShellCustomizationFromStorage,
  normalizeShellCustomizationConfig,
  resetShellCustomizationToDefaults,
  resolveShellSpringPresets,
  saveShellCustomizationToStorage,
} from "../../stores/shellCustomization.ts";
import type {
  InstalledApp,
  PinnedAppConfig,
  RunningApp,
  ShellSizePreset,
} from "../../types/ipc.ts";
import {
  BOTTOM_DOCK_CANVAS_MAX_HEIGHT,
  BOTTOM_DOCK_CANVAS_MAX_WIDTH,
  buildDockItems,
  clampPreviewOffsetX,
  collectPreviewHwnds,
  computeAppMemoryBarRatio,
  computeAppMemoryPercent,
  computeBottomDockHitTestRects,
  computeBottomDockVisibility,
  computeDragTargetIndex,
  computeIslandTargetMetrics,
  computePreviewCardWidth,
  derivePinFromInstalledApp,
  describeMaximizedBehavior,
  extractUpcomingHourlyWeather,
  formatMemoryMb,
  formatNotificationRelativeTime,
  formatUptime,
  getBottomDockSizeMetrics,
  ISLAND_EXPANDED_RADIUS,
  ISLAND_IDLE_HEIGHT,
  ISLAND_IDLE_RADIUS,
  isDefaultOrEmptyPins,
  MAXIMIZED_BEHAVIOR_OPTIONS,
  mapWeatherCode,
  mergeSyncedWindowsPins,
  movePinnedAppLeft,
  movePinnedAppRight,
  normalizePinnedApps,
  PINNED_APPS_STORAGE_KEY,
  parseGeoJsLocation,
  parseIpWhoLocation,
  parseOpenMeteoGeocodingResult,
  reorderPinnedApps,
  toggleInstalledAppPin,
  togglePinnedApp,
  type CenterIslandMode,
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

test("MAXIMIZED_BEHAVIOR_OPTIONS exposes the three shell dock modes with hints", () => {
  assert.deepEqual(
    MAXIMIZED_BEHAVIOR_OPTIONS.map((opt) => opt.value),
    ["autohide", "workarea", "float"],
  );
  assert.ok(describeMaximizedBehavior("autohide").toLowerCase().includes("bottom"));
  assert.ok(describeMaximizedBehavior("workarea").toLowerCase().includes("above"));
  assert.ok(describeMaximizedBehavior("float").toLowerCase().includes("float"));
});

test("formatMemoryMb and memory ratio helpers format MB/GB cleanly", () => {
  assert.equal(formatMemoryMb(480), "480 MB");
  assert.equal(formatMemoryMb(1024), "1.0 GB");
  assert.equal(formatMemoryMb(2560), "2.5 GB");
  assert.equal(computeAppMemoryPercent(1600, 16000), 10);
  assert.equal(computeAppMemoryBarRatio(500, 2000), 0.25);
});

test("parseIpWhoLocation and parseGeoJsLocation parse valid coordinates and reject invalid payloads", () => {
  assert.deepEqual(
    parseIpWhoLocation({
      success: true,
      city: "Jakarta",
      region: "Jakarta",
      latitude: -6.2088,
      longitude: 106.8456,
    }),
    { city: "Jakarta", latitude: -6.2088, longitude: 106.8456 },
  );
  assert.equal(parseIpWhoLocation({ success: false, city: "X", latitude: 0, longitude: 0 }), null);

  assert.deepEqual(
    parseGeoJsLocation({
      city: "Banjarmasin",
      region: "South Kalimantan",
      latitude: "-3.2844",
      longitude: "114.5631",
    }),
    { city: "Banjarmasin", latitude: -3.2844, longitude: 114.5631 },
  );
  assert.equal(parseGeoJsLocation({ city: "", latitude: "nan", longitude: "114" }), null);

  assert.deepEqual(
    parseOpenMeteoGeocodingResult({
      results: [{ name: "Bandung", admin1: "West Java", latitude: -6.9222, longitude: 107.6069 }],
    }),
    { city: "Bandung", latitude: -6.9222, longitude: 107.6069, source: "manual" },
  );
  assert.equal(parseOpenMeteoGeocodingResult({ results: [] }), null);
});

test("extractUpcomingHourlyWeather slices 6 upcoming hours including midnight rollover", () => {
  const now = new Date(2026, 11, 12, 22, 15, 0).getTime();
  const hourly = {
    time: [
      "2026-12-12T20:00",
      "2026-12-12T21:00",
      "2026-12-12T22:00",
      "2026-12-12T23:00",
      "2026-12-13T00:00",
      "2026-12-13T01:00",
      "2026-12-13T02:00",
      "2026-12-13T03:00",
      "2026-12-13T04:00",
    ],
    temperature_2m: [28.1, 27.4, 26.8, 26.2, 25.7, 25.2, 24.9, 24.6, 24.3],
    weather_code: [1, 2, 0, 61, 3, 0, 80, 1, 0],
    precipitation_probability: [10, 15, 0, 72, 20, 5, 60, 0, 0],
  };

  const slots = extractUpcomingHourlyWeather(hourly, now, 6);
  assert.equal(slots.length, 6);
  assert.equal(slots[0].hourLabel, "22:00");
  assert.equal(slots[0].temperatureC, 27);
  assert.equal(slots[0].iconKind, "moon");
  assert.equal(slots[1].hourLabel, "23:00");
  assert.equal(slots[1].precipitationProbability, 72);
  assert.equal(slots[1].iconKind, "rain");
  assert.equal(slots[5].hourLabel, "03:00");
});

test("formatNotificationRelativeTime formats compact relative timestamps", () => {
  const now = 1_765_540_000_000;
  assert.equal(formatNotificationRelativeTime(now - 20_000, now), "now");
  assert.equal(formatNotificationRelativeTime(now - 5 * 60_000, now), "5m ago");
  assert.equal(formatNotificationRelativeTime(now - 3 * 3_600_000, now), "3h ago");
  assert.equal(formatNotificationRelativeTime(now - 2 * 86_400_000, now), "2d ago");
});

test("computeIslandTargetMetrics computes numeric-only morph targets for idle and expanded states", () => {
  const modes: CenterIslandMode[] = ["idle", "preview", "search", "switcher"];
  assert.equal(modes.length, 4);

  assert.deepEqual(
    computeIslandTargetMetrics({
      isExpanded: false,
      idleWidth: 184,
      expandedMinWidth: 320,
      expandedContentHeight: 280,
    }),
    {
      width: 184,
      height: ISLAND_IDLE_HEIGHT,
      borderRadius: ISLAND_IDLE_RADIUS,
      borderTopLeftRadius: ISLAND_IDLE_RADIUS,
      borderTopRightRadius: ISLAND_IDLE_RADIUS,
      borderBottomLeftRadius: ISLAND_IDLE_RADIUS,
      borderBottomRightRadius: ISLAND_IDLE_RADIUS,
    },
  );

  assert.deepEqual(
    computeIslandTargetMetrics({
      isExpanded: true,
      idleWidth: 184,
      expandedMinWidth: 320,
      expandedContentHeight: 280,
    }),
    {
      width: 320,
      height: ISLAND_IDLE_HEIGHT + 280,
      borderRadius: ISLAND_EXPANDED_RADIUS,
      borderTopLeftRadius: ISLAND_EXPANDED_RADIUS,
      borderTopRightRadius: ISLAND_EXPANDED_RADIUS,
      borderBottomLeftRadius: ISLAND_EXPANDED_RADIUS,
      borderBottomRightRadius: ISLAND_EXPANDED_RADIUS,
    },
  );

  // Expanded island never shrinks narrower than its bottom trigger bar
  assert.deepEqual(
    computeIslandTargetMetrics({
      isExpanded: true,
      idleWidth: 520,
      expandedMinWidth: 280,
      expandedContentHeight: 196,
    }),
    {
      width: 520,
      height: ISLAND_IDLE_HEIGHT + 196,
      borderRadius: ISLAND_EXPANDED_RADIUS,
      borderTopLeftRadius: ISLAND_EXPANDED_RADIUS,
      borderTopRightRadius: ISLAND_EXPANDED_RADIUS,
      borderBottomLeftRadius: ISLAND_EXPANDED_RADIUS,
      borderBottomRightRadius: ISLAND_EXPANDED_RADIUS,
    },
  );
});

test("computeBottomDockVisibility handles desktop, maximized autohide, borderless peek, and exclusive game", () => {
  assert.deepEqual(
    computeBottomDockVisibility({
      fullscreenHidden: false,
      fullscreenMode: "none",
      autoHidden: false,
      edgePeeking: false,
    }),
    {
      isExclusiveGame: false,
      isDockVisible: true,
      isAlertPeekOnly: false,
      showEdgeIndicator: false,
    },
  );
  assert.deepEqual(
    computeBottomDockVisibility({
      fullscreenHidden: false,
      fullscreenMode: "none",
      autoHidden: true,
      edgePeeking: false,
    }),
    {
      isExclusiveGame: false,
      isDockVisible: false,
      isAlertPeekOnly: false,
      showEdgeIndicator: true,
    },
  );
  assert.deepEqual(
    computeBottomDockVisibility({
      fullscreenHidden: false,
      fullscreenMode: "none",
      autoHidden: true,
      edgePeeking: true,
    }),
    {
      isExclusiveGame: false,
      isDockVisible: true,
      isAlertPeekOnly: false,
      showEdgeIndicator: false,
    },
  );
  assert.deepEqual(
    computeBottomDockVisibility({
      fullscreenHidden: true,
      fullscreenMode: "borderlessOrVideo",
      autoHidden: false,
      edgePeeking: false,
    }),
    {
      isExclusiveGame: false,
      isDockVisible: false,
      isAlertPeekOnly: false,
      showEdgeIndicator: true,
    },
  );
  // Search/Switcher overlay reveals dock during borderless fullscreen or idle auto-hide, never during exclusiveGame.
  assert.deepEqual(
    computeBottomDockVisibility({
      fullscreenHidden: true,
      fullscreenMode: "borderlessOrVideo",
      autoHidden: true,
      edgePeeking: false,
      overlayOpen: true,
    }),
    {
      isExclusiveGame: false,
      isDockVisible: true,
      isAlertPeekOnly: false,
      showEdgeIndicator: false,
    },
  );
  assert.deepEqual(
    computeBottomDockVisibility({
      fullscreenHidden: true,
      fullscreenMode: "exclusiveGame",
      autoHidden: true,
      edgePeeking: true,
      overlayOpen: true,
    }),
    {
      isExclusiveGame: true,
      isDockVisible: false,
      isAlertPeekOnly: false,
      showEdgeIndicator: false,
    },
  );
  assert.deepEqual(
    computeBottomDockVisibility({
      fullscreenHidden: true,
      fullscreenMode: "exclusiveGame",
      autoHidden: true,
      edgePeeking: true,
    }),
    {
      isExclusiveGame: true,
      isDockVisible: false,
      isAlertPeekOnly: false,
      showEdgeIndicator: false,
    },
  );
});

test("reorderPinnedApps moves items across indices cleanly without mutating original array", () => {
  const initial: PinnedAppConfig[] = [
    { id: "pin-zed", appKey: "zed", name: "Zed", launchPath: "C:\\Zed.exe" },
    { id: "pin-chrome", appKey: "chrome", name: "Chrome", launchPath: "C:\\chrome.exe" },
    { id: "pin-alpha", appKey: "alpha", name: "Alpha", launchPath: "C:\\alpha.exe" },
    { id: "pin-note", appKey: "notepad", name: "Notepad", launchPath: "notepad.exe" },
  ];

  // Forward move (index 0 -> index 2)
  const forward = reorderPinnedApps(initial, 0, 2);
  assert.deepEqual(
    forward.map((p) => p.appKey),
    ["chrome", "alpha", "zed", "notepad"],
  );
  // Original array must stay untouched
  assert.deepEqual(
    initial.map((p) => p.appKey),
    ["zed", "chrome", "alpha", "notepad"],
  );

  // Backward move (index 3 -> index 1)
  const backward = reorderPinnedApps(initial, 3, 1);
  assert.deepEqual(
    backward.map((p) => p.appKey),
    ["zed", "notepad", "chrome", "alpha"],
  );

  // Out-of-bounds / no-op returns unchanged copy
  assert.deepEqual(
    reorderPinnedApps(initial, -1, 2).map((p) => p.appKey),
    ["zed", "chrome", "alpha", "notepad"],
  );
  assert.deepEqual(
    reorderPinnedApps(initial, 1, 99).map((p) => p.appKey),
    ["zed", "chrome", "alpha", "notepad"],
  );
});

test("movePinnedAppLeft and movePinnedAppRight shift 1 slot and clamp safely at boundaries", () => {
  const list: PinnedAppConfig[] = [
    { id: "pin-zed", appKey: "zed", name: "Zed", launchPath: "C:\\Zed.exe" },
    { id: "pin-mid", appKey: "mid", name: "Mid", launchPath: "C:\\Mid.exe" },
    { id: "pin-alpha", appKey: "alpha", name: "Alpha", launchPath: "C:\\Alpha.exe" },
  ];

  // Left boundary is a no-op
  assert.deepEqual(
    movePinnedAppLeft(list, "zed").map((p) => p.appKey),
    ["zed", "mid", "alpha"],
  );
  // Middle moves left -> slot 0
  assert.deepEqual(
    movePinnedAppLeft(list, "mid").map((p) => p.appKey),
    ["mid", "zed", "alpha"],
  );
  // Right boundary is a no-op
  assert.deepEqual(
    movePinnedAppRight(list, "alpha").map((p) => p.appKey),
    ["zed", "mid", "alpha"],
  );
  // Middle moves right -> slot 2
  assert.deepEqual(
    movePinnedAppRight(list, "mid").map((p) => p.appKey),
    ["zed", "alpha", "mid"],
  );
});

test("computeDragTargetIndex selects nearest horizontal slot center", () => {
  const centers = [100, 140, 180, 220];
  assert.equal(computeDragTargetIndex(centers, 1, 140), 1);
  assert.equal(computeDragTargetIndex(centers, 1, 165), 2);
  assert.equal(computeDragTargetIndex(centers, 1, 230), 3);
  assert.equal(computeDragTargetIndex(centers, 2, 110), 0);
});

test("normalizePinnedApps and toggleInstalledAppPin preserve user order and append new UWP pins at the right end", () => {
  const migrated = normalizePinnedApps([
    { id: "pin-zed", appKey: "zed", name: "Zed", launchPath: "C:\\Zed.exe" },
    {
      id: "pin-calc",
      appKey: "windowscalculator",
      name: "Calculator",
      launchPath: "shell:AppsFolder\\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App",
    },
    { id: "pin-alpha", appKey: "alpha", name: "Alpha", launchPath: "C:\\Alpha.exe" },
  ]);
  assert.ok(migrated);
  assert.deepEqual(
    migrated.map((p) => p.appKey),
    ["zed", "windowscalculator", "alpha"],
  );

  const cameraApp: InstalledApp = {
    id: "app-cam",
    name: "Camera",
    launchPath: "shell:AppsFolder\\Microsoft.WindowsCamera_8wekyb3d8bbwe!App",
    iconBase64: null,
    source: "appsFolder",
  };
  const derived = derivePinFromInstalledApp(cameraApp);
  assert.equal(derived.appKey, "windowscamera");

  // Pinning appends to the rightmost slot
  const withCam = toggleInstalledAppPin(migrated, cameraApp);
  assert.deepEqual(
    withCam.map((p) => p.appKey),
    ["zed", "windowscalculator", "alpha", "windowscamera"],
  );

  // Unpinning removes target while preserving relative order of remaining pins
  const withoutCalc = toggleInstalledAppPin(withCam, {
    id: "app-calc",
    name: "Calculator",
    launchPath: "shell:AppsFolder\\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App",
    iconBase64: null,
    source: "appsFolder",
  });
  assert.deepEqual(
    withoutCalc.map((p) => p.appKey),
    ["zed", "alpha", "windowscamera"],
  );
});

test("buildDockItems preserves exact custom pin order and matches running UWP WindowsApps processes", () => {
  const pinned: PinnedAppConfig[] = [
    {
      id: "pin-calc",
      appKey: "windowscalculator",
      name: "Calculator",
      launchPath: "shell:AppsFolder\\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App",
    },
    {
      id: "pin-alpha",
      appKey: "alpha",
      name: "Alpha",
      launchPath: "C:\\Alpha.exe",
    },
  ];
  const running: RunningApp[] = [
    makeRunning({
      hwnd: 55,
      appKey: "calculatorapp",
      processName: "CalculatorApp.exe",
      executablePath:
        "C:\\Program Files\\WindowsApps\\Microsoft.WindowsCalculator_11.2411.1.0_x64__8wekyb3d8bbwe\\CalculatorApp.exe",
      title: "Calculator",
      isFocused: true,
    }),
  ];

  const { pinnedItems, runningUnpinnedItems } = buildDockItems(pinned, running);
  assert.deepEqual(
    pinnedItems.map((p) => p.appKey),
    ["windowscalculator", "alpha"],
  );
  assert.equal(pinnedItems[0].isRunning, true);
  assert.equal(pinnedItems[0].hwnd, 55);
  assert.equal(
    pinnedItems[0].launchPath,
    "shell:AppsFolder\\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App",
  );
  assert.equal(runningUnpinnedItems.length, 0);
});

test("normalizeShellCustomizationConfig validates partial/corrupt payloads and reset preserves pinnedApps storage", () => {
  // Null or non-object falls back cleanly to v1.1 defaults
  assert.deepEqual(normalizeShellCustomizationConfig(null), DEFAULT_SHELL_CUSTOMIZATION_CONFIG);
  assert.deepEqual(
    normalizeShellCustomizationConfig("invalid"),
    DEFAULT_SHELL_CUSTOMIZATION_CONFIG,
  );

  // Partial valid fields merge while invalid enum/number fields snap back to defaults
  const normalized = normalizeShellCustomizationConfig({
    topPillSize: "compact",
    bottomDockSize: "extra-huge",
    edgeIndicatorMode: "maximize-only",
    autoHidePillInFullscreen: false,
    cursorEdgePeekEnabled: true,
    cursorPeekDelayMs: 150,
    showIdleBattery: false,
    notificationExpandEnabled: false,
    notificationBannerDurationMs: 9999,
    suppressNativeToasts: false,
    hardwareHudEnabled: false,
    pomodoroChimeEnabled: true,
    pomodoroChimeVolume: "high",
    animationStyle: "snappy",
    weatherLocationMode: "manual",
    weatherManualCity: "  Bandung \n  City  ",
  });

  assert.equal(normalized.topPillSize, "compact");
  assert.equal(normalized.bottomDockSize, "default");
  assert.equal(normalized.edgeIndicatorMode, "maximize-only");
  assert.equal(normalized.autoHidePillInFullscreen, false);
  assert.equal(normalized.topPillIdleAutoHide, false);
  assert.equal(normalized.bottomDockIdleAutoHide, false);
  assert.equal(normalized.cursorPeekDelayMs, 150);
  assert.equal(normalized.showIdleBattery, false);
  assert.equal(normalized.notificationExpandEnabled, false);
  assert.equal(normalized.notificationBannerDurationMs, 4500);
  assert.equal(normalized.suppressNativeToasts, false);
  assert.equal(normalized.hardwareHudEnabled, false);
  assert.equal(normalized.pomodoroChimeVolume, "high");
  assert.equal(normalized.animationStyle, "snappy");
  assert.equal(normalized.weatherLocationMode, "manual");
  assert.equal(normalized.weatherManualCity, "Bandung City");
  assert.equal(isDefaultShellCustomization(normalized), false);

  // Reset returns exact default snapshot without touching pinnedApps in storage
  const backing = new Map<string, string>();
  const mockStorage = {
    getItem: (k: string) => backing.get(k) ?? null,
    setItem: (k: string, v: string) => {
      backing.set(k, v);
    },
  };
  mockStorage.setItem(
    PINNED_APPS_STORAGE_KEY,
    JSON.stringify([{ id: "pin-zed", appKey: "zed", name: "Zed", launchPath: "C:\\Zed.exe" }]),
  );

  saveShellCustomizationToStorage(normalized, mockStorage);
  assert.equal(loadShellCustomizationFromStorage(mockStorage).topPillSize, "compact");

  const reset = resetShellCustomizationToDefaults();
  assert.equal(isDefaultShellCustomization(reset), true);
  saveShellCustomizationToStorage(reset, mockStorage);
  assert.deepEqual(
    loadShellCustomizationFromStorage(mockStorage),
    DEFAULT_SHELL_CUSTOMIZATION_CONFIG,
  );
  assert.ok(backing.has(SHELL_CUSTOMIZATION_STORAGE_KEY));
  assert.ok(
    mockStorage.getItem(PINNED_APPS_STORAGE_KEY)?.includes("pin-zed"),
    "Resetting customization must never erase user pinnedApps",
  );
});

test("getBottomDockSizeMetrics and resolveShellSpringPresets keep compact, default, and large presets bounded inside 1380x560", () => {
  const presets: ShellSizePreset[] = ["compact", "default", "large"];
  const springs = resolveShellSpringPresets("smooth");

  assert.equal(getBottomDockSizeMetrics("compact").islandIdleHeight, 44);
  assert.equal(getBottomDockSizeMetrics("compact").dockButtonSizePx, 32);
  assert.equal(getBottomDockSizeMetrics("compact").dockIconSizePx, 22);
  assert.equal(getBottomDockSizeMetrics("default").islandIdleHeight, 50);
  assert.equal(getBottomDockSizeMetrics("default").dockButtonSizePx, 36);
  assert.equal(getBottomDockSizeMetrics("default").dockIconSizePx, 25);
  assert.equal(getBottomDockSizeMetrics("large").islandIdleHeight, 56);
  assert.equal(getBottomDockSizeMetrics("large").dockButtonSizePx, 42);
  assert.equal(getBottomDockSizeMetrics("large").dockIconSizePx, 29);

  // Safety floors at 75% compact scale
  const minScaled = getBottomDockSizeMetrics("compact", 75);
  assert.equal(minScaled.islandIdleHeight, 36);
  assert.equal(minScaled.dockIconSizePx, 18);
  assert.equal(minScaled.sideTextPx, 10);

  // Clamping out-of-range scales to 75%-115%
  assert.deepEqual(getBottomDockSizeMetrics("compact", 40), minScaled);
  assert.deepEqual(getBottomDockSizeMetrics("large", 160), getBottomDockSizeMetrics("large", 115));

  // computeIslandTargetMetrics must respect 36px floor for 75% compact dock
  const minIslandTarget = computeIslandTargetMetrics({
    isExpanded: false,
    idleWidth: 160,
    idleHeight: minScaled.islandIdleHeight,
    expandedMinWidth: 320,
    expandedContentHeight: 200,
    idleRadius: minScaled.islandIdleRadius,
    expandedRadius: minScaled.islandExpandedRadius,
  });
  assert.equal(minIslandTarget.height, 36);

  for (const preset of presets) {
    for (const scale of [75, 100, 115]) {
      const m = getBottomDockSizeMetrics(preset, scale);
      assert.ok(m.islandIdleHeight >= 36);
      assert.ok(m.dockIconSizePx >= 18);
      assert.ok(m.sideTextPx >= 10);

      // Hover magnification + lift + bottom indicator must fit inside idle island capsule without clipping
      const hoverTopNeeded =
        m.dockButtonSizePx * springs.dockMagnifyPeakScale +
        Math.abs(springs.dockMagnifyPeakLiftPx) +
        7;
      assert.ok(
        hoverTopNeeded < m.islandIdleHeight,
        `${preset}@${scale}% hover zoom ${hoverTopNeeded} clipped idle height ${m.islandIdleHeight}`,
      );

      // Tallest expanded island (Settings Customization: ~444px content + idleHeight + 8px bottom margin) must stay <= 560px
      const settingsMetrics = computeIslandTargetMetrics({
        isExpanded: true,
        idleWidth: 184,
        idleHeight: m.islandIdleHeight,
        expandedMinWidth: 344,
        expandedContentHeight: 456,
        idleRadius: m.islandIdleRadius,
        expandedRadius: m.islandExpandedRadius,
      });
      assert.ok(settingsMetrics.width <= BOTTOM_DOCK_CANVAS_MAX_WIDTH);
      assert.ok(
        settingsMetrics.height + 8 <= BOTTOM_DOCK_CANVAS_MAX_HEIGHT,
        `${preset}@${scale}% expanded settings height ${settingsMetrics.height + 8} exceeded 560`,
      );
    }
  }

  // All 3 motion styles must remain strictly numeric spring definitions with calibrated v1.2.2 runtime transitions
  for (const style of ["snappy", "smooth", "reduced"] as const) {
    const bundle = resolveShellSpringPresets(style);
    assert.equal(bundle.topPillMorph.type, "spring");
    assert.equal(bundle.islandMorph.type, "spring");
    assert.ok(bundle.topPillMorph.stiffness > 0 && bundle.topPillMorph.damping > 0);
  }
  const smoothBundle = resolveShellSpringPresets("smooth");
  assert.deepEqual(smoothBundle.topPillMorph, {
    type: "spring",
    stiffness: 360,
    damping: 30,
    mass: 0.85,
  });
  const snappyBundle = resolveShellSpringPresets("snappy");
  assert.deepEqual(snappyBundle.topPillMorph, {
    type: "spring",
    stiffness: 480,
    damping: 34,
    mass: 0.75,
  });
  const reducedBundle = resolveShellSpringPresets("reduced");
  assert.equal(reducedBundle.isReduced, true);
  assert.equal(reducedBundle.morphTransition.type, "tween");
  assert.equal(reducedBundle.morphTransition.duration, 0.12);
});

test("computeBottomDockVisibility respects edgeIndicatorMode off, maximize-only, and always", () => {
  // Maximize auto-hide shows edge indicator on both "always" and "maximize-only", hides on "off"
  assert.equal(
    computeBottomDockVisibility({
      fullscreenHidden: false,
      fullscreenMode: "none",
      autoHidden: true,
      edgePeeking: false,
      edgeIndicatorMode: "maximize-only",
    }).showEdgeIndicator,
    true,
  );
  assert.equal(
    computeBottomDockVisibility({
      fullscreenHidden: false,
      fullscreenMode: "none",
      autoHidden: true,
      edgePeeking: false,
      edgeIndicatorMode: "off",
    }).showEdgeIndicator,
    false,
  );

  // Borderless/video fullscreen shows edge indicator only on "always", hides on "maximize-only" and "off"
  assert.equal(
    computeBottomDockVisibility({
      fullscreenHidden: true,
      fullscreenMode: "borderlessOrVideo",
      autoHidden: false,
      edgePeeking: false,
      edgeIndicatorMode: "always",
    }).showEdgeIndicator,
    true,
  );
  assert.equal(
    computeBottomDockVisibility({
      fullscreenHidden: true,
      fullscreenMode: "borderlessOrVideo",
      autoHidden: true,
      edgePeeking: false,
      edgeIndicatorMode: "maximize-only",
    }).showEdgeIndicator,
    false,
  );
  assert.equal(
    computeBottomDockVisibility({
      fullscreenHidden: true,
      fullscreenMode: "borderlessOrVideo",
      autoHidden: false,
      edgePeeking: false,
      edgeIndicatorMode: "off",
    }).showEdgeIndicator,
    false,
  );
});

test("normalizeShellCustomizationConfig sanitizes targetMonitorId for valid, empty, and control-char inputs", () => {
  assert.equal(DEFAULT_SHELL_CUSTOMIZATION_CONFIG.targetMonitorId, "primary");

  const valid = normalizeShellCustomizationConfig({
    targetMonitorId: "\\\\.\\DISPLAY2@1920,0:1920x1080",
  });
  assert.equal(valid.targetMonitorId, "\\\\.\\DISPLAY2@1920,0:1920x1080");
  assert.equal(isDefaultShellCustomization(valid), false);

  const empty = normalizeShellCustomizationConfig({
    targetMonitorId: "   \t\n  ",
  });
  assert.equal(empty.targetMonitorId, "primary");
  assert.equal(isDefaultShellCustomization(empty), true);

  const withControlChars = normalizeShellCustomizationConfig({
    targetMonitorId: " \u0000\\\\.\\DISPLAY3@-2560,0:2560x1440\r\n ",
  });
  assert.equal(withControlChars.targetMonitorId, "\\\\.\\DISPLAY3@-2560,0:2560x1440");

  const primaryUpper = normalizeShellCustomizationConfig({
    targetMonitorId: "PRIMARY",
  });
  assert.equal(primaryUpper.targetMonitorId, "primary");

  const overlong = normalizeShellCustomizationConfig({
    targetMonitorId: "m".repeat(200),
  });
  assert.equal(overlong.targetMonitorId.length, 128);
});

test("computeIslandTargetMetrics, computeBottomDockHitTestRects, and applyShellAppearanceToDocument support Floating, Attached Island, and Full-Width Bar", () => {
  // Per-corner radii for attached-island vs floating vs full-width-bar
  const attachedPillIdle = computeIslandTargetMetrics({
    isExpanded: false,
    idleWidth: 184,
    expandedMinWidth: 320,
    expandedContentHeight: 240,
    shapeProfile: "pill",
    layoutMode: "attached-island",
  });
  assert.equal(attachedPillIdle.borderTopLeftRadius, ISLAND_EXPANDED_RADIUS);
  assert.equal(attachedPillIdle.borderTopRightRadius, ISLAND_EXPANDED_RADIUS);
  assert.equal(attachedPillIdle.borderBottomLeftRadius, 0);
  assert.equal(attachedPillIdle.borderBottomRightRadius, 0);
  assert.ok(attachedPillIdle.borderTopLeftRadius + 16 <= attachedPillIdle.height);

  const attached = computeIslandTargetMetrics({
    isExpanded: false,
    idleWidth: 184,
    expandedMinWidth: 320,
    expandedContentHeight: 240,
    shapeProfile: "squircle",
    layoutMode: "attached-island",
  });
  assert.equal(attached.borderTopLeftRadius, 16);
  assert.equal(attached.borderTopRightRadius, 16);
  assert.equal(attached.borderBottomLeftRadius, 0);
  assert.equal(attached.borderBottomRightRadius, 0);

  const attachedSharp = computeIslandTargetMetrics({
    isExpanded: true,
    idleWidth: 184,
    expandedMinWidth: 320,
    expandedContentHeight: 240,
    shapeProfile: "sharp",
    layoutMode: "attached-island",
  });
  assert.equal(attachedSharp.borderTopLeftRadius, 8);
  assert.equal(attachedSharp.borderTopRightRadius, 8);
  assert.equal(attachedSharp.borderBottomLeftRadius, 0);
  assert.equal(attachedSharp.borderBottomRightRadius, 0);

  const fullBar = computeIslandTargetMetrics({
    isExpanded: false,
    idleWidth: 184,
    expandedMinWidth: 320,
    expandedContentHeight: 240,
    shapeProfile: "pill",
    layoutMode: "full-width-bar",
  });
  assert.equal(fullBar.borderTopLeftRadius, 0);
  assert.equal(fullBar.borderTopRightRadius, 0);
  assert.equal(fullBar.borderBottomLeftRadius, 0);
  assert.equal(fullBar.borderBottomRightRadius, 0);

  // Hit-test rects: attached-island extends to viewport bottom while keeping gaps click-through
  const attachedRects = computeBottomDockHitTestRects({
    layoutMode: "attached-island",
    viewportWidth: 1380,
    viewportHeight: 560,
    barHeight: 62,
    islandRects: [
      { left: 200, top: 498, width: 170, height: 62 },
      { left: 500, top: 498, width: 380, height: 62 },
    ],
  });
  assert.equal(attachedRects.length, 2);
  assert.ok(attachedRects[0].y + attachedRects[0].height >= 560);
  assert.ok(attachedRects[1].y + attachedRects[1].height >= 560);
  // Gap between x=372 and x=496 stays click-through
  assert.ok(attachedRects[0].x + attachedRects[0].width < attachedRects[1].x);

  // Hit-test rects: full-width-bar covers full bottom strip + open overlay only
  const fullBarRects = computeBottomDockHitTestRects({
    layoutMode: "full-width-bar",
    viewportWidth: 1920,
    viewportHeight: 560,
    barHeight: 62,
    islandRects: [],
    overlayRects: [{ left: 1536, top: 120, width: 372, height: 370 }],
  });
  assert.equal(fullBarRects.length, 2);
  assert.deepEqual(fullBarRects[0], { x: 0, y: 498, width: 1920, height: 62 });
  assert.ok(fullBarRects[1].y <= 120);

  // Dataset attributes sync via applyShellAppearanceToDocument
  const attrs = new Map<string, string>();
  const mockRoot = {
    setAttribute: (k: string, v: string) => {
      attrs.set(k, v);
    },
  };
  applyShellAppearanceToDocument(
    {
      ...DEFAULT_SHELL_CUSTOMIZATION_CONFIG,
      topPillLayoutMode: "notch",
      bottomDockLayoutMode: "full-width-bar",
    },
    mockRoot,
  );
  assert.equal(attrs.get("data-pill-layout"), "notch");
  assert.equal(attrs.get("data-dock-layout"), "full-width-bar");
});

test("attached-island concave wing visibility and max center width stay bounded inside 1380px canvas", async () => {
  const {
    BOTTOM_DOCK_ATTACHED_WING_WIDTH,
    computeBottomDockMaxCenterWidth,
    shouldRenderAttachedDockWings,
  } = await import("./dockHelpers.ts");

  assert.equal(shouldRenderAttachedDockWings("attached-island"), true);
  assert.equal(shouldRenderAttachedDockWings("floating"), false);
  assert.equal(shouldRenderAttachedDockWings("full-width-bar"), false);

  const maxCenterAttached = computeBottomDockMaxCenterWidth({
    viewportWidth: BOTTOM_DOCK_CANVAS_MAX_WIDTH,
    leftReserveWidth: 176,
    rightReserveWidth: 182,
    layoutMode: "attached-island",
  });
  const totalFootprint = 176 + maxCenterAttached + 182 + BOTTOM_DOCK_ATTACHED_WING_WIDTH * 6 + 32;
  assert.ok(
    totalFootprint <= BOTTOM_DOCK_CANVAS_MAX_WIDTH,
    `attached-island total footprint ${totalFootprint} exceeded ${BOTTOM_DOCK_CANVAS_MAX_WIDTH}`,
  );
  assert.ok(maxCenterAttached >= 480);

  const maxCenterFloating = computeBottomDockMaxCenterWidth({
    viewportWidth: BOTTOM_DOCK_CANVAS_MAX_WIDTH,
    leftReserveWidth: 176,
    rightReserveWidth: 182,
    layoutMode: "floating",
  });
  assert.ok(maxCenterFloating > maxCenterAttached);
});

test("top-floating-split computes unified 34/38/42 metrics, right-side apps max width, alertPeekOnly, and extendToTop hit-test rects", async () => {
  const { computeTopSplitAppsMaxWidth } = await import("./dockHelpers.ts");

  const compactSplit = getBottomDockSizeMetrics("compact", 100, "top-floating-split");
  assert.deepEqual(compactSplit, {
    islandIdleHeight: 34,
    islandIdleRadius: 17,
    islandExpandedRadius: 18,
    dockButtonSizePx: 28,
    dockIconSizePx: 20,
    dockGapPx: 3,
    dockPadXPx: 6,
    sidePillHeightPx: 26,
    sideGearSizePx: 26,
    sideBarPadXPx: 5,
    sideTextPx: 11,
    islandRowGapPx: 6,
  });

  const defaultSplit = getBottomDockSizeMetrics("default", 100, "top-floating-split");
  assert.deepEqual(defaultSplit, {
    islandIdleHeight: 38,
    islandIdleRadius: 19,
    islandExpandedRadius: 20,
    dockButtonSizePx: 32,
    dockIconSizePx: 22,
    dockGapPx: 4,
    dockPadXPx: 8,
    sidePillHeightPx: 30,
    sideGearSizePx: 30,
    sideBarPadXPx: 6,
    sideTextPx: 12,
    islandRowGapPx: 8,
  });

  const largeSplit = getBottomDockSizeMetrics("large", 100, "top-floating-split");
  assert.deepEqual(largeSplit, {
    islandIdleHeight: 42,
    islandIdleRadius: 21,
    islandExpandedRadius: 22,
    dockButtonSizePx: 36,
    dockIconSizePx: 25,
    dockGapPx: 5,
    dockPadXPx: 10,
    sidePillHeightPx: 34,
    sideGearSizePx: 34,
    sideBarPadXPx: 8,
    sideTextPx: 13,
    islandRowGapPx: 10,
  });

  // Safety floors at 75% manual scale on compact top-floating-split
  const floorSplit = getBottomDockSizeMetrics("compact", 75, "top-floating-split");
  assert.equal(floorSplit.islandIdleHeight, 28);
  assert.ok(floorSplit.dockButtonSizePx >= 24);
  assert.ok(floorSplit.dockIconSizePx >= 16);
  assert.ok(floorSplit.sidePillHeightPx >= 22);
  assert.ok(floorSplit.sideTextPx >= 10);

  // Full-viewport Apps Dock budget keeps all 4 centered capsules inside viewport across 1920px, 1536px (125% DPI), 1366px, and narrow screens
  const budgetCases = [
    {
      viewportWidth: 1920,
      leftIslandWidth: 176,
      pillWidth: 220,
      rightIslandWidth: 182,
      rowGapPx: 8,
      edgePadPx: 12,
      expected: 1294,
    },
    {
      viewportWidth: 1536,
      leftIslandWidth: 176,
      pillWidth: 220,
      rightIslandWidth: 182,
      rowGapPx: 8,
      edgePadPx: 12,
      expected: 910,
    },
    {
      viewportWidth: 1366,
      leftIslandWidth: 176,
      pillWidth: 220,
      rightIslandWidth: 182,
      rowGapPx: 8,
      edgePadPx: 12,
      expected: 740,
    },
    {
      viewportWidth: 960,
      leftIslandWidth: 176,
      pillWidth: 220,
      rightIslandWidth: 182,
      rowGapPx: 8,
      edgePadPx: 12,
      expected: 334,
    },
  ];
  for (const c of budgetCases) {
    const appsMax = computeTopSplitAppsMaxWidth(c);
    assert.equal(appsMax, c.expected);
    assert.ok(appsMax >= 220);
    const totalRowWidth =
      c.leftIslandWidth + c.pillWidth + appsMax + c.rightIslandWidth + c.rowGapPx * 3;
    assert.ok(
      totalRowWidth <= c.viewportWidth - c.edgePadPx * 2,
      `row ${totalRowWidth} overflowed viewport ${c.viewportWidth - c.edgePadPx * 2}`,
    );
  }

  // Narrow viewport clamps below 220 floor if needed so total row never overflows viewport
  const narrowAppsMax = computeTopSplitAppsMaxWidth({
    viewportWidth: 800,
    leftIslandWidth: 176,
    pillWidth: 220,
    rightIslandWidth: 182,
    rowGapPx: 8,
    edgePadPx: 12,
  });
  assert.equal(narrowAppsMax, 174);
  assert.ok(176 + 220 + narrowAppsMax + 182 + 8 * 3 <= 800 - 12 * 2);

  // Extreme narrow / expanded pill never returns negative width
  const extremeNarrowAppsMax = computeTopSplitAppsMaxWidth({
    viewportWidth: 800,
    leftIslandWidth: 176,
    pillWidth: 454,
    rightIslandWidth: 190,
    rowGapPx: 8,
    edgePadPx: 12,
  });
  assert.equal(extremeNarrowAppsMax, 0);

  // Compact top-split resting height (28..34px) is honored by computeIslandTargetMetrics
  const topSplitCompactIdle = computeIslandTargetMetrics({
    isExpanded: false,
    idleWidth: 180,
    idleHeight: 28,
    idleRadius: 14,
    expandedMinWidth: 340,
    expandedContentHeight: 0,
    shapeProfile: "pill",
    layoutMode: "top-floating-split",
  });
  assert.equal(topSplitCompactIdle.height, 28);
  assert.equal(topSplitCompactIdle.borderTopLeftRadius, 14);

  const topSplitExpanded = computeIslandTargetMetrics({
    isExpanded: true,
    idleWidth: 260,
    idleHeight: 38,
    idleRadius: 19,
    expandedMinWidth: 360,
    expandedContentHeight: 240,
    shapeProfile: "pill",
    layoutMode: "top-floating-split",
  });
  assert.equal(topSplitExpanded.width, 360);
  assert.equal(topSplitExpanded.height, 278);
  assert.equal(topSplitExpanded.borderTopLeftRadius, ISLAND_EXPANDED_RADIUS);
  assert.equal(topSplitExpanded.borderBottomRightRadius, ISLAND_EXPANDED_RADIUS);

  // Alert-peek-only visibility reveals only the center pill while auto-hidden
  const alertPeekVis = computeBottomDockVisibility({
    fullscreenHidden: false,
    fullscreenMode: "none",
    autoHidden: true,
    edgePeeking: true,
    alertPeekOnly: true,
    edgeIndicatorMode: "always",
  });
  assert.equal(alertPeekVis.isDockVisible, true);
  assert.equal(alertPeekVis.isAlertPeekOnly, true);

  // Hit-test rects: unified top-floating-split extends to y=0 for all 4 capsules
  const topSplitRects = computeBottomDockHitTestRects({
    layoutMode: "top-floating-split",
    viewportWidth: 1920,
    viewportHeight: 560,
    barHeight: 38,
    islandRects: [
      { left: 668, top: 4, width: 170, height: 38 },
      { left: 846, top: 4, width: 228, height: 38 },
      { left: 1082, top: 4, width: 260, height: 38 },
      { left: 1350, top: 4, width: 186, height: 38 },
    ],
  });
  assert.equal(topSplitRects.length, 4);
  for (const r of topSplitRects) {
    assert.equal(r.y, 0);
    assert.ok(r.height >= 42 && r.height < 70);
  }
});

import assert from "node:assert/strict";
import test from "node:test";
import type { AppLaunchStat, InstalledApp } from "../../types/ipc.ts";
import {
  ALPHABET_RAIL_LETTERS,
  buildDefaultSearchView,
  buildSearchResults,
  evaluateInlineMath,
  expandSearchAliases,
  groupAppsAlphabetically,
  matchQuickCommand,
  resolveActiveAlphabetLetter,
  resolveRailLetterFromPointerY,
  resolveSearchNextIndex,
  selectFrequentApps,
} from "./searchHelpers.ts";

const SAMPLE_APPS: InstalledApp[] = [
  {
    id: "app-1",
    name: "Visual Studio Code",
    launchPath: "C:\\Users\\Demo\\AppData\\Local\\Programs\\Microsoft VS Code\\Code.exe",
    iconBase64: null,
    source: "startMenu",
  },
  {
    id: "app-2",
    name: "Google Chrome",
    launchPath: "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe",
    iconBase64: null,
    source: "startMenu",
  },
  {
    id: "app-3",
    name: "7-Zip File Manager",
    launchPath: "C:\\Program Files\\7-Zip\\7zFM.exe",
    iconBase64: null,
    source: "startMenu",
  },
  {
    id: "app-4",
    name: "Windows Terminal",
    launchPath: "shell:AppsFolder\\Microsoft.WindowsTerminal_8wekyb3d8bbwe!App",
    iconBase64: null,
    source: "startMenu",
  },
];

test("evaluateInlineMath evaluates arithmetic, parentheses, and percentage expressions safely", () => {
  assert.deepEqual(evaluateInlineMath("18% of 240"), {
    expression: "18% of 240",
    formatted: "43.2",
    value: 43.2,
  });
  assert.deepEqual(evaluateInlineMath("240 * 18%"), {
    expression: "240 * 18%",
    formatted: "43.2",
    value: 43.2,
  });
  assert.deepEqual(evaluateInlineMath("(15000 + 2500) * 12"), {
    expression: "(15000 + 2500) * 12",
    formatted: "210000",
    value: 210000,
  });
  assert.deepEqual(evaluateInlineMath("200 - 15%"), {
    expression: "200 - 15%",
    formatted: "170",
    value: 170,
  });
  assert.deepEqual(evaluateInlineMath("2 ^ 10"), {
    expression: "2 ^ 10",
    formatted: "1024",
    value: 1024,
  });
});

test("evaluateInlineMath rejects plain app queries, invalid syntax, and division by zero", () => {
  assert.equal(evaluateInlineMath(""), null);
  assert.equal(evaluateInlineMath("7zip"), null);
  assert.equal(evaluateInlineMath("42"), null);
  assert.equal(evaluateInlineMath("10 / 0"), null);
  assert.equal(evaluateInlineMath("(1 + 2"), null);
  assert.equal(evaluateInlineMath("window.alert(1)"), null);
});

test("matchQuickCommand recognizes pomodoro and system power commands", () => {
  const pomo = matchQuickCommand("pomo 25");
  assert.ok(pomo);
  assert.equal(pomo.commandText, "pomo 25");
  assert.equal(pomo.requiresConfirm, false);

  const timer = matchQuickCommand("timer 10");
  assert.ok(timer);
  assert.equal(timer.commandText, "pomo 10");

  const restart = matchQuickCommand("restart");
  assert.ok(restart);
  assert.equal(restart.requiresConfirm, true);

  const shutdown = matchQuickCommand("shutdown");
  assert.ok(shutdown);
  assert.equal(shutdown.requiresConfirm, true);

  assert.equal(matchQuickCommand("chrome"), null);
});

test("buildSearchResults ranks calculator first, then quick commands, then fuzzy/prefix apps", () => {
  const mathResults = buildSearchResults("240 * 18%", SAMPLE_APPS);
  assert.equal(mathResults[0]?.kind, "calculator");

  const appResults = buildSearchResults("vsc", SAMPLE_APPS);
  assert.equal(appResults[0]?.kind, "app");
  assert.equal(appResults[0]?.title, "Visual Studio Code");

  const zipResults = buildSearchResults("7z", SAMPLE_APPS);
  assert.equal(zipResults[0]?.kind, "app");
  assert.equal(zipResults[0]?.title, "7-Zip File Manager");
});

test("bilingual search aliases match Indonesian and English app names bidirectionally", () => {
  const uwpApps: InstalledApp[] = [
    {
      id: "uwp-cam",
      name: "Camera",
      launchPath: "shell:AppsFolder\\Microsoft.WindowsCamera_8wekyb3d8bbwe!App",
      iconBase64: null,
      source: "appsFolder",
    },
    {
      id: "uwp-calc",
      name: "Calculator",
      launchPath: "shell:AppsFolder\\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App",
      iconBase64: null,
      source: "appsFolder",
    },
    {
      id: "uwp-set",
      name: "Settings",
      launchPath:
        "shell:AppsFolder\\windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel",
      iconBase64: null,
      source: "appsFolder",
    },
    {
      id: "uwp-photos",
      name: "Photos",
      launchPath: "shell:AppsFolder\\Microsoft.Windows.Photos_8wekyb3d8bbwe!App",
      iconBase64: null,
      source: "appsFolder",
    },
    {
      id: "uwp-notepad",
      name: "Notepad",
      launchPath: "shell:AppsFolder\\Microsoft.WindowsNotepad_8wekyb3d8bbwe!App",
      iconBase64: null,
      source: "appsFolder",
    },
    {
      id: "uwp-clock",
      name: "Clock",
      launchPath: "shell:AppsFolder\\Microsoft.WindowsAlarms_8wekyb3d8bbwe!App",
      iconBase64: null,
      source: "appsFolder",
    },
    {
      id: "uwp-cal",
      name: "Calendar",
      launchPath: "shell:AppsFolder\\microsoft.windowscommunicationsapps_8wekyb3d8bbwe!App",
      iconBase64: null,
      source: "appsFolder",
    },
    {
      id: "uwp-weather",
      name: "Weather",
      launchPath: "shell:AppsFolder\\Microsoft.BingWeather_8wekyb3d8bbwe!App",
      iconBase64: null,
      source: "appsFolder",
    },
    {
      id: "uwp-store",
      name: "Microsoft Store",
      launchPath: "shell:AppsFolder\\Microsoft.WindowsStore_8wekyb3d8bbwe!App",
      iconBase64: null,
      source: "appsFolder",
    },
    {
      id: "uwp-rec",
      name: "Sound Recorder",
      launchPath: "shell:AppsFolder\\Microsoft.WindowsSoundRecorder_8wekyb3d8bbwe!App",
      iconBase64: null,
      source: "appsFolder",
    },
    {
      id: "win-exp",
      name: "File Explorer",
      launchPath: "C:\\Windows\\explorer.exe",
      iconBase64: null,
      source: "startMenu",
    },
  ];

  assert.equal(buildSearchResults("kamera", uwpApps)[0]?.title, "Camera");
  assert.equal(buildSearchResults("kam", uwpApps)[0]?.title, "Camera");
  assert.equal(buildSearchResults("kalkulator", uwpApps)[0]?.title, "Calculator");
  assert.equal(buildSearchResults("pengaturan", uwpApps)[0]?.title, "Settings");
  assert.equal(buildSearchResults("foto", uwpApps)[0]?.title, "Photos");
  assert.equal(buildSearchResults("catatan", uwpApps)[0]?.title, "Notepad");
  assert.equal(buildSearchResults("jam", uwpApps)[0]?.title, "Clock");
  assert.equal(buildSearchResults("kalender", uwpApps)[0]?.title, "Calendar");
  assert.equal(buildSearchResults("cuaca", uwpApps)[0]?.title, "Weather");
  assert.equal(buildSearchResults("toko", uwpApps)[0]?.title, "Microsoft Store");
  assert.equal(buildSearchResults("rekam suara", uwpApps)[0]?.title, "Sound Recorder");
  assert.equal(buildSearchResults("berkas", uwpApps)[0]?.title, "File Explorer");

  // Reverse direction EN -> ID localized app names
  const idApps: InstalledApp[] = [
    {
      id: "id-cam",
      name: "Kamera",
      launchPath: "shell:AppsFolder\\Microsoft.WindowsCamera_8wekyb3d8bbwe!App",
      iconBase64: null,
      source: "appsFolder",
    },
    {
      id: "id-set",
      name: "Pengaturan",
      launchPath:
        "shell:AppsFolder\\windows.immersivecontrolpanel_cw5n1h2txyewy!microsoft.windows.immersivecontrolpanel",
      iconBase64: null,
      source: "appsFolder",
    },
  ];
  assert.equal(buildSearchResults("camera", idApps)[0]?.title, "Kamera");
  assert.equal(buildSearchResults("settings", idApps)[0]?.title, "Pengaturan");
  assert.ok(expandSearchAliases("kamera").includes("camera"));
});

test("groupAppsAlphabetically sorts A-Z and places numeric/symbol apps into # group at end", () => {
  const apps: InstalledApp[] = [
    ...SAMPLE_APPS,
    {
      id: "app-5",
      name: ".NET Runtime Tool",
      launchPath: "C:\\dotnet.exe",
      iconBase64: null,
      source: "startMenu",
    },
    {
      id: "app-6",
      name: "Calculator",
      launchPath: "shell:AppsFolder\\Microsoft.WindowsCalculator_8wekyb3d8bbwe!App",
      iconBase64: null,
      source: "appsFolder",
    },
  ];

  const groups = groupAppsAlphabetically(apps);
  assert.deepEqual(
    groups.map((g) => g.letter),
    ["C", "G", "V", "W", "#"],
  );
  assert.deepEqual(
    groups.find((g) => g.letter === "#")?.apps.map((a) => a.name),
    [".NET Runtime Tool", "7-Zip File Manager"],
  );
  assert.equal(groups.find((g) => g.letter === "C")?.apps[0].name, "Calculator");
});

test("selectFrequentApps ranks by frecency and excludes uninstalled apps", () => {
  const now = 1_750_000_000_000;
  const hour = 3_600_000;
  const stats: AppLaunchStat[] = [
    {
      appKey: "c:\\program files\\removed\\gone.exe",
      launchCount: 99,
      lastLaunchedMs: now,
    },
    {
      appKey: "c:\\program files\\google\\chrome\\application\\chrome.exe",
      launchCount: 3,
      lastLaunchedMs: now - 300 * hour,
    },
    {
      appKey: "c:/users/demo/appdata/local/programs/microsoft vs code/code.exe",
      launchCount: 4,
      lastLaunchedMs: now - hour,
    },
    {
      appKey: "shell:appsfolder\\microsoft.windowsterminal_8wekyb3d8bbwe!app",
      launchCount: 2,
      lastLaunchedMs: now - 2 * hour,
    },
  ];

  const frequent = selectFrequentApps(SAMPLE_APPS, stats, 5, now);
  assert.deepEqual(
    frequent.map((a) => a.name),
    ["Visual Studio Code", "Windows Terminal", "Google Chrome"],
  );
});

test("buildDefaultSearchView builds unified keyboard flat list without duplicating frequent apps", () => {
  const now = 1_750_000_000_000;
  const stats: AppLaunchStat[] = [
    {
      appKey: "shell:appsfolder\\microsoft.windowsterminal_8wekyb3d8bbwe!app",
      launchCount: 6,
      lastLaunchedMs: now,
    },
  ];

  const view = buildDefaultSearchView(SAMPLE_APPS, stats, 5, 8, now);
  assert.equal(view.frequentCount, 1);
  assert.equal(view.items[0]?.kind, "app");
  assert.equal(view.items[0]?.title, "Windows Terminal");
  assert.equal(view.items.length, SAMPLE_APPS.length);
  const ids = view.items.map((item) => item.id);
  assert.equal(new Set(ids).size, ids.length);
});

test("A-Z jump rail helpers resolve active scroll-spy letter and pointer scrub targets", () => {
  assert.equal(ALPHABET_RAIL_LETTERS.length, 27);
  assert.equal(ALPHABET_RAIL_LETTERS[0], "A");
  assert.equal(ALPHABET_RAIL_LETTERS[25], "Z");
  assert.equal(ALPHABET_RAIL_LETTERS[26], "#");

  const offsets = [
    { letter: "A", offsetTop: 0 },
    { letter: "C", offsetTop: 120 },
    { letter: "M", offsetTop: 340 },
    { letter: "Z", offsetTop: 620 },
  ];
  assert.equal(resolveActiveAlphabetLetter(offsets, 0), "A");
  assert.equal(resolveActiveAlphabetLetter(offsets, 115), "C");
  assert.equal(resolveActiveAlphabetLetter(offsets, 350), "M");
  assert.equal(resolveActiveAlphabetLetter(offsets, 700), "Z");
  assert.equal(resolveActiveAlphabetLetter([], 0), null);

  assert.equal(resolveRailLetterFromPointerY(100, 100, 270, ALPHABET_RAIL_LETTERS), "A");
  assert.equal(resolveRailLetterFromPointerY(90, 100, 270, ALPHABET_RAIL_LETTERS), "A");
  assert.equal(resolveRailLetterFromPointerY(369, 100, 270, ALPHABET_RAIL_LETTERS), "#");
  assert.equal(resolveRailLetterFromPointerY(500, 100, 270, ALPHABET_RAIL_LETTERS), "#");
  assert.equal(resolveRailLetterFromPointerY(100, 100, 0, ALPHABET_RAIL_LETTERS), null);
});

test("resolveSearchNextIndex handles 2D horizontal frequent strip and vertical apps list transitions", () => {
  // Horizontal strip (indices 0..4) + vertical apps list (indices 5..9)
  assert.equal(
    resolveSearchNextIndex({
      currentIndex: 0,
      key: "ArrowRight",
      totalCount: 10,
      frequentCount: 5,
      isHorizontalFrequentActive: true,
    }),
    1,
  );
  assert.equal(
    resolveSearchNextIndex({
      currentIndex: 4,
      key: "ArrowRight",
      totalCount: 10,
      frequentCount: 5,
      isHorizontalFrequentActive: true,
    }),
    0,
  );
  assert.equal(
    resolveSearchNextIndex({
      currentIndex: 0,
      key: "ArrowLeft",
      totalCount: 10,
      frequentCount: 5,
      isHorizontalFrequentActive: true,
    }),
    4,
  );
  assert.equal(
    resolveSearchNextIndex({
      currentIndex: 2,
      key: "ArrowDown",
      totalCount: 10,
      frequentCount: 5,
      isHorizontalFrequentActive: true,
    }),
    5,
  );
  assert.equal(
    resolveSearchNextIndex({
      currentIndex: 2,
      key: "ArrowUp",
      totalCount: 10,
      frequentCount: 5,
      isHorizontalFrequentActive: true,
    }),
    9,
  );

  // When frequentCount === totalCount (no Apps rows below), ArrowDown stays on current tile
  assert.equal(
    resolveSearchNextIndex({
      currentIndex: 2,
      key: "ArrowDown",
      totalCount: 3,
      frequentCount: 3,
      isHorizontalFrequentActive: true,
    }),
    2,
  );

  // Vertical list zone (currentIndex >= frequentCount)
  assert.equal(
    resolveSearchNextIndex({
      currentIndex: 5,
      key: "ArrowUp",
      totalCount: 10,
      frequentCount: 5,
      isHorizontalFrequentActive: true,
    }),
    0,
  );
  assert.equal(
    resolveSearchNextIndex({
      currentIndex: 7,
      key: "ArrowUp",
      totalCount: 10,
      frequentCount: 5,
      isHorizontalFrequentActive: true,
    }),
    6,
  );
  assert.equal(
    resolveSearchNextIndex({
      currentIndex: 9,
      key: "ArrowDown",
      totalCount: 10,
      frequentCount: 5,
      isHorizontalFrequentActive: true,
    }),
    0,
  );
  assert.equal(
    resolveSearchNextIndex({
      currentIndex: 6,
      key: "ArrowLeft",
      totalCount: 10,
      frequentCount: 5,
      isHorizontalFrequentActive: true,
    }),
    null,
  );
  assert.equal(
    resolveSearchNextIndex({
      currentIndex: 6,
      key: "ArrowRight",
      totalCount: 10,
      frequentCount: 5,
      isHorizontalFrequentActive: true,
    }),
    null,
  );

  // Standard vertical mode (active query or no frequent apps)
  assert.equal(
    resolveSearchNextIndex({
      currentIndex: 0,
      key: "ArrowUp",
      totalCount: 6,
      frequentCount: 0,
      isHorizontalFrequentActive: false,
    }),
    5,
  );
  assert.equal(
    resolveSearchNextIndex({
      currentIndex: 5,
      key: "ArrowDown",
      totalCount: 6,
      frequentCount: 0,
      isHorizontalFrequentActive: false,
    }),
    0,
  );
  assert.equal(
    resolveSearchNextIndex({
      currentIndex: 2,
      key: "ArrowLeft",
      totalCount: 6,
      frequentCount: 3,
      isHorizontalFrequentActive: false,
    }),
    null,
  );
  assert.equal(
    resolveSearchNextIndex({
      currentIndex: 0,
      key: "ArrowDown",
      totalCount: 0,
      frequentCount: 0,
      isHorizontalFrequentActive: true,
    }),
    null,
  );
});

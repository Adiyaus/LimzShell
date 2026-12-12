import assert from "node:assert/strict";
import test from "node:test";
import type { InstalledApp } from "../../types/ipc.ts";
import {
  buildSearchResults,
  evaluateInlineMath,
  matchQuickCommand,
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

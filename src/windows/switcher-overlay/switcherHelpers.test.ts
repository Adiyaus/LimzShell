import assert from "node:assert/strict";
import test from "node:test";
import type { RunningApp } from "../../types/ipc.ts";
import {
  filterSwitcherWindows,
  stepSelectionIndex,
} from "./switcherHelpers.ts";

function makeWin(hwnd: number, title: string, processName: string): RunningApp {
  return {
    hwnd,
    title,
    processName,
    executablePath: `C:\\Apps\\${processName}`,
    iconBase64: null,
    isMinimized: false,
    isFocused: hwnd === 1,
    appKey: processName.replace(".exe", ""),
  };
}

test("filterSwitcherWindows matches title, process name, and appKey case-insensitively", () => {
  const list = [
    makeWin(1, "PRD.md - Visual Studio Code", "Code.exe"),
    makeWin(2, "YouTube - Google Chrome", "chrome.exe"),
    makeWin(3, "PowerShell 7", "pwsh.exe"),
  ];

  assert.equal(filterSwitcherWindows(list, "").length, 3);
  assert.deepEqual(
    filterSwitcherWindows(list, "chr").map((w) => w.hwnd),
    [2],
  );
  assert.deepEqual(
    filterSwitcherWindows(list, "prd").map((w) => w.hwnd),
    [1],
  );
  assert.deepEqual(
    filterSwitcherWindows(list, "pw").map((w) => w.hwnd),
    [3],
  );
});

test("stepSelectionIndex wraps forward and backward cleanly", () => {
  assert.equal(stepSelectionIndex(0, 4, false), 1);
  assert.equal(stepSelectionIndex(3, 4, false), 0);
  assert.equal(stepSelectionIndex(0, 4, true), 3);
  assert.equal(stepSelectionIndex(2, 4, true), 1);
  assert.equal(stepSelectionIndex(0, 0, false), 0);
});

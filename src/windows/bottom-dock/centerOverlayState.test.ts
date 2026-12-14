import assert from "node:assert/strict";
import test from "node:test";
import {
  clampSwitcherIndex,
  resolveOverlayBlurCommand,
  resolveOverlayEventTransition,
} from "./centerOverlayState.ts";

test("resolveOverlayEventTransition opens Search/Switcher from idle and respects fullscreen", () => {
  assert.deepEqual(resolveOverlayEventTransition(null, false, "search-open"), {
    nextMode: "search",
    accepted: true,
    shouldResetSwitcher: true,
    shouldResetAutoHidden: true,
  });

  assert.deepEqual(resolveOverlayEventTransition(null, true, "search-open"), {
    nextMode: null,
    accepted: false,
    shouldResetSwitcher: false,
    shouldResetAutoHidden: false,
  });

  assert.deepEqual(resolveOverlayEventTransition(null, false, "switcher-open"), {
    nextMode: "switcher",
    accepted: true,
    shouldResetSwitcher: false,
    shouldResetAutoHidden: true,
  });

  assert.deepEqual(resolveOverlayEventTransition(null, true, "switcher-open"), {
    nextMode: null,
    accepted: false,
    shouldResetSwitcher: false,
    shouldResetAutoHidden: false,
  });
});

test("resolveOverlayEventTransition isolates close events to their active mode and handles handoffs", () => {
  assert.deepEqual(resolveOverlayEventTransition("search", false, "search-close"), {
    nextMode: null,
    accepted: true,
    shouldResetSwitcher: false,
    shouldResetAutoHidden: false,
  });

  assert.deepEqual(resolveOverlayEventTransition("switcher", false, "search-close"), {
    nextMode: "switcher",
    accepted: false,
    shouldResetSwitcher: false,
    shouldResetAutoHidden: false,
  });

  assert.deepEqual(resolveOverlayEventTransition("search", false, "switcher-commit"), {
    nextMode: "search",
    accepted: false,
    shouldResetSwitcher: false,
    shouldResetAutoHidden: false,
  });

  assert.deepEqual(resolveOverlayEventTransition("switcher", false, "switcher-commit"), {
    nextMode: null,
    accepted: true,
    shouldResetSwitcher: true,
    shouldResetAutoHidden: false,
  });

  assert.deepEqual(resolveOverlayEventTransition("switcher", false, "switcher-cancel"), {
    nextMode: null,
    accepted: true,
    shouldResetSwitcher: true,
    shouldResetAutoHidden: false,
  });

  assert.deepEqual(resolveOverlayEventTransition("switcher", false, "search-open"), {
    nextMode: "search",
    accepted: true,
    shouldResetSwitcher: true,
    shouldResetAutoHidden: true,
  });
});

test("clampSwitcherIndex handles empty lists, negative values, floats, and upper bounds", () => {
  assert.equal(clampSwitcherIndex(1, 4), 1);
  assert.equal(clampSwitcherIndex(99, 4), 3);
  assert.equal(clampSwitcherIndex(-2, 4), 0);
  assert.equal(clampSwitcherIndex(Number.NaN, 4), 0);
  assert.equal(clampSwitcherIndex(2.8, 4), 2);
  assert.equal(clampSwitcherIndex(1, 0), 0);
});

test("resolveOverlayBlurCommand protects Search and Switcher within their open grace windows", () => {
  assert.equal(
    resolveOverlayBlurCommand({
      mode: "search",
      nowMs: 1150,
      searchOpenedAtMs: 1000,
      switcherOpenedAtMs: 0,
      searchGraceMs: 200,
      switcherGraceMs: 250,
    }),
    "ignore",
  );

  assert.equal(
    resolveOverlayBlurCommand({
      mode: "search",
      nowMs: 1200,
      searchOpenedAtMs: 1000,
      switcherOpenedAtMs: 0,
      searchGraceMs: 200,
      switcherGraceMs: 250,
    }),
    "hide-search",
  );

  assert.equal(
    resolveOverlayBlurCommand({
      mode: "switcher",
      nowMs: 2249,
      searchOpenedAtMs: 0,
      switcherOpenedAtMs: 2000,
      searchGraceMs: 200,
      switcherGraceMs: 250,
    }),
    "ignore",
  );

  assert.equal(
    resolveOverlayBlurCommand({
      mode: "switcher",
      nowMs: 2250,
      searchOpenedAtMs: 0,
      switcherOpenedAtMs: 2000,
      searchGraceMs: 200,
      switcherGraceMs: 250,
    }),
    "hide-switcher",
  );

  assert.equal(
    resolveOverlayBlurCommand({
      mode: null,
      nowMs: 2250,
      searchOpenedAtMs: 0,
      switcherOpenedAtMs: 0,
      searchGraceMs: 200,
      switcherGraceMs: 250,
    }),
    "close-all",
  );
});

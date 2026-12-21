import assert from "node:assert/strict";
import test from "node:test";
import {
  ACCENT_COLOR_PRESETS,
  applyAccentColorToDocument,
  normalizeShellCustomizationConfig,
  resolveAccentColorPreset,
} from "../../stores/shellCustomization.ts";

test("resolveAccentColorPreset accepts all 5 curated presets and falls back to indigo", () => {
  assert.equal(resolveAccentColorPreset("indigo"), "indigo");
  assert.equal(resolveAccentColorPreset("emerald"), "emerald");
  assert.equal(resolveAccentColorPreset("amber"), "amber");
  assert.equal(resolveAccentColorPreset("rose"), "rose");
  assert.equal(resolveAccentColorPreset("ice"), "ice");
  assert.equal(resolveAccentColorPreset("neon-pink"), "indigo");
  assert.equal(resolveAccentColorPreset(undefined), "indigo");
  assert.equal(resolveAccentColorPreset(null), "indigo");
});

test("ACCENT_COLOR_PRESETS exposes all 5 curated presets with indigo first", () => {
  assert.deepEqual(
    ACCENT_COLOR_PRESETS.map((p) => p.id),
    ["indigo", "emerald", "amber", "rose", "ice"],
  );
  assert.equal(ACCENT_COLOR_PRESETS[0].swatchHex.toUpperCase(), "#8B9DFF");
});

test("normalizeShellCustomizationConfig defaults missing or invalid accentColor to indigo", () => {
  const legacy = normalizeShellCustomizationConfig({ topPillSize: "large" });
  assert.equal(legacy.accentColor, "indigo");

  const valid = normalizeShellCustomizationConfig({ accentColor: "rose" });
  assert.equal(valid.accentColor, "rose");

  const invalid = normalizeShellCustomizationConfig({ accentColor: "purple" });
  assert.equal(invalid.accentColor, "indigo");
});

test("applyAccentColorToDocument sets data-accent attribute on root element", () => {
  const attrs = new Map<string, string>();
  const mockRoot = {
    setAttribute(name: string, value: string) {
      attrs.set(name, value);
    },
  };
  applyAccentColorToDocument("ice", mockRoot);
  assert.equal(attrs.get("data-accent"), "ice");
});

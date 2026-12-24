import assert from "node:assert/strict";
import test from "node:test";
import {
  BOTTOM_DOCK_LAYOUT_MODES,
  SHELL_BORDER_STYLES,
  SHELL_SHAPE_PROFILES,
  SURFACE_THEME_PRESETS,
  applyShellAppearanceToDocument,
  createDefaultShellCustomizationConfig,
  isDefaultShellCustomization,
  normalizeShellCustomizationConfig,
  resolveBottomDockLayoutMode,
  resolveShapeBorderRadius,
  resolveShellBorderStyle,
  resolveShellShapeProfile,
  resolveSurfaceThemePreset,
  sanitizeShellScalePercent,
} from "../../stores/shellCustomization.ts";
import { computeTopPillMorphMetrics } from "../top-pill/topPillStateMachine.ts";
import { computeIslandTargetMetrics } from "./dockHelpers.ts";

test("theme, shape, and border resolvers accept valid values and fall back safely", () => {
  assert.equal(resolveSurfaceThemePreset("obsidian"), "obsidian");
  assert.equal(resolveSurfaceThemePreset("liquid-glass"), "liquid-glass");
  assert.equal(resolveSurfaceThemePreset("daylight-glass"), "daylight-glass");
  assert.equal(resolveSurfaceThemePreset("cyber-hud"), "cyber-hud");
  assert.equal(resolveSurfaceThemePreset("warm-studio"), "warm-studio");
  assert.equal(resolveSurfaceThemePreset("neon-vapor"), "obsidian");
  assert.equal(resolveSurfaceThemePreset(undefined), "obsidian");

  assert.equal(resolveShellShapeProfile("pill"), "pill");
  assert.equal(resolveShellShapeProfile("squircle"), "squircle");
  assert.equal(resolveShellShapeProfile("sharp"), "sharp");
  assert.equal(resolveShellShapeProfile("round"), "pill");
  assert.equal(resolveShellShapeProfile(null), "pill");

  assert.equal(resolveShellBorderStyle("subtle"), "subtle");
  assert.equal(resolveShellBorderStyle("crisp"), "crisp");
  assert.equal(resolveShellBorderStyle("heavy"), "subtle");
  assert.equal(resolveShellBorderStyle(42), "subtle");
});

test("preset metadata exposes all 5 surface themes, 3 shape profiles, and 2 border styles", () => {
  assert.deepEqual(
    SURFACE_THEME_PRESETS.map((t) => t.id),
    ["obsidian", "liquid-glass", "daylight-glass", "cyber-hud", "warm-studio"],
  );
  assert.equal(
    SURFACE_THEME_PRESETS.find((t) => t.id === "daylight-glass")?.isLight,
    true,
  );
  assert.equal(
    SURFACE_THEME_PRESETS.find((t) => t.id === "obsidian")?.isLight,
    false,
  );
  assert.deepEqual(
    SHELL_SHAPE_PROFILES.map((s) => s.id),
    ["pill", "squircle", "sharp"],
  );
  assert.deepEqual(
    SHELL_BORDER_STYLES.map((b) => b.id),
    ["subtle", "crisp"],
  );
});

test("normalizeShellCustomizationConfig and isDefaultShellCustomization handle v1.5.1 legacy payloads", () => {
  const legacy = normalizeShellCustomizationConfig({
    topPillSize: "default",
    accentColor: "emerald",
  });
  assert.equal(legacy.surfaceTheme, "obsidian");
  assert.equal(legacy.shapeProfile, "pill");
  assert.equal(legacy.borderStyle, "subtle");
  assert.equal(isDefaultShellCustomization(legacy), false);

  const defaults = createDefaultShellCustomizationConfig();
  assert.equal(isDefaultShellCustomization(defaults), true);
  assert.equal(
    isDefaultShellCustomization({ ...defaults, surfaceTheme: "daylight-glass" }),
    false,
  );
  assert.equal(
    isDefaultShellCustomization({ ...defaults, shapeProfile: "sharp" }),
    false,
  );
  assert.equal(
    isDefaultShellCustomization({ ...defaults, borderStyle: "crisp" }),
    false,
  );
});

test("applyShellAppearanceToDocument sets all 4 data attributes atomically with safe fallbacks", () => {
  const attrs = new Map<string, string>();
  const mockRoot = {
    setAttribute(name: string, value: string) {
      attrs.set(name, value);
    },
  };

  applyShellAppearanceToDocument(
    {
      surfaceTheme: "daylight-glass",
      shapeProfile: "squircle",
      borderStyle: "crisp",
      accentColor: "emerald",
    },
    mockRoot,
  );

  assert.equal(attrs.get("data-theme"), "daylight-glass");
  assert.equal(attrs.get("data-shape"), "squircle");
  assert.equal(attrs.get("data-border"), "crisp");
  assert.equal(attrs.get("data-accent"), "emerald");
});

test("resolveShapeBorderRadius and morph metrics return numeric radii per shape profile", () => {
  assert.equal(resolveShapeBorderRadius("pill", 20, "pill"), 20);
  assert.equal(resolveShapeBorderRadius("squircle", 20, "pill"), 14);
  assert.equal(resolveShapeBorderRadius("sharp", 20, "pill"), 6);

  assert.equal(resolveShapeBorderRadius("pill", 31, "dock"), 31);
  assert.equal(resolveShapeBorderRadius("squircle", 31, "dock"), 16);
  assert.equal(resolveShapeBorderRadius("sharp", 31, "dock"), 8);

  assert.equal(resolveShapeBorderRadius("pill", 28, "panel"), 28);
  assert.equal(resolveShapeBorderRadius("squircle", 28, "panel"), 16);
  assert.equal(resolveShapeBorderRadius("sharp", 28, "panel"), 8);

  const pillIdleSharp = computeTopPillMorphMetrics({
    mode: "idle",
    idleWidth: 224,
    measuredExpandedHeight: 236,
    measuredNotifHeight: 106,
    measuredToastHeight: 100,
    sizePreset: "default",
    shapeProfile: "sharp",
  });
  assert.equal(pillIdleSharp.borderRadius, 6);

  const pillExpandedSquircle = computeTopPillMorphMetrics({
    mode: "manualExpanded",
    idleWidth: 224,
    measuredExpandedHeight: 236,
    measuredNotifHeight: 106,
    measuredToastHeight: 100,
    sizePreset: "default",
    shapeProfile: "squircle",
  });
  assert.equal(pillExpandedSquircle.borderRadius, 16);

  const dockIdleSquircle = computeIslandTargetMetrics({
    isExpanded: false,
    idleWidth: 240,
    expandedMinWidth: 360,
    expandedContentHeight: 240,
    shapeProfile: "squircle",
  });
  assert.equal(dockIdleSquircle.borderRadius, 16);

  const dockExpandedSharp = computeIslandTargetMetrics({
    isExpanded: true,
    idleWidth: 240,
    expandedMinWidth: 360,
    expandedContentHeight: 240,
    shapeProfile: "sharp",
  });
  assert.equal(dockExpandedSharp.borderRadius, 8);
});

test("sanitizeShellScalePercent clamps 75-115, snaps to step 5, and integrates with customization normalization", () => {
  assert.equal(sanitizeShellScalePercent(undefined), 100);
  assert.equal(sanitizeShellScalePercent(Number.NaN), 100);
  assert.equal(sanitizeShellScalePercent(0), 75);
  assert.equal(sanitizeShellScalePercent(77), 75);
  assert.equal(sanitizeShellScalePercent(78), 80);
  assert.equal(sanitizeShellScalePercent(100), 100);
  assert.equal(sanitizeShellScalePercent(103), 105);
  assert.equal(sanitizeShellScalePercent(113), 115);
  assert.equal(sanitizeShellScalePercent(180), 115);

  const normalized = normalizeShellCustomizationConfig({
    topPillScalePercent: 60,
    bottomDockScalePercent: 112,
  });
  assert.equal(normalized.topPillScalePercent, 75);
  assert.equal(normalized.bottomDockScalePercent, 110);
  assert.equal(isDefaultShellCustomization(normalized), false);

  const defaults = createDefaultShellCustomizationConfig();
  assert.equal(defaults.topPillScalePercent, 100);
  assert.equal(defaults.bottomDockScalePercent, 100);
  assert.equal(isDefaultShellCustomization(defaults), true);
});

test("top-floating-split layout mode is registered, normalized, and synced to data-dock-layout", () => {
  assert.ok(
    BOTTOM_DOCK_LAYOUT_MODES.some(
      (m) => m.id === "top-floating-split" && m.label === "Top Split",
    ),
  );
  assert.equal(
    resolveBottomDockLayoutMode("top-floating-split"),
    "top-floating-split",
  );
  const normalized = normalizeShellCustomizationConfig({
    bottomDockLayoutMode: "top-floating-split",
  });
  assert.equal(normalized.bottomDockLayoutMode, "top-floating-split");
  assert.equal(isDefaultShellCustomization(normalized), false);

  const attrs = new Map<string, string>();
  applyShellAppearanceToDocument(normalized, {
    setAttribute(name, value) {
      attrs.set(name, value);
    },
  });
  assert.equal(attrs.get("data-dock-layout"), "top-floating-split");
});

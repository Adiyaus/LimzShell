import { m, type Transition } from "framer-motion";
import {
  ACCENT_COLOR_PRESETS,
  SHELL_BORDER_STYLES,
  SHELL_SHAPE_PROFILES,
  SURFACE_THEME_PRESETS,
} from "@/stores/shellCustomization";
import type { ShellBorderStyle, ShellCustomizationConfig, ShellShapeProfile } from "@/types/ipc";
import { SegmentedPills } from "./SegmentedPills";

const SHAPE_PROFILE_OPTIONS: ReadonlyArray<{ value: ShellShapeProfile; label: string }> =
  SHELL_SHAPE_PROFILES.map((s) => ({ value: s.id, label: s.label }));

const BORDER_STYLE_OPTIONS: ReadonlyArray<{ value: ShellBorderStyle; label: string }> =
  SHELL_BORDER_STYLES.map((b) => ({ value: b.id, label: b.label }));

interface CustomizationAppearanceSectionProps {
  customization: ShellCustomizationConfig;
  indicatorTransition: Transition;
  onUpdateCustomization: (patch: Partial<ShellCustomizationConfig>) => void;
}

export function CustomizationAppearanceSection({
  customization,
  indicatorTransition,
  onUpdateCustomization,
}: CustomizationAppearanceSectionProps) {
  const activeThemeLabel =
    SURFACE_THEME_PRESETS.find((t) => t.id === customization.surfaceTheme)?.label ?? "Obsidian";

  return (
    <div className="space-y-3 pb-3">
      <p className="section-label">Surface &amp; style</p>

      <div>
        <div className="mb-1.5 flex items-center justify-between">
          <span className="text-[13.5px] font-medium text-[var(--shell-text-body)]">
            Surface Theme
          </span>
          <span className="text-[12px] text-[var(--shell-text-secondary)]">{activeThemeLabel}</span>
        </div>
        <div role="group" aria-label="Surface Theme Presets" className="grid grid-cols-3 gap-1.5">
          {SURFACE_THEME_PRESETS.map((theme) => {
            const selected = customization.surfaceTheme === theme.id;
            return (
              <m.button
                key={theme.id}
                type="button"
                whileTap={{ scale: 0.96 }}
                aria-pressed={selected}
                aria-label={`${theme.label} surface theme`}
                title={theme.label}
                onClick={() => onUpdateCustomization({ surfaceTheme: theme.id })}
                className={`ui-transition flex flex-col items-stretch gap-1 rounded-[var(--shell-radius-sm)] p-1.5 text-left ${
                  selected
                    ? "surface-selected text-[var(--shell-text-primary)] ring-1 ring-[var(--accent-primary)]"
                    : "text-[var(--shell-text-secondary)] hover:bg-[var(--shell-hover-bg)] hover:text-[var(--shell-text-body)]"
                }`}
              >
                <span
                  aria-hidden="true"
                  className="relative flex h-6 w-full items-center justify-between overflow-hidden rounded-[6px] px-2"
                  style={{
                    background: `${theme.previewSheen}, ${theme.previewSurface}`,
                    border: `1px solid ${theme.previewBorder}`,
                  }}
                >
                  <span
                    className="h-[3px] w-7 rounded-full opacity-90"
                    style={{ backgroundColor: theme.previewInk }}
                  />
                  <span
                    className="h-1.5 w-1.5 rounded-full"
                    style={{ backgroundColor: "var(--accent-primary)" }}
                  />
                </span>
                <span className="truncate px-0.5 text-[11px] leading-tight font-medium">
                  {theme.label}
                </span>
              </m.button>
            );
          })}
        </div>
      </div>

      <div>
        <div className="mb-1.5 flex items-center justify-between">
          <span className="text-[13.5px] font-medium text-[var(--shell-text-body)]">
            Shape Profile
          </span>
          <span className="text-[12px] text-[var(--shell-text-secondary)] capitalize">
            {customization.shapeProfile}
          </span>
        </div>
        <SegmentedPills
          ariaLabel="Shape Profile"
          indicatorTransition={indicatorTransition}
          options={SHAPE_PROFILE_OPTIONS}
          value={customization.shapeProfile}
          onChange={(shapeProfile) => onUpdateCustomization({ shapeProfile })}
        />
      </div>

      <div>
        <div className="mb-1.5 flex items-center justify-between">
          <span className="text-[13.5px] font-medium text-[var(--shell-text-body)]">
            Border Style
          </span>
          <span className="text-[12px] text-[var(--shell-text-secondary)] capitalize">
            {customization.borderStyle}
          </span>
        </div>
        <SegmentedPills
          ariaLabel="Border Style"
          indicatorTransition={indicatorTransition}
          options={BORDER_STYLE_OPTIONS}
          value={customization.borderStyle}
          onChange={(borderStyle) => onUpdateCustomization({ borderStyle })}
        />
      </div>

      <div>
        <div className="mb-1.5 flex items-center justify-between">
          <span className="text-[13.5px] font-medium text-[var(--shell-text-body)]">
            Accent Color
          </span>
          <span className="text-[12px] text-[var(--shell-text-secondary)] capitalize">
            {customization.accentColor}
          </span>
        </div>
        <div role="group" aria-label="Accent Color Presets" className="grid grid-cols-5 gap-1.5">
          {ACCENT_COLOR_PRESETS.map((preset) => {
            const selected = customization.accentColor === preset.id;
            return (
              <m.button
                key={preset.id}
                type="button"
                whileTap={{ scale: 0.95 }}
                aria-pressed={selected}
                aria-label={`${preset.label} accent color`}
                title={preset.label}
                onClick={() => onUpdateCustomization({ accentColor: preset.id })}
                className={`ui-transition flex flex-col items-center justify-center gap-1 rounded-[var(--shell-radius-sm)] py-1.5 text-[11px] font-medium ${
                  selected
                    ? "bg-[var(--shell-active-bg)] text-[var(--shell-text-primary)] ring-1 ring-[var(--accent-primary)]"
                    : "text-[var(--shell-text-secondary)] hover:bg-[var(--shell-hover-bg)] hover:text-[var(--shell-text-body)]"
                }`}
              >
                <span
                  aria-hidden="true"
                  className={`h-3.5 w-3.5 rounded-full transition-transform duration-150 ${
                    selected
                      ? "scale-110 ring-2 ring-[var(--shell-text-primary)] ring-offset-1 ring-offset-[var(--shell-ring-offset)]"
                      : ""
                  }`}
                  style={{ backgroundColor: preset.swatchHex }}
                />
                <span>{preset.label}</span>
              </m.button>
            );
          })}
        </div>
      </div>
    </div>
  );
}

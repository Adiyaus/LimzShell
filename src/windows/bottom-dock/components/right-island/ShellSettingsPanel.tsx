import { lazy, Suspense, useState } from "react";
import { AnimatePresence, m } from "framer-motion";
import { IconArrowLeft, IconSettings, IconSliders } from "@/components/icons/ShellIcons";
import { resolveShellSpringPresets } from "@/stores/shellCustomization";
import type { ShellCustomizationConfig, TaskbarSettings } from "@/types/ipc";
import type { ShellSettingsSubTab } from "../../QuickControlsPill";
import type { WeatherLocation } from "../../dockHelpers";

const loadSettingsGeneralTab = () =>
  import("./SettingsGeneralTab").then((mod) => ({ default: mod.SettingsGeneralTab }));
const loadSettingsCustomizationTab = () =>
  import("./SettingsCustomizationTab").then((mod) => ({
    default: mod.SettingsCustomizationTab,
  }));

const SettingsGeneralTab = lazy(loadSettingsGeneralTab);
const SettingsCustomizationTab = lazy(loadSettingsCustomizationTab);

export function preloadSettingsGeneralTab() {
  void loadSettingsGeneralTab();
}

export function preloadSettingsCustomizationTab() {
  void loadSettingsCustomizationTab();
}

interface ShellSettingsPanelProps {
  taskbarSettings: TaskbarSettings;
  customization: ShellCustomizationConfig;
  onBack: () => void;
  onUpdateTaskbarSettings: (next: TaskbarSettings) => void;
  onUpdateCustomization: (patch: Partial<ShellCustomizationConfig>) => void;
  onResetCustomization: () => void;
  onWeatherLocationResolved?: (loc: WeatherLocation) => void;
  onTestPomodoroChime: () => void;
  onQuitLimzShell: () => void;
}

export function ShellSettingsPanel({
  taskbarSettings,
  customization,
  onBack,
  onUpdateTaskbarSettings,
  onUpdateCustomization,
  onResetCustomization,
  onWeatherLocationResolved,
  onTestPomodoroChime,
  onQuitLimzShell,
}: ShellSettingsPanelProps) {
  const [shellTab, setShellTab] = useState<ShellSettingsSubTab>("general");
  const springs = resolveShellSpringPresets(customization.animationStyle);

  return (
    <div>
      <div className="mb-2.5 flex items-center justify-between gap-2">
        <div className="flex items-center gap-1.5">
          <m.button
            type="button"
            whileTap={{ scale: 0.95 }}
            onClick={onBack}
            aria-label="Back to Control Center"
            title="Back"
            className="ui-transition flex h-7 w-7 items-center justify-center rounded-[var(--shell-radius-inner)] text-[var(--shell-text-secondary)] hover:bg-[var(--shell-hover-bg)] hover:text-[var(--shell-text-primary)]"
          >
            <IconArrowLeft className="h-4 w-4" />
          </m.button>
          <span className="text-[14px] font-semibold tracking-[-0.015em] text-[var(--shell-text-primary)]">
            Shell Settings
          </span>
        </div>
        <span className="text-[12px] font-medium text-[var(--shell-text-secondary)]">
          {taskbarSettings.hideTaskbar ? "Taskbar Hidden" : "Taskbar Visible"}
        </span>
      </div>

      <div
        role="tablist"
        aria-label="Settings Categories"
        className="mb-2.5 grid grid-cols-2 border-b border-[var(--shell-divider)]"
      >
        {(
          [
            { id: "general", label: "General", Icon: IconSettings },
            { id: "customization", label: "Customization", Icon: IconSliders },
          ] as const
        ).map(({ id, label, Icon }) => {
          const active = shellTab === id;
          return (
            <m.button
              key={id}
              type="button"
              role="tab"
              whileTap={{ scale: 0.95 }}
              aria-selected={active}
              onPointerEnter={() =>
                id === "general" ? preloadSettingsGeneralTab() : preloadSettingsCustomizationTab()
              }
              onFocus={() =>
                id === "general" ? preloadSettingsGeneralTab() : preloadSettingsCustomizationTab()
              }
              onClick={() => setShellTab(id)}
              className={`ui-transition relative flex items-center justify-center gap-1.5 py-2 text-[13.5px] font-medium ${
                active
                  ? "text-[var(--shell-text-primary)]"
                  : "text-[var(--shell-text-secondary)] hover:text-[var(--shell-text-body)]"
              }`}
            >
              <Icon active={active} className="h-4 w-4" />
              <span>{label}</span>
              {active && (
                <m.span
                  layoutId="shell-settings-subtab-pill"
                  transition={springs.indicatorTransition}
                  className="active-indicator-h absolute inset-x-6 bottom-0"
                />
              )}
            </m.button>
          );
        })}
      </div>

      <Suspense fallback={null}>
        <AnimatePresence mode="wait" initial={false}>
          {shellTab === "general" ? (
            <SettingsGeneralTab
              taskbarSettings={taskbarSettings}
              customization={customization}
              indicatorTransition={springs.indicatorTransition}
              contentTransition={springs.contentTransition}
              onUpdateTaskbarSettings={onUpdateTaskbarSettings}
              onUpdateCustomization={onUpdateCustomization}
              onWeatherLocationResolved={onWeatherLocationResolved}
              onQuitLimzShell={onQuitLimzShell}
            />
          ) : (
            <SettingsCustomizationTab
              customization={customization}
              indicatorTransition={springs.indicatorTransition}
              contentTransition={springs.contentTransition}
              onUpdateCustomization={onUpdateCustomization}
              onResetCustomization={onResetCustomization}
              onTestPomodoroChime={onTestPomodoroChime}
            />
          )}
        </AnimatePresence>
      </Suspense>
    </div>
  );
}

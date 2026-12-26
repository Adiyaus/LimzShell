import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { m, type Transition } from "framer-motion";
import type { MonitorInfo, ShellCustomizationConfig } from "@/types/ipc";
import { CustomizationAppearanceSection } from "./CustomizationAppearanceSection";
import { CustomizationBehaviorSection } from "./CustomizationBehaviorSection";
import { CustomizationLayoutSection } from "./CustomizationLayoutSection";
import { CustomizationScalingSection } from "./CustomizationScalingSection";

interface SettingsCustomizationTabProps {
  customization: ShellCustomizationConfig;
  indicatorTransition: Transition;
  contentTransition: Transition;
  onUpdateCustomization: (patch: Partial<ShellCustomizationConfig>) => void;
  onResetCustomization: () => void;
  onTestPomodoroChime: () => void;
}

export function SettingsCustomizationTab({
  customization,
  indicatorTransition,
  contentTransition,
  onUpdateCustomization,
  onResetCustomization,
  onTestPomodoroChime,
}: SettingsCustomizationTabProps) {
  const [resetConfirmed, setResetConfirmed] = useState(false);
  const [monitors, setMonitors] = useState<MonitorInfo[]>([]);
  const [monitorsLoading, setMonitorsLoading] = useState(true);
  const [monitorsError, setMonitorsError] = useState(false);
  const resetTimerRef = useRef<number | null>(null);
  const mountedRef = useRef(true);

  const loadMonitors = useCallback(async () => {
    setMonitorsLoading(true);
    setMonitorsError(false);
    try {
      const list = await invoke<MonitorInfo[]>("list_available_monitors");
      if (mountedRef.current) {
        setMonitors(Array.isArray(list) ? list : []);
      }
    } catch {
      if (mountedRef.current) {
        setMonitorsError(true);
      }
    } finally {
      if (mountedRef.current) {
        setMonitorsLoading(false);
      }
    }
  }, []);

  useEffect(() => {
    mountedRef.current = true;
    void loadMonitors();
    return () => {
      mountedRef.current = false;
      if (resetTimerRef.current !== null) {
        window.clearTimeout(resetTimerRef.current);
      }
    };
  }, [loadMonitors]);

  const savedTargetDisconnected =
    !monitorsLoading &&
    !monitorsError &&
    customization.targetMonitorId !== "primary" &&
    !monitors.some((mon) => mon.id === customization.targetMonitorId);

  const isTopSplit = customization.bottomDockLayoutMode === "top-floating-split";

  const handleTriggerReset = () => {
    onResetCustomization();
    setResetConfirmed(true);
    if (resetTimerRef.current !== null) {
      window.clearTimeout(resetTimerRef.current);
    }
    resetTimerRef.current = window.setTimeout(() => {
      resetTimerRef.current = null;
      setResetConfirmed(false);
    }, 1500);
  };

  return (
    <m.div
      key="shell-tab-customization"
      initial={{ opacity: 0, scale: 0.97, y: 3 }}
      animate={{ opacity: 1, scale: 1, y: 0 }}
      exit={{ opacity: 0, scale: 0.98, y: 2 }}
      transition={contentTransition}
      className="pill-scroll max-h-[346px] divide-y divide-[var(--shell-divider)] overflow-y-auto pr-1"
    >
      <CustomizationAppearanceSection
        customization={customization}
        indicatorTransition={indicatorTransition}
        onUpdateCustomization={onUpdateCustomization}
      />

      <CustomizationLayoutSection
        customization={customization}
        indicatorTransition={indicatorTransition}
        monitors={monitors}
        monitorsLoading={monitorsLoading}
        monitorsError={monitorsError}
        savedTargetDisconnected={savedTargetDisconnected}
        onRefreshMonitors={() => {
          void loadMonitors();
        }}
        onUpdateCustomization={onUpdateCustomization}
      />

      <CustomizationScalingSection
        customization={customization}
        indicatorTransition={indicatorTransition}
        isTopSplit={isTopSplit}
        onUpdateCustomization={onUpdateCustomization}
      />

      <CustomizationBehaviorSection
        customization={customization}
        indicatorTransition={indicatorTransition}
        isTopSplit={isTopSplit}
        resetConfirmed={resetConfirmed}
        onUpdateCustomization={onUpdateCustomization}
        onTestPomodoroChime={onTestPomodoroChime}
        onTriggerReset={handleTriggerReset}
      />
    </m.div>
  );
}

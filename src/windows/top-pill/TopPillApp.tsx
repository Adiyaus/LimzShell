import { useEffect } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { recordDiagnosticError } from "@/lib/diagnostics";
import { applyShellAppearanceToDocument } from "@/stores/shellCustomization";
import { useShellStore } from "@/stores/useShellStore";
import { SHELL_EVENTS, type ShellCustomizationConfig } from "@/types/ipc";
import { TopPillCore } from "./TopPillCore";

export function TopPillApp() {
  const customization = useShellStore((s) => s.customization);
  const setCustomization = useShellStore((s) => s.setCustomization);

  useEffect(() => {
    applyShellAppearanceToDocument(customization);
  }, [
    customization.surfaceTheme,
    customization.shapeProfile,
    customization.borderStyle,
    customization.accentColor,
    customization.topPillLayoutMode,
    customization.bottomDockLayoutMode,
  ]);

  // Keep lightweight customization sync alive even when TopPillCore is unmounted in TopFloatingSplit.
  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | null = null;

    void invoke<ShellCustomizationConfig>("get_shell_customization")
      .then((v) => {
        if (active) setCustomization(v);
      })
      .catch((err) => recordDiagnosticError("pill.guard.get_shell_customization", err));

    void listen<ShellCustomizationConfig>(
      SHELL_EVENTS.SHELL_CUSTOMIZATION_UPDATED,
      (event) => {
        if (active) setCustomization(event.payload);
      },
    )
      .then((fn) => {
        if (active) unlisten = fn;
        else fn();
      })
      .catch((err) => recordDiagnosticError("pill.guard.listen_customization", err));

    return () => {
      active = false;
      unlisten?.();
    };
  }, [setCustomization]);

  if (customization.bottomDockLayoutMode === "top-floating-split") {
    return null;
  }

  return <TopPillCore hostMode="standalone" />;
}

import { Layers } from "lucide-react";
import { GlassSurface } from "@/components/glass/GlassSurface";

export function SwitcherOverlayApp() {
  return (
    <div className="flex h-full w-full items-center justify-center bg-transparent p-4">
      <GlassSurface className="w-full max-w-2xl rounded-2xl px-5 py-4">
        <div className="flex items-center gap-2.5 text-sm text-white/75">
          <Layers className="h-4 w-4 text-sky-300" />
          <span>LimzShell Alt+Tab Switcher — Phase 4 Stub</span>
        </div>
      </GlassSurface>
    </div>
  );
}

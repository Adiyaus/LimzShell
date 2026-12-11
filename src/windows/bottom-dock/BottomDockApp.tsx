import { Cpu, LayoutGrid, SlidersHorizontal } from "lucide-react";
import { GlassSurface } from "@/components/glass/GlassSurface";
import { useShellStore } from "@/stores/useShellStore";

export function BottomDockApp() {
  const isFullscreenHidden = useShellStore((s) => s.isFullscreenHidden);

  if (isFullscreenHidden) {
    return null;
  }

  return (
    <div className="flex h-full w-full items-end justify-center gap-2.5 bg-transparent pb-2.5">
      <GlassSurface className="flex items-center gap-2 px-3 py-2 text-xs text-white/75">
        <Cpu className="h-3.5 w-3.5 text-sky-300" />
        <span className="tabular-nums">System</span>
      </GlassSurface>

      <GlassSurface className="flex items-center gap-2 px-4 py-2 text-xs font-medium text-white/90">
        <LayoutGrid className="h-4 w-4 text-white/80" />
        <span>LimzShell Dock</span>
      </GlassSurface>

      <GlassSurface className="flex items-center gap-2 px-3 py-2 text-xs text-white/75">
        <SlidersHorizontal className="h-3.5 w-3.5 text-emerald-300" />
        <span>Quick Controls</span>
      </GlassSurface>
    </div>
  );
}

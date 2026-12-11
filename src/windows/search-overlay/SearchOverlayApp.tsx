import { Search } from "lucide-react";
import { GlassSurface } from "@/components/glass/GlassSurface";

export function SearchOverlayApp() {
  return (
    <div className="flex h-full w-full items-start justify-center bg-transparent pt-6">
      <GlassSurface className="w-full max-w-xl rounded-2xl px-4 py-3">
        <div className="flex items-center gap-3 text-sm text-white/70">
          <Search className="h-4 w-4 text-white/60" />
          <span>LimzShell Search Launcher — Phase 4 Stub</span>
        </div>
      </GlassSurface>
    </div>
  );
}

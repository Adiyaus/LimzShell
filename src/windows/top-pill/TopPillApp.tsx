import { useEffect, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import { Clock, Sparkles } from "lucide-react";
import { GlassSurface } from "@/components/glass/GlassSurface";
import { useShellStore } from "@/stores/useShellStore";

function formatClock(date: Date): string {
  return date.toLocaleTimeString([], {
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
    hour12: false,
  });
}

function formatDate(date: Date): string {
  return date.toLocaleDateString([], {
    weekday: "short",
    day: "2-digit",
    month: "short",
  });
}

export function TopPillApp() {
  const [now, setNow] = useState<Date>(() => new Date());
  const { isFullscreenHidden, isPillExpanded, togglePillExpanded } =
    useShellStore();

  useEffect(() => {
    const timer = window.setInterval(() => {
      setNow(new Date());
    }, 1000);
    return () => window.clearInterval(timer);
  }, []);

  return (
    <div className="flex h-full w-full items-start justify-center bg-transparent pt-2">
      <AnimatePresence>
        {!isFullscreenHidden && (
          <GlassSurface
            layout
            initial={{ opacity: 0, y: -12, scale: 0.96 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: -12, scale: 0.96 }}
            onClick={togglePillExpanded}
            className={`cursor-pointer px-4 py-1.5 ${
              isPillExpanded ? "rounded-2xl" : "rounded-full"
            }`}
          >
            <div className="flex items-center gap-3">
              <span className="h-2 w-2 rounded-full bg-emerald-400 shadow-[0_0_8px_rgba(52,211,153,0.8)]" />
              <div className="flex items-center gap-1.5 text-xs font-medium tracking-wide text-white/95 tabular-nums">
                <Clock className="h-3.5 w-3.5 text-white/70" />
                <span>{formatClock(now)}</span>
              </div>
              <span className="text-[11px] text-white/60">
                {formatDate(now)}
              </span>
            </div>

            <AnimatePresence initial={false}>
              {isPillExpanded && (
                <motion.div
                  layout
                  initial={{ opacity: 0, height: 0 }}
                  animate={{ opacity: 1, height: "auto" }}
                  exit={{ opacity: 0, height: 0 }}
                  className="mt-2 overflow-hidden border-t border-white/10 pt-2 text-[11px] text-white/70"
                >
                  <div className="flex items-center gap-1.5">
                    <Sparkles className="h-3.5 w-3.5 text-sky-300" />
                    <span>LimzShell Top Pill — Phase 0 Ready</span>
                  </div>
                </motion.div>
              )}
            </AnimatePresence>
          </GlassSurface>
        )}
      </AnimatePresence>
    </div>
  );
}

import { useLayoutEffect, useRef, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import { AppWindow, X } from "lucide-react";
import type { WindowPreview } from "@/types/ipc";
import {
  PREVIEW_MAX_WINDOWS,
  clampPreviewOffsetX,
  computePreviewCardWidth,
  type DockDisplayItem,
} from "./dockHelpers";

const PREVIEW_SLIDE_SPRING = {
  type: "spring" as const,
  stiffness: 460,
  damping: 34,
  mass: 0.72,
};

interface DockWindowPreviewShelfProps {
  item: DockDisplayItem;
  resolvedIcon: string | null;
  previews: WindowPreview[];
  loading: boolean;
  offsetFromCenter: number;
  onMouseEnter: () => void;
  onMouseLeave: () => void;
  onFocusWindow: (hwnd: number) => void;
  onCloseWindow: (hwnd: number) => void;
}

export function DockWindowPreviewShelf({
  item,
  resolvedIcon,
  previews,
  loading,
  offsetFromCenter,
  onMouseEnter,
  onMouseLeave,
  onFocusWindow,
  onCloseWindow,
}: DockWindowPreviewShelfProps) {
  const trackRef = useRef<HTMLDivElement | null>(null);
  const [trackWidth, setTrackWidth] = useState(0);

  useLayoutEffect(() => {
    const el = trackRef.current;
    if (!el) return;
    const measure = () => {
      const next = Math.ceil(el.offsetWidth);
      if (next > 0) setTrackWidth((prev) => (prev === next ? prev : next));
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(el);
    return () => observer.disconnect();
  }, []);

  const visibleWindows = item.windows.slice(0, PREVIEW_MAX_WINDOWS);
  if (visibleWindows.length === 0) {
    return null;
  }

  const previewMap = new Map(previews.map((p) => [p.hwnd, p]));
  const isMulti = visibleWindows.length > 1;
  const totalCardsWidth = computePreviewCardWidth(visibleWindows.length);
  const innerTrackWidth = Math.max(totalCardsWidth, trackWidth);
  const anchorInTrackX = innerTrackWidth / 2 + offsetFromCenter;
  const slideX = clampPreviewOffsetX(anchorInTrackX, totalCardsWidth, innerTrackWidth, 0);
  const fallbackIcon = item.iconBase64 ?? resolvedIcon;
  const cleanAppName = item.name.split(" — ")[0] || item.appKey;

  return (
    <div
      onMouseEnter={onMouseEnter}
      onMouseLeave={onMouseLeave}
      className="px-3 pt-2.5 pb-2.5"
    >
      {/* Attached Shelf Header */}
      <div className="mb-2 flex items-center justify-between gap-2 px-0.5">
        <div className="flex min-w-0 items-center gap-1.5">
          {fallbackIcon ? (
            <img
              src={fallbackIcon}
              alt=""
              draggable={false}
              className="h-3.5 w-3.5 shrink-0 object-contain"
            />
          ) : (
            <AppWindow className="h-3.5 w-3.5 shrink-0 text-white/70" />
          )}
          <span className="truncate text-[11px] font-semibold text-white/95">
            {cleanAppName}
          </span>
          <span className="shrink-0 rounded-full border border-white/[0.08] bg-white/[0.04] px-1.5 py-0.2 text-[9px] font-medium text-[#8E8E93] tabular-nums">
            {visibleWindows.length} {visibleWindows.length === 1 ? "window" : "windows"}
          </span>
        </div>
        <span className="shrink-0 text-[10px] text-[#8E8E93]">
          Click to focus
        </span>
      </div>

      {/* Sliding Preview Cards Bay */}
      <div ref={trackRef} className="relative overflow-hidden">
        <motion.div
          animate={{ x: slideX }}
          transition={PREVIEW_SLIDE_SPRING}
          style={{ willChange: "transform" }}
          className="w-max"
        >
          <AnimatePresence mode="popLayout" initial={false}>
            <motion.div
              key={item.key}
              initial={{ opacity: 0, y: 6, filter: "blur(3px)" }}
              animate={{ opacity: 1, y: 0, filter: "blur(0px)" }}
              exit={{
                opacity: 0,
                y: -4,
                filter: "blur(2px)",
                transition: { duration: 0.1, ease: "easeOut" },
              }}
              transition={{ duration: 0.16, ease: "easeOut" }}
              style={{ willChange: "transform, opacity, filter" }}
              className="flex items-stretch gap-2"
            >
              {visibleWindows.map((win) => {
                const preview = previewMap.get(win.hwnd);
                const title = preview?.title || win.title || item.name;
                const isMinimized = preview ? preview.isMinimized : win.isMinimized;
                const thumbnail = preview?.thumbnailBase64 ?? null;
                const iconSrc = win.iconBase64 ?? fallbackIcon;

                return (
                  <div
                    key={win.hwnd}
                    role="button"
                    tabIndex={0}
                    onClick={() => onFocusWindow(win.hwnd)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter" || e.key === " ") {
                        e.preventDefault();
                        onFocusWindow(win.hwnd);
                      }
                    }}
                    className={`group oled-card flex cursor-pointer flex-col overflow-hidden rounded-xl transition-colors hover:border-white/22 hover:bg-[#16161c] ${
                      isMulti ? "w-[204px]" : "w-[248px]"
                    }`}
                  >
                    <div className="flex items-center justify-between gap-2 px-2.5 pt-2 pb-1.5">
                      <div className="flex min-w-0 flex-1 items-center gap-1.5">
                        {iconSrc ? (
                          <img
                            src={iconSrc}
                            alt=""
                            draggable={false}
                            className="h-3.5 w-3.5 shrink-0 object-contain"
                          />
                        ) : (
                          <AppWindow className="h-3.5 w-3.5 shrink-0 text-white/70" />
                        )}
                        <span className="truncate text-[11px] font-medium text-white/92">
                          {title}
                        </span>
                      </div>

                      <button
                        type="button"
                        aria-label={`Close ${title}`}
                        onClick={(e) => {
                          e.stopPropagation();
                          onCloseWindow(win.hwnd);
                        }}
                        className="flex h-5 w-5 shrink-0 cursor-pointer items-center justify-center rounded-md text-[#8E8E93] transition-colors hover:bg-rose-500/25 hover:text-rose-200"
                      >
                        <X className="h-3 w-3" />
                      </button>
                    </div>

                    <div className="px-2 pb-2">
                      <div
                        className={`relative flex w-full items-center justify-center overflow-hidden rounded-lg border border-white/[0.08] bg-[#050507] ${
                          isMulti ? "h-[110px]" : "h-[132px]"
                        }`}
                      >
                        {thumbnail ? (
                          <motion.img
                            key={win.hwnd}
                            src={thumbnail}
                            alt={title}
                            draggable={false}
                            initial={{ opacity: 0 }}
                            animate={{ opacity: 1 }}
                            transition={{ duration: 0.14, ease: "easeOut" }}
                            className="h-full w-full rounded-md object-contain"
                          />
                        ) : loading ? (
                          <div className="flex h-full w-full flex-col items-center justify-center gap-2 bg-gradient-to-b from-white/[0.03] to-transparent">
                            {iconSrc ? (
                              <img
                                src={iconSrc}
                                alt=""
                                draggable={false}
                                className="h-7 w-7 animate-pulse object-contain opacity-75"
                              />
                            ) : (
                              <AppWindow className="h-7 w-7 animate-pulse text-white/45" />
                            )}
                            <div className="h-1.5 w-16 animate-pulse rounded-full bg-white/10" />
                          </div>
                        ) : isMinimized ? (
                          <div className="flex flex-col items-center gap-2">
                            {iconSrc ? (
                              <img
                                src={iconSrc}
                                alt=""
                                draggable={false}
                                className="h-7 w-7 object-contain opacity-80"
                              />
                            ) : (
                              <AppWindow className="h-7 w-7 text-white/55" />
                            )}
                            <span className="rounded-full border border-white/12 bg-[#16161b] px-2 py-0.5 text-[10px] font-medium text-white/80">
                              Minimized
                            </span>
                          </div>
                        ) : (
                          <div className="flex flex-col items-center gap-1.5">
                            {iconSrc ? (
                              <img
                                src={iconSrc}
                                alt=""
                                draggable={false}
                                className="h-7 w-7 object-contain opacity-65"
                              />
                            ) : (
                              <AppWindow className="h-7 w-7 text-white/50" />
                            )}
                            <span className="text-[10px] text-[#8E8E93]">
                              Preview unavailable
                            </span>
                          </div>
                        )}
                      </div>
                    </div>
                  </div>
                );
              })}
            </motion.div>
          </AnimatePresence>
        </motion.div>
      </div>
    </div>
  );
}

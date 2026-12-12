import { forwardRef } from "react";
import { motion } from "framer-motion";
import { AppWindow, X } from "lucide-react";
import { DOCK_ICON_SPRING_TRANSITION } from "@/components/glass/GlassSurface";
import type { WindowPreview } from "@/types/ipc";
import {
  PREVIEW_MAX_WINDOWS,
  clampPreviewOffsetX,
  computePreviewCardWidth,
  type DockDisplayItem,
} from "./dockHelpers";

const PREVIEW_SLIDE_SPRING = {
  type: "spring" as const,
  stiffness: 500,
  damping: 38,
  mass: 0.7,
};

interface DockWindowPreviewCardProps {
  item: DockDisplayItem;
  resolvedIcon: string | null;
  previews: WindowPreview[];
  loading: boolean;
  anchorCenterX: number;
  containerWidth: number;
  onMouseEnter: () => void;
  onMouseLeave: () => void;
  onFocusWindow: (hwnd: number) => void;
  onCloseWindow: (hwnd: number) => void;
}

export const DockWindowPreviewCard = forwardRef<HTMLDivElement, DockWindowPreviewCardProps>(
  function DockWindowPreviewCard(
    {
      item,
      resolvedIcon,
      previews,
      loading,
      anchorCenterX,
      containerWidth,
      onMouseEnter,
      onMouseLeave,
      onFocusWindow,
      onCloseWindow,
    },
    ref,
  ) {
    const visibleWindows = item.windows.slice(0, PREVIEW_MAX_WINDOWS);
    if (visibleWindows.length === 0) {
      return null;
    }

    const previewMap = new Map(previews.map((p) => [p.hwnd, p]));
    const isMulti = visibleWindows.length > 1;
    const totalWidth = computePreviewCardWidth(visibleWindows.length);
    const leftOffset = clampPreviewOffsetX(anchorCenterX, totalWidth, containerWidth);
    const fallbackIcon = item.iconBase64 ?? resolvedIcon;

    return (
      <motion.div
        ref={ref}
        initial={{ opacity: 0, y: 10, scale: 0.95, x: leftOffset }}
        animate={{ opacity: 1, y: 0, scale: 1, x: leftOffset }}
        exit={{ opacity: 0, y: 8, scale: 0.96 }}
        transition={{
          ...DOCK_ICON_SPRING_TRANSITION,
          x: PREVIEW_SLIDE_SPRING,
        }}
        style={{ left: 0, willChange: "transform, opacity" }}
        onMouseEnter={onMouseEnter}
        onMouseLeave={onMouseLeave}
        onClick={(e) => e.stopPropagation()}
        className="pointer-events-auto absolute bottom-12 z-40 flex items-stretch gap-2 pb-2.5"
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
              className={`group flex cursor-pointer flex-col overflow-hidden rounded-xl border border-white/[0.14] bg-[#09090B] shadow-[0_14px_34px_rgba(0,0,0,0.92),inset_0_1px_0_rgba(255,255,255,0.06)] transition-colors hover:border-white/25 hover:bg-[#0e0e12] ${
                isMulti ? "w-[204px]" : "w-[248px]"
              }`}
            >
              {/* Card Header: App Icon + Truncated Window Title + Close Button */}
              <motion.div
                key={`hdr-${win.hwnd}`}
                initial={{ opacity: 0.55 }}
                animate={{ opacity: 1 }}
                transition={{ duration: 0.12, ease: "easeOut" }}
                className="flex items-center justify-between gap-2 px-2.5 pt-2 pb-1.5"
              >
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
                  <span className="truncate text-[11px] font-medium text-white/90">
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
                  className="flex h-5 w-5 shrink-0 cursor-pointer items-center justify-center rounded-md text-white/50 transition-colors hover:bg-rose-500/25 hover:text-rose-200"
                >
                  <X className="h-3 w-3" />
                </button>
              </motion.div>

              {/* Card Body: Live Thumbnail, Minimal Dark Skeleton, or Minimized Placeholder */}
              <div className="px-2 pb-2">
                <div
                  className={`relative flex w-full items-center justify-center overflow-hidden rounded-lg border border-white/10 bg-[#050507] ${
                    isMulti ? "h-[114px]" : "h-[138px]"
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
                      <span className="rounded-full border border-white/12 bg-[#141418] px-2 py-0.5 text-[10px] font-medium text-white/75">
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
                      <span className="text-[10px] text-white/45">Preview unavailable</span>
                    </div>
                  )}
                </div>
              </div>
            </div>
          );
        })}
      </motion.div>
    );
  },
);

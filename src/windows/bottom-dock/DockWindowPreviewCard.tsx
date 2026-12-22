import { useLayoutEffect, useRef, useState } from "react";
import { AnimatePresence, motion } from "framer-motion";
import { IconAppWindow, IconX } from "@/components/icons/ShellIcons";
import type { WindowPreview } from "@/types/ipc";
import {
  PREVIEW_MAX_WINDOWS,
  clampPreviewOffsetX,
  computePreviewCardWidth,
  type DockDisplayItem,
} from "./dockHelpers";

const PREVIEW_SLIDE_SPRING = {
  type: "spring" as const,
  stiffness: 420,
  damping: 32,
  mass: 0.75,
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
  const cleanAppName = item.name.split(" · ")[0] || item.appKey;

  return (
    <div
      onMouseEnter={onMouseEnter}
      onMouseLeave={onMouseLeave}
      className="px-3.5 pt-3 pb-3"
    >
      <div className="mb-2 flex items-center justify-between gap-2 border-b border-[var(--shell-divider)] pb-2">
        <div className="flex min-w-0 items-center gap-2">
          {fallbackIcon ? (
            <img
              src={fallbackIcon}
              alt=""
              width={16}
              height={16}
              draggable={false}
              className="h-4 w-4 shrink-0 object-contain"
            />
          ) : (
            <IconAppWindow className="h-4 w-4 shrink-0 text-[var(--shell-text-secondary)]" />
          )}
          <span className="truncate text-[13.5px] font-semibold tracking-[-0.015em] text-[var(--shell-text-primary)]">
            {cleanAppName}
          </span>
        </div>
        <span className="shrink-0 text-[12px] text-[var(--shell-text-secondary)] tabular-nums">
          {visibleWindows.length} {visibleWindows.length === 1 ? "window" : "windows"}
        </span>
      </div>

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
              initial={{ opacity: 0, scale: 0.96, y: 4 }}
              animate={{ opacity: 1, scale: 1, y: 0 }}
              exit={{
                opacity: 0,
                scale: 0.97,
                y: 2,
                transition: { duration: 0.12, ease: [0.22, 1, 0.36, 1] },
              }}
              transition={{ duration: 0.16, ease: [0.22, 1, 0.36, 1] }}
              style={{ willChange: "transform, opacity" }}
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
                    className={`group ui-transition flex cursor-pointer flex-col overflow-hidden rounded-[var(--shell-radius-control)] p-1.5 hover:bg-[var(--shell-hover-bg)] ${
                      isMulti ? "w-[204px]" : "w-[248px]"
                    }`}
                  >
                    <div className="mb-1.5 flex items-center justify-between gap-2 px-1">
                      <div className="flex min-w-0 flex-1 items-center gap-1.5">
                        {iconSrc ? (
                          <img
                            src={iconSrc}
                            alt=""
                            width={16}
                            height={16}
                            draggable={false}
                            className="h-4 w-4 shrink-0 object-contain"
                          />
                        ) : (
                          <IconAppWindow className="h-4 w-4 shrink-0 text-[var(--shell-text-secondary)]" />
                        )}
                        <span className="truncate text-[13px] font-medium text-[var(--shell-text-body)] group-hover:text-[var(--shell-text-primary)]">
                          {title}
                        </span>
                      </div>

                      <motion.button
                        type="button"
                        whileTap={{ scale: 0.95 }}
                        aria-label={`Close ${title}`}
                        title="Close window"
                        onClick={(e) => {
                          e.stopPropagation();
                          onCloseWindow(win.hwnd);
                        }}
                        className="ui-transition flex h-5.5 w-5.5 shrink-0 items-center justify-center rounded-[var(--shell-radius-inner)] text-[var(--shell-text-secondary)] opacity-0 group-hover:opacity-100 group-focus-within:opacity-100 hover:bg-[var(--shell-active-bg)] hover:text-[var(--semantic-crimson)] focus-visible:opacity-100"
                      >
                        <IconX className="h-3.5 w-3.5" />
                      </motion.button>
                    </div>

                    <div
                      className={`recessed-well relative flex w-full items-center justify-center overflow-hidden rounded-[var(--shell-radius-inner)] ${
                        isMulti ? "h-[112px]" : "h-[134px]"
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
                          transition={{ duration: 0.14, ease: [0.22, 1, 0.36, 1] }}
                          className="h-full w-full rounded-[var(--shell-radius-inner)] object-contain"
                        />
                      ) : loading ? (
                        <div className="flex h-full w-full flex-col items-center justify-center gap-1.5">
                          {iconSrc ? (
                            <img
                              src={iconSrc}
                              alt=""
                              width={30}
                              height={30}
                              draggable={false}
                              className="h-7.5 w-7.5 object-contain opacity-65"
                            />
                          ) : (
                            <IconAppWindow className="h-7.5 w-7.5 text-[var(--shell-icon-muted)]" />
                          )}
                          <span className="text-[12px] text-[var(--shell-text-secondary)]">Capturing preview...</span>
                        </div>
                      ) : (
                        <div className="flex flex-col items-center gap-1.5">
                          {iconSrc ? (
                            <img
                              src={iconSrc}
                              alt=""
                              width={30}
                              height={30}
                              draggable={false}
                              className={`h-7.5 w-7.5 object-contain ${
                                isMinimized ? "opacity-75" : "opacity-60"
                              }`}
                            />
                          ) : (
                            <IconAppWindow className="h-7.5 w-7.5 text-[var(--shell-icon-muted)]" />
                          )}
                          <span className="text-[12px] text-[var(--shell-text-secondary)]">
                            {isMinimized ? "Minimized" : "Preview unavailable"}
                          </span>
                        </div>
                      )}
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

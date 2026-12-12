import { useEffect, useRef } from "react";
import { AnimatePresence, motion } from "framer-motion";
import { AppWindow, Layers, Pin, PinOff, Search, X } from "lucide-react";
import type { RunningApp, WindowPreview } from "@/types/ipc";
import { ISLAND_MICRO_SPRING } from "./MorphingIslandShell";
import { cleanProcessLabel } from "./switcherHelpers";

const CARD_HIGHLIGHT_SPRING = {
  type: "spring" as const,
  stiffness: 440,
  damping: 32,
  mass: 0.75,
};

interface CenterSwitcherPanelProps {
  windows: RunningApp[];
  selectedIndex: number;
  filterQuery: string;
  stickyMode: boolean;
  previewsByHwnd: Record<number, WindowPreview>;
  loadingPreviews: boolean;
  onSelectIndex: (idx: number, hwnd: number) => void;
  onCommitWindow: (hwnd: number) => void;
  onCloseWindowItem: (hwnd: number) => void;
  onClearFilter: () => void;
  onToggleSticky: () => void;
}

export function CenterSwitcherPanel({
  windows,
  selectedIndex,
  filterQuery,
  stickyMode,
  previewsByHwnd,
  loadingPreviews,
  onSelectIndex,
  onCommitWindow,
  onCloseWindowItem,
  onClearFilter,
  onToggleSticky,
}: CenterSwitcherPanelProps) {
  const cardRefs = useRef<Array<HTMLDivElement | null>>([]);

  useEffect(() => {
    cardRefs.current[selectedIndex]?.scrollIntoView({
      block: "nearest",
      inline: "nearest",
    });
  }, [selectedIndex, windows.length]);

  return (
    <div className="flex w-full flex-col px-3 pt-2.5 pb-2">
      {/* Compact Header & Inline Type-to-Filter Pill */}
      <div className="mb-2 flex items-center justify-between gap-2.5 px-0.5">
        <div className="flex shrink-0 items-center gap-2 text-[11px] font-semibold text-white/92">
          <Layers className="h-3.5 w-3.5 text-sky-300" />
          <span>Window Switcher</span>
          <span className="rounded-full border border-white/10 bg-[#141418] px-1.5 py-0.2 text-[10px] font-medium text-[#8E8E93] tabular-nums">
            {windows.length}
          </span>
        </div>

        <AnimatePresence initial={false}>
          {(filterQuery.length > 0 || stickyMode) && (
            <motion.div
              initial={{ opacity: 0, scale: 0.94, y: -2 }}
              animate={{ opacity: 1, scale: 1, y: 0 }}
              exit={{ opacity: 0, scale: 0.94, y: -2 }}
              transition={ISLAND_MICRO_SPRING}
              className="flex min-w-0 items-center gap-1.5 rounded-full border border-sky-400/45 bg-[#121620] px-2.5 py-0.5 text-[11px] text-white shadow-[0_0_12px_rgba(56,189,248,0.16)]"
            >
              <Search className="h-3 w-3 shrink-0 text-sky-300" />
              <span className="max-w-[170px] truncate font-medium">
                {filterQuery || (
                  <span className="text-white/45">Type to filter...</span>
                )}
              </span>
              {filterQuery.length > 0 && (
                <button
                  type="button"
                  aria-label="Clear switcher filter"
                  onClick={onClearFilter}
                  className="ml-0.5 cursor-pointer rounded-full p-0.5 text-white/55 transition-colors hover:bg-white/10 hover:text-white"
                >
                  <X className="h-2.5 w-2.5" />
                </button>
              )}
            </motion.div>
          )}
        </AnimatePresence>

        <div className="flex shrink-0 items-center gap-1.5">
          <button
            type="button"
            onClick={onToggleSticky}
            title={
              stickyMode
                ? "Sticky filter active (press Enter or click card to switch)"
                : "Pin switcher open to type without holding Alt"
            }
            className={`flex cursor-pointer items-center gap-1 rounded-lg border px-2 py-0.5 text-[10px] font-medium transition-colors ${
              stickyMode
                ? "border-sky-400/45 bg-sky-500/20 text-sky-200"
                : "border-white/10 bg-[#131318] text-[#8E8E93] hover:text-white"
            }`}
          >
            {stickyMode ? <PinOff className="h-3 w-3" /> : <Pin className="h-3 w-3" />}
            <span>{stickyMode ? "Sticky" : "Type to filter"}</span>
          </button>
          <span className="hidden rounded border border-white/10 bg-[#121217] px-1.5 py-0.5 text-[10px] text-[#8E8E93] sm:inline">
            Esc
          </span>
        </div>
      </div>

      {/* Horizontal Switcher Cards Row */}
      {windows.length === 0 ? (
        <div className="oled-card flex h-[142px] flex-col items-center justify-center rounded-xl text-center">
          <p className="text-xs font-medium text-white/80">
            No windows match "{filterQuery}"
          </p>
          <p className="mt-1 text-[10px] text-[#8E8E93]">
            Press Backspace to clear filter or Esc to close
          </p>
        </div>
      ) : (
        <div className="pill-scroll flex items-stretch gap-2.5 overflow-x-auto px-0.5 py-1">
          {windows.map((win, idx) => {
            const isSelected = idx === selectedIndex;
            const preview = previewsByHwnd[win.hwnd];
            const thumbnail = preview?.thumbnailBase64 ?? null;
            const isMinimized = preview ? preview.isMinimized : win.isMinimized;
            const title =
              preview?.title || win.title || cleanProcessLabel(win.processName);

            return (
              <div
                key={win.hwnd}
                ref={(el) => {
                  cardRefs.current[idx] = el;
                }}
                role="button"
                tabIndex={0}
                onMouseEnter={() => onSelectIndex(idx, win.hwnd)}
                onClick={() => onCommitWindow(win.hwnd)}
                onKeyDown={(e) => {
                  if (e.key === "Enter" || e.key === " ") {
                    e.preventDefault();
                    onCommitWindow(win.hwnd);
                  }
                }}
                className="group relative flex w-[196px] shrink-0 cursor-pointer flex-col overflow-hidden rounded-xl border border-white/10 bg-[#111115] transition-colors hover:border-white/22 hover:bg-[#16161c]"
              >
                {isSelected && (
                  <motion.div
                    layoutId="center-switcher-active-card"
                    transition={CARD_HIGHLIGHT_SPRING}
                    className="pointer-events-none absolute inset-0 z-10 rounded-xl border border-sky-400/80 ring-1 ring-sky-400/50 shadow-[0_0_20px_rgba(56,189,248,0.2)]"
                  />
                )}

                {/* Card Header */}
                <div className="relative z-20 flex items-center justify-between gap-1.5 px-2.5 pt-2 pb-1.5">
                  <div className="flex min-w-0 flex-1 items-center gap-1.5">
                    {win.iconBase64 ? (
                      <img
                        src={win.iconBase64}
                        alt=""
                        draggable={false}
                        className="h-3.5 w-3.5 shrink-0 object-contain"
                      />
                    ) : (
                      <AppWindow className="h-3.5 w-3.5 shrink-0 text-white/65" />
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
                      onCloseWindowItem(win.hwnd);
                    }}
                    className="flex h-4.5 w-4.5 shrink-0 cursor-pointer items-center justify-center rounded-md text-white/45 opacity-0 transition-[opacity,background-color,color] group-hover:opacity-100 focus:opacity-100 hover:bg-rose-500/25 hover:text-rose-200"
                  >
                    <X className="h-3 w-3" />
                  </button>
                </div>

                {/* Live / Cached Preview Body */}
                <div className="px-2 pb-1.5">
                  <div className="relative flex h-[92px] w-full items-center justify-center overflow-hidden rounded-lg border border-white/[0.08] bg-[#050507]">
                    {thumbnail ? (
                      <img
                        src={thumbnail}
                        alt={title}
                        draggable={false}
                        className="h-full w-full object-contain"
                      />
                    ) : loadingPreviews ? (
                      <div className="flex flex-col items-center gap-1.5">
                        {win.iconBase64 ? (
                          <img
                            src={win.iconBase64}
                            alt=""
                            draggable={false}
                            className="h-6 w-6 animate-pulse object-contain opacity-75"
                          />
                        ) : (
                          <AppWindow className="h-6 w-6 animate-pulse text-white/45" />
                        )}
                        <div className="h-1.5 w-12 animate-pulse rounded-full bg-white/10" />
                      </div>
                    ) : isMinimized ? (
                      <div className="flex flex-col items-center gap-1">
                        {win.iconBase64 ? (
                          <img
                            src={win.iconBase64}
                            alt=""
                            draggable={false}
                            className="h-6 w-6 object-contain opacity-80"
                          />
                        ) : (
                          <AppWindow className="h-6 w-6 text-white/55" />
                        )}
                        <span className="rounded-full border border-white/12 bg-[#16161b] px-2 py-0.5 text-[9px] font-medium text-white/75">
                          Minimized
                        </span>
                      </div>
                    ) : (
                      <div className="flex flex-col items-center gap-1">
                        {win.iconBase64 ? (
                          <img
                            src={win.iconBase64}
                            alt=""
                            draggable={false}
                            className="h-6 w-6 object-contain opacity-65"
                          />
                        ) : (
                          <AppWindow className="h-6 w-6 text-white/50" />
                        )}
                        <span className="text-[9px] text-[#8E8E93]">
                          {cleanProcessLabel(win.processName)}
                        </span>
                      </div>
                    )}
                  </div>
                </div>

                {/* Subtle Footer */}
                <div className="flex items-center justify-between px-2.5 pb-1.5 text-[10px] text-[#8E8E93]">
                  <span className="truncate">{cleanProcessLabel(win.processName)}</span>
                  {win.isFocused && (
                    <span className="flex items-center gap-1 text-emerald-300">
                      <span className="h-1.5 w-1.5 rounded-full bg-emerald-400" />
                      Active
                    </span>
                  )}
                </div>
              </div>
            );
          })}
        </div>
      )}
    </div>
  );
}

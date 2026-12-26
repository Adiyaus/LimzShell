import { useEffect, useRef } from "react";
import { AnimatePresence, m } from "framer-motion";
import {
  IconAppWindow,
  IconLayers,
  IconPin,
  IconPinOff,
  IconSearch,
  IconX,
} from "@/components/icons/ShellIcons";
import type { RunningApp, WindowPreview } from "@/types/ipc";
import { ISLAND_MICRO_SPRING } from "./MorphingIslandShell";
import { cleanProcessLabel } from "./switcherHelpers";

const CARD_HIGHLIGHT_SPRING = {
  type: "spring" as const,
  stiffness: 420,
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
    <div className="flex w-full flex-col px-3.5 pt-3 pb-2.5">
      <div className="mb-2.5 flex items-center justify-between gap-2.5 border-b border-[var(--shell-divider)] pb-2">
        <div className="flex shrink-0 items-center gap-2 text-[13.5px] font-semibold tracking-[-0.015em] text-[var(--shell-text-primary)]">
          <IconLayers active className="h-[18px] w-[18px] text-[var(--accent-primary)]" />
          <span>Window Switcher</span>
          <span className="text-[12px] font-normal text-[var(--shell-text-secondary)] tabular-nums">
            {windows.length}
          </span>
        </div>

        <AnimatePresence initial={false}>
          {(filterQuery.length > 0 || stickyMode) && (
            <m.div
              initial={{ opacity: 0, scale: 0.96, y: -2 }}
              animate={{ opacity: 1, scale: 1, y: 0 }}
              exit={{ opacity: 0, scale: 0.96, y: -2 }}
              transition={ISLAND_MICRO_SPRING}
              className="recessed-well flex min-w-0 items-center gap-1.5 rounded-[var(--shell-radius-pill)] px-3 py-1 text-[12.5px] text-[var(--shell-text-primary)]"
            >
              <IconSearch className="h-3.5 w-3.5 shrink-0 text-[var(--shell-text-secondary)]" />
              <span className="max-w-[170px] truncate font-medium">
                {filterQuery || (
                  <span className="text-[var(--shell-text-secondary)]">Type to filter...</span>
                )}
              </span>
              {filterQuery.length > 0 && (
                <m.button
                  type="button"
                  whileTap={{ scale: 0.95 }}
                  aria-label="Clear switcher filter"
                  onClick={onClearFilter}
                  className="ui-transition ml-0.5 rounded-full p-0.5 text-[var(--shell-text-secondary)] hover:bg-[var(--shell-active-bg)] hover:text-[var(--shell-text-primary)]"
                >
                  <IconX className="h-3 w-3" />
                </m.button>
              )}
            </m.div>
          )}
        </AnimatePresence>

        <div className="flex shrink-0 items-center gap-2">
          <m.button
            type="button"
            whileTap={{ scale: 0.95 }}
            onClick={onToggleSticky}
            title={
              stickyMode
                ? "Sticky filter active (press Enter or click item to switch)"
                : "Pin switcher open to type without holding Alt"
            }
            className={`ui-transition flex h-7 items-center gap-1.5 rounded-[var(--shell-radius-inner)] px-2.5 text-[12px] font-medium ${
              stickyMode
                ? "surface-selected text-[var(--shell-text-primary)]"
                : "text-[var(--shell-text-secondary)] hover:bg-[var(--shell-hover-bg)] hover:text-[var(--shell-text-primary)]"
            }`}
          >
            {stickyMode ? (
              <IconPinOff active className="h-3.5 w-3.5 text-[var(--accent-primary)]" />
            ) : (
              <IconPin className="h-3.5 w-3.5" />
            )}
            <span>{stickyMode ? "Sticky" : "Filter"}</span>
          </m.button>
          <kbd className="recessed-well hidden rounded-[var(--shell-radius-inner)] px-2 py-0.5 font-mono text-[11.5px] text-[var(--shell-text-secondary)] sm:inline">
            Esc
          </kbd>
        </div>
      </div>

      {windows.length === 0 ? (
        <div className="flex h-[146px] flex-col items-center justify-center text-center">
          <p className="text-[14px] font-medium text-[var(--shell-text-primary)]">
            No windows match &ldquo;{filterQuery}&rdquo;
          </p>
          <p className="mt-1 text-[12.5px] text-[var(--shell-text-secondary)]">
            Backspace to clear filter or Esc to close
          </p>
        </div>
      ) : (
        <div className="pill-scroll flex items-stretch gap-2 overflow-x-auto py-0.5">
          {windows.map((win, idx) => {
            const isSelected = idx === selectedIndex;
            const preview = previewsByHwnd[win.hwnd];
            const thumbnail = preview?.thumbnailBase64 ?? null;
            const isMinimized = preview ? preview.isMinimized : win.isMinimized;
            const title = preview?.title || win.title || cleanProcessLabel(win.processName);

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
                className="group ui-transition relative flex w-[196px] shrink-0 cursor-pointer flex-col overflow-hidden rounded-[var(--shell-radius-control)] p-1.5 hover:bg-[var(--shell-hover-bg)]"
              >
                {isSelected && (
                  <m.div
                    layoutId="center-switcher-active-card"
                    transition={CARD_HIGHLIGHT_SPRING}
                    className="surface-selected pointer-events-none absolute inset-0 z-10 rounded-[var(--shell-radius-control)]"
                  >
                    <span className="active-indicator-h absolute inset-x-4 bottom-0" />
                  </m.div>
                )}

                <div className="relative z-20 mb-1.5 flex items-center justify-between gap-1.5 px-1">
                  <div className="flex min-w-0 flex-1 items-center gap-1.5">
                    {win.iconBase64 ? (
                      <img
                        src={win.iconBase64}
                        alt=""
                        width={16}
                        height={16}
                        draggable={false}
                        className="h-4 w-4 shrink-0 object-contain"
                      />
                    ) : (
                      <IconAppWindow className="h-4 w-4 shrink-0 text-[var(--shell-text-secondary)]" />
                    )}
                    <span
                      className={`truncate text-[13px] font-medium ${
                        isSelected
                          ? "text-[var(--shell-text-primary)]"
                          : "text-[var(--shell-text-body)]"
                      }`}
                    >
                      {title}
                    </span>
                  </div>

                  <m.button
                    type="button"
                    whileTap={{ scale: 0.95 }}
                    aria-label={`Close ${title}`}
                    title="Close window"
                    onClick={(e) => {
                      e.stopPropagation();
                      onCloseWindowItem(win.hwnd);
                    }}
                    className="ui-transition flex h-5.5 w-5.5 shrink-0 items-center justify-center rounded-[var(--shell-radius-inner)] text-[var(--shell-text-secondary)] opacity-0 group-hover:opacity-100 group-focus-within:opacity-100 hover:bg-[var(--shell-active-bg)] hover:text-[var(--semantic-crimson)] focus-visible:opacity-100"
                  >
                    <IconX className="h-3.5 w-3.5" />
                  </m.button>
                </div>

                <div className="recessed-well relative z-20 flex h-[96px] w-full items-center justify-center overflow-hidden rounded-[var(--shell-radius-inner)]">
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
                          width={26}
                          height={26}
                          draggable={false}
                          className="h-6.5 w-6.5 object-contain opacity-65"
                        />
                      ) : (
                        <IconAppWindow className="h-6.5 w-6.5 text-[var(--shell-icon-muted)]" />
                      )}
                      <span className="text-[11.5px] text-[var(--shell-text-secondary)]">
                        Capturing...
                      </span>
                    </div>
                  ) : (
                    <div className="flex flex-col items-center gap-1">
                      {win.iconBase64 ? (
                        <img
                          src={win.iconBase64}
                          alt=""
                          width={26}
                          height={26}
                          draggable={false}
                          className={`h-6.5 w-6.5 object-contain ${
                            isMinimized ? "opacity-75" : "opacity-60"
                          }`}
                        />
                      ) : (
                        <IconAppWindow className="h-6.5 w-6.5 text-[var(--shell-icon-muted)]" />
                      )}
                      <span className="text-[11.5px] text-[var(--shell-text-secondary)]">
                        {isMinimized ? "Minimized" : cleanProcessLabel(win.processName)}
                      </span>
                    </div>
                  )}
                </div>

                <div className="relative z-20 mt-1.5 flex items-center justify-between px-1 pb-0.5 text-[11.5px] text-[var(--shell-text-secondary)]">
                  <span className="truncate">{cleanProcessLabel(win.processName)}</span>
                  {win.isFocused && (
                    <span
                      className="h-1.5 w-1.5 shrink-0 rounded-full bg-[var(--accent-primary)]"
                      aria-label="Focused window"
                    />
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

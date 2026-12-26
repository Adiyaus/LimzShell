import type { MouseEvent as ReactMouseEvent, MutableRefObject } from "react";
import { m, type Transition } from "framer-motion";
import { IconAppWindow } from "@/components/icons/ShellIcons";
import type { InstalledApp } from "@/types/ipc";
import type { SearchResultItem } from "../../searchHelpers";

interface FrequentAppsRowProps {
  items: SearchResultItem[];
  selectedIndex: number;
  highlightSpring: Transition;
  itemRefs: MutableRefObject<Array<HTMLDivElement | null>>;
  resolveAppIconSrc: (app: InstalledApp) => string | null;
  onSelectIndex: (idx: number) => void;
  onExecuteItem: (item: SearchResultItem) => void;
  onOpenContextMenu: (app: InstalledApp, e: ReactMouseEvent<HTMLElement>) => void;
}

export function FrequentAppsRow({
  items,
  selectedIndex,
  highlightSpring,
  itemRefs,
  resolveAppIconSrc,
  onSelectIndex,
  onExecuteItem,
  onOpenContextMenu,
}: FrequentAppsRowProps) {
  return (
    <>
      <div className="flex items-center gap-2.5 px-3 pt-1 pb-1.5">
        <span className="text-[11.5px] font-semibold text-[var(--shell-text-secondary)]">
          Frequently Used
        </span>
        <span className="h-px flex-1 bg-[var(--shell-divider)]" aria-hidden="true" />
      </div>
      <div className="grid grid-cols-5 gap-1.5 px-3 pb-1.5">
        {items.map((item, idx) => {
          if (item.kind !== "app") return null;
          const isSelected = idx === selectedIndex;
          const appIconSrc = resolveAppIconSrc(item.app);
          return (
            <div
              key={item.id}
              ref={(el) => {
                itemRefs.current[idx] = el;
              }}
              role="button"
              tabIndex={0}
              title={item.title}
              onMouseEnter={() => onSelectIndex(idx)}
              onClick={() => onExecuteItem(item)}
              onContextMenu={(e) => onOpenContextMenu(item.app, e)}
              onKeyDown={(e) => {
                if (e.key === "Enter" || e.key === " ") {
                  e.preventDefault();
                  onExecuteItem(item);
                }
              }}
              className={`group ui-transition relative flex min-w-0 cursor-pointer flex-col items-center justify-center gap-1.5 rounded-[var(--shell-radius-sm)] px-1.5 py-2 text-center ${
                isSelected ? "" : "hover:bg-[var(--shell-hover-bg)]"
              }`}
            >
              {isSelected && (
                <m.span
                  layoutId="center-search-active-highlight"
                  transition={highlightSpring}
                  className="surface-selected pointer-events-none absolute inset-0 rounded-[var(--shell-radius-sm)]"
                >
                  <span className="active-indicator-h absolute inset-x-3 bottom-0" />
                </m.span>
              )}
              <span className="relative z-10 flex h-[28px] w-[28px] shrink-0 items-center justify-center">
                {appIconSrc ? (
                  <img
                    src={appIconSrc}
                    alt=""
                    width={28}
                    height={28}
                    draggable={false}
                    className="h-[28px] w-[28px] object-contain"
                  />
                ) : (
                  <IconAppWindow
                    active={isSelected}
                    className={`h-[28px] w-[28px] ${
                      isSelected
                        ? "text-[var(--shell-text-primary)]"
                        : "text-[var(--shell-text-secondary)]"
                    }`}
                  />
                )}
              </span>
              <span
                className={`relative z-10 max-w-full truncate text-[11px] leading-tight font-medium ${
                  isSelected
                    ? "text-[var(--shell-text-primary)]"
                    : "text-[var(--shell-text-body)] group-hover:text-[var(--shell-text-primary)]"
                }`}
              >
                {item.title}
              </span>
            </div>
          );
        })}
      </div>
    </>
  );
}

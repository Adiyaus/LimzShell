import type { KeyboardEvent as ReactKeyboardEvent, RefObject } from "react";
import { m } from "framer-motion";
import {
  IconArrowLeft,
  IconLayoutGrid,
  IconRefresh,
  IconSearch,
  IconX,
} from "@/components/icons/ShellIcons";
import { SearchPowerButton } from "../SearchPowerMenu";

interface SearchInputBarProps {
  inputRef: RefObject<HTMLInputElement | null>;
  query: string;
  viewMode: "search" | "all";
  appsCount: number;
  refreshingApps: boolean;
  powerMenuOpen: boolean;
  onQueryChange: (nextValue: string) => void;
  onClearQuery: () => void;
  onKeyDown: (e: ReactKeyboardEvent<HTMLInputElement>) => void;
  onToggleAllView: () => void;
  onRefreshApps: () => void;
  onTogglePowerMenu: () => void;
}

export function SearchInputBar({
  inputRef,
  query,
  viewMode,
  appsCount,
  refreshingApps,
  powerMenuOpen,
  onQueryChange,
  onClearQuery,
  onKeyDown,
  onToggleAllView,
  onRefreshApps,
  onTogglePowerMenu,
}: SearchInputBarProps) {
  return (
    <div className="flex items-center gap-2 border-b border-[var(--shell-divider)] px-3.5 pt-3.5 pb-3">
      <div className="recessed-well flex min-h-[42px] min-w-0 flex-1 items-center gap-2.5 rounded-[var(--shell-radius-pill)] px-4 py-2">
        <IconSearch
          active={query.length > 0}
          className={`h-[18px] w-[18px] shrink-0 ${
            query.length > 0 ? "text-[var(--accent-primary)]" : "text-[var(--shell-text-secondary)]"
          }`}
        />
        <input
          ref={inputRef}
          type="text"
          value={query}
          onChange={(e) => onQueryChange(e.target.value)}
          onKeyDown={onKeyDown}
          autoFocus
          spellCheck={false}
          autoComplete="off"
          placeholder="Search apps, math (18% of 240), or 'pomo 25'..."
          aria-label="Search apps and commands"
          className="min-w-0 flex-1 bg-transparent text-[14.5px] font-medium text-[var(--shell-text-primary)] outline-none placeholder:text-[var(--shell-text-secondary)] focus-visible:outline-none"
        />

        {query.length > 0 && (
          <m.button
            type="button"
            whileTap={{ scale: 0.95 }}
            onClick={onClearQuery}
            title="Clear query"
            aria-label="Clear search query"
            className="ui-transition flex h-6 w-6 shrink-0 items-center justify-center rounded-full text-[var(--shell-text-secondary)] hover:bg-[var(--shell-active-bg)] hover:text-[var(--shell-text-primary)]"
          >
            <IconX className="h-3.5 w-3.5" />
          </m.button>
        )}
      </div>

      <m.button
        type="button"
        whileTap={{ scale: 0.95 }}
        onClick={(e) => {
          e.stopPropagation();
          onToggleAllView();
        }}
        className={`ui-transition relative flex h-9 shrink-0 items-center gap-1.5 rounded-[var(--shell-radius-pill)] px-3 text-[13px] font-medium ${
          viewMode === "all"
            ? "surface-selected text-[var(--shell-text-primary)]"
            : "text-[var(--shell-text-secondary)] hover:bg-[var(--shell-hover-bg)] hover:text-[var(--shell-text-primary)]"
        }`}
      >
        {viewMode === "all" ? (
          <>
            <IconArrowLeft className="h-4 w-4" />
            <span>Back</span>
          </>
        ) : (
          <>
            <IconLayoutGrid className="h-4 w-4" />
            <span>View All</span>
            {appsCount > 0 && (
              <span className="text-[12px] text-[var(--shell-text-secondary)] tabular-nums">
                {appsCount}
              </span>
            )}
          </>
        )}
      </m.button>

      <m.button
        type="button"
        whileTap={{ scale: 0.95 }}
        onClick={onRefreshApps}
        title="Refresh installed apps index"
        aria-label="Refresh installed apps"
        className="ui-transition flex h-9 w-9 shrink-0 items-center justify-center rounded-[var(--shell-radius-pill)] text-[var(--shell-text-secondary)] hover:bg-[var(--shell-hover-bg)] hover:text-[var(--shell-text-primary)]"
      >
        <IconRefresh className={`h-4 w-4 ${refreshingApps ? "animate-spin" : ""}`} />
      </m.button>

      <SearchPowerButton open={powerMenuOpen} onToggle={onTogglePowerMenu} />
    </div>
  );
}

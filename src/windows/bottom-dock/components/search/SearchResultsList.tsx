import type {
  MouseEvent as ReactMouseEvent,
  MutableRefObject,
  PointerEvent as ReactPointerEvent,
  RefObject,
} from "react";
import { m, type Transition } from "framer-motion";
import {
  IconAppWindow,
  IconCalculator,
  IconCheck,
  IconCopy,
  IconPin,
  IconPinOff,
} from "@/components/icons/ShellIcons";
import type { InstalledApp, PinnedAppConfig } from "@/types/ipc";
import { ISLAND_MICRO_SPRING } from "../../MorphingIslandShell";
import { isInstalledAppPinned } from "../../dockHelpers";
import {
  ALPHABET_RAIL_LETTERS,
  type AlphabetAppGroup,
  type SearchResultItem,
} from "../../searchHelpers";
import { FrequentAppsRow } from "./FrequentAppsRow";
import { SearchCommandGlyph } from "./SearchCommandGlyph";

interface SearchResultsListProps {
  viewMode: "search" | "all";
  loadingApps: boolean;
  results: SearchResultItem[];
  frequentSectionCount: number;
  isHorizontalFrequentActive: boolean;
  alphabetGroups: AlphabetAppGroup[];
  availableAlphabetSet: Set<string>;
  activeAlphabetLetter: string | null;
  selectedIndex: number;
  confirmCommandId: string | null;
  feedback: string | null;
  pinnedApps: PinnedAppConfig[];
  highlightSpring: Transition;
  allListScrollRef: RefObject<HTMLDivElement | null>;
  alphabetRailRef: RefObject<HTMLDivElement | null>;
  alphabetGroupNodesRef: MutableRefObject<Map<string, HTMLDivElement>>;
  itemRefs: MutableRefObject<Array<HTMLDivElement | null>>;
  resolveAppIconSrc: (app: InstalledApp) => string | null;
  registerAllAppRowRef: (launchPath: string, node: HTMLDivElement | null) => void;
  onSelectIndex: (idx: number) => void;
  onExecuteItem: (item: SearchResultItem) => void;
  onLaunchApp: (app: InstalledApp) => void;
  onTogglePinWithIcon: (app: InstalledApp) => void;
  onOpenContextMenu: (app: InstalledApp, e: ReactMouseEvent<HTMLElement>) => void;
  onClearPopups: () => void;
  onAllListScroll: () => void;
  onJumpToLetter: (letter: string) => void;
  onRailPointerDown: (e: ReactPointerEvent<HTMLDivElement>) => void;
  onRailPointerMove: (e: ReactPointerEvent<HTMLDivElement>) => void;
  onRailPointerEnd: (e: ReactPointerEvent<HTMLDivElement>) => void;
}

export function SearchResultsList({
  viewMode,
  loadingApps,
  results,
  frequentSectionCount,
  isHorizontalFrequentActive,
  alphabetGroups,
  availableAlphabetSet,
  activeAlphabetLetter,
  selectedIndex,
  confirmCommandId,
  feedback,
  pinnedApps,
  highlightSpring,
  allListScrollRef,
  alphabetRailRef,
  alphabetGroupNodesRef,
  itemRefs,
  resolveAppIconSrc,
  registerAllAppRowRef,
  onSelectIndex,
  onExecuteItem,
  onLaunchApp,
  onTogglePinWithIcon,
  onOpenContextMenu,
  onClearPopups,
  onAllListScroll,
  onJumpToLetter,
  onRailPointerDown,
  onRailPointerMove,
  onRailPointerEnd,
}: SearchResultsListProps) {
  if (viewMode === "all") {
    return (
      <div className="relative flex h-[304px] w-full">
        <div
          ref={allListScrollRef}
          onScroll={onAllListScroll}
          onWheel={(e) => e.stopPropagation()}
          className="pill-scroll relative h-full min-w-0 flex-1 overflow-y-auto py-2 pr-1 pl-2.5"
        >
          {loadingApps && alphabetGroups.length === 0 ? (
            <div className="flex h-full items-center justify-center text-[13px] text-[var(--shell-text-secondary)]">
              Indexing Start Menu &amp; Windows Apps...
            </div>
          ) : alphabetGroups.length === 0 ? (
            <div className="flex h-full items-center justify-center text-[13px] text-[var(--shell-text-secondary)]">
              No applications indexed
            </div>
          ) : (
            <div className="flex flex-col gap-1.5">
              {alphabetGroups.map((group) => (
                <div
                  key={group.letter}
                  ref={(node) => {
                    if (node) {
                      alphabetGroupNodesRef.current.set(group.letter, node);
                    } else {
                      alphabetGroupNodesRef.current.delete(group.letter);
                    }
                  }}
                  className="flex flex-col"
                >
                  <div className="flex items-center gap-2.5 px-3 pt-2 pb-1">
                    <span
                      className={`text-[12.5px] font-semibold tracking-[0.02em] ${
                        activeAlphabetLetter === group.letter
                          ? "text-[var(--accent-primary)]"
                          : "text-[var(--shell-text-secondary)]"
                      }`}
                    >
                      {group.letter}
                    </span>
                    <span className="h-px flex-1 bg-[var(--shell-divider)]" aria-hidden="true" />
                    <span className="text-[11.5px] text-[var(--shell-text-secondary)] tabular-nums">
                      {group.apps.length}
                    </span>
                  </div>

                  {group.apps.map((app) => {
                    const isPinned = isInstalledAppPinned(pinnedApps, app);
                    const appIconSrc = resolveAppIconSrc(app);
                    return (
                      <div
                        key={app.id}
                        ref={(node) => registerAllAppRowRef(app.launchPath, node)}
                        data-launch-path={app.launchPath}
                        role="button"
                        tabIndex={0}
                        onClick={() => onLaunchApp(app)}
                        onContextMenu={(e) => onOpenContextMenu(app, e)}
                        onKeyDown={(e) => {
                          if (e.key === "Enter" || e.key === " ") {
                            e.preventDefault();
                            onLaunchApp(app);
                          }
                        }}
                        className="group ui-transition row-hover-selected relative flex w-full cursor-pointer items-center justify-between gap-2.5 rounded-[var(--shell-radius-sm)] py-2 pr-2.5 pl-3.5 text-left"
                      >
                        <span
                          aria-hidden="true"
                          className="active-indicator-v pointer-events-none absolute top-2 bottom-2 left-1 opacity-0 transition-opacity duration-150 group-hover:opacity-100 group-focus-visible:opacity-100"
                        />

                        <div className="flex min-w-0 items-center gap-3">
                          {appIconSrc ? (
                            <img
                              src={appIconSrc}
                              alt=""
                              width={22}
                              height={22}
                              draggable={false}
                              className="h-[22px] w-[22px] shrink-0 object-contain"
                            />
                          ) : (
                            <IconAppWindow className="h-[22px] w-[22px] shrink-0 text-[var(--shell-text-secondary)] group-hover:text-[var(--shell-text-primary)]" />
                          )}
                          <span className="truncate text-[14px] font-medium tracking-[-0.015em] text-[var(--shell-text-primary)]">
                            {app.name}
                          </span>
                        </div>

                        <div className="flex shrink-0 items-center gap-1.5">
                          {isPinned && (
                            <IconPin className="h-3.5 w-3.5 text-[var(--shell-text-secondary)] transition-opacity duration-150 group-hover:opacity-0" />
                          )}
                          <m.button
                            type="button"
                            whileTap={{ scale: 0.95 }}
                            onClick={(e) => {
                              e.stopPropagation();
                              onClearPopups();
                              onTogglePinWithIcon(app);
                            }}
                            title={isPinned ? "Unpin from Dock" : "Pin to Dock"}
                            aria-label={isPinned ? `Unpin ${app.name}` : `Pin ${app.name} to Dock`}
                            className={`ui-transition flex shrink-0 items-center gap-1 rounded-[var(--shell-radius-inner)] px-2.5 py-1 text-[12px] font-medium opacity-0 group-hover:opacity-100 group-focus-within:opacity-100 focus-visible:opacity-100 ${
                              isPinned
                                ? "bg-[var(--shell-active-bg)] text-[var(--shell-text-primary)] hover:text-[var(--semantic-crimson)]"
                                : "bg-[var(--shell-hover-bg)] text-[var(--shell-text-body)] hover:bg-[var(--shell-active-bg)] hover:text-[var(--shell-text-primary)]"
                            }`}
                          >
                            {isPinned ? (
                              <>
                                <IconPinOff className="h-3.5 w-3.5" />
                                <span>Unpin</span>
                              </>
                            ) : (
                              <>
                                <IconPin className="h-3.5 w-3.5" />
                                <span>Pin</span>
                              </>
                            )}
                          </m.button>
                        </div>
                      </div>
                    );
                  })}
                </div>
              ))}
            </div>
          )}
        </div>

        {alphabetGroups.length > 0 && (
          <div
            ref={alphabetRailRef}
            role="navigation"
            aria-label="Alphabet jump rail"
            onPointerDown={onRailPointerDown}
            onPointerMove={onRailPointerMove}
            onPointerUp={onRailPointerEnd}
            onPointerCancel={onRailPointerEnd}
            className="flex h-full w-[22px] shrink-0 touch-none flex-col items-center justify-between border-l border-[var(--shell-divider)] py-1.5 pr-1 pl-0.5 select-none"
          >
            {ALPHABET_RAIL_LETTERS.map((letter) => {
              const enabled = availableAlphabetSet.has(letter);
              const isActive = enabled && activeAlphabetLetter === letter;
              return (
                <button
                  key={letter}
                  type="button"
                  disabled={!enabled}
                  aria-disabled={!enabled}
                  aria-label={`Jump to ${letter}`}
                  aria-current={isActive ? "location" : undefined}
                  onClick={(e) => {
                    e.stopPropagation();
                    onJumpToLetter(letter);
                  }}
                  className={`flex h-[10px] w-[16px] items-center justify-center rounded-[3px] text-[9.5px] leading-none font-semibold transition-colors duration-100 focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-[var(--accent-ring)] ${
                    !enabled
                      ? "cursor-not-allowed text-[var(--shell-text-muted)] opacity-40"
                      : isActive
                        ? "cursor-pointer text-[var(--accent-primary)]"
                        : "cursor-pointer text-[var(--shell-text-secondary)] hover:text-[var(--shell-text-primary)]"
                  }`}
                >
                  {letter}
                </button>
              );
            })}
          </div>
        )}
      </div>
    );
  }

  return (
    <div
      onScroll={onClearPopups}
      onWheel={(e) => e.stopPropagation()}
      className="pill-scroll min-h-[220px] max-h-[296px] overflow-y-auto px-2.5 py-2"
    >
      {loadingApps && results.length === 0 ? (
        <div className="flex h-[200px] items-center justify-center text-[13px] text-[var(--shell-text-secondary)]">
          Indexing Start Menu &amp; Windows Apps...
        </div>
      ) : results.length === 0 ? (
        <div className="flex h-[200px] flex-col items-center justify-center px-3 text-center">
          <p className="text-[14px] font-medium text-[var(--shell-text-primary)]">
            No matching apps or commands
          </p>
          <p className="mt-1 text-[13px] text-[var(--shell-text-secondary)]">
            Try <span className="text-[var(--shell-text-body)]">18% of 240</span>,{" "}
            <span className="text-[var(--shell-text-body)]">pomo 25</span>,{" "}
            <span className="text-[var(--shell-text-body)]">lock</span>, or{" "}
            <span className="text-[var(--shell-text-body)]">sleep</span>
          </p>
        </div>
      ) : (
        <div className="flex flex-col">
          {isHorizontalFrequentActive && (
            <FrequentAppsRow
              items={results.slice(0, frequentSectionCount)}
              selectedIndex={selectedIndex}
              highlightSpring={highlightSpring}
              itemRefs={itemRefs}
              resolveAppIconSrc={resolveAppIconSrc}
              onSelectIndex={onSelectIndex}
              onExecuteItem={onExecuteItem}
              onOpenContextMenu={onOpenContextMenu}
            />
          )}

          {(isHorizontalFrequentActive ? results.slice(frequentSectionCount) : results).map(
            (item, localIdx) => {
              const idx = isHorizontalFrequentActive ? frequentSectionCount + localIdx : localIdx;
              const isSelected = idx === selectedIndex;

              if (item.kind === "calculator") {
                return (
                  <m.div
                    key={item.id}
                    ref={(el) => {
                      itemRefs.current[idx] = el;
                    }}
                    role="button"
                    tabIndex={0}
                    initial={{ opacity: 0, y: -4 }}
                    animate={{ opacity: 1, y: 0 }}
                    transition={ISLAND_MICRO_SPRING}
                    onMouseEnter={() => onSelectIndex(idx)}
                    onClick={() => onExecuteItem(item)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter" || e.key === " ") {
                        e.preventDefault();
                        onExecuteItem(item);
                      }
                    }}
                    className="group relative flex w-full cursor-pointer items-center justify-between gap-3 rounded-[var(--shell-radius-sm)] py-2.5 pr-2.5 pl-3.5 text-left"
                  >
                    {isSelected && (
                      <m.span
                        layoutId="center-search-active-highlight"
                        transition={highlightSpring}
                        className="surface-selected pointer-events-none absolute inset-0 rounded-[var(--shell-radius-sm)]"
                      >
                        <span className="active-indicator-v absolute top-2 bottom-2 left-1" />
                      </m.span>
                    )}
                    <div className="relative z-10 flex min-w-0 items-center gap-3">
                      <IconCalculator
                        active
                        glowColor="var(--semantic-emerald-border)"
                        className="h-[22px] w-[22px] shrink-0 text-[var(--semantic-emerald)]"
                      />
                      <div className="flex min-w-0 items-baseline gap-2.5">
                        <span className="truncate text-[18px] leading-tight font-semibold tracking-[-0.02em] text-[var(--shell-text-primary)] tabular-nums">
                          {item.title}
                        </span>
                        <span className="truncate text-[13px] text-[var(--shell-text-secondary)]">
                          {item.subtitle}
                        </span>
                      </div>
                    </div>

                    <span
                      className={`relative z-10 flex shrink-0 items-center gap-1 rounded-[var(--shell-radius-inner)] px-2.5 py-1 text-[12px] font-medium transition-opacity duration-150 ${
                        feedback
                          ? "bg-[var(--semantic-emerald)] text-[var(--shell-on-accent)] opacity-100"
                          : "bg-[var(--shell-hover-bg)] text-[var(--shell-text-primary)] opacity-0 group-hover:opacity-100 group-focus-within:opacity-100"
                      }`}
                    >
                      {feedback ? (
                        <>
                          <IconCheck className="h-3.5 w-3.5" />
                          <span>Copied</span>
                        </>
                      ) : (
                        <>
                          <IconCopy className="h-3.5 w-3.5" />
                          <span>Copy</span>
                        </>
                      )}
                    </span>
                  </m.div>
                );
              }

              if (item.kind === "command") {
                const isConfirmArmed = confirmCommandId === item.id;
                const isRestartConfirm = isConfirmArmed && item.commandText.startsWith("restart");
                return (
                  <div
                    key={item.id}
                    ref={(el) => {
                      itemRefs.current[idx] = el;
                    }}
                    role="button"
                    tabIndex={0}
                    onMouseEnter={() => onSelectIndex(idx)}
                    onClick={() => onExecuteItem(item)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter" || e.key === " ") {
                        e.preventDefault();
                        onExecuteItem(item);
                      }
                    }}
                    className={`ui-transition relative flex w-full cursor-pointer items-center justify-between gap-3 rounded-[var(--shell-radius-sm)] py-2 pr-2.5 pl-3.5 text-left ${
                      isRestartConfirm
                        ? "bg-[var(--semantic-amber-soft)]"
                        : isConfirmArmed
                          ? "bg-[var(--semantic-crimson-soft)]"
                          : ""
                    }`}
                  >
                    {isSelected && !isConfirmArmed && (
                      <m.span
                        layoutId="center-search-active-highlight"
                        transition={highlightSpring}
                        className="surface-selected pointer-events-none absolute inset-0 rounded-[var(--shell-radius-sm)]"
                      >
                        <span className="active-indicator-v absolute top-2 bottom-2 left-1" />
                      </m.span>
                    )}
                    {isConfirmArmed && (
                      <span
                        aria-hidden="true"
                        className={`absolute top-2 bottom-2 left-1 w-[3px] rounded-full ${
                          isRestartConfirm
                            ? "bg-[var(--semantic-amber)]"
                            : "bg-[var(--semantic-crimson)]"
                        }`}
                      />
                    )}
                    <div className="relative z-10 flex min-w-0 items-center gap-3">
                      <SearchCommandGlyph
                        commandText={item.commandText}
                        confirmArmed={isConfirmArmed}
                        active={isSelected}
                      />
                      <div className="min-w-0">
                        <p
                          className={`truncate text-[14px] font-medium tracking-[-0.015em] ${
                            isSelected || isConfirmArmed
                              ? "text-[var(--shell-text-primary)]"
                              : "text-[var(--shell-text-body)]"
                          }`}
                        >
                          {isConfirmArmed ? `Confirm: ${item.title}?` : item.title}
                        </p>
                        <p className="truncate text-[12.5px] text-[var(--shell-text-secondary)]">
                          {isConfirmArmed
                            ? "Press Enter again or click to execute · Esc to cancel"
                            : item.subtitle}
                        </p>
                      </div>
                    </div>

                    {isConfirmArmed ? (
                      <span
                        className={`relative z-10 shrink-0 rounded-[var(--shell-radius-inner)] px-2.5 py-0.5 text-[12px] font-semibold text-[var(--shell-on-accent)] ${
                          isRestartConfirm
                            ? "bg-[var(--semantic-amber)]"
                            : "bg-[var(--semantic-crimson)]"
                        }`}
                      >
                        Confirm
                      </span>
                    ) : (
                      <span className="relative z-10 shrink-0 text-[12px] text-[var(--shell-text-secondary)]">
                        Command
                      </span>
                    )}
                  </div>
                );
              }

              const isPinned = isInstalledAppPinned(pinnedApps, item.app);
              const appIconSrc = resolveAppIconSrc(item.app);
              const showSuggestedHeader =
                isHorizontalFrequentActive && idx === frequentSectionCount;
              return (
                <div key={item.id}>
                  {showSuggestedHeader && (
                    <div className="flex items-center gap-2.5 px-3 pt-2 pb-1">
                      <span className="text-[11.5px] font-semibold text-[var(--shell-text-secondary)]">
                        Apps
                      </span>
                      <span className="h-px flex-1 bg-[var(--shell-divider)]" aria-hidden="true" />
                    </div>
                  )}
                  <div
                    ref={(el) => {
                      itemRefs.current[idx] = el;
                    }}
                    role="button"
                    tabIndex={0}
                    onMouseEnter={() => onSelectIndex(idx)}
                    onClick={() => onExecuteItem(item)}
                    onContextMenu={(e) => onOpenContextMenu(item.app, e)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter" || e.key === " ") {
                        e.preventDefault();
                        onExecuteItem(item);
                      }
                    }}
                    className="group relative flex w-full cursor-pointer items-center justify-between gap-3 rounded-[var(--shell-radius-sm)] py-2 pr-2.5 pl-3.5 text-left"
                  >
                    {isSelected && (
                      <m.span
                        layoutId="center-search-active-highlight"
                        transition={highlightSpring}
                        className="surface-selected pointer-events-none absolute inset-0 rounded-[var(--shell-radius-sm)]"
                      >
                        <span className="active-indicator-v absolute top-2 bottom-2 left-1" />
                      </m.span>
                    )}
                    <div className="relative z-10 flex min-w-0 items-center gap-3">
                      {appIconSrc ? (
                        <img
                          src={appIconSrc}
                          alt=""
                          width={22}
                          height={22}
                          draggable={false}
                          className="h-[22px] w-[22px] shrink-0 object-contain"
                        />
                      ) : (
                        <IconAppWindow
                          active={isSelected}
                          className={`h-[22px] w-[22px] shrink-0 ${
                            isSelected
                              ? "text-[var(--shell-text-primary)]"
                              : "text-[var(--shell-text-secondary)]"
                          }`}
                        />
                      )}
                      <span
                        className={`truncate text-[14px] font-medium tracking-[-0.015em] ${
                          isSelected
                            ? "text-[var(--shell-text-primary)]"
                            : "text-[var(--shell-text-body)] group-hover:text-[var(--shell-text-primary)]"
                        }`}
                      >
                        {item.title}
                      </span>
                    </div>

                    <div className="relative z-10 flex shrink-0 items-center gap-1.5">
                      {isPinned && (
                        <IconPin className="h-3.5 w-3.5 text-[var(--shell-text-secondary)] transition-opacity duration-150 group-hover:opacity-0" />
                      )}
                      <m.button
                        type="button"
                        whileTap={{ scale: 0.95 }}
                        onClick={(e) => {
                          e.stopPropagation();
                          onClearPopups();
                          onTogglePinWithIcon(item.app);
                        }}
                        title={isPinned ? "Unpin from Dock" : "Pin to Dock"}
                        aria-label={isPinned ? `Unpin ${item.title}` : `Pin ${item.title} to Dock`}
                        className={`ui-transition flex items-center gap-1 rounded-[var(--shell-radius-inner)] px-2.5 py-1 text-[12px] font-medium opacity-0 group-hover:opacity-100 group-focus-within:opacity-100 focus-visible:opacity-100 ${
                          isPinned
                            ? "bg-[var(--shell-active-bg)] text-[var(--shell-text-primary)] hover:text-[var(--semantic-crimson)]"
                            : "bg-[var(--shell-hover-bg)] text-[var(--shell-text-body)] hover:bg-[var(--shell-active-bg)] hover:text-[var(--shell-text-primary)]"
                        }`}
                      >
                        {isPinned ? (
                          <>
                            <IconPinOff className="h-3.5 w-3.5" />
                            <span>Unpin</span>
                          </>
                        ) : (
                          <>
                            <IconPin className="h-3.5 w-3.5" />
                            <span>Pin</span>
                          </>
                        )}
                      </m.button>
                    </div>
                  </div>
                </div>
              );
            },
          )}
        </div>
      )}
    </div>
  );
}

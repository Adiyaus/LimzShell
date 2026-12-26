import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type MouseEvent as ReactMouseEvent,
  type PointerEvent as ReactPointerEvent,
} from "react";
import { invoke } from "@tauri-apps/api/core";
import { IconPin, IconPinOff, IconPlay } from "@/components/icons/ShellIcons";
import { recordDiagnosticError } from "@/lib/diagnostics";
import type {
  AppLaunchStat,
  InstalledApp,
  PinnedAppConfig,
  PowerActionCommand,
  SystemCommandResult,
} from "@/types/ipc";
import { SearchPowerDropdown } from "./components/SearchPowerMenu";
import { SearchInputBar } from "./components/search/SearchInputBar";
import { SearchResultsList } from "./components/search/SearchResultsList";
import { isInstalledAppPinned } from "./dockHelpers";
import { useSearchIconPrefetch } from "./hooks/useSearchIconPrefetch";
import { useSearchKeyboardNav } from "./hooks/useSearchKeyboardNav";
import {
  ALPHABET_RAIL_LETTERS,
  buildDefaultSearchView,
  buildSearchResults,
  groupAppsAlphabetically,
  normalizeAppLaunchKey,
  resolveActiveAlphabetLetter,
  resolveRailLetterFromPointerY,
  type SearchResultItem,
} from "./searchHelpers";

const HIGHLIGHT_SPRING = {
  type: "spring" as const,
  stiffness: 420,
  damping: 32,
  mass: 0.72,
};

interface CenterSearchPanelProps {
  isOpen: boolean;
  openSeq: number;
  apps: InstalledApp[];
  pinnedApps: PinnedAppConfig[];
  loadingApps: boolean;
  refreshingApps: boolean;
  onRefreshApps: () => void;
  onCloseSearch: () => void;
  onItemExecuted: () => void;
  onTogglePinApp: (app: InstalledApp) => void;
}

export function CenterSearchPanel({
  isOpen,
  openSeq,
  apps,
  pinnedApps,
  loadingApps,
  refreshingApps,
  onRefreshApps,
  onCloseSearch,
  onItemExecuted,
  onTogglePinApp,
}: CenterSearchPanelProps) {
  const [query, setQuery] = useState("");
  const [viewMode, setViewMode] = useState<"search" | "all">("search");
  const [feedback, setFeedback] = useState<string | null>(null);
  const [powerMenuOpen, setPowerMenuOpen] = useState(false);
  const [rowMenu, setRowMenu] = useState<{
    app: InstalledApp;
    left: number;
    top: number;
  } | null>(null);
  const [launchStats, setLaunchStats] = useState<AppLaunchStat[]>([]);
  const [activeAlphabetLetter, setActiveAlphabetLetter] = useState<string | null>(null);

  const panelRef = useRef<HTMLDivElement | null>(null);
  const inputRef = useRef<HTMLInputElement | null>(null);
  const allListScrollRef = useRef<HTMLDivElement | null>(null);
  const alphabetGroupNodesRef = useRef<Map<string, HTMLDivElement>>(new Map());
  const alphabetRailRef = useRef<HTMLDivElement | null>(null);
  const railScrubPointerIdRef = useRef<number | null>(null);
  const scrollSpyRafRef = useRef<number | null>(null);
  const closeFeedbackTimerRef = useRef<number | null>(null);
  const mountedRef = useRef(true);

  const focusInputSafely = useCallback(() => {
    inputRef.current?.focus({ preventScroll: true });
  }, []);

  useEffect(() => {
    mountedRef.current = true;
    return () => {
      mountedRef.current = false;
      if (closeFeedbackTimerRef.current !== null) {
        window.clearTimeout(closeFeedbackTimerRef.current);
      }
      if (scrollSpyRafRef.current !== null) {
        window.cancelAnimationFrame(scrollSpyRafRef.current);
      }
    };
  }, []);

  const trimmedQuery = query.trim();
  const defaultSearchView = useMemo(
    () => buildDefaultSearchView(apps, launchStats, 5, 10),
    [apps, launchStats],
  );
  const results = useMemo(
    () =>
      trimmedQuery.length === 0 ? defaultSearchView.items : buildSearchResults(query, apps, 8),
    [apps, defaultSearchView.items, query, trimmedQuery],
  );
  const frequentSectionCount = trimmedQuery.length === 0 ? defaultSearchView.frequentCount : 0;
  const isHorizontalFrequentActive =
    viewMode === "search" && trimmedQuery.length === 0 && frequentSectionCount > 0;
  const alphabetGroups = useMemo(() => groupAppsAlphabetically(apps), [apps]);
  const availableAlphabetSet = useMemo(
    () => new Set(alphabetGroups.map((g) => g.letter)),
    [alphabetGroups],
  );

  const { resolveAppIconSrc, registerAllAppRowRef, seedObservedPaths, resetIconCache } =
    useSearchIconPrefetch({
      isOpen,
      viewMode,
      results,
      alphabetGroups,
      allListScrollRef,
    });

  const handleTogglePinWithIcon = useCallback(
    (app: InstalledApp) => {
      const iconBase64 = resolveAppIconSrc(app);
      onTogglePinApp(iconBase64 ? { ...app, iconBase64 } : app);
    },
    [onTogglePinApp, resolveAppIconSrc],
  );

  const launchInstalledApp = useCallback(
    (app: InstalledApp) => {
      setRowMenu(null);
      setPowerMenuOpen(false);
      const normKey = normalizeAppLaunchKey(app.launchPath);
      const nowMs = Date.now();
      setLaunchStats((prev) => {
        const idx = prev.findIndex((s) => normalizeAppLaunchKey(s.appKey) === normKey);
        if (idx >= 0) {
          const next = [...prev];
          next[idx] = {
            ...next[idx],
            launchCount: next[idx].launchCount + 1,
            lastLaunchedMs: nowMs,
          };
          return next;
        }
        return [...prev, { appKey: normKey, launchCount: 1, lastLaunchedMs: nowMs }];
      });
      onItemExecuted();
      void invoke("launch_search_app", {
        path: app.launchPath,
        args: app.args ?? null,
      }).catch((err) => recordDiagnosticError("search.launch_app", err));
    },
    [onItemExecuted],
  );

  const executeItemRef = useRef<(item: SearchResultItem) => void>(() => {});
  const nav = useSearchKeyboardNav({
    query,
    viewMode,
    results,
    frequentSectionCount,
    isHorizontalFrequentActive,
    powerMenuOpen,
    hasRowMenu: rowMenu !== null,
    onClosePowerMenu: () => setPowerMenuOpen(false),
    onCloseRowMenu: () => setRowMenu(null),
    onCloseSearch,
    onExecuteItem: (item) => executeItemRef.current(item),
  });

  const executeItem = useCallback(
    (item: SearchResultItem) => {
      setRowMenu(null);
      if (item.kind === "calculator") {
        void invoke("copy_search_result", { text: item.copyValue })
          .catch(() => navigator.clipboard?.writeText(item.copyValue))
          .finally(() => {
            setFeedback(`Copied ${item.copyValue}`);
            closeFeedbackTimerRef.current = window.setTimeout(() => {
              onCloseSearch();
            }, 220);
          });
        return;
      }

      if (item.kind === "command") {
        if (item.requiresConfirm && nav.confirmCommandId !== item.id) {
          nav.setConfirmCommandId(item.id);
          return;
        }
        nav.setConfirmCommandId(null);
        onItemExecuted();
        void invoke<SystemCommandResult>("execute_system_command", {
          cmd: item.commandText,
        }).catch((err) => recordDiagnosticError(`search.cmd.${item.commandText}`, err));
        return;
      }

      launchInstalledApp(item.app);
    },
    [launchInstalledApp, nav, onCloseSearch, onItemExecuted],
  );
  executeItemRef.current = executeItem;

  useEffect(() => {
    if (!isOpen) return;
    if (closeFeedbackTimerRef.current !== null) {
      window.clearTimeout(closeFeedbackTimerRef.current);
      closeFeedbackTimerRef.current = null;
    }
    setQuery("");
    setViewMode("search");
    nav.setSelectedIndex(0);
    nav.setConfirmCommandId(null);
    setFeedback(null);
    setPowerMenuOpen(false);
    setRowMenu(null);

    void invoke<AppLaunchStat[]>("get_app_launch_stats")
      .then((stats) => {
        if (mountedRef.current && Array.isArray(stats)) {
          setLaunchStats(stats);
        }
      })
      .catch((err) => recordDiagnosticError("search.get_app_launch_stats", err));

    focusInputSafely();
    const raf = window.requestAnimationFrame(focusInputSafely);
    const timer = window.setTimeout(focusInputSafely, 45);
    return () => {
      window.cancelAnimationFrame(raf);
      window.clearTimeout(timer);
    };
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [focusInputSafely, isOpen, openSeq]);

  useEffect(() => {
    if (!isOpen) return;
    const onFocus = () => focusInputSafely();
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, [focusInputSafely, isOpen]);

  const updateActiveAlphabetFromScroll = useCallback(() => {
    const container = allListScrollRef.current;
    if (!container || alphabetGroups.length === 0) {
      setActiveAlphabetLetter(null);
      return;
    }
    const offsets: Array<{ letter: string; offsetTop: number }> = [];
    for (const group of alphabetGroups) {
      const node = alphabetGroupNodesRef.current.get(group.letter);
      if (node) {
        offsets.push({ letter: group.letter, offsetTop: node.offsetTop });
      }
    }
    const nextLetter = resolveActiveAlphabetLetter(offsets, container.scrollTop, 16);
    setActiveAlphabetLetter((prev) => (prev === nextLetter ? prev : nextLetter));
  }, [alphabetGroups]);

  useEffect(() => {
    if (!isOpen || viewMode !== "all") {
      setActiveAlphabetLetter(null);
      return;
    }
    setActiveAlphabetLetter(alphabetGroups[0]?.letter ?? null);
    const raf = window.requestAnimationFrame(updateActiveAlphabetFromScroll);
    return () => window.cancelAnimationFrame(raf);
  }, [alphabetGroups, isOpen, updateActiveAlphabetFromScroll, viewMode]);

  const jumpToAlphabetLetter = useCallback(
    (letter: string) => {
      if (!availableAlphabetSet.has(letter)) return;
      const container = allListScrollRef.current;
      const targetNode = alphabetGroupNodesRef.current.get(letter);
      if (!container || !targetNode) return;
      container.scrollTop = Math.max(0, targetNode.offsetTop - 4);
      setActiveAlphabetLetter(letter);
      setRowMenu(null);
      setPowerMenuOpen(false);

      const group = alphabetGroups.find((g) => g.letter === letter);
      if (group && group.apps.length > 0) {
        seedObservedPaths(
          group.apps
            .slice(0, 12)
            .filter((a) => !a.iconBase64)
            .map((a) => a.launchPath),
        );
      }
    },
    [alphabetGroups, availableAlphabetSet, seedObservedPaths],
  );

  const handleAlphabetRailPointer = useCallback(
    (clientY: number) => {
      const rail = alphabetRailRef.current;
      if (!rail) return;
      const rect = rail.getBoundingClientRect();
      const letter = resolveRailLetterFromPointerY(
        clientY,
        rect.top,
        rect.height,
        ALPHABET_RAIL_LETTERS,
      );
      if (letter) {
        jumpToAlphabetLetter(letter);
      }
    },
    [jumpToAlphabetLetter],
  );

  const handleRailPointerDown = (e: ReactPointerEvent<HTMLDivElement>) => {
    if (e.button !== 0) return;
    e.preventDefault();
    e.stopPropagation();
    railScrubPointerIdRef.current = e.pointerId;
    e.currentTarget.setPointerCapture(e.pointerId);
    handleAlphabetRailPointer(e.clientY);
  };

  const handleRailPointerMove = (e: ReactPointerEvent<HTMLDivElement>) => {
    if (railScrubPointerIdRef.current !== e.pointerId) return;
    e.preventDefault();
    handleAlphabetRailPointer(e.clientY);
  };

  const handleRailPointerEnd = (e: ReactPointerEvent<HTMLDivElement>) => {
    if (railScrubPointerIdRef.current !== e.pointerId) return;
    railScrubPointerIdRef.current = null;
    if (e.currentTarget.hasPointerCapture(e.pointerId)) {
      e.currentTarget.releasePointerCapture(e.pointerId);
    }
  };

  const handlePowerAction = useCallback(
    (cmd: PowerActionCommand) => {
      setPowerMenuOpen(false);
      setRowMenu(null);
      nav.setConfirmCommandId(null);
      onItemExecuted();
      void invoke<SystemCommandResult>("execute_system_command", { cmd }).catch((err) =>
        recordDiagnosticError(`search.power.${cmd}`, err),
      );
    },
    [nav, onItemExecuted],
  );

  const openAppRowContextMenu = useCallback(
    (app: InstalledApp, e: ReactMouseEvent<HTMLElement>) => {
      e.preventDefault();
      e.stopPropagation();
      const rect = panelRef.current?.getBoundingClientRect();
      if (!rect) return;
      const left = Math.max(8, Math.min(rect.width - 186, e.clientX - rect.left));
      const top = Math.max(8, Math.min(rect.height - 96, e.clientY - rect.top));
      setRowMenu({ app, left, top });
    },
    [],
  );

  const handleToggleAllView = useCallback(() => {
    setRowMenu(null);
    setPowerMenuOpen(false);
    nav.setConfirmCommandId(null);
    setViewMode((prev) => {
      const next = prev === "all" ? "search" : "all";
      if (next === "all") setQuery("");
      return next;
    });
    focusInputSafely();
  }, [focusInputSafely, nav]);

  const clearPopups = useCallback(() => {
    setRowMenu(null);
    setPowerMenuOpen(false);
  }, []);

  return (
    <div ref={panelRef} onClick={clearPopups} className="relative flex w-full flex-col">
      <SearchInputBar
        inputRef={inputRef}
        query={query}
        viewMode={viewMode}
        appsCount={apps.length}
        refreshingApps={refreshingApps}
        powerMenuOpen={powerMenuOpen}
        onQueryChange={(nextVal) => {
          setQuery(nextVal);
          clearPopups();
          if (viewMode === "all" && nextVal.trim().length > 0) {
            setViewMode("search");
          }
        }}
        onClearQuery={() => {
          setQuery("");
          focusInputSafely();
        }}
        onKeyDown={nav.handleKeyDown}
        onToggleAllView={handleToggleAllView}
        onRefreshApps={() => {
          setPowerMenuOpen(false);
          resetIconCache();
          onRefreshApps();
          focusInputSafely();
        }}
        onTogglePowerMenu={() => {
          setRowMenu(null);
          nav.setConfirmCommandId(null);
          setPowerMenuOpen((prev) => !prev);
        }}
      />

      <SearchPowerDropdown
        open={powerMenuOpen}
        onClose={(restoreFocus) => {
          setPowerMenuOpen(false);
          if (restoreFocus) focusInputSafely();
        }}
        onSelect={handlePowerAction}
      />

      <SearchResultsList
        viewMode={viewMode}
        loadingApps={loadingApps}
        results={results}
        frequentSectionCount={frequentSectionCount}
        isHorizontalFrequentActive={isHorizontalFrequentActive}
        alphabetGroups={alphabetGroups}
        availableAlphabetSet={availableAlphabetSet}
        activeAlphabetLetter={activeAlphabetLetter}
        selectedIndex={nav.selectedIndex}
        confirmCommandId={nav.confirmCommandId}
        feedback={feedback}
        pinnedApps={pinnedApps}
        highlightSpring={HIGHLIGHT_SPRING}
        allListScrollRef={allListScrollRef}
        alphabetRailRef={alphabetRailRef}
        alphabetGroupNodesRef={alphabetGroupNodesRef}
        itemRefs={nav.itemRefs}
        resolveAppIconSrc={resolveAppIconSrc}
        registerAllAppRowRef={registerAllAppRowRef}
        onSelectIndex={nav.setSelectedIndex}
        onExecuteItem={executeItem}
        onLaunchApp={launchInstalledApp}
        onTogglePinWithIcon={handleTogglePinWithIcon}
        onOpenContextMenu={openAppRowContextMenu}
        onClearPopups={clearPopups}
        onAllListScroll={() => {
          clearPopups();
          if (scrollSpyRafRef.current === null) {
            scrollSpyRafRef.current = window.requestAnimationFrame(() => {
              scrollSpyRafRef.current = null;
              updateActiveAlphabetFromScroll();
            });
          }
        }}
        onJumpToLetter={jumpToAlphabetLetter}
        onRailPointerDown={handleRailPointerDown}
        onRailPointerMove={handleRailPointerMove}
        onRailPointerEnd={handleRailPointerEnd}
      />

      {rowMenu && (
        <div
          onClick={(e) => e.stopPropagation()}
          style={{ left: rowMenu.left, top: rowMenu.top }}
          className="glass-surface glass-border absolute z-30 w-44 rounded-[var(--shell-radius-control)] p-1.5 text-[13px]"
        >
          <button
            type="button"
            onClick={() => launchInstalledApp(rowMenu.app)}
            className="ui-transition flex w-full items-center gap-2 rounded-[var(--shell-radius-inner)] px-2.5 py-1.5 text-left text-[var(--shell-text-body)] hover:bg-[var(--shell-hover-bg)] hover:text-[var(--shell-text-primary)]"
          >
            <IconPlay className="h-4 w-4 text-[var(--semantic-emerald)]" />
            <span>Open</span>
          </button>
          <button
            type="button"
            onClick={() => {
              handleTogglePinWithIcon(rowMenu.app);
              setRowMenu(null);
            }}
            className="ui-transition flex w-full items-center gap-2 rounded-[var(--shell-radius-inner)] px-2.5 py-1.5 text-left text-[var(--shell-text-body)] hover:bg-[var(--shell-hover-bg)] hover:text-[var(--shell-text-primary)]"
          >
            {isInstalledAppPinned(pinnedApps, rowMenu.app) ? (
              <>
                <IconPinOff className="h-4 w-4 text-[var(--shell-text-secondary)]" />
                <span>Unpin from Dock</span>
              </>
            ) : (
              <>
                <IconPin className="h-4 w-4 text-[var(--shell-text-secondary)]" />
                <span>Pin to Dock</span>
              </>
            )}
          </button>
        </div>
      )}
    </div>
  );
}

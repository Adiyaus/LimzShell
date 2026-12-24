import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type KeyboardEvent as ReactKeyboardEvent,
  type MouseEvent as ReactMouseEvent,
  type PointerEvent as ReactPointerEvent,
} from "react";
import { invoke } from "@tauri-apps/api/core";
import { motion } from "framer-motion";
import {
  IconAppWindow,
  IconArrowLeft,
  IconCalculator,
  IconCheck,
  IconCopy,
  IconLayoutGrid,
  IconLock,
  IconMoon,
  IconPin,
  IconPinOff,
  IconPlay,
  IconPower,
  IconRefresh,
  IconReset,
  IconSearch,
  IconTimer,
  IconX,
} from "@/components/icons/ShellIcons";
import type {
  AppLaunchStat,
  InstalledApp,
  PinnedAppConfig,
  PowerActionCommand,
  SystemCommandResult,
} from "@/types/ipc";
import { recordDiagnosticError } from "@/lib/diagnostics";
import { ISLAND_MICRO_SPRING } from "./MorphingIslandShell";
import {
  SearchPowerButton,
  SearchPowerDropdown,
} from "./components/SearchPowerMenu";
import { isInstalledAppPinned } from "./dockHelpers";
import {
  ICON_BATCH_MAX_PATHS,
  searchIconLruCache,
  selectMissingIconPaths,
} from "./iconCache";
import {
  ALPHABET_RAIL_LETTERS,
  buildDefaultSearchView,
  buildSearchResults,
  groupAppsAlphabetically,
  normalizeAppLaunchKey,
  resolveActiveAlphabetLetter,
  resolveRailLetterFromPointerY,
  resolveSearchNextIndex,
  type SearchResultItem,
} from "./searchHelpers";

const ICON_BATCH_DEBOUNCE_MS = 35;
const INITIAL_ALL_VIEW_PREFETCH_COUNT = 16;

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

function CommandGlyph({
  commandText,
  confirmArmed,
  active,
}: {
  commandText: string;
  confirmArmed: boolean;
  active: boolean;
}) {
  const head = commandText.split(" ")[0];
  const iconTone =
    head === "shutdown"
      ? "text-[var(--semantic-crimson)]"
      : head === "restart"
        ? "text-[var(--semantic-amber)]"
        : head === "sleep"
          ? "text-[var(--semantic-sky)]"
          : head === "lock" || head === "pomo"
            ? "text-[var(--semantic-emerald)]"
            : active
              ? "text-[var(--shell-text-primary)]"
              : "text-[var(--shell-text-secondary)]";
  const glowColor =
    confirmArmed && head === "restart"
      ? "var(--semantic-amber-border)"
      : confirmArmed
        ? "var(--semantic-crimson-border)"
        : head === "pomo" || head === "lock"
          ? "var(--semantic-emerald-border)"
          : head === "sleep"
            ? "var(--semantic-sky-border)"
            : undefined;

  return (
    <span className="flex h-[22px] w-[22px] shrink-0 items-center justify-center">
      {head === "pomo" ? (
        <IconTimer active={active} glowColor={glowColor} className={`h-[20px] w-[20px] ${iconTone}`} />
      ) : head === "lock" ? (
        <IconLock active={active} glowColor={glowColor} className={`h-[20px] w-[20px] ${iconTone}`} />
      ) : head === "sleep" ? (
        <IconMoon active={active} glowColor={glowColor} className={`h-[20px] w-[20px] ${iconTone}`} />
      ) : head === "restart" ? (
        <IconReset active={active || confirmArmed} glowColor={glowColor} className={`h-[20px] w-[20px] ${iconTone}`} />
      ) : (
        <IconPower active={active || confirmArmed} glowColor={glowColor} className={`h-[20px] w-[20px] ${iconTone}`} />
      )}
    </span>
  );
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
  const [selectedIndex, setSelectedIndex] = useState(0);
  const [confirmCommandId, setConfirmCommandId] = useState<string | null>(null);
  const [feedback, setFeedback] = useState<string | null>(null);
  const [powerMenuOpen, setPowerMenuOpen] = useState(false);
  const [rowMenu, setRowMenu] = useState<{
    app: InstalledApp;
    left: number;
    top: number;
  } | null>(null);
  const [iconRenderVersion, setIconRenderVersion] = useState(0);
  const [observedAllPaths, setObservedAllPaths] = useState<string[]>([]);
  const [batchContinueSeq, setBatchContinueSeq] = useState(0);
  const [launchStats, setLaunchStats] = useState<AppLaunchStat[]>([]);
  const [activeAlphabetLetter, setActiveAlphabetLetter] = useState<string | null>(null);

  const panelRef = useRef<HTMLDivElement | null>(null);
  const inputRef = useRef<HTMLInputElement | null>(null);
  const allListScrollRef = useRef<HTMLDivElement | null>(null);
  const allRowObserverRef = useRef<IntersectionObserver | null>(null);
  const allRowNodesRef = useRef<Map<string, HTMLDivElement>>(new Map());
  const alphabetGroupNodesRef = useRef<Map<string, HTMLDivElement>>(new Map());
  const alphabetRailRef = useRef<HTMLDivElement | null>(null);
  const railScrubPointerIdRef = useRef<number | null>(null);
  const scrollSpyRafRef = useRef<number | null>(null);
  const itemRefs = useRef<Array<HTMLDivElement | null>>([]);
  const closeFeedbackTimerRef = useRef<number | null>(null);
  const inFlightIconPathsRef = useRef<Set<string>>(new Set());
  const failedIconPathsRef = useRef<Set<string>>(new Set());
  const mountedRef = useRef(true);

  const focusInputSafely = useCallback(() => {
    inputRef.current?.focus({ preventScroll: true });
  }, []);

  useEffect(() => {
    if (!isOpen) return;
    if (closeFeedbackTimerRef.current !== null) {
      window.clearTimeout(closeFeedbackTimerRef.current);
      closeFeedbackTimerRef.current = null;
    }
    setQuery("");
    setViewMode("search");
    setSelectedIndex(0);
    setConfirmCommandId(null);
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
  }, [focusInputSafely, isOpen, openSeq]);

  useEffect(() => {
    if (!isOpen) return;
    const onFocus = () => focusInputSafely();
    window.addEventListener("focus", onFocus);
    return () => window.removeEventListener("focus", onFocus);
  }, [focusInputSafely, isOpen]);

  useEffect(() => {
    mountedRef.current = true;
    const inFlight = inFlightIconPathsRef.current;
    const rowNodes = allRowNodesRef.current;
    return () => {
      mountedRef.current = false;
      inFlight.clear();
      allRowObserverRef.current?.disconnect();
      allRowObserverRef.current = null;
      rowNodes.clear();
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
      trimmedQuery.length === 0
        ? defaultSearchView.items
        : buildSearchResults(query, apps, 8),
    [apps, defaultSearchView.items, query, trimmedQuery],
  );
  const frequentSectionCount =
    trimmedQuery.length === 0 ? defaultSearchView.frequentCount : 0;
  const isHorizontalFrequentActive =
    viewMode === "search" &&
    trimmedQuery.length === 0 &&
    frequentSectionCount > 0;
  const alphabetGroups = useMemo(() => groupAppsAlphabetically(apps), [apps]);
  const availableAlphabetSet = useMemo(
    () => new Set(alphabetGroups.map((g) => g.letter)),
    [alphabetGroups],
  );

  const visibleIconTargetPaths = useMemo(() => {
    if (!isOpen) return [];
    if (viewMode === "search") {
      const paths: string[] = [];
      for (const item of results) {
        if (item.kind === "app" && !item.app.iconBase64) {
          paths.push(item.app.launchPath);
        }
      }
      return paths;
    }

    if (observedAllPaths.length > 0) {
      return observedAllPaths;
    }

    const initialPaths: string[] = [];
    for (const group of alphabetGroups) {
      for (const app of group.apps) {
        if (initialPaths.length >= INITIAL_ALL_VIEW_PREFETCH_COUNT) break;
        if (!app.iconBase64) {
          initialPaths.push(app.launchPath);
        }
      }
      if (initialPaths.length >= INITIAL_ALL_VIEW_PREFETCH_COUNT) break;
    }
    return initialPaths;
  }, [alphabetGroups, isOpen, observedAllPaths, results, viewMode]);

  useEffect(() => {
    if (!isOpen || viewMode !== "all") {
      allRowObserverRef.current?.disconnect();
      allRowObserverRef.current = null;
      setObservedAllPaths((prev) => (prev.length === 0 ? prev : []));
      return;
    }

    const root = allListScrollRef.current;
    if (!root || typeof IntersectionObserver === "undefined") {
      return;
    }

    const observer = new IntersectionObserver(
      (entries) => {
        setObservedAllPaths((prev) => {
          const next = new Set(prev);
          let changed = false;
          for (const entry of entries) {
            const launchPath = (entry.target as HTMLElement).dataset.launchPath;
            if (!launchPath) continue;
            if (entry.isIntersecting) {
              if (!next.has(launchPath)) {
                next.add(launchPath);
                changed = true;
              }
            } else if (next.delete(launchPath)) {
              changed = true;
            }
          }
          return changed ? Array.from(next) : prev;
        });
      },
      { root, rootMargin: "120px 0px" },
    );

    allRowObserverRef.current = observer;
    for (const node of allRowNodesRef.current.values()) {
      observer.observe(node);
    }

    return () => {
      observer.disconnect();
      if (allRowObserverRef.current === observer) {
        allRowObserverRef.current = null;
      }
    };
  }, [alphabetGroups, isOpen, viewMode]);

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

      // Seed visible icon paths for the jumped bucket immediately so lazy icons load without waiting.
      const group = alphabetGroups.find((g) => g.letter === letter);
      if (group && group.apps.length > 0) {
        const seedPaths = group.apps
          .slice(0, 12)
          .filter((a) => !a.iconBase64)
          .map((a) => a.launchPath);
        if (seedPaths.length > 0) {
          setObservedAllPaths((prev) => {
            const merged = new Set(prev);
            let changed = false;
            for (const p of seedPaths) {
              if (!merged.has(p)) {
                merged.add(p);
                changed = true;
              }
            }
            return changed ? Array.from(merged) : prev;
          });
        }
      }
    },
    [alphabetGroups, availableAlphabetSet],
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

  const registerAllAppRowRef = useCallback(
    (launchPath: string, node: HTMLDivElement | null) => {
      const prev = allRowNodesRef.current.get(launchPath);
      if (prev && prev !== node) {
        allRowObserverRef.current?.unobserve(prev);
        allRowNodesRef.current.delete(launchPath);
      }
      if (node) {
        allRowNodesRef.current.set(launchPath, node);
        allRowObserverRef.current?.observe(node);
      }
    },
    [],
  );

  useEffect(() => {
    if (!isOpen || visibleIconTargetPaths.length === 0) return;

    // Promote currently visible cached entries to MRU so scrolling keeps active rows warm.
    for (const path of visibleIconTargetPaths) {
      searchIconLruCache.get(path);
    }

    const pending = selectMissingIconPaths(
      visibleIconTargetPaths,
      searchIconLruCache,
      inFlightIconPathsRef.current,
      failedIconPathsRef.current,
      ICON_BATCH_MAX_PATHS,
    );
    if (pending.length === 0) return;

    let cancelled = false;
    const timer = window.setTimeout(() => {
      if (cancelled || !mountedRef.current) return;
      const batch = selectMissingIconPaths(
        visibleIconTargetPaths,
        searchIconLruCache,
        inFlightIconPathsRef.current,
        failedIconPathsRef.current,
        ICON_BATCH_MAX_PATHS,
      );
      if (batch.length === 0) return;

      for (const path of batch) {
        inFlightIconPathsRef.current.add(path.toLowerCase());
      }

      void invoke<Record<string, string>>("get_app_icons_batch", { paths: batch })
        .then((fetched) => {
          for (const path of batch) {
            inFlightIconPathsRef.current.delete(path.toLowerCase());
          }
          const resolvedMap = fetched && typeof fetched === "object" ? fetched : {};
          searchIconLruCache.setMany(resolvedMap);

          for (const path of batch) {
            if (!resolvedMap[path] && !searchIconLruCache.has(path)) {
              failedIconPathsRef.current.add(path.toLowerCase());
            }
          }

          if (!mountedRef.current) return;
          if (Object.keys(resolvedMap).length > 0) {
            setIconRenderVersion((v) => v + 1);
          }
          if (batch.length >= ICON_BATCH_MAX_PATHS) {
            setBatchContinueSeq((seq) => seq + 1);
          }
        })
        .catch((err) => {
          for (const path of batch) {
            inFlightIconPathsRef.current.delete(path.toLowerCase());
          }
          recordDiagnosticError("search.get_app_icons_batch", err);
        });
    }, ICON_BATCH_DEBOUNCE_MS);

    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [batchContinueSeq, isOpen, visibleIconTargetPaths]);

  const resolveAppIconSrc = useCallback(
    (app: InstalledApp): string | null => {
      void iconRenderVersion;
      return app.iconBase64 ?? searchIconLruCache.peek(app.launchPath) ?? null;
    },
    [iconRenderVersion],
  );

  const handleTogglePinWithIcon = useCallback(
    (app: InstalledApp) => {
      const iconBase64 = resolveAppIconSrc(app);
      onTogglePinApp(iconBase64 ? { ...app, iconBase64 } : app);
    },
    [onTogglePinApp, resolveAppIconSrc],
  );

  useEffect(() => {
    setSelectedIndex(0);
    setConfirmCommandId(null);
  }, [query]);

  useEffect(() => {
    if (selectedIndex >= results.length && results.length > 0) {
      setSelectedIndex(0);
    }
  }, [results.length, selectedIndex]);

  useEffect(() => {
    if (viewMode === "search") {
      itemRefs.current[selectedIndex]?.scrollIntoView({ block: "nearest" });
    }
  }, [selectedIndex, viewMode]);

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

  const handlePowerAction = useCallback(
    (cmd: PowerActionCommand) => {
      setPowerMenuOpen(false);
      setRowMenu(null);
      setConfirmCommandId(null);
      onItemExecuted();
      void invoke<SystemCommandResult>("execute_system_command", { cmd }).catch(
        (err) => recordDiagnosticError(`search.power.${cmd}`, err),
      );
    },
    [onItemExecuted],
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
        if (item.requiresConfirm && confirmCommandId !== item.id) {
          setConfirmCommandId(item.id);
          return;
        }
        setConfirmCommandId(null);
        onItemExecuted();
        void invoke<SystemCommandResult>("execute_system_command", {
          cmd: item.commandText,
        }).catch((err) =>
          recordDiagnosticError(`search.cmd.${item.commandText}`, err),
        );
        return;
      }

      launchInstalledApp(item.app);
    },
    [confirmCommandId, launchInstalledApp, onCloseSearch, onItemExecuted],
  );

  const handleToggleAllView = useCallback(() => {
    setRowMenu(null);
    setPowerMenuOpen(false);
    setConfirmCommandId(null);
    setViewMode((prev) => {
      const next = prev === "all" ? "search" : "all";
      if (next === "all") {
        setQuery("");
      }
      return next;
    });
    focusInputSafely();
  }, [focusInputSafely]);

  const handleKeyDown = (e: ReactKeyboardEvent<HTMLInputElement>) => {
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      if (powerMenuOpen) {
        setPowerMenuOpen(false);
        return;
      }
      if (rowMenu) {
        setRowMenu(null);
        return;
      }
      if (confirmCommandId) {
        setConfirmCommandId(null);
        return;
      }
      onCloseSearch();
      return;
    }

    if (viewMode === "all" || results.length === 0) return;

    if (
      e.key === "ArrowDown" ||
      e.key === "ArrowUp" ||
      e.key === "ArrowLeft" ||
      e.key === "ArrowRight"
    ) {
      const nextIndex = resolveSearchNextIndex({
        currentIndex: selectedIndex,
        key: e.key,
        totalCount: results.length,
        frequentCount: frequentSectionCount,
        isHorizontalFrequentActive,
      });
      if (nextIndex !== null) {
        e.preventDefault();
        setConfirmCommandId(null);
        setSelectedIndex(nextIndex);
      }
      return;
    }

    if (e.key === "Enter") {
      e.preventDefault();
      const target = results[selectedIndex] ?? results[0];
      if (target) {
        executeItem(target);
      }
    }
  };

  return (
    <div
      ref={panelRef}
      onClick={() => {
        setRowMenu(null);
        setPowerMenuOpen(false);
      }}
      className="relative flex w-full flex-col"
    >
      {/* Top-Anchored Recessed Pill Command Input */}
      <div className="flex items-center gap-2 border-b border-[var(--shell-divider)] px-3.5 pt-3.5 pb-3">
        <div className="recessed-well flex min-h-[42px] min-w-0 flex-1 items-center gap-2.5 rounded-[var(--shell-radius-pill)] px-4 py-2">
          <IconSearch
            active={query.length > 0}
            className={`h-[18px] w-[18px] shrink-0 ${
              query.length > 0
                ? "text-[var(--accent-primary)]"
                : "text-[var(--shell-text-secondary)]"
            }`}
          />
          <input
            ref={inputRef}
            type="text"
            value={query}
            onChange={(e) => {
              const nextVal = e.target.value;
              setQuery(nextVal);
              setRowMenu(null);
              setPowerMenuOpen(false);
              if (viewMode === "all" && nextVal.trim().length > 0) {
                setViewMode("search");
              }
            }}
            onKeyDown={handleKeyDown}
            autoFocus
            spellCheck={false}
            autoComplete="off"
            placeholder="Search apps, math (18% of 240), or 'pomo 25'..."
            aria-label="Search apps and commands"
            className="min-w-0 flex-1 bg-transparent text-[14.5px] font-medium text-[var(--shell-text-primary)] outline-none placeholder:text-[var(--shell-text-secondary)] focus-visible:outline-none"
          />

          {query.length > 0 && (
            <motion.button
              type="button"
              whileTap={{ scale: 0.95 }}
              onClick={() => {
                setQuery("");
                focusInputSafely();
              }}
              title="Clear query"
              aria-label="Clear search query"
              className="ui-transition flex h-6 w-6 shrink-0 items-center justify-center rounded-full text-[var(--shell-text-secondary)] hover:bg-[var(--shell-active-bg)] hover:text-[var(--shell-text-primary)]"
            >
              <IconX className="h-3.5 w-3.5" />
            </motion.button>
          )}
        </div>

        <motion.button
          type="button"
          whileTap={{ scale: 0.95 }}
          onClick={(e) => {
            e.stopPropagation();
            handleToggleAllView();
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
              {apps.length > 0 && (
                <span className="text-[12px] text-[var(--shell-text-secondary)] tabular-nums">
                  {apps.length}
                </span>
              )}
            </>
          )}
        </motion.button>

        <motion.button
          type="button"
          whileTap={{ scale: 0.95 }}
          onClick={() => {
            setPowerMenuOpen(false);
            searchIconLruCache.clear();
            failedIconPathsRef.current.clear();
            setIconRenderVersion((v) => v + 1);
            onRefreshApps();
            focusInputSafely();
          }}
          title="Refresh installed apps index"
          aria-label="Refresh installed apps"
          className="ui-transition flex h-9 w-9 shrink-0 items-center justify-center rounded-[var(--shell-radius-pill)] text-[var(--shell-text-secondary)] hover:bg-[var(--shell-hover-bg)] hover:text-[var(--shell-text-primary)]"
        >
          <IconRefresh
            className={`h-4 w-4 ${refreshingApps ? "animate-spin" : ""}`}
          />
        </motion.button>

        <SearchPowerButton
          open={powerMenuOpen}
          onToggle={() => {
            setRowMenu(null);
            setConfirmCommandId(null);
            setPowerMenuOpen((prev) => !prev);
          }}
        />
      </div>

      <SearchPowerDropdown
        open={powerMenuOpen}
        onClose={(restoreFocus) => {
          setPowerMenuOpen(false);
          if (restoreFocus) {
            focusInputSafely();
          }
        }}
        onSelect={handlePowerAction}
      />

      {/* Single-Column Quiet Results / A-Z List with Jump Rail */}
      {viewMode === "all" ? (
        <div className="relative flex h-[304px] w-full">
          <div
            ref={allListScrollRef}
            onScroll={() => {
              setRowMenu(null);
              setPowerMenuOpen(false);
              if (scrollSpyRafRef.current === null) {
                scrollSpyRafRef.current = window.requestAnimationFrame(() => {
                  scrollSpyRafRef.current = null;
                  updateActiveAlphabetFromScroll();
                });
              }
            }}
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
                          onClick={() => launchInstalledApp(app)}
                          onContextMenu={(e) => openAppRowContextMenu(app, e)}
                          onKeyDown={(e) => {
                            if (e.key === "Enter" || e.key === " ") {
                              e.preventDefault();
                              launchInstalledApp(app);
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
                            <motion.button
                              type="button"
                              whileTap={{ scale: 0.95 }}
                              onClick={(e) => {
                                e.stopPropagation();
                                setRowMenu(null);
                                handleTogglePinWithIcon(app);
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
                            </motion.button>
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
              onPointerDown={handleRailPointerDown}
              onPointerMove={handleRailPointerMove}
              onPointerUp={handleRailPointerEnd}
              onPointerCancel={handleRailPointerEnd}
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
                      jumpToAlphabetLetter(letter);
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
      ) : (
        <div
          onScroll={() => {
            setRowMenu(null);
            setPowerMenuOpen(false);
          }}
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
                <>
                  <div className="flex items-center gap-2.5 px-3 pt-1 pb-1.5">
                    <span className="text-[11.5px] font-semibold text-[var(--shell-text-secondary)]">
                      Frequently Used
                    </span>
                    <span
                      className="h-px flex-1 bg-[var(--shell-divider)]"
                      aria-hidden="true"
                    />
                  </div>
                  <div className="grid grid-cols-5 gap-1.5 px-3 pb-1.5">
                    {results.slice(0, frequentSectionCount).map((item, idx) => {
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
                          onMouseEnter={() => setSelectedIndex(idx)}
                          onClick={() => executeItem(item)}
                          onContextMenu={(e) => openAppRowContextMenu(item.app, e)}
                          onKeyDown={(e) => {
                            if (e.key === "Enter" || e.key === " ") {
                              e.preventDefault();
                              executeItem(item);
                            }
                          }}
                          className={`group ui-transition relative flex min-w-0 cursor-pointer flex-col items-center justify-center gap-1.5 rounded-[var(--shell-radius-sm)] px-1.5 py-2 text-center ${
                            isSelected ? "" : "hover:bg-[var(--shell-hover-bg)]"
                          }`}
                        >
                          {isSelected && (
                            <motion.span
                              layoutId="center-search-active-highlight"
                              transition={HIGHLIGHT_SPRING}
                              className="surface-selected pointer-events-none absolute inset-0 rounded-[var(--shell-radius-sm)]"
                            >
                              <span className="active-indicator-h absolute inset-x-3 bottom-0" />
                            </motion.span>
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
              )}

              {(isHorizontalFrequentActive
                ? results.slice(frequentSectionCount)
                : results
              ).map((item, localIdx) => {
                const idx = isHorizontalFrequentActive
                  ? frequentSectionCount + localIdx
                  : localIdx;
                const isSelected = idx === selectedIndex;

                if (item.kind === "calculator") {
                  return (
                    <motion.div
                      key={item.id}
                      ref={(el) => {
                        itemRefs.current[idx] = el;
                      }}
                      role="button"
                      tabIndex={0}
                      initial={{ opacity: 0, y: -4 }}
                      animate={{ opacity: 1, y: 0 }}
                      transition={ISLAND_MICRO_SPRING}
                      onMouseEnter={() => setSelectedIndex(idx)}
                      onClick={() => executeItem(item)}
                      onKeyDown={(e) => {
                        if (e.key === "Enter" || e.key === " ") {
                          e.preventDefault();
                          executeItem(item);
                        }
                      }}
                      className="group relative flex w-full cursor-pointer items-center justify-between gap-3 rounded-[var(--shell-radius-sm)] py-2.5 pr-2.5 pl-3.5 text-left"
                    >
                      {isSelected && (
                        <motion.span
                          layoutId="center-search-active-highlight"
                          transition={HIGHLIGHT_SPRING}
                          className="surface-selected pointer-events-none absolute inset-0 rounded-[var(--shell-radius-sm)]"
                        >
                          <span className="active-indicator-v absolute top-2 bottom-2 left-1" />
                        </motion.span>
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
                    </motion.div>
                  );
                }

                if (item.kind === "command") {
                  const isConfirmArmed = confirmCommandId === item.id;
                  const isRestartConfirm =
                    isConfirmArmed && item.commandText.startsWith("restart");
                  return (
                    <div
                      key={item.id}
                      ref={(el) => {
                        itemRefs.current[idx] = el;
                      }}
                      role="button"
                      tabIndex={0}
                      onMouseEnter={() => setSelectedIndex(idx)}
                      onClick={() => executeItem(item)}
                      onKeyDown={(e) => {
                        if (e.key === "Enter" || e.key === " ") {
                          e.preventDefault();
                          executeItem(item);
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
                        <motion.span
                          layoutId="center-search-active-highlight"
                          transition={HIGHLIGHT_SPRING}
                          className="surface-selected pointer-events-none absolute inset-0 rounded-[var(--shell-radius-sm)]"
                        >
                          <span className="active-indicator-v absolute top-2 bottom-2 left-1" />
                        </motion.span>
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
                        <CommandGlyph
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
                      onMouseEnter={() => setSelectedIndex(idx)}
                      onClick={() => executeItem(item)}
                      onContextMenu={(e) => openAppRowContextMenu(item.app, e)}
                      onKeyDown={(e) => {
                        if (e.key === "Enter" || e.key === " ") {
                          e.preventDefault();
                          executeItem(item);
                        }
                      }}
                      className="group relative flex w-full cursor-pointer items-center justify-between gap-3 rounded-[var(--shell-radius-sm)] py-2 pr-2.5 pl-3.5 text-left"
                    >
                      {isSelected && (
                        <motion.span
                          layoutId="center-search-active-highlight"
                          transition={HIGHLIGHT_SPRING}
                          className="surface-selected pointer-events-none absolute inset-0 rounded-[var(--shell-radius-sm)]"
                        >
                          <span className="active-indicator-v absolute top-2 bottom-2 left-1" />
                        </motion.span>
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
                        <motion.button
                          type="button"
                          whileTap={{ scale: 0.95 }}
                          onClick={(e) => {
                            e.stopPropagation();
                            setRowMenu(null);
                            handleTogglePinWithIcon(item.app);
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
                        </motion.button>
                      </div>
                    </div>
                  </div>
                );
              })}
            </div>
          )}
        </div>
      )}

      {/* Inline Right-Click Menu for App Rows */}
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

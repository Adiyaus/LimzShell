import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type KeyboardEvent as ReactKeyboardEvent,
  type MouseEvent as ReactMouseEvent,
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
  buildSearchResults,
  groupAppsAlphabetically,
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
  const iconTone = confirmArmed
    ? "text-[#F87171]"
    : head === "pomo"
      ? "text-[#34D399]"
      : active
        ? "text-[#F8FAFC]"
        : "text-[#949BA8]";
  const glowColor = confirmArmed
    ? "rgba(248, 113, 113, 0.45)"
    : head === "pomo"
      ? "rgba(52, 211, 153, 0.45)"
      : undefined;

  return (
    <span className="flex h-[22px] w-[22px] shrink-0 items-center justify-center">
      {head === "pomo" ? (
        <IconTimer active={active} glowColor={glowColor} className={`h-[20px] w-[20px] ${iconTone}`} />
      ) : head === "lock" ? (
        <IconLock active={active} className={`h-[20px] w-[20px] ${iconTone}`} />
      ) : head === "sleep" ? (
        <IconMoon active={active} className={`h-[20px] w-[20px] ${iconTone}`} />
      ) : head === "restart" ? (
        <IconReset active={active} className={`h-[20px] w-[20px] ${iconTone}`} />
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

  const panelRef = useRef<HTMLDivElement | null>(null);
  const inputRef = useRef<HTMLInputElement | null>(null);
  const allListScrollRef = useRef<HTMLDivElement | null>(null);
  const allRowObserverRef = useRef<IntersectionObserver | null>(null);
  const allRowNodesRef = useRef<Map<string, HTMLDivElement>>(new Map());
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
    };
  }, []);

  const results = useMemo(() => buildSearchResults(query, apps, 8), [query, apps]);
  const alphabetGroups = useMemo(() => groupAppsAlphabetically(apps), [apps]);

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

    if (e.key === "ArrowDown") {
      e.preventDefault();
      setConfirmCommandId(null);
      setSelectedIndex((prev) => (prev + 1) % results.length);
      return;
    }

    if (e.key === "ArrowUp") {
      e.preventDefault();
      setConfirmCommandId(null);
      setSelectedIndex((prev) => (prev - 1 + results.length) % results.length);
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
      <div className="flex items-center gap-2 border-b border-white/[0.065] px-3.5 pt-3.5 pb-3">
        <div className="recessed-well flex min-h-[42px] min-w-0 flex-1 items-center gap-2.5 rounded-full px-4 py-2">
          <IconSearch
            active={query.length > 0}
            className={`h-[18px] w-[18px] shrink-0 ${
              query.length > 0 ? "text-[var(--accent-primary)]" : "text-[#949BA8]"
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
            className="min-w-0 flex-1 bg-transparent text-[14.5px] font-medium text-[#F8FAFC] outline-none placeholder:text-[#949BA8] focus-visible:outline-none"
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
              className="ui-transition flex h-6 w-6 shrink-0 items-center justify-center rounded-full text-[#949BA8] hover:bg-white/[0.08] hover:text-[#F8FAFC]"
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
          className={`ui-transition relative flex h-9 shrink-0 items-center gap-1.5 rounded-full px-3 text-[13px] font-medium ${
            viewMode === "all"
              ? "surface-selected text-[#F8FAFC]"
              : "text-[#949BA8] hover:bg-white/[0.06] hover:text-[#F8FAFC]"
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
                <span className="text-[12px] text-[#949BA8] tabular-nums">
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
          className="ui-transition flex h-9 w-9 shrink-0 items-center justify-center rounded-full text-[#949BA8] hover:bg-white/[0.06] hover:text-[#F8FAFC]"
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

      {/* Single-Column Quiet Results / A-Z List */}
      {viewMode === "all" ? (
        <div
          ref={allListScrollRef}
          onScroll={() => {
            setRowMenu(null);
            setPowerMenuOpen(false);
          }}
          onWheel={(e) => e.stopPropagation()}
          className="pill-scroll h-[304px] overflow-y-auto px-2.5 py-2"
        >
          {loadingApps && alphabetGroups.length === 0 ? (
            <div className="flex h-full items-center justify-center text-[13px] text-[#949BA8]">
              Indexing Start Menu &amp; Windows Apps...
            </div>
          ) : alphabetGroups.length === 0 ? (
            <div className="flex h-full items-center justify-center text-[13px] text-[#949BA8]">
              No applications indexed
            </div>
          ) : (
            <div className="flex flex-col gap-1.5">
              {alphabetGroups.map((group) => (
                <div key={group.letter} className="flex flex-col">
                  <div className="flex items-center gap-2.5 px-3 pt-2 pb-1">
                    <span className="text-[12.5px] font-semibold tracking-[0.02em] text-[#949BA8]">
                      {group.letter}
                    </span>
                    <span className="h-px flex-1 bg-white/[0.065]" aria-hidden="true" />
                    <span className="text-[11.5px] text-[#949BA8] tabular-nums">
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
                        className="group ui-transition row-hover-selected relative flex w-full cursor-pointer items-center justify-between gap-2.5 rounded-[10px] py-2 pr-2.5 pl-3.5 text-left"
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
                            <IconAppWindow className="h-[22px] w-[22px] shrink-0 text-[#949BA8] group-hover:text-[#F8FAFC]" />
                          )}
                          <span className="truncate text-[14px] font-medium tracking-[-0.015em] text-[#F8FAFC]">
                            {app.name}
                          </span>
                        </div>

                        <div className="flex shrink-0 items-center gap-1.5">
                          {isPinned && (
                            <IconPin className="h-3.5 w-3.5 text-[#949BA8] transition-opacity duration-150 group-hover:opacity-0" />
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
                            className={`ui-transition flex shrink-0 items-center gap-1 rounded-[8px] px-2.5 py-1 text-[12px] font-medium opacity-0 group-hover:opacity-100 group-focus-within:opacity-100 focus-visible:opacity-100 ${
                              isPinned
                                ? "bg-white/[0.08] text-[#F8FAFC] hover:text-[#F87171]"
                                : "bg-white/[0.06] text-[#CBD5E1] hover:bg-white/[0.12] hover:text-[#F8FAFC]"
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
            <div className="flex h-[200px] items-center justify-center text-[13px] text-[#949BA8]">
              Indexing Start Menu &amp; Windows Apps...
            </div>
          ) : results.length === 0 ? (
            <div className="flex h-[200px] flex-col items-center justify-center px-3 text-center">
              <p className="text-[14px] font-medium text-[#F8FAFC]">
                No matching apps or commands
              </p>
              <p className="mt-1 text-[13px] text-[#949BA8]">
                Try <span className="text-[#CBD5E1]">18% of 240</span>,{" "}
                <span className="text-[#CBD5E1]">pomo 25</span>,{" "}
                <span className="text-[#CBD5E1]">lock</span>, or{" "}
                <span className="text-[#CBD5E1]">sleep</span>
              </p>
            </div>
          ) : (
            <div className="flex flex-col">
              {results.map((item, idx) => {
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
                      className="group relative flex w-full cursor-pointer items-center justify-between gap-3 rounded-[10px] py-2.5 pr-2.5 pl-3.5 text-left"
                    >
                      {isSelected && (
                        <motion.span
                          layoutId="center-search-active-highlight"
                          transition={HIGHLIGHT_SPRING}
                          className="surface-selected pointer-events-none absolute inset-0 rounded-[10px]"
                        >
                          <span className="active-indicator-v absolute top-2 bottom-2 left-1" />
                        </motion.span>
                      )}
                      <div className="relative z-10 flex min-w-0 items-center gap-3">
                        <IconCalculator
                          active
                          glowColor="rgba(52, 211, 153, 0.45)"
                          className="h-[22px] w-[22px] shrink-0 text-[#34D399]"
                        />
                        <div className="flex min-w-0 items-baseline gap-2.5">
                          <span className="truncate text-[18px] leading-tight font-semibold tracking-[-0.02em] text-[#F8FAFC] tabular-nums">
                            {item.title}
                          </span>
                          <span className="truncate text-[13px] text-[#949BA8]">
                            {item.subtitle}
                          </span>
                        </div>
                      </div>

                      <span
                        className={`relative z-10 flex shrink-0 items-center gap-1 rounded-[8px] px-2.5 py-1 text-[12px] font-medium transition-opacity duration-150 ${
                          feedback
                            ? "bg-[#34D399] text-[#040507] opacity-100"
                            : "bg-white/[0.06] text-[#F8FAFC] opacity-0 group-hover:opacity-100 group-focus-within:opacity-100"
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
                      className={`ui-transition relative flex w-full cursor-pointer items-center justify-between gap-3 rounded-[10px] py-2 pr-2.5 pl-3.5 text-left ${
                        isConfirmArmed ? "bg-[#F87171]/12" : ""
                      }`}
                    >
                      {isSelected && !isConfirmArmed && (
                        <motion.span
                          layoutId="center-search-active-highlight"
                          transition={HIGHLIGHT_SPRING}
                          className="surface-selected pointer-events-none absolute inset-0 rounded-[10px]"
                        >
                          <span className="active-indicator-v absolute top-2 bottom-2 left-1" />
                        </motion.span>
                      )}
                      {isConfirmArmed && (
                        <span
                          aria-hidden="true"
                          className="absolute top-2 bottom-2 left-1 w-[3px] rounded-full bg-[#F87171]"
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
                                ? "text-[#F8FAFC]"
                                : "text-[#CBD5E1]"
                            }`}
                          >
                            {isConfirmArmed ? `Confirm: ${item.title}?` : item.title}
                          </p>
                          <p className="truncate text-[12.5px] text-[#949BA8]">
                            {isConfirmArmed
                              ? "Press Enter again or click to execute · Esc to cancel"
                              : item.subtitle}
                          </p>
                        </div>
                      </div>

                      {isConfirmArmed ? (
                        <span className="relative z-10 shrink-0 rounded-[8px] bg-[#F87171] px-2.5 py-0.5 text-[12px] font-semibold text-[#040507]">
                          Confirm
                        </span>
                      ) : (
                        <span className="relative z-10 shrink-0 text-[12px] text-[#949BA8]">
                          Command
                        </span>
                      )}
                    </div>
                  );
                }

                const isPinned = isInstalledAppPinned(pinnedApps, item.app);
                const appIconSrc = resolveAppIconSrc(item.app);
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
                    onContextMenu={(e) => openAppRowContextMenu(item.app, e)}
                    onKeyDown={(e) => {
                      if (e.key === "Enter" || e.key === " ") {
                        e.preventDefault();
                        executeItem(item);
                      }
                    }}
                    className="group relative flex w-full cursor-pointer items-center justify-between gap-3 rounded-[10px] py-2 pr-2.5 pl-3.5 text-left"
                  >
                    {isSelected && (
                      <motion.span
                        layoutId="center-search-active-highlight"
                        transition={HIGHLIGHT_SPRING}
                        className="surface-selected pointer-events-none absolute inset-0 rounded-[10px]"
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
                            isSelected ? "text-[#F8FAFC]" : "text-[#949BA8]"
                          }`}
                        />
                      )}
                      <span
                        className={`truncate text-[14px] font-medium tracking-[-0.015em] ${
                          isSelected ? "text-[#F8FAFC]" : "text-[#CBD5E1] group-hover:text-[#F8FAFC]"
                        }`}
                      >
                        {item.title}
                      </span>
                    </div>

                    <div className="relative z-10 flex shrink-0 items-center gap-1.5">
                      {isPinned && (
                        <IconPin className="h-3.5 w-3.5 text-[#949BA8] transition-opacity duration-150 group-hover:opacity-0" />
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
                        className={`ui-transition flex items-center gap-1 rounded-[8px] px-2.5 py-1 text-[12px] font-medium opacity-0 group-hover:opacity-100 group-focus-within:opacity-100 focus-visible:opacity-100 ${
                          isPinned
                            ? "bg-white/[0.08] text-[#F8FAFC] hover:text-[#F87171]"
                            : "bg-white/[0.06] text-[#CBD5E1] hover:bg-white/[0.12] hover:text-[#F8FAFC]"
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
          )}
        </div>
      )}

      {/* Inline Right-Click Menu for App Rows */}
      {rowMenu && (
        <div
          onClick={(e) => e.stopPropagation()}
          style={{ left: rowMenu.left, top: rowMenu.top }}
          className="glass-surface glass-border absolute z-30 w-44 rounded-[12px] p-1.5 text-[13px]"
        >
          <button
            type="button"
            onClick={() => launchInstalledApp(rowMenu.app)}
            className="ui-transition flex w-full items-center gap-2 rounded-[8px] px-2.5 py-1.5 text-left text-[#CBD5E1] hover:bg-white/[0.06] hover:text-[#F8FAFC]"
          >
            <IconPlay className="h-4 w-4 text-[#34D399]" />
            <span>Open</span>
          </button>
          <button
            type="button"
            onClick={() => {
              handleTogglePinWithIcon(rowMenu.app);
              setRowMenu(null);
            }}
            className="ui-transition flex w-full items-center gap-2 rounded-[8px] px-2.5 py-1.5 text-left text-[#CBD5E1] hover:bg-white/[0.06] hover:text-[#F8FAFC]"
          >
            {isInstalledAppPinned(pinnedApps, rowMenu.app) ? (
              <>
                <IconPinOff className="h-4 w-4 text-[#949BA8]" />
                <span>Unpin from Dock</span>
              </>
            ) : (
              <>
                <IconPin className="h-4 w-4 text-[#949BA8]" />
                <span>Pin to Dock</span>
              </>
            )}
          </button>
        </div>
      )}
    </div>
  );
}

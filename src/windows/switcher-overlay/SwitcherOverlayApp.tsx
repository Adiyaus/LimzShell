import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { AnimatePresence, motion } from "framer-motion";
import { AppWindow, Layers, Pin, PinOff, Search, X } from "lucide-react";
import {
  DOCK_ICON_SPRING_TRANSITION,
  GLASS_SPRING_TRANSITION,
  GlassSurface,
} from "@/components/glass/GlassSurface";
import {
  SHELL_EVENTS,
  type RunningApp,
  type SwitcherOpenEvent,
  type SwitcherStepEvent,
  type WindowPreview,
} from "@/types/ipc";
import {
  cleanProcessLabel,
  filterSwitcherWindows,
  stepSelectionIndex,
} from "./switcherHelpers";

const BLUR_GRACE_MS = 250;
const PREVIEW_CHUNK_SIZE = 8;

export function SwitcherOverlayApp() {
  const [windows, setWindows] = useState<RunningApp[]>([]);
  const [selectedIndex, setSelectedIndex] = useState(0);
  const [filterQuery, setFilterQuery] = useState("");
  const [stickyMode, setStickyMode] = useState(false);
  const [previewsByHwnd, setPreviewsByHwnd] = useState<Record<number, WindowPreview>>({});
  const [loadingPreviews, setLoadingPreviews] = useState(false);

  const windowsRef = useRef<RunningApp[]>([]);
  const filterQueryRef = useRef("");
  const selectedIndexRef = useRef(0);
  const stickyModeRef = useRef(false);
  const openedAtRef = useRef<number>(Date.now());
  const previewSeqRef = useRef(0);
  const cardRefs = useRef<Array<HTMLDivElement | null>>([]);

  windowsRef.current = windows;
  filterQueryRef.current = filterQuery;
  selectedIndexRef.current = selectedIndex;
  stickyModeRef.current = stickyMode;

  const filteredWindows = useMemo(
    () => filterSwitcherWindows(windows, filterQuery),
    [windows, filterQuery],
  );

  const fetchWindowPreviews = useCallback((list: RunningApp[]) => {
    const seq = ++previewSeqRef.current;
    const hwnds = list.map((w) => w.hwnd).filter((h) => h !== 0);
    if (hwnds.length === 0) {
      setLoadingPreviews(false);
      return;
    }

    setLoadingPreviews(true);
    const chunks: number[][] = [];
    for (let i = 0; i < hwnds.length; i += PREVIEW_CHUNK_SIZE) {
      chunks.push(hwnds.slice(i, i + PREVIEW_CHUNK_SIZE));
    }

    void Promise.allSettled(
      chunks.map((chunk) =>
        invoke<WindowPreview[]>("get_app_window_previews", { hwnds: chunk }).then((batch) => {
          if (previewSeqRef.current !== seq) return;
          setPreviewsByHwnd((prev) => {
            const next = { ...prev };
            for (const p of batch) {
              next[p.hwnd] = p;
            }
            return next;
          });
        }),
      ),
    ).finally(() => {
      if (previewSeqRef.current === seq) {
        setLoadingPreviews(false);
      }
    });
  }, []);

  const syncBackendSelection = useCallback((hwnd: number | undefined, filtered: boolean) => {
    void invoke("sync_switcher_selection", {
      hwnd: hwnd ?? null,
      customFiltered: filtered,
    }).catch(() => {});
  }, []);

  const commitWindow = useCallback((hwnd: number | undefined) => {
    if (!hwnd) {
      void invoke("hide_switcher_overlay").catch(() => {});
      return;
    }
    void invoke("commit_switcher_window", { hwnd }).catch(() => {});
  }, []);

  const cancelSwitcher = useCallback(() => {
    filterQueryRef.current = "";
    stickyModeRef.current = false;
    setFilterQuery("");
    setStickyMode(false);
    void invoke("hide_switcher_overlay").catch(() => {});
  }, []);

  const toggleStickyMode = useCallback(() => {
    const next = !stickyModeRef.current;
    stickyModeRef.current = next;
    setStickyMode(next);
    void invoke("set_switcher_sticky_mode", { sticky: next }).catch(() => {});
  }, []);

  const closeWindowItem = useCallback((hwnd: number) => {
    void invoke("close_window", { hwnd }).catch(() => {});
    setWindows((prev) => {
      const next = prev.filter((w) => w.hwnd !== hwnd);
      windowsRef.current = next;
      const nextFiltered = filterSwitcherWindows(next, filterQueryRef.current);
      const nextIdx =
        nextFiltered.length > 0
          ? Math.min(selectedIndexRef.current, nextFiltered.length - 1)
          : 0;
      selectedIndexRef.current = nextIdx;
      setSelectedIndex(nextIdx);
      syncBackendSelection(nextFiltered[nextIdx]?.hwnd, filterQueryRef.current.trim().length > 0);
      if (next.length === 0) {
        void invoke("hide_switcher_overlay").catch(() => {});
      }
      return next;
    });
  }, [syncBackendSelection]);

  useEffect(() => {
    if (selectedIndex >= filteredWindows.length && filteredWindows.length > 0) {
      setSelectedIndex(0);
    }
  }, [filteredWindows.length, selectedIndex]);

  useEffect(() => {
    cardRefs.current[selectedIndex]?.scrollIntoView({
      block: "nearest",
      inline: "nearest",
    });
  }, [selectedIndex]);

  useEffect(() => {
    let active = true;
    const unlisteners: Array<() => void> = [];

    const register = <T,>(eventName: string, handler: (payload: T) => void) => {
      void listen<T>(eventName, (event) => {
        if (active) handler(event.payload);
      })
        .then((unlisten) => {
          if (active) unlisteners.push(unlisten);
          else unlisten();
        })
        .catch(() => {});
    };

    register<SwitcherOpenEvent>(SHELL_EVENTS.SWITCHER_OPEN, (payload) => {
      openedAtRef.current = Date.now();
      windowsRef.current = payload.windows;
      filterQueryRef.current = "";
      stickyModeRef.current = false;
      const safeIndex =
        payload.windows.length > 0
          ? Math.min(payload.initialIndex, payload.windows.length - 1)
          : 0;
      selectedIndexRef.current = safeIndex;

      setWindows(payload.windows);
      setFilterQuery("");
      setStickyMode(false);
      setSelectedIndex(safeIndex);
      setPreviewsByHwnd({});
      fetchWindowPreviews(payload.windows);
    });

    register<SwitcherStepEvent>(SHELL_EVENTS.SWITCHER_STEP, (payload) => {
      const isFiltered = filterQueryRef.current.trim().length > 0;
      const filtered = filterSwitcherWindows(
        windowsRef.current,
        filterQueryRef.current,
      );
      const nextIdx = stepSelectionIndex(
        selectedIndexRef.current,
        filtered.length,
        payload.reverse,
      );
      selectedIndexRef.current = nextIdx;
      setSelectedIndex(nextIdx);
      if (isFiltered) {
        syncBackendSelection(filtered[nextIdx]?.hwnd, true);
      }
    });

    const resetOverlayUi = () => {
      filterQueryRef.current = "";
      stickyModeRef.current = false;
      selectedIndexRef.current = 0;
      setFilterQuery("");
      setStickyMode(false);
      setSelectedIndex(0);
    };

    register(SHELL_EVENTS.SWITCHER_COMMIT, resetOverlayUi);
    register(SHELL_EVENTS.SWITCHER_CANCEL, resetOverlayUi);

    // Hydrate on initial mount if launched directly during dev testing.
    void invoke<RunningApp[]>("get_switcher_windows")
      .then((list) => {
        if (!active || windowsRef.current.length > 0 || list.length === 0) return;
        windowsRef.current = list;
        setWindows(list);
        setSelectedIndex(list.length > 1 ? 1 : 0);
        fetchWindowPreviews(list);
      })
      .catch(() => {});

    return () => {
      active = false;
      for (const unlisten of unlisteners) {
        unlisten();
      }
    };
  }, [fetchWindowPreviews, syncBackendSelection]);

  // Global keyboard support for arrows, Enter, Esc, and Type-to-Filter (with Alt held or sticky).
  useEffect(() => {
    const onKeyDown = (e: globalThis.KeyboardEvent) => {
      if (e.key === "Escape") {
        e.preventDefault();
        cancelSwitcher();
        return;
      }

      if (e.key === "Enter") {
        e.preventDefault();
        const filtered = filterSwitcherWindows(
          windowsRef.current,
          filterQueryRef.current,
        );
        const target = filtered[selectedIndexRef.current] ?? filtered[0];
        commitWindow(target?.hwnd);
        return;
      }

      if (e.key === "ArrowRight" || e.key === "ArrowDown" || e.key === "Tab") {
        e.preventDefault();
        const isFiltered = filterQueryRef.current.trim().length > 0;
        const filtered = filterSwitcherWindows(
          windowsRef.current,
          filterQueryRef.current,
        );
        const nextIdx = stepSelectionIndex(
          selectedIndexRef.current,
          filtered.length,
          e.shiftKey && e.key === "Tab",
        );
        selectedIndexRef.current = nextIdx;
        setSelectedIndex(nextIdx);
        syncBackendSelection(filtered[nextIdx]?.hwnd, isFiltered);
        return;
      }

      if (e.key === "ArrowLeft" || e.key === "ArrowUp") {
        e.preventDefault();
        const isFiltered = filterQueryRef.current.trim().length > 0;
        const filtered = filterSwitcherWindows(
          windowsRef.current,
          filterQueryRef.current,
        );
        const nextIdx = stepSelectionIndex(
          selectedIndexRef.current,
          filtered.length,
          true,
        );
        selectedIndexRef.current = nextIdx;
        setSelectedIndex(nextIdx);
        syncBackendSelection(filtered[nextIdx]?.hwnd, isFiltered);
        return;
      }

      if (e.key === "Backspace") {
        e.preventDefault();
        const nextQuery = e.ctrlKey ? "" : filterQueryRef.current.slice(0, -1);
        const nextFiltered = filterSwitcherWindows(windowsRef.current, nextQuery);
        filterQueryRef.current = nextQuery;
        selectedIndexRef.current = 0;
        setFilterQuery(nextQuery);
        setSelectedIndex(0);
        syncBackendSelection(nextFiltered[0]?.hwnd, nextQuery.trim().length > 0);
        return;
      }

      if (e.key.length === 1 && !e.ctrlKey && !e.metaKey) {
        e.preventDefault();
        const nextQuery = filterQueryRef.current + e.key;
        const nextFiltered = filterSwitcherWindows(windowsRef.current, nextQuery);
        filterQueryRef.current = nextQuery;
        selectedIndexRef.current = 0;
        setFilterQuery(nextQuery);
        setSelectedIndex(0);
        syncBackendSelection(nextFiltered[0]?.hwnd, nextQuery.trim().length > 0);
      }
    };

    const onBlur = () => {
      if (Date.now() - openedAtRef.current < BLUR_GRACE_MS) {
        return;
      }
      // Rust rejects blur dismissal while physical Alt is still held (prevents Alt+Tab session reset).
      void invoke("hide_switcher_overlay", { fromBlur: true }).catch(() => {});
    };

    window.addEventListener("keydown", onKeyDown);
    window.addEventListener("blur", onBlur);
    return () => {
      window.removeEventListener("keydown", onKeyDown);
      window.removeEventListener("blur", onBlur);
    };
  }, [cancelSwitcher, commitWindow, syncBackendSelection]);

  return (
    <div
      onClick={cancelSwitcher}
      className="flex h-full w-full items-center justify-center bg-transparent p-4"
    >
      <GlassSurface
        initial={{ opacity: 0, scale: 0.96, y: 8 }}
        animate={{ opacity: 1, scale: 1, y: 0 }}
        transition={GLASS_SPRING_TRANSITION}
        onClick={(e) => e.stopPropagation()}
        className="flex max-h-[348px] w-full max-w-[872px] flex-col gap-3 rounded-2xl p-3.5"
      >
        {/* Header / Type-to-Filter Pill */}
        <div className="flex items-center justify-between gap-3">
          <div className="flex items-center gap-2 text-xs font-semibold text-white/90">
            <Layers className="h-3.5 w-3.5 text-sky-300" />
            <span>Window Switcher</span>
            <span className="rounded-full border border-white/10 bg-[#141418] px-1.5 py-0.5 text-[10px] font-medium text-white/65 tabular-nums">
              {filteredWindows.length}
            </span>
          </div>

          <AnimatePresence initial={false}>
            {(filterQuery.length > 0 || stickyMode) && (
              <motion.div
                initial={{ opacity: 0, scale: 0.95 }}
                animate={{ opacity: 1, scale: 1 }}
                exit={{ opacity: 0, scale: 0.95 }}
                transition={DOCK_ICON_SPRING_TRANSITION}
                className="flex items-center gap-1.5 rounded-full border border-sky-400/40 bg-[#141418] px-3 py-1 text-xs text-white"
              >
                <Search className="h-3 w-3 text-sky-300" />
                <span className="max-w-[180px] truncate font-medium">
                  {filterQuery || (
                    <span className="text-white/40">Type to filter windows...</span>
                  )}
                </span>
                {filterQuery.length > 0 && (
                  <button
                    type="button"
                    aria-label="Clear filter"
                    onClick={() => {
                      filterQueryRef.current = "";
                      selectedIndexRef.current = 0;
                      setFilterQuery("");
                      setSelectedIndex(0);
                      syncBackendSelection(windowsRef.current[0]?.hwnd, false);
                    }}
                    className="ml-0.5 cursor-pointer rounded-full p-0.5 text-white/55 hover:bg-white/10 hover:text-white"
                  >
                    <X className="h-2.5 w-2.5" />
                  </button>
                )}
              </motion.div>
            )}
          </AnimatePresence>

          <div className="flex items-center gap-1.5">
            <button
              type="button"
              onClick={toggleStickyMode}
              title={
                stickyMode
                  ? "Sticky filter active (press Enter or click card to switch)"
                  : "Pin switcher open to type without holding Alt"
              }
              className={`flex cursor-pointer items-center gap-1 rounded-lg border px-2 py-1 text-[10px] font-medium transition-colors ${
                stickyMode
                  ? "border-sky-400/45 bg-sky-500/20 text-sky-200"
                  : "border-white/10 bg-[#141418] text-white/60 hover:text-white"
              }`}
            >
              {stickyMode ? <PinOff className="h-3 w-3" /> : <Pin className="h-3 w-3" />}
              <span>{stickyMode ? "Sticky" : "Type to filter"}</span>
            </button>
          </div>
        </div>

        {/* Horizontal Window Preview Cards */}
        {filteredWindows.length === 0 ? (
          <div className="oled-card flex h-[172px] flex-col items-center justify-center rounded-xl text-center">
            <p className="text-xs font-medium text-white/75">
              No windows match "{filterQuery}"
            </p>
            <p className="mt-1 text-[10px] text-white/45">
              Press Backspace to clear filter or Esc to close
            </p>
          </div>
        ) : (
          <div className="flex max-h-[256px] flex-wrap justify-center gap-2.5 overflow-y-auto p-0.5">
            {filteredWindows.map((win, idx) => {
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
                  onMouseEnter={() => {
                    selectedIndexRef.current = idx;
                    setSelectedIndex(idx);
                    syncBackendSelection(win.hwnd, filterQueryRef.current.trim().length > 0);
                  }}
                  onClick={() => commitWindow(win.hwnd)}
                  onKeyDown={(e) => {
                    if (e.key === "Enter" || e.key === " ") {
                      e.preventDefault();
                      commitWindow(win.hwnd);
                    }
                  }}
                  className={`group flex w-[198px] cursor-pointer flex-col overflow-hidden rounded-xl border transition-all ${
                    isSelected
                      ? "border-sky-400/80 bg-[#141418] ring-1 ring-sky-400/55 shadow-[0_0_20px_rgba(56,189,248,0.18)]"
                      : "border-white/10 bg-[#111114] hover:border-white/22 hover:bg-[#17171c]"
                  }`}
                >
                  {/* Card Header */}
                  <div className="flex items-center justify-between gap-1.5 px-2.5 pt-2 pb-1.5">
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
                        closeWindowItem(win.hwnd);
                      }}
                      className="flex h-5 w-5 shrink-0 cursor-pointer items-center justify-center rounded-md text-white/45 transition-colors hover:bg-rose-500/25 hover:text-rose-200"
                    >
                      <X className="h-3 w-3" />
                    </button>
                  </div>

                  {/* Card Preview Body */}
                  <div className="px-2 pb-1.5">
                    <div className="relative flex h-[108px] w-full items-center justify-center overflow-hidden rounded-lg border border-white/10 bg-[#050507]">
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
                              className="h-7 w-7 animate-pulse object-contain opacity-75"
                            />
                          ) : (
                            <AppWindow className="h-7 w-7 animate-pulse text-white/45" />
                          )}
                          <div className="h-1.5 w-14 animate-pulse rounded-full bg-white/10" />
                        </div>
                      ) : isMinimized ? (
                        <div className="flex flex-col items-center gap-1.5">
                          {win.iconBase64 ? (
                            <img
                              src={win.iconBase64}
                              alt=""
                              draggable={false}
                              className="h-7 w-7 object-contain opacity-80"
                            />
                          ) : (
                            <AppWindow className="h-7 w-7 text-white/55" />
                          )}
                          <span className="rounded-full border border-white/12 bg-[#141418] px-2 py-0.5 text-[9px] font-medium text-white/75">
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
                              className="h-7 w-7 object-contain opacity-65"
                            />
                          ) : (
                            <AppWindow className="h-7 w-7 text-white/50" />
                          )}
                          <span className="text-[9px] text-white/45">
                            {cleanProcessLabel(win.processName)}
                          </span>
                        </div>
                      )}
                    </div>
                  </div>

                  {/* Subtle Footer */}
                  <div className="flex items-center justify-between px-2.5 pb-1.5 text-[10px] text-white/45">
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
      </GlassSurface>
    </div>
  );
}

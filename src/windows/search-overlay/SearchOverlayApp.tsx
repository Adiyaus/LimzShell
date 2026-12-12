import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type KeyboardEvent as ReactKeyboardEvent,
} from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { motion } from "framer-motion";
import {
  AppWindow,
  Calculator,
  Check,
  Copy,
  CornerDownLeft,
  Lock,
  Moon,
  Power,
  RefreshCw,
  RotateCcw,
  Search,
  Timer,
} from "lucide-react";
import { GLASS_SPRING_TRANSITION, GlassSurface } from "@/components/glass/GlassSurface";
import { SHELL_EVENTS, type InstalledApp, type SystemCommandResult } from "@/types/ipc";
import { buildSearchResults, type SearchResultItem } from "./searchHelpers";

const BLUR_GRACE_MS = 200;

function CommandGlyph({
  commandText,
  accent,
}: {
  commandText: string;
  accent: "rose" | "sky" | "amber" | "emerald";
}) {
  const colorClass =
    accent === "rose"
      ? "bg-[#241117] text-rose-300 border-rose-400/25"
      : accent === "amber"
        ? "bg-[#22190c] text-amber-300 border-amber-400/25"
        : accent === "emerald"
          ? "bg-[#0d2117] text-emerald-300 border-emerald-400/25"
          : "bg-[#0e1a26] text-sky-300 border-sky-400/25";

  const head = commandText.split(" ")[0];
  return (
    <span
      className={`flex h-8 w-8 shrink-0 items-center justify-center rounded-lg border ${colorClass}`}
    >
      {head === "pomo" ? (
        <Timer className="h-4 w-4" />
      ) : head === "lock" ? (
        <Lock className="h-4 w-4" />
      ) : head === "sleep" ? (
        <Moon className="h-4 w-4" />
      ) : head === "restart" ? (
        <RotateCcw className="h-4 w-4" />
      ) : (
        <Power className="h-4 w-4" />
      )}
    </span>
  );
}

export function SearchOverlayApp() {
  const [query, setQuery] = useState("");
  const [apps, setApps] = useState<InstalledApp[]>([]);
  const [loadingApps, setLoadingApps] = useState(true);
  const [refreshing, setRefreshing] = useState(false);
  const [selectedIndex, setSelectedIndex] = useState(0);
  const [confirmCommandId, setConfirmCommandId] = useState<string | null>(null);
  const [feedback, setFeedback] = useState<string | null>(null);

  const inputRef = useRef<HTMLInputElement | null>(null);
  const itemRefs = useRef<Array<HTMLButtonElement | null>>([]);
  const openedAtRef = useRef<number>(Date.now());
  const closeFeedbackTimerRef = useRef<number | null>(null);
  const appsCountRef = useRef(0);
  appsCountRef.current = apps.length;

  const loadApps = useCallback((forceRefresh = false) => {
    if (forceRefresh) {
      setRefreshing(true);
    }
    void invoke<InstalledApp[]>("get_installed_apps", { forceRefresh })
      .then((list) => {
        setApps(list);
      })
      .catch(() => {})
      .finally(() => {
        setLoadingApps(false);
        setRefreshing(false);
      });
  }, []);

  const resetAndFocusInput = useCallback(() => {
    openedAtRef.current = Date.now();
    if (closeFeedbackTimerRef.current !== null) {
      window.clearTimeout(closeFeedbackTimerRef.current);
      closeFeedbackTimerRef.current = null;
    }
    setQuery("");
    setSelectedIndex(0);
    setConfirmCommandId(null);
    setFeedback(null);
    inputRef.current?.focus();
    window.requestAnimationFrame(() => {
      inputRef.current?.focus();
      inputRef.current?.select();
    });
  }, []);

  const closeOverlay = useCallback(() => {
    if (closeFeedbackTimerRef.current !== null) {
      window.clearTimeout(closeFeedbackTimerRef.current);
      closeFeedbackTimerRef.current = null;
    }
    setConfirmCommandId(null);
    void invoke("hide_search_overlay").catch(() => {});
  }, []);

  useEffect(() => {
    loadApps(false);

    let active = true;
    const unlisteners: Array<() => void> = [];

    void listen(SHELL_EVENTS.SEARCH_OPEN, () => {
      if (!active) return;
      resetAndFocusInput();
      if (appsCountRef.current === 0) {
        loadApps(false);
      }
    })
      .then((unlisten) => {
        if (active) unlisteners.push(unlisten);
        else unlisten();
      })
      .catch(() => {});

    const onWindowFocus = () => {
      openedAtRef.current = Date.now();
      inputRef.current?.focus();
    };

    const onWindowBlur = () => {
      if (Date.now() - openedAtRef.current < BLUR_GRACE_MS) {
        return;
      }
      // Rust rejects blur dismissal during the 200ms post-open grace window (prevents double open).
      void invoke("hide_search_overlay", { fromBlur: true }).catch(() => {});
    };

    const onWindowKeyDown = (e: globalThis.KeyboardEvent) => {
      if (e.key === "Escape" && !e.defaultPrevented) {
        e.preventDefault();
        closeOverlay();
      }
    };

    window.addEventListener("focus", onWindowFocus);
    window.addEventListener("blur", onWindowBlur);
    window.addEventListener("keydown", onWindowKeyDown);

    return () => {
      active = false;
      window.removeEventListener("focus", onWindowFocus);
      window.removeEventListener("blur", onWindowBlur);
      window.removeEventListener("keydown", onWindowKeyDown);
      for (const unlisten of unlisteners) {
        unlisten();
      }
      if (closeFeedbackTimerRef.current !== null) {
        window.clearTimeout(closeFeedbackTimerRef.current);
      }
    };
  }, [closeOverlay, loadApps, resetAndFocusInput]);

  const results = useMemo(() => buildSearchResults(query, apps, 9), [query, apps]);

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
    const activeNode = itemRefs.current[selectedIndex];
    activeNode?.scrollIntoView({ block: "nearest" });
  }, [selectedIndex]);

  const executeItem = useCallback(
    (item: SearchResultItem) => {
      if (item.kind === "calculator") {
        void invoke("copy_search_result", { text: item.copyValue })
          .catch(() => navigator.clipboard?.writeText(item.copyValue))
          .finally(() => {
            setFeedback(`Copied ${item.copyValue}`);
            closeFeedbackTimerRef.current = window.setTimeout(() => {
              closeOverlay();
            }, 260);
          });
        return;
      }

      if (item.kind === "command") {
        if (item.requiresConfirm && confirmCommandId !== item.id) {
          setConfirmCommandId(item.id);
          return;
        }
        setConfirmCommandId(null);
        void invoke<SystemCommandResult>("execute_system_command", {
          cmd: item.commandText,
        }).catch(() => {});
        return;
      }

      void invoke("launch_search_app", {
        path: item.app.launchPath,
        args: item.app.args ?? null,
      }).catch(() => {});
    },
    [closeOverlay, confirmCommandId],
  );

  const handleKeyDown = (e: ReactKeyboardEvent<HTMLInputElement>) => {
    if (e.key === "Escape") {
      e.preventDefault();
      if (confirmCommandId) {
        setConfirmCommandId(null);
        return;
      }
      closeOverlay();
      return;
    }

    if (results.length === 0) return;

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
      onClick={closeOverlay}
      className="flex h-full w-full items-start justify-center bg-transparent px-4 pt-4 pb-4"
    >
      <GlassSurface
        initial={{ opacity: 0, y: -12, scale: 0.97 }}
        animate={{ opacity: 1, y: 0, scale: 1 }}
        transition={GLASS_SPRING_TRANSITION}
        onClick={(e) => e.stopPropagation()}
        className="flex max-h-[404px] w-full max-w-[596px] flex-col overflow-hidden rounded-2xl"
      >
        {/* Search Input Header */}
        <div className="flex items-center gap-3 border-b border-white/10 px-4 py-3">
          <Search className="h-4 w-4 shrink-0 text-white/55" />
          <input
            ref={inputRef}
            type="text"
            value={query}
            onChange={(e) => setQuery(e.target.value)}
            onKeyDown={handleKeyDown}
            autoFocus
            spellCheck={false}
            autoComplete="off"
            placeholder="Search apps, calculate (18% of 240), or type 'pomo 25'..."
            aria-label="Search apps and commands"
            className="min-w-0 flex-1 bg-transparent text-sm font-medium text-white/95 outline-none placeholder:text-white/38"
          />

          <button
            type="button"
            onClick={() => {
              loadApps(true);
              inputRef.current?.focus();
            }}
            title="Refresh installed apps index"
            aria-label="Refresh installed apps"
            className="oled-interactive flex h-7 w-7 shrink-0 cursor-pointer items-center justify-center rounded-lg text-white/60 hover:text-white"
          >
            <RefreshCw className={`h-3.5 w-3.5 ${refreshing ? "animate-spin" : ""}`} />
          </button>

          <kbd className="shrink-0 rounded-md border border-white/12 bg-[#141418] px-1.5 py-0.5 font-mono text-[10px] text-white/55">
            ESC
          </kbd>
        </div>

        {/* Results List */}
        <div className="flex-1 overflow-y-auto p-2">
          {loadingApps && results.length === 0 ? (
            <div className="px-3 py-8 text-center text-xs text-white/45">
              Indexing Start Menu applications...
            </div>
          ) : results.length === 0 ? (
            <div className="px-3 py-8 text-center">
              <p className="text-xs font-medium text-white/75">No matching apps or commands</p>
              <p className="mt-1 text-[11px] text-white/40">
                Try math like <span className="text-white/65">18% of 240</span> or commands like{" "}
                <span className="text-white/65">pomo 25</span>,{" "}
                <span className="text-white/65">lock</span>,{" "}
                <span className="text-white/65">sleep</span>
              </p>
            </div>
          ) : (
            <div className="flex flex-col gap-1">
              {results.map((item, idx) => {
                const isSelected = idx === selectedIndex;

                if (item.kind === "calculator") {
                  return (
                    <motion.button
                      key={item.id}
                      ref={(el) => {
                        itemRefs.current[idx] = el;
                      }}
                      type="button"
                      initial={{ opacity: 0, y: -4 }}
                      animate={{ opacity: 1, y: 0 }}
                      transition={GLASS_SPRING_TRANSITION}
                      onMouseEnter={() => setSelectedIndex(idx)}
                      onClick={() => executeItem(item)}
                      className={`flex w-full cursor-pointer items-center justify-between gap-3 rounded-xl border px-3.5 py-3 text-left transition-colors ${
                        isSelected
                          ? "border-emerald-400/50 bg-[#141418]"
                          : "border-white/10 bg-[#111114] hover:border-white/20"
                      }`}
                    >
                      <div className="flex min-w-0 items-center gap-3">
                        <span className="flex h-10 w-10 shrink-0 items-center justify-center rounded-xl border border-emerald-400/30 bg-[#0d2117] text-emerald-300">
                          <Calculator className="h-5 w-5" />
                        </span>
                        <div className="min-w-0">
                          <p className="truncate text-xl font-semibold tracking-tight text-white tabular-nums">
                            {item.title}
                          </p>
                          <p className="truncate text-[11px] text-white/50">{item.subtitle}</p>
                        </div>
                      </div>

                      <span
                        className={`flex shrink-0 items-center gap-1 rounded-lg border px-2 py-1 text-[11px] font-medium ${
                          feedback
                            ? "border-emerald-400/50 bg-emerald-500/20 text-emerald-200"
                            : "border-white/12 bg-[#1c1c22] text-white/80"
                        }`}
                      >
                        {feedback ? (
                          <>
                            <Check className="h-3 w-3" />
                            <span>Copied</span>
                          </>
                        ) : (
                          <>
                            <Copy className="h-3 w-3" />
                            <span>Copy</span>
                          </>
                        )}
                      </span>
                    </motion.button>
                  );
                }

                if (item.kind === "command") {
                  const isConfirmArmed = confirmCommandId === item.id;
                  return (
                    <button
                      key={item.id}
                      ref={(el) => {
                        itemRefs.current[idx] = el;
                      }}
                      type="button"
                      onMouseEnter={() => setSelectedIndex(idx)}
                      onClick={() => executeItem(item)}
                      className={`flex w-full cursor-pointer items-center justify-between gap-3 rounded-xl border px-3 py-2 text-left transition-colors ${
                        isConfirmArmed
                          ? "border-rose-400/60 bg-[#221015]"
                          : isSelected
                            ? "border-white/22 bg-[#141418]"
                            : "border-transparent bg-transparent hover:bg-[#111114]"
                      }`}
                    >
                      <div className="flex min-w-0 items-center gap-2.5">
                        <CommandGlyph commandText={item.commandText} accent={item.accent} />
                        <div className="min-w-0">
                          <p className="truncate text-xs font-medium text-white/95">
                            {isConfirmArmed ? `Confirm: ${item.title}?` : item.title}
                          </p>
                          <p className="truncate text-[10px] text-white/50">
                            {isConfirmArmed
                              ? "Press Enter again or click to execute • Esc to cancel"
                              : item.subtitle}
                          </p>
                        </div>
                      </div>

                      <span
                        className={`shrink-0 rounded-md border px-1.5 py-0.5 text-[10px] font-medium ${
                          isConfirmArmed
                            ? "border-rose-400/50 bg-rose-500/25 text-rose-200"
                            : "border-white/10 bg-[#18181d] text-white/60"
                        }`}
                      >
                        {isConfirmArmed ? "Confirm" : "Command"}
                      </span>
                    </button>
                  );
                }

                return (
                  <button
                    key={item.id}
                    ref={(el) => {
                      itemRefs.current[idx] = el;
                    }}
                    type="button"
                    onMouseEnter={() => setSelectedIndex(idx)}
                    onClick={() => executeItem(item)}
                    className={`flex w-full cursor-pointer items-center justify-between gap-3 rounded-xl border px-3 py-2 text-left transition-colors ${
                      isSelected
                        ? "border-white/20 bg-[#141418]"
                        : "border-transparent bg-transparent hover:bg-[#111114]"
                    }`}
                  >
                    <div className="flex min-w-0 items-center gap-2.5">
                      <div className="flex h-8 w-8 shrink-0 items-center justify-center overflow-hidden rounded-lg border border-white/10 bg-[#111114]">
                        {item.app.iconBase64 ? (
                          <img
                            src={item.app.iconBase64}
                            alt=""
                            draggable={false}
                            className="h-5 w-5 object-contain"
                          />
                        ) : (
                          <AppWindow className="h-4 w-4 text-white/60" />
                        )}
                      </div>
                      <div className="min-w-0">
                        <p className="truncate text-xs font-medium text-white/95">{item.title}</p>
                        <p className="truncate text-[10px] text-white/45">{item.subtitle}</p>
                      </div>
                    </div>

                    {isSelected && (
                      <span className="flex shrink-0 items-center gap-1 rounded-md border border-white/12 bg-[#1c1c22] px-1.5 py-0.5 text-[10px] text-white/75">
                        <CornerDownLeft className="h-2.5 w-2.5" />
                        <span>Open</span>
                      </span>
                    )}
                  </button>
                );
              })}
            </div>
          )}
        </div>

        {/* Subtle Footer Hints */}
        <div className="flex items-center justify-between border-t border-white/10 bg-[#09090B] px-3.5 py-1.5 text-[10px] text-white/45">
          <div className="flex items-center gap-2.5">
            <span>↑↓ Navigate</span>
            <span>↵ Run</span>
            <span>Quick: pomo 25 • lock • sleep</span>
          </div>
          <span className="tabular-nums">{apps.length} apps</span>
        </div>
      </GlassSurface>
    </div>
  );
}

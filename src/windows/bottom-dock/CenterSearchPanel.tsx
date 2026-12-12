import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type KeyboardEvent as ReactKeyboardEvent,
} from "react";
import { invoke } from "@tauri-apps/api/core";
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
  X,
} from "lucide-react";
import type { InstalledApp, SystemCommandResult } from "@/types/ipc";
import { ISLAND_MICRO_SPRING } from "./MorphingIslandShell";
import { buildSearchResults, type SearchResultItem } from "./searchHelpers";

const HIGHLIGHT_SPRING = {
  type: "spring" as const,
  stiffness: 460,
  damping: 34,
  mass: 0.72,
};

interface CenterSearchPanelProps {
  isOpen: boolean;
  openSeq: number;
  apps: InstalledApp[];
  loadingApps: boolean;
  refreshingApps: boolean;
  onRefreshApps: () => void;
  onCloseSearch: () => void;
  onItemExecuted: () => void;
}

function CommandGlyph({
  commandText,
  accent,
}: {
  commandText: string;
  accent: "rose" | "sky" | "amber" | "emerald";
}) {
  const colorClass =
    accent === "rose"
      ? "border-rose-400/25 bg-[#241117] text-rose-300"
      : accent === "amber"
        ? "border-amber-400/25 bg-[#22190c] text-amber-300"
        : accent === "emerald"
          ? "border-emerald-400/25 bg-[#0d2117] text-emerald-300"
          : "border-sky-400/25 bg-[#0e1a26] text-sky-300";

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

export function CenterSearchPanel({
  isOpen,
  openSeq,
  apps,
  loadingApps,
  refreshingApps,
  onRefreshApps,
  onCloseSearch,
  onItemExecuted,
}: CenterSearchPanelProps) {
  const [query, setQuery] = useState("");
  const [selectedIndex, setSelectedIndex] = useState(0);
  const [confirmCommandId, setConfirmCommandId] = useState<string | null>(null);
  const [feedback, setFeedback] = useState<string | null>(null);

  const inputRef = useRef<HTMLInputElement | null>(null);
  const itemRefs = useRef<Array<HTMLButtonElement | null>>([]);
  const closeFeedbackTimerRef = useRef<number | null>(null);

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
    setSelectedIndex(0);
    setConfirmCommandId(null);
    setFeedback(null);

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
    return () => {
      if (closeFeedbackTimerRef.current !== null) {
        window.clearTimeout(closeFeedbackTimerRef.current);
      }
    };
  }, []);

  const results = useMemo(() => buildSearchResults(query, apps, 8), [query, apps]);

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
    itemRefs.current[selectedIndex]?.scrollIntoView({ block: "nearest" });
  }, [selectedIndex]);

  const executeItem = useCallback(
    (item: SearchResultItem) => {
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
        }).catch(() => {});
        return;
      }

      onItemExecuted();
      void invoke("launch_search_app", {
        path: item.app.launchPath,
        args: item.app.args ?? null,
      }).catch(() => {});
    },
    [confirmCommandId, onCloseSearch, onItemExecuted],
  );

  const handleKeyDown = (e: ReactKeyboardEvent<HTMLInputElement>) => {
    if (e.key === "Escape") {
      e.preventDefault();
      e.stopPropagation();
      if (confirmCommandId) {
        setConfirmCommandId(null);
        return;
      }
      onCloseSearch();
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
    <div className="flex w-full flex-col">
      {/* Dynamic Results Bay (top/middle of expanded Center Island) */}
      <div className="pill-scroll min-h-[208px] max-h-[280px] overflow-y-auto px-2.5 pt-2.5 pb-2">
        {loadingApps && results.length === 0 ? (
          <div className="flex h-[188px] items-center justify-center text-xs text-[#8E8E93]">
            Indexing Start Menu applications...
          </div>
        ) : results.length === 0 ? (
          <div className="flex h-[188px] flex-col items-center justify-center px-3 text-center">
            <p className="text-xs font-medium text-white/80">
              No matching apps or commands
            </p>
            <p className="mt-1 text-[11px] text-[#8E8E93]">
              Try math like <span className="text-white/70">18% of 240</span> or commands like{" "}
              <span className="text-white/70">pomo 25</span>,{" "}
              <span className="text-white/70">lock</span>,{" "}
              <span className="text-white/70">sleep</span>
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
                    transition={ISLAND_MICRO_SPRING}
                    onMouseEnter={() => setSelectedIndex(idx)}
                    onClick={() => executeItem(item)}
                    className="relative flex w-full cursor-pointer items-center justify-between gap-3 rounded-xl border border-emerald-400/35 bg-[#0b1611] px-3.5 py-2.5 text-left"
                  >
                    {isSelected && (
                      <motion.span
                        layoutId="center-search-active-highlight"
                        transition={HIGHLIGHT_SPRING}
                        className="pointer-events-none absolute inset-0 rounded-xl border border-emerald-400/55 bg-emerald-500/[0.08]"
                      />
                    )}
                    <div className="relative z-10 flex min-w-0 items-center gap-3">
                      <span className="flex h-9 w-9 shrink-0 items-center justify-center rounded-xl border border-emerald-400/30 bg-[#0d2117] text-emerald-300">
                        <Calculator className="h-4.5 w-4.5" />
                      </span>
                      <div className="min-w-0">
                        <p className="truncate text-lg font-semibold tracking-tight text-white tabular-nums">
                          {item.title}
                        </p>
                        <p className="truncate text-[10px] text-white/55">
                          {item.subtitle}
                        </p>
                      </div>
                    </div>

                    <span
                      className={`relative z-10 flex shrink-0 items-center gap-1 rounded-lg border px-2 py-1 text-[10px] font-medium ${
                        feedback
                          ? "border-emerald-400/50 bg-emerald-500/20 text-emerald-200"
                          : "border-white/12 bg-[#161a18] text-white/80"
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
                    className={`relative flex w-full cursor-pointer items-center justify-between gap-3 rounded-xl px-2.5 py-2 text-left transition-colors ${
                      isConfirmArmed ? "border border-rose-400/60 bg-[#221015]" : ""
                    }`}
                  >
                    {isSelected && !isConfirmArmed && (
                      <motion.span
                        layoutId="center-search-active-highlight"
                        transition={HIGHLIGHT_SPRING}
                        className="pointer-events-none absolute inset-0 rounded-xl border border-white/16 bg-white/[0.07]"
                      />
                    )}
                    <div className="relative z-10 flex min-w-0 items-center gap-2.5">
                      <CommandGlyph commandText={item.commandText} accent={item.accent} />
                      <div className="min-w-0">
                        <p className="truncate text-xs font-medium text-white/95">
                          {isConfirmArmed ? `Confirm: ${item.title}?` : item.title}
                        </p>
                        <p className="truncate text-[10px] text-[#8E8E93]">
                          {isConfirmArmed
                            ? "Press Enter again or click to execute • Esc to cancel"
                            : item.subtitle}
                        </p>
                      </div>
                    </div>

                    <span
                      className={`relative z-10 shrink-0 rounded-md border px-1.5 py-0.5 text-[10px] font-medium ${
                        isConfirmArmed
                          ? "border-rose-400/50 bg-rose-500/25 text-rose-200"
                          : "border-white/10 bg-[#141418] text-white/65"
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
                  className="relative flex w-full cursor-pointer items-center justify-between gap-3 rounded-xl px-2.5 py-1.5 text-left"
                >
                  {isSelected && (
                    <motion.span
                      layoutId="center-search-active-highlight"
                      transition={HIGHLIGHT_SPRING}
                      className="pointer-events-none absolute inset-0 rounded-xl border border-white/16 bg-white/[0.07]"
                    />
                  )}
                  <div className="relative z-10 flex min-w-0 items-center gap-2.5">
                    <div className="flex h-8 w-8 shrink-0 items-center justify-center overflow-hidden rounded-lg border border-white/10 bg-[#111115]">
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
                      <p className="truncate text-xs font-medium text-white/95">
                        {item.title}
                      </p>
                      <p className="truncate text-[10px] text-[#8E8E93]">
                        {item.subtitle}
                      </p>
                    </div>
                  </div>

                  {isSelected && (
                    <span className="relative z-10 flex shrink-0 items-center gap-1 rounded-md border border-white/12 bg-[#1a1a21] px-1.5 py-0.5 text-[10px] text-white/80">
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

      {/* Bottom-Anchored Search Input Bar (sits seamlessly above Center Dock icons) */}
      <div className="flex items-center gap-2.5 border-t border-white/[0.06] bg-[#08080b]/85 px-3 py-2.5">
        <Search className="h-4 w-4 shrink-0 text-sky-300/80" />
        <input
          ref={inputRef}
          type="text"
          value={query}
          onChange={(e) => setQuery(e.target.value)}
          onKeyDown={handleKeyDown}
          autoFocus
          spellCheck={false}
          autoComplete="off"
          placeholder="Search apps, math (18% of 240), or 'pomo 25'..."
          aria-label="Search apps and commands"
          className="min-w-0 flex-1 bg-transparent text-[13px] font-medium text-white/95 outline-none placeholder:text-white/38"
        />

        {query.length > 0 && (
          <button
            type="button"
            onClick={() => {
              setQuery("");
              focusInputSafely();
            }}
            title="Clear query"
            aria-label="Clear search query"
            className="flex h-6 w-6 shrink-0 cursor-pointer items-center justify-center rounded-md text-white/55 transition-colors hover:bg-white/10 hover:text-white"
          >
            <X className="h-3.5 w-3.5" />
          </button>
        )}

        <button
          type="button"
          onClick={() => {
            onRefreshApps();
            focusInputSafely();
          }}
          title="Refresh installed apps index"
          aria-label="Refresh installed apps"
          className="oled-interactive flex h-6 w-6 shrink-0 cursor-pointer items-center justify-center rounded-md text-white/60 hover:text-white"
        >
          <RefreshCw className={`h-3 w-3 ${refreshingApps ? "animate-spin" : ""}`} />
        </button>

        <div className="hidden items-center gap-1.5 text-[10px] text-[#8E8E93] sm:flex">
          <span className="rounded border border-white/10 bg-[#121217] px-1.5 py-0.5 text-white/70">
            ↵ Open
          </span>
          <span className="rounded border border-white/10 bg-[#121217] px-1.5 py-0.5 text-white/70">
            Esc Close
          </span>
          <span className="pl-0.5 tabular-nums">{apps.length}</span>
        </div>
      </div>
    </div>
  );
}

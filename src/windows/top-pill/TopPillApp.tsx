import { useCallback, useEffect, useRef, useState } from "react";
import { invoke } from "@tauri-apps/api/core";
import { listen } from "@tauri-apps/api/event";
import { AnimatePresence, motion } from "framer-motion";
import { Clock, Disc3, Music2, Timer } from "lucide-react";
import { GLASS_SPRING_TRANSITION, GlassSurface } from "@/components/glass/GlassSurface";
import { useShellStore } from "@/stores/useShellStore";
import {
  SHELL_EVENTS,
  type FullscreenEvent,
  type MediaState,
  type PomodoroPhase,
} from "@/types/ipc";
import { MediaView } from "./MediaView";
import { PomodoroView } from "./PomodoroView";
import {
  computeProgressRatio,
  computeRemainingFromEnd,
  formatDurationSecs,
  playCompletionChime,
  warmUpAudioContext,
} from "./pomodoro";

const WINDOW_PAD_X = 20;
const WINDOW_PAD_Y = 20;
const EXPANDED_PILL_WIDTH = 344;
const EXPANDED_MIN_HEIGHT = 178;
const HOVER_CLOSE_DEBOUNCE_MS = 200;
const COLLAPSE_RESIZE_SETTLE_MS = 230;

function formatClock(date: Date): string {
  return date.toLocaleTimeString([], {
    hour: "2-digit",
    minute: "2-digit",
    second: "2-digit",
    hour12: false,
  });
}

function formatDate(date: Date): string {
  return date.toLocaleDateString([], {
    weekday: "short",
    day: "2-digit",
    month: "short",
  });
}

function AudioVisualizer() {
  return (
    <span className="flex h-3 items-end gap-0.5" aria-hidden="true">
      {[0, 0.16, 0.32].map((delay, idx) => (
        <motion.span
          key={idx}
          className="w-0.5 rounded-full bg-emerald-400"
          animate={{ height: ["30%", "100%", "45%", "85%", "30%"] }}
          transition={{
            duration: 1.1,
            repeat: Number.POSITIVE_INFINITY,
            ease: "easeInOut",
            delay,
          }}
        />
      ))}
    </span>
  );
}

function MiniProgressRing({
  ratio,
  phase,
}: {
  ratio: number;
  phase: PomodoroPhase;
}) {
  const radius = 5.5;
  const circumference = 2 * Math.PI * radius;
  const offset = circumference * (1 - Math.min(1, Math.max(0, ratio)));
  const strokeClass =
    phase === "focus"
      ? "stroke-rose-400"
      : phase === "shortBreak"
        ? "stroke-emerald-400"
        : "stroke-sky-400";

  return (
    <svg className="h-3.5 w-3.5 -rotate-90" viewBox="0 0 16 16" aria-hidden="true">
      <circle
        cx="8"
        cy="8"
        r={radius}
        fill="none"
        stroke="rgba(255,255,255,0.16)"
        strokeWidth="2"
      />
      <circle
        cx="8"
        cy="8"
        r={radius}
        fill="none"
        strokeWidth="2"
        strokeLinecap="round"
        strokeDasharray={circumference}
        strokeDashoffset={offset}
        className={strokeClass}
      />
    </svg>
  );
}

export function TopPillApp() {
  const [now, setNow] = useState<Date>(() => new Date());
  const [isCustomInputFocused, setIsCustomInputFocused] = useState(false);

  const {
    isFullscreenHidden,
    isPillExpanded,
    activePillTab,
    media,
    pomodoro,
    setFullscreenHidden,
    setPillExpanded,
    setActivePillTab,
    setMedia,
    setPomodoro,
    setPomodoroPreset,
  } = useShellStore();

  const pillRef = useRef<HTMLDivElement | null>(null);
  const closeTimerRef = useRef<number | null>(null);
  const shrinkTimerRef = useRef<number | null>(null);
  const endAtMsRef = useRef<number | null>(null);
  const openedAtRef = useRef<number>(0);

  const syncWindowBounds = useCallback((width: number, height: number) => {
    void invoke("set_top_pill_bounds", {
      width: Math.ceil(width) + WINDOW_PAD_X,
      height: Math.ceil(height) + WINDOW_PAD_Y,
    }).catch(() => {});
  }, []);

  // Clock tick (1s)
  useEffect(() => {
    const timer = window.setInterval(() => {
      setNow(new Date());
    }, 1000);
    return () => window.clearInterval(timer);
  }, []);

  // Backend IPC hydration & event listeners (media + fullscreen)
  useEffect(() => {
    let active = true;
    const unlisteners: Array<() => void> = [];

    void invoke<MediaState>("get_current_media")
      .then((initial) => {
        if (active) setMedia(initial);
      })
      .catch(() => {});

    void invoke<FullscreenEvent>("get_fullscreen_state")
      .then((initial) => {
        if (active) setFullscreenHidden(initial.isFullscreen);
      })
      .catch(() => {});

    void listen<MediaState>(SHELL_EVENTS.MEDIA_CHANGED, (event) => {
      if (active) setMedia(event.payload);
    })
      .then((unlisten) => {
        if (active) unlisteners.push(unlisten);
        else unlisten();
      })
      .catch(() => {});

    void listen<FullscreenEvent>(SHELL_EVENTS.FULLSCREEN_CHANGED, (event) => {
      if (!active) return;
      const hidden = event.payload.isFullscreen;
      setFullscreenHidden(hidden);
      if (hidden) {
        setPillExpanded(false);
        setIsCustomInputFocused(false);
      }
    })
      .then((unlisten) => {
        if (active) unlisteners.push(unlisten);
        else unlisten();
      })
      .catch(() => {});

    return () => {
      active = false;
      for (const unlisten of unlisteners) {
        unlisten();
      }
    };
  }, [setFullscreenHidden, setMedia, setPillExpanded]);

  // Pomodoro accurate countdown loop driven by target end timestamp
  useEffect(() => {
    if (!pomodoro.isRunning) {
      endAtMsRef.current = null;
      return;
    }

    if (endAtMsRef.current === null) {
      const initialRemaining = useShellStore.getState().pomodoro.remainingSecs;
      endAtMsRef.current = Date.now() + initialRemaining * 1000;
    }

    const timer = window.setInterval(() => {
      const targetEnd = endAtMsRef.current;
      if (targetEnd === null) return;
      const nextRemaining = computeRemainingFromEnd(targetEnd, Date.now());

      if (nextRemaining <= 0) {
        endAtMsRef.current = null;
        setPomodoro((prev) => ({
          ...prev,
          isRunning: false,
          remainingSecs: 0,
          completedSessions:
            prev.phase === "focus"
              ? prev.completedSessions + 1
              : prev.completedSessions,
        }));
        playCompletionChime();
      } else {
        setPomodoro((prev) =>
          prev.remainingSecs === nextRemaining
            ? prev
            : { ...prev, remainingSecs: nextRemaining },
        );
      }
    }, 250);

    return () => window.clearInterval(timer);
  }, [pomodoro.isRunning, setPomodoro]);

  // Dynamic OS window sizing synchronized with capsule & expansion animations
  useEffect(() => {
    if (shrinkTimerRef.current !== null) {
      window.clearTimeout(shrinkTimerRef.current);
      shrinkTimerRef.current = null;
    }

    if (isFullscreenHidden) {
      return;
    }

    const el = pillRef.current;
    if (!el) return;

    if (isPillExpanded) {
      const rect = el.getBoundingClientRect();
      syncWindowBounds(
        Math.max(EXPANDED_PILL_WIDTH, rect.width),
        Math.max(EXPANDED_MIN_HEIGHT, rect.height),
      );
    }

    const observer = new ResizeObserver((entries) => {
      const entry = entries[0];
      if (!entry) return;
      const { width, height } = entry.contentRect;
      const box = el.getBoundingClientRect();
      const targetW = Math.max(box.width, width);
      const targetH = Math.max(box.height, height);

      if (isPillExpanded) {
        syncWindowBounds(
          Math.max(EXPANDED_PILL_WIDTH, targetW),
          Math.max(EXPANDED_MIN_HEIGHT, targetH),
        );
      } else if (shrinkTimerRef.current === null) {
        syncWindowBounds(targetW, targetH);
      }
    });

    observer.observe(el);

    if (!isPillExpanded) {
      shrinkTimerRef.current = window.setTimeout(() => {
        shrinkTimerRef.current = null;
        const currentEl = pillRef.current;
        if (!currentEl) return;
        const box = currentEl.getBoundingClientRect();
        syncWindowBounds(box.width, box.height);
      }, COLLAPSE_RESIZE_SETTLE_MS);
    }

    return () => {
      observer.disconnect();
      if (shrinkTimerRef.current !== null) {
        window.clearTimeout(shrinkTimerRef.current);
        shrinkTimerRef.current = null;
      }
    };
  }, [
    isFullscreenHidden,
    isPillExpanded,
    activePillTab,
    media.hasSession,
    media.isPlaying,
    pomodoro.phase,
    syncWindowBounds,
  ]);

  useEffect(() => {
    return () => {
      if (closeTimerRef.current !== null) {
        window.clearTimeout(closeTimerRef.current);
      }
    };
  }, []);

  const clearPendingClose = () => {
    if (closeTimerRef.current !== null) {
      window.clearTimeout(closeTimerRef.current);
      closeTimerRef.current = null;
    }
  };

  const handleMouseEnter = () => {
    clearPendingClose();
    if (isFullscreenHidden || isPillExpanded) return;
    openedAtRef.current = Date.now();
    if (!media.hasSession && pomodoro.phase !== "idle") {
      setActivePillTab("pomodoro");
    }
    setPillExpanded(true);
  };

  const handleMouseLeave = () => {
    clearPendingClose();
    if (isCustomInputFocused) return;
    closeTimerRef.current = window.setTimeout(() => {
      closeTimerRef.current = null;
      setPillExpanded(false);
    }, HOVER_CLOSE_DEBOUNCE_MS);
  };

  const handleCustomInputFocusChange = (focused: boolean) => {
    setIsCustomInputFocused(focused);
    if (focused) {
      clearPendingClose();
    }
  };

  const handleHeaderClick = () => {
    if (isFullscreenHidden) return;
    if (!isPillExpanded) {
      openedAtRef.current = Date.now();
      setPillExpanded(true);
    } else if (Date.now() - openedAtRef.current > 280) {
      setPillExpanded(false);
    }
  };

  const sendMediaAction = (command: "media_play_pause" | "media_next" | "media_previous") => {
    void invoke<boolean>(command)
      .then(() => invoke<MediaState>("get_current_media"))
      .then((fresh) => setMedia(fresh))
      .catch(() => {});
  };

  const handleSelectPreset = (
    phase: Exclude<PomodoroPhase, "idle">,
    minutes: number,
  ) => {
    endAtMsRef.current = null;
    setPomodoroPreset(phase, minutes);
  };

  const handleTogglePomodoro = () => {
    warmUpAudioContext();
    setPomodoro((prev) => {
      const nextPhase = prev.phase === "idle" ? "focus" : prev.phase;
      const resetWhenFinished = prev.remainingSecs <= 0 ? prev.totalSecs : prev.remainingSecs;
      const nextRunning = !prev.isRunning;
      endAtMsRef.current = nextRunning
        ? Date.now() + resetWhenFinished * 1000
        : null;
      return {
        ...prev,
        phase: nextPhase,
        remainingSecs: resetWhenFinished,
        isRunning: nextRunning,
      };
    });
  };

  const handleResetPomodoro = () => {
    endAtMsRef.current = null;
    setPomodoro((prev) => {
      const alreadyAtStart = !prev.isRunning && prev.remainingSecs === prev.totalSecs;
      return {
        ...prev,
        phase: alreadyAtStart ? "idle" : prev.phase,
        isRunning: false,
        remainingSecs: prev.totalSecs,
      };
    });
  };

  const showIdleMedia = media.hasSession && media.isPlaying;
  const showIdlePomodoro = pomodoro.phase !== "idle";
  const pomodoroRatio = computeProgressRatio(
    pomodoro.remainingSecs,
    pomodoro.totalSecs,
  );

  return (
    <div
      className={`flex h-full w-full items-start justify-center bg-transparent px-2.5 pt-1 pb-4 ${
        isFullscreenHidden ? "pointer-events-none" : ""
      }`}
    >
      <AnimatePresence>
        {!isFullscreenHidden && (
          <GlassSurface
            ref={pillRef}
            layout
            initial={{ opacity: 0, y: -28, scale: 0.94 }}
            animate={{ opacity: 1, y: 0, scale: 1 }}
            exit={{ opacity: 0, y: -28, scale: 0.94 }}
            transition={GLASS_SPRING_TRANSITION}
            onMouseEnter={handleMouseEnter}
            onMouseLeave={handleMouseLeave}
            style={{
              width: isPillExpanded ? EXPANDED_PILL_WIDTH : "auto",
              transformOrigin: "top center",
            }}
            className={`px-3.5 py-1.5 ${
              isPillExpanded ? "rounded-2xl" : "rounded-full"
            }`}
          >
            {/* Idle Header Row */}
            <div
              onClick={handleHeaderClick}
              className="flex cursor-pointer items-center justify-between gap-2.5 whitespace-nowrap"
            >
              {/* Left: Mini Album Art + Visualizer when playing */}
              {showIdleMedia ? (
                <div className="flex items-center gap-1.5 pr-1">
                  <div className="h-5 w-5 shrink-0 overflow-hidden rounded-full border border-white/15 bg-white/10">
                    {media.thumbnailBase64 ? (
                      <img
                        src={media.thumbnailBase64}
                        alt={media.title || "Track art"}
                        className="h-full w-full object-cover"
                        draggable={false}
                      />
                    ) : (
                      <div className="flex h-full w-full items-center justify-center text-emerald-300">
                        <Disc3 className="h-3 w-3" />
                      </div>
                    )}
                  </div>
                  <AudioVisualizer />
                  <span className="ml-1 h-3 w-px bg-white/15" />
                </div>
              ) : (
                <span className="h-2 w-2 shrink-0 rounded-full bg-emerald-400 shadow-[0_0_8px_rgba(52,211,153,0.75)]" />
              )}

              {/* Center: Clock & Date */}
              <div className="flex items-center gap-2">
                <div className="flex items-center gap-1.5 text-xs font-medium tracking-wide text-white/95 tabular-nums">
                  <Clock className="h-3.5 w-3.5 text-white/65" />
                  <span>{formatClock(now)}</span>
                </div>
                <span className="text-[11px] text-white/60">
                  {formatDate(now)}
                </span>
              </div>

              {/* Right: Compact Pomodoro countdown + progress ring when active */}
              {showIdlePomodoro && (
                <div className="flex items-center gap-1.5 pl-0.5">
                  <span className="mr-0.5 h-3 w-px bg-white/15" />
                  <MiniProgressRing ratio={pomodoroRatio} phase={pomodoro.phase} />
                  <span
                    className={`text-[11px] font-medium tabular-nums ${
                      pomodoro.isRunning ? "text-white/95" : "text-white/60"
                    }`}
                  >
                    {formatDurationSecs(pomodoro.remainingSecs)}
                  </span>
                </div>
              )}
            </div>

            {/* Expanded Panel */}
            <AnimatePresence initial={false}>
              {isPillExpanded && (
                <motion.div
                  initial={{ opacity: 0, height: 0 }}
                  animate={{ opacity: 1, height: "auto" }}
                  exit={{ opacity: 0, height: 0 }}
                  transition={GLASS_SPRING_TRANSITION}
                  onClick={(e) => e.stopPropagation()}
                  className="overflow-hidden"
                >
                  <div className="mt-2 border-t border-white/12 pt-2.5">
                    {/* Compact Tab Switch */}
                    <div className="mb-2.5 grid grid-cols-2 gap-1 rounded-xl border border-white/10 bg-white/5 p-0.5">
                      <button
                        type="button"
                        onClick={() => setActivePillTab("media")}
                        className={`flex items-center justify-center gap-1.5 rounded-lg py-1 text-[11px] font-medium transition ${
                          activePillTab === "media"
                            ? "bg-white/16 text-white shadow-xs"
                            : "text-white/60 hover:text-white/85"
                        }`}
                      >
                        <Music2 className="h-3 w-3" />
                        <span>Media</span>
                      </button>

                      <button
                        type="button"
                        onClick={() => setActivePillTab("pomodoro")}
                        className={`flex items-center justify-center gap-1.5 rounded-lg py-1 text-[11px] font-medium transition ${
                          activePillTab === "pomodoro"
                            ? "bg-white/16 text-white shadow-xs"
                            : "text-white/60 hover:text-white/85"
                        }`}
                      >
                        <Timer className="h-3 w-3" />
                        <span>Pomodoro</span>
                      </button>
                    </div>

                    {activePillTab === "media" ? (
                      <MediaView
                        media={media}
                        onPlayPause={() => sendMediaAction("media_play_pause")}
                        onNext={() => sendMediaAction("media_next")}
                        onPrevious={() => sendMediaAction("media_previous")}
                      />
                    ) : (
                      <PomodoroView
                        pomodoro={pomodoro}
                        onSelectPreset={handleSelectPreset}
                        onToggleRun={handleTogglePomodoro}
                        onReset={handleResetPomodoro}
                        onCustomInputFocusChange={handleCustomInputFocusChange}
                      />
                    )}
                  </div>
                </motion.div>
              )}
            </AnimatePresence>
          </GlassSurface>
        )}
      </AnimatePresence>
    </div>
  );
}

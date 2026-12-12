import { useEffect, useState } from "react";
import { motion } from "framer-motion";
import { Disc3, Pause, Play, SkipBack, SkipForward } from "lucide-react";
import type { MediaState } from "@/types/ipc";
import { computeProgressRatio, formatDurationSecs } from "./pomodoro";

interface MediaViewProps {
  media: MediaState;
  onPlayPause: () => void;
  onNext: () => void;
  onPrevious: () => void;
}

const MICRO_SPRING = {
  type: "spring",
  stiffness: 520,
  damping: 26,
  mass: 0.6,
} as const;

export function MediaView({
  media,
  onPlayPause,
  onNext,
  onPrevious,
}: MediaViewProps) {
  const [displayPosSecs, setDisplayPosSecs] = useState(media.positionSecs);

  useEffect(() => {
    setDisplayPosSecs(media.positionSecs);
  }, [media.positionSecs, media.title, media.artist, media.isPlaying]);

  useEffect(() => {
    if (!media.hasSession || !media.isPlaying) {
      return;
    }
    const timer = window.setInterval(() => {
      setDisplayPosSecs((prev) => {
        const next = prev + 1;
        return media.durationSecs > 0 ? Math.min(media.durationSecs, next) : next;
      });
    }, 1000);
    return () => window.clearInterval(timer);
  }, [media.hasSession, media.isPlaying, media.durationSecs]);

  const hasTimeline = media.hasSession && media.durationSecs > 0;
  const remaining = Math.max(0, media.durationSecs - displayPosSecs);
  const progressPct = hasTimeline
    ? Math.round(computeProgressRatio(remaining, media.durationSecs) * 1000) / 10
    : 0;

  return (
    <div className="flex flex-col gap-2.5 px-0.5 py-0.5">
      <div className="flex items-center gap-3">
        <div className="relative h-14 w-14 shrink-0 overflow-hidden rounded-2xl border border-white/10 bg-[#141418]">
          {media.hasSession && media.thumbnailBase64 ? (
            <img
              src={media.thumbnailBase64}
              alt={media.title || "Album art"}
              className="h-full w-full object-cover"
              draggable={false}
            />
          ) : (
            <div className="flex h-full w-full items-center justify-center text-white/40">
              <Disc3
                className={`h-6 w-6 ${media.isPlaying ? "animate-spin" : ""}`}
                style={{ animationDuration: "6s" }}
              />
            </div>
          )}
        </div>

        <div className="min-w-0 flex-1">
          <div className="flex items-center gap-1.5">
            <p className="truncate text-[13px] font-semibold text-white">
              {media.hasSession
                ? media.title || "Unknown Title"
                : "No Active Media"}
            </p>
            {media.hasSession && media.sourceApp && (
              <span className="shrink-0 rounded-full border border-white/10 bg-[#1A1A1E] px-1.5 py-0.5 text-[9px] font-medium text-white/60">
                {media.sourceApp}
              </span>
            )}
          </div>
          <p className="mt-0.5 truncate text-[11px] text-white/55">
            {media.hasSession
              ? media.artist || media.album || "Playing via Windows SMTC"
              : "Start Spotify, Chrome, or a local player"}
          </p>

          {hasTimeline && (
            <div className="mt-2">
              <div className="h-1 w-full overflow-hidden rounded-full bg-[#1A1A1E]">
                <div
                  className="h-full w-full origin-left rounded-full bg-emerald-400 transition-transform duration-300 ease-out"
                  style={{
                    transform: `scaleX(${Math.min(1, Math.max(0, progressPct / 100))})`,
                    willChange: "transform",
                  }}
                />
              </div>
              <div className="mt-1 flex justify-between text-[10px] text-white/45 tabular-nums">
                <span>{formatDurationSecs(displayPosSecs)}</span>
                <span>{formatDurationSecs(media.durationSecs)}</span>
              </div>
            </div>
          )}
        </div>
      </div>

      <div className="flex items-center justify-center gap-2.5 pt-0.5">
        <motion.button
          type="button"
          onClick={onPrevious}
          disabled={!media.hasSession}
          whileHover={media.hasSession ? { scale: 1.04 } : undefined}
          whileTap={media.hasSession ? { scale: 0.94 } : undefined}
          transition={MICRO_SPRING}
          aria-label="Previous track"
          className="flex h-8 w-8 cursor-pointer items-center justify-center rounded-full border border-white/10 bg-[#1A1A1E] text-white/80 transition-colors hover:border-white/20 hover:bg-[#232329] hover:text-white disabled:cursor-not-allowed disabled:opacity-35"
        >
          <SkipBack className="h-3.5 w-3.5" />
        </motion.button>

        <motion.button
          type="button"
          onClick={onPlayPause}
          disabled={!media.hasSession}
          whileHover={media.hasSession ? { scale: 1.04 } : undefined}
          whileTap={media.hasSession ? { scale: 0.94 } : undefined}
          transition={MICRO_SPRING}
          aria-label={media.isPlaying ? "Pause" : "Play"}
          className="flex h-8 min-w-[52px] cursor-pointer items-center justify-center rounded-full bg-white px-4 text-black shadow-sm transition hover:bg-white/90 disabled:cursor-not-allowed disabled:opacity-35"
        >
          {media.isPlaying ? (
            <Pause className="h-3.5 w-3.5 fill-current" />
          ) : (
            <Play className="ml-0.5 h-3.5 w-3.5 fill-current" />
          )}
        </motion.button>

        <motion.button
          type="button"
          onClick={onNext}
          disabled={!media.hasSession}
          whileHover={media.hasSession ? { scale: 1.04 } : undefined}
          whileTap={media.hasSession ? { scale: 0.94 } : undefined}
          transition={MICRO_SPRING}
          aria-label="Next track"
          className="flex h-8 w-8 cursor-pointer items-center justify-center rounded-full border border-white/10 bg-[#1A1A1E] text-white/80 transition-colors hover:border-white/20 hover:bg-[#232329] hover:text-white disabled:cursor-not-allowed disabled:opacity-35"
        >
          <SkipForward className="h-3.5 w-3.5" />
        </motion.button>
      </div>
    </div>
  );
}

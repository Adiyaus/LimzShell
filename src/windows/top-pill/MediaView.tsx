import { useEffect, useState } from "react";
import { Disc3, Pause, Play, SkipBack, SkipForward } from "lucide-react";
import type { MediaState } from "@/types/ipc";
import { computeProgressRatio, formatDurationSecs } from "./pomodoro";

interface MediaViewProps {
  media: MediaState;
  onPlayPause: () => void;
  onNext: () => void;
  onPrevious: () => void;
}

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
    <div className="flex flex-col gap-2.5">
      <div className="flex items-center gap-3">
        <div className="relative h-13 w-13 shrink-0 overflow-hidden rounded-xl border border-white/12 bg-[#111114] shadow-inner">
          {media.hasSession && media.thumbnailBase64 ? (
            <img
              src={media.thumbnailBase64}
              alt={media.title || "Album art"}
              className="h-full w-full object-cover"
              draggable={false}
            />
          ) : (
            <div className="flex h-full w-full items-center justify-center text-white/45">
              <Disc3
                className={`h-6 w-6 ${media.isPlaying ? "animate-spin" : ""}`}
                style={{ animationDuration: "6s" }}
              />
            </div>
          )}
        </div>

        <div className="min-w-0 flex-1">
          <div className="flex items-center gap-1.5">
            <p className="truncate text-xs font-semibold text-white/95">
              {media.hasSession
                ? media.title || "Unknown Title"
                : "No Active Media"}
            </p>
            {media.hasSession && media.sourceApp && (
              <span className="shrink-0 rounded-full border border-white/12 bg-[#18181b] px-1.5 py-0.5 text-[9px] font-medium text-white/65">
                {media.sourceApp}
              </span>
            )}
          </div>
          <p className="mt-0.5 truncate text-[11px] text-white/65">
            {media.hasSession
              ? media.artist || media.album || "Playing via Windows SMTC"
              : "Start Spotify, Chrome, or a local player"}
          </p>

          {hasTimeline && (
            <div className="mt-2">
              <div className="h-1 w-full overflow-hidden rounded-full bg-[#18181b]">
                <div
                  className="h-full w-full origin-left rounded-full bg-emerald-400/90 transition-transform duration-300 ease-out"
                  style={{
                    transform: `scaleX(${Math.min(1, Math.max(0, progressPct / 100))})`,
                    willChange: "transform",
                  }}
                />
              </div>
              <div className="mt-1 flex justify-between text-[10px] text-white/50 tabular-nums">
                <span>{formatDurationSecs(displayPosSecs)}</span>
                <span>{formatDurationSecs(media.durationSecs)}</span>
              </div>
            </div>
          )}
        </div>
      </div>

      <div className="flex items-center justify-center gap-2 pt-0.5">
        <button
          type="button"
          onClick={onPrevious}
          disabled={!media.hasSession}
          aria-label="Previous track"
          className="oled-interactive flex h-8 w-8 cursor-pointer items-center justify-center rounded-full text-white/80 transition-transform hover:text-white active:scale-95 disabled:cursor-not-allowed disabled:opacity-35"
        >
          <SkipBack className="h-3.5 w-3.5" />
        </button>

        <button
          type="button"
          onClick={onPlayPause}
          disabled={!media.hasSession}
          aria-label={media.isPlaying ? "Pause" : "Play"}
          className="flex h-9 w-11 cursor-pointer items-center justify-center rounded-full bg-white text-black shadow-sm transition hover:bg-white/90 active:scale-95 disabled:cursor-not-allowed disabled:opacity-35"
        >
          {media.isPlaying ? (
            <Pause className="h-4 w-4 fill-current" />
          ) : (
            <Play className="ml-0.5 h-4 w-4 fill-current" />
          )}
        </button>

        <button
          type="button"
          onClick={onNext}
          disabled={!media.hasSession}
          aria-label="Next track"
          className="oled-interactive flex h-8 w-8 cursor-pointer items-center justify-center rounded-full text-white/80 transition-transform hover:text-white active:scale-95 disabled:cursor-not-allowed disabled:opacity-35"
        >
          <SkipForward className="h-3.5 w-3.5" />
        </button>
      </div>
    </div>
  );
}

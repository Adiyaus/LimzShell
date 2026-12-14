import { useEffect, useState } from "react";
import { motion } from "framer-motion";
import {
  IconMediaDisc,
  IconPause,
  IconPlay,
  IconSkipBack,
  IconSkipForward,
} from "@/components/icons/ShellIcons";
import type { MediaState } from "@/types/ipc";
import { computeProgressRatio, formatDurationSecs } from "../pomodoro";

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
  const progressRatio = hasTimeline
    ? computeProgressRatio(remaining, media.durationSecs)
    : 0;

  return (
    <div className="flex flex-col gap-2.5 pt-0.5">
      <div className="flex items-center gap-3">
        <div className="recessed-well relative h-14 w-14 shrink-0 overflow-hidden rounded-[14px] ring-1 ring-white/[0.075]">
          {media.hasSession && media.thumbnailBase64 ? (
            <img
              src={media.thumbnailBase64}
              alt={media.title || "Album art"}
              width={56}
              height={56}
              className="h-full w-full object-cover"
              draggable={false}
            />
          ) : (
            <div className="flex h-full w-full items-center justify-center text-[#949BA8]">
              <IconMediaDisc
                active={media.isPlaying}
                className={`h-6 w-6 ${media.isPlaying ? "animate-spin text-[#8B9DFF]" : ""}`}
                style={{ animationDuration: "6s" }}
              />
            </div>
          )}
        </div>

        <div className="min-w-0 flex-1">
          <div className="flex items-center justify-between gap-2">
            <p className="truncate text-[14px] font-semibold tracking-[-0.015em] text-[#F8FAFC]">
              {media.hasSession
                ? media.title || "Unknown Title"
                : "No Active Media"}
            </p>
            {media.hasSession && media.sourceApp && (
              <span className="shrink-0 text-[11.5px] font-medium text-[#949BA8]">
                {media.sourceApp}
              </span>
            )}
          </div>
          <p className="mt-0.5 truncate text-[13px] text-[#949BA8]">
            {media.hasSession
              ? media.artist || media.album || "Windows Media Session"
              : "Play audio in Spotify, browser, or media player"}
          </p>

          {hasTimeline && (
            <div className="mt-2">
              <div className="recessed-well h-[4px] w-full overflow-hidden rounded-full">
                <motion.div
                  animate={{ scaleX: Math.min(1, Math.max(0, progressRatio)) }}
                  transition={{ type: "spring", stiffness: 280, damping: 30, mass: 0.7 }}
                  className={`h-full w-full origin-left rounded-full ${
                    media.isPlaying ? "bg-[#8B9DFF]" : "bg-[#646B78]"
                  }`}
                  style={{ willChange: "transform" }}
                />
              </div>
              <div className="mt-1 flex justify-between text-[11px] text-[#949BA8] tabular-nums">
                <span>{formatDurationSecs(displayPosSecs)}</span>
                <span>{formatDurationSecs(media.durationSecs)}</span>
              </div>
            </div>
          )}
        </div>
      </div>

      <div className="flex items-center justify-center gap-2.5 border-t border-white/[0.065] pt-2.5">
        <motion.button
          type="button"
          whileTap={{ scale: 0.95 }}
          onClick={onPrevious}
          disabled={!media.hasSession}
          aria-label="Previous track"
          title="Previous track"
          className="ui-transition flex h-9 w-9 items-center justify-center rounded-[10px] text-[#949BA8] hover:bg-white/[0.06] hover:text-[#F8FAFC] disabled:opacity-35"
        >
          <IconSkipBack className="h-[18px] w-[18px]" />
        </motion.button>

        <motion.button
          type="button"
          whileTap={{ scale: 0.95 }}
          onClick={onPlayPause}
          disabled={!media.hasSession}
          aria-label={media.isPlaying ? "Pause" : "Play"}
          title={media.isPlaying ? "Pause" : "Play"}
          className="ui-transition flex h-9 min-w-[60px] items-center justify-center rounded-[12px] bg-[#F8FAFC] px-4 text-[#040507] hover:bg-white disabled:opacity-35"
        >
          {media.isPlaying ? (
            <IconPause className="h-[18px] w-[18px]" />
          ) : (
            <IconPlay className="ml-0.5 h-[18px] w-[18px]" />
          )}
        </motion.button>

        <motion.button
          type="button"
          whileTap={{ scale: 0.95 }}
          onClick={onNext}
          disabled={!media.hasSession}
          aria-label="Next track"
          title="Next track"
          className="ui-transition flex h-9 w-9 items-center justify-center rounded-[10px] text-[#949BA8] hover:bg-white/[0.06] hover:text-[#F8FAFC] disabled:opacity-35"
        >
          <IconSkipForward className="h-[18px] w-[18px]" />
        </motion.button>
      </div>
    </div>
  );
}

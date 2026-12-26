import { memo, useEffect, useRef, useState, type KeyboardEvent, type PointerEvent } from "react";
import { m } from "framer-motion";
import {
  IconMediaDisc,
  IconPause,
  IconPlay,
  IconSkipBack,
  IconSkipForward,
} from "@/components/icons/ShellIcons";
import type { MediaState } from "@/types/ipc";
import {
  buildMediaTrackKey,
  clampSeekMs,
  computeSeekProgressRatio,
  isMediaSeekable,
  pointerClientXToSeekMs,
  resolveMediaDisplayPositionMs,
  stepSeekMsByKey,
} from "../mediaSeekHelpers";
import { formatDurationSecs } from "../pomodoro";

interface MediaViewProps {
  media: MediaState;
  onPlayPause: () => void;
  onNext: () => void;
  onPrevious: () => void;
  onSeek: (positionMs: number) => void;
}

export const MediaView = memo(function MediaView({
  media,
  onPlayPause,
  onNext,
  onPrevious,
  onSeek,
}: MediaViewProps) {
  const trackKey = buildMediaTrackKey(media);
  const { positionMs: incomingPosMs, durationMs } = resolveMediaDisplayPositionMs(media);

  const [displayPosMs, setDisplayPosMs] = useState(incomingPosMs);
  const [scrubPosMs, setScrubPosMs] = useState<number | null>(null);
  const trackRef = useRef<HTMLDivElement | null>(null);
  const draggingPointerIdRef = useRef<number | null>(null);
  const scrubPosRef = useRef<number | null>(null);
  const prevTrackKeyRef = useRef(trackKey);

  const canSeek = isMediaSeekable({
    hasSession: media.hasSession,
    canSeek: media.canSeek,
    durationMs,
  });

  useEffect(() => {
    const trackChanged = prevTrackKeyRef.current !== trackKey;
    prevTrackKeyRef.current = trackKey;
    if (trackChanged) {
      draggingPointerIdRef.current = null;
      scrubPosRef.current = null;
      setScrubPosMs(null);
      setDisplayPosMs(clampSeekMs(incomingPosMs, durationMs));
      return;
    }
    if (draggingPointerIdRef.current !== null) return;
    setDisplayPosMs(clampSeekMs(incomingPosMs, durationMs));
  }, [trackKey, incomingPosMs, durationMs, media.isPlaying]);

  useEffect(() => {
    if (!media.hasSession || !media.isPlaying || scrubPosMs !== null) {
      return;
    }
    const timer = window.setInterval(() => {
      setDisplayPosMs((prev) => {
        const next = prev + 250;
        return durationMs > 0 ? Math.min(durationMs, next) : next;
      });
    }, 250);
    return () => window.clearInterval(timer);
  }, [media.hasSession, media.isPlaying, durationMs, scrubPosMs]);

  const hasTimeline = media.hasSession && durationMs > 0;
  const effectivePosMs = scrubPosMs ?? displayPosMs;
  const progressRatio = hasTimeline ? computeSeekProgressRatio(effectivePosMs, durationMs) : 0;

  const commitSeek = (targetMs: number) => {
    const clamped = clampSeekMs(targetMs, durationMs);
    setDisplayPosMs(clamped);
    onSeek(clamped);
  };

  const resolvePointerSeekMs = (clientX: number): number => {
    const rect = trackRef.current?.getBoundingClientRect();
    if (!rect) return effectivePosMs;
    return pointerClientXToSeekMs(clientX, rect.left, rect.width, durationMs);
  };

  const handlePointerDown = (e: PointerEvent<HTMLDivElement>) => {
    if (!canSeek || e.button !== 0) return;
    e.preventDefault();
    draggingPointerIdRef.current = e.pointerId;
    e.currentTarget.setPointerCapture(e.pointerId);
    const nextMs = resolvePointerSeekMs(e.clientX);
    scrubPosRef.current = nextMs;
    setScrubPosMs(nextMs);
  };

  const handlePointerMove = (e: PointerEvent<HTMLDivElement>) => {
    if (!canSeek || draggingPointerIdRef.current !== e.pointerId) return;
    const nextMs = resolvePointerSeekMs(e.clientX);
    scrubPosRef.current = nextMs;
    setScrubPosMs(nextMs);
  };

  const handlePointerUp = (e: PointerEvent<HTMLDivElement>) => {
    if (draggingPointerIdRef.current !== e.pointerId) return;
    draggingPointerIdRef.current = null;
    if (e.currentTarget.hasPointerCapture(e.pointerId)) {
      e.currentTarget.releasePointerCapture(e.pointerId);
    }
    const finalMs = scrubPosRef.current ?? resolvePointerSeekMs(e.clientX);
    scrubPosRef.current = null;
    setScrubPosMs(null);
    commitSeek(finalMs);
  };

  const handlePointerCancel = (e: PointerEvent<HTMLDivElement>) => {
    if (draggingPointerIdRef.current !== e.pointerId) return;
    draggingPointerIdRef.current = null;
    scrubPosRef.current = null;
    setScrubPosMs(null);
  };

  const handleKeyDown = (e: KeyboardEvent<HTMLDivElement>) => {
    if (!canSeek) return;
    const nextMs = stepSeekMsByKey(e.key, effectivePosMs, durationMs);
    if (nextMs === null) return;
    e.preventDefault();
    e.stopPropagation();
    commitSeek(nextMs);
  };

  const isDragging = scrubPosMs !== null;

  return (
    <div className="flex flex-col gap-2.5 pt-0.5">
      <div className="flex items-center gap-3">
        <div className="recessed-well relative h-14 w-14 shrink-0 overflow-hidden rounded-[var(--shell-radius-control)] ring-1 ring-[var(--shell-border)]">
          {media.hasSession && media.thumbnailBase64 ? (
            <img
              key={trackKey}
              src={media.thumbnailBase64}
              alt={media.title || "Album art"}
              width={56}
              height={56}
              className="h-full w-full object-cover"
              draggable={false}
            />
          ) : (
            <div className="flex h-full w-full items-center justify-center text-[var(--shell-text-secondary)]">
              <IconMediaDisc
                active={media.isPlaying}
                className={`h-6 w-6 ${media.isPlaying ? "animate-spin text-[var(--accent-primary)]" : ""}`}
                style={{ animationDuration: "6s" }}
              />
            </div>
          )}
        </div>

        <div className="min-w-0 flex-1">
          <div className="flex items-center justify-between gap-2">
            <p className="truncate text-[14px] font-semibold tracking-[-0.015em] text-[var(--shell-text-primary)]">
              {media.hasSession ? media.title || "Unknown Title" : "No Active Media"}
            </p>
            {media.hasSession && media.sourceApp && (
              <span className="shrink-0 text-[11.5px] font-medium text-[var(--shell-text-secondary)]">
                {media.sourceApp}
              </span>
            )}
          </div>
          <p className="mt-0.5 truncate text-[13px] text-[var(--shell-text-secondary)]">
            {media.hasSession
              ? media.artist || media.album || "Windows Media Session"
              : "Play audio in Spotify, browser, or media player"}
          </p>

          {hasTimeline && (
            <div className="mt-1.5">
              {canSeek ? (
                <div
                  ref={trackRef}
                  role="slider"
                  tabIndex={0}
                  aria-label="Seek media position"
                  aria-valuemin={0}
                  aria-valuemax={durationMs}
                  aria-valuenow={Math.round(effectivePosMs)}
                  aria-valuetext={`${formatDurationSecs(effectivePosMs / 1000)} of ${formatDurationSecs(durationMs / 1000)}`}
                  onPointerDown={handlePointerDown}
                  onPointerMove={handlePointerMove}
                  onPointerUp={handlePointerUp}
                  onPointerCancel={handlePointerCancel}
                  onKeyDown={handleKeyDown}
                  className="group relative flex h-4 w-full cursor-pointer touch-none items-center rounded-full focus-visible:outline-none focus-visible:ring-1 focus-visible:ring-[var(--accent-ring)]"
                >
                  <div className="recessed-well relative h-[5px] w-full overflow-hidden rounded-full transition-[height] duration-150 group-hover:h-[6px]">
                    <div
                      className={`h-full w-full origin-left rounded-full ${
                        media.isPlaying || isDragging
                          ? "bg-[var(--accent-primary)]"
                          : "bg-[var(--shell-icon-muted)]"
                      }`}
                      style={{
                        transform: `scaleX(${progressRatio})`,
                        transition: isDragging
                          ? "none"
                          : "transform 180ms cubic-bezier(0.22, 1, 0.36, 1)",
                        willChange: "transform",
                      }}
                    />
                  </div>
                  <span
                    aria-hidden="true"
                    className={`pointer-events-none absolute top-1/2 h-2.5 w-2.5 -translate-x-1/2 -translate-y-1/2 rounded-full bg-[var(--shell-switch-thumb-on)] shadow-[0_0_8px_rgba(0,0,0,0.45)] ring-2 ring-[var(--accent-primary)] transition-opacity duration-150 ${
                      isDragging
                        ? "opacity-100 scale-110"
                        : "opacity-0 group-hover:opacity-100 group-focus-visible:opacity-100"
                    }`}
                    style={{ left: `${progressRatio * 100}%` }}
                  />
                </div>
              ) : (
                <div className="py-1.5">
                  <div className="recessed-well h-[4px] w-full overflow-hidden rounded-full">
                    <div
                      className={`h-full w-full origin-left rounded-full ${
                        media.isPlaying
                          ? "bg-[var(--accent-primary)]"
                          : "bg-[var(--shell-icon-muted)]"
                      }`}
                      style={{
                        transform: `scaleX(${progressRatio})`,
                        transition: "transform 220ms cubic-bezier(0.22, 1, 0.36, 1)",
                        willChange: "transform",
                      }}
                    />
                  </div>
                </div>
              )}
              <div className="mt-0.5 flex justify-between text-[11px] text-[var(--shell-text-secondary)] tabular-nums">
                <span>{formatDurationSecs(effectivePosMs / 1000)}</span>
                <span>{formatDurationSecs(durationMs / 1000)}</span>
              </div>
            </div>
          )}
        </div>
      </div>

      <div className="flex items-center justify-center gap-2.5 border-t border-[var(--shell-divider)] pt-2.5">
        <m.button
          type="button"
          whileTap={{ scale: 0.95 }}
          onClick={onPrevious}
          disabled={!media.hasSession}
          aria-label="Previous track"
          title="Previous track"
          className="ui-transition flex h-9 w-9 items-center justify-center rounded-[var(--shell-radius-sm)] text-[var(--shell-text-secondary)] hover:bg-[var(--shell-hover-bg)] hover:text-[var(--shell-text-primary)] disabled:opacity-35"
        >
          <IconSkipBack className="h-[18px] w-[18px]" />
        </m.button>

        <m.button
          type="button"
          whileTap={{ scale: 0.95 }}
          onClick={onPlayPause}
          disabled={!media.hasSession}
          aria-label={media.isPlaying ? "Pause" : "Play"}
          title={media.isPlaying ? "Pause" : "Play"}
          className="ui-transition flex h-9 min-w-[60px] items-center justify-center rounded-[var(--shell-radius-control)] bg-[var(--shell-text-primary)] px-4 text-[var(--shell-on-accent)] hover:opacity-90 disabled:opacity-35"
        >
          {media.isPlaying ? (
            <IconPause className="h-[18px] w-[18px]" />
          ) : (
            <IconPlay className="ml-0.5 h-[18px] w-[18px]" />
          )}
        </m.button>

        <m.button
          type="button"
          whileTap={{ scale: 0.95 }}
          onClick={onNext}
          disabled={!media.hasSession}
          aria-label="Next track"
          title="Next track"
          className="ui-transition flex h-9 w-9 items-center justify-center rounded-[var(--shell-radius-sm)] text-[var(--shell-text-secondary)] hover:bg-[var(--shell-hover-bg)] hover:text-[var(--shell-text-primary)] disabled:opacity-35"
        >
          <IconSkipForward className="h-[18px] w-[18px]" />
        </m.button>
      </div>
    </div>
  );
});

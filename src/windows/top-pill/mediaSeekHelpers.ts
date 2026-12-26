export interface SeekableMediaFields {
  hasSession: boolean;
  canSeek: boolean;
  durationMs: number;
}

export interface MediaTrackIdentityFields {
  hasSession: boolean;
  title: string;
  artist: string;
  album: string | null;
  sourceApp: string | null;
}

export interface MediaTimelineFields {
  hasSession: boolean;
  positionMs: number;
  positionSecs: number;
  durationMs: number;
  durationSecs: number;
}

export const MEDIA_SEEK_KEYBOARD_STEP_MS = 5_000;

export function buildMediaTrackKey(media: MediaTrackIdentityFields): string {
  if (!media.hasSession) {
    return "no-session";
  }
  const source = media.sourceApp?.trim() ?? "";
  const title = media.title.trim();
  const artist = media.artist.trim();
  const album = media.album?.trim() ?? "";
  return `${source}\0${title}\0${artist}\0${album}`;
}

export function resolveMediaDisplayPositionMs(media: MediaTimelineFields): {
  positionMs: number;
  durationMs: number;
} {
  if (!media.hasSession) {
    return { positionMs: 0, durationMs: 0 };
  }
  const durationMs =
    Number.isFinite(media.durationMs) && media.durationMs > 0
      ? Math.round(media.durationMs)
      : Number.isFinite(media.durationSecs) && media.durationSecs > 0
        ? Math.round(media.durationSecs * 1000)
        : 0;
  const rawPosMs =
    Number.isFinite(media.positionMs) && (media.positionMs > 0 || media.positionSecs <= 0)
      ? Math.max(0, Math.round(media.positionMs))
      : Number.isFinite(media.positionSecs) && media.positionSecs > 0
        ? Math.round(media.positionSecs * 1000)
        : 0;
  return {
    positionMs: durationMs > 0 ? clampSeekMs(rawPosMs, durationMs) : rawPosMs,
    durationMs,
  };
}

export function isMediaSeekable(media: SeekableMediaFields): boolean {
  return (
    media.hasSession && media.canSeek && Number.isFinite(media.durationMs) && media.durationMs > 0
  );
}

export function clampSeekMs(positionMs: number, durationMs: number): number {
  if (!Number.isFinite(durationMs) || durationMs <= 0) {
    return 0;
  }
  if (!Number.isFinite(positionMs) || positionMs <= 0) {
    return 0;
  }
  return Math.min(Math.round(durationMs), Math.round(positionMs));
}

export function pointerClientXToSeekMs(
  clientX: number,
  rectLeft: number,
  rectWidth: number,
  durationMs: number,
): number {
  if (
    !Number.isFinite(rectWidth) ||
    rectWidth <= 0 ||
    !Number.isFinite(durationMs) ||
    durationMs <= 0
  ) {
    return 0;
  }
  const ratio = Math.min(1, Math.max(0, (clientX - rectLeft) / rectWidth));
  return clampSeekMs(ratio * durationMs, durationMs);
}

export function stepSeekMsByKey(
  key: string,
  currentMs: number,
  durationMs: number,
  stepMs = MEDIA_SEEK_KEYBOARD_STEP_MS,
): number | null {
  if (!Number.isFinite(durationMs) || durationMs <= 0) {
    return null;
  }
  const safeCurrent = clampSeekMs(currentMs, durationMs);
  switch (key) {
    case "ArrowLeft":
      return clampSeekMs(safeCurrent - stepMs, durationMs);
    case "ArrowRight":
      return clampSeekMs(safeCurrent + stepMs, durationMs);
    case "Home":
      return 0;
    case "End":
      return clampSeekMs(durationMs, durationMs);
    default:
      return null;
  }
}

export function computeSeekProgressRatio(positionMs: number, durationMs: number): number {
  if (!Number.isFinite(durationMs) || durationMs <= 0) {
    return 0;
  }
  return Math.min(1, Math.max(0, clampSeekMs(positionMs, durationMs) / durationMs));
}

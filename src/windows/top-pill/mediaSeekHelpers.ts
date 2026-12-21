export interface SeekableMediaFields {
  hasSession: boolean;
  canSeek: boolean;
  durationMs: number;
}

export const MEDIA_SEEK_KEYBOARD_STEP_MS = 5_000;

export function isMediaSeekable(media: SeekableMediaFields): boolean {
  return media.hasSession && media.canSeek && Number.isFinite(media.durationMs) && media.durationMs > 0;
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
  if (!Number.isFinite(rectWidth) || rectWidth <= 0 || !Number.isFinite(durationMs) || durationMs <= 0) {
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

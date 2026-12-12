import type { RunningApp } from "../../types/ipc.ts";

export const SWITCHER_CARD_WIDTH = 196;
export const SWITCHER_CARD_GAP = 10;
export const SWITCHER_CONTAINER_PADDING = 28;
export const SWITCHER_MIN_DECK_WIDTH = 480;
export const SWITCHER_MAX_DECK_WIDTH = 1040;

export function computeSwitcherDeckWidth(
  cardCount: number,
  maxAvailableWidth: number,
  minIdleWidth = SWITCHER_MIN_DECK_WIDTH,
): number {
  const floorWidth = Math.max(SWITCHER_MIN_DECK_WIDTH, Math.ceil(minIdleWidth));
  const safeMax = Math.max(
    floorWidth,
    Math.min(SWITCHER_MAX_DECK_WIDTH, Math.floor(maxAvailableWidth)),
  );
  const visibleCards = Math.max(1, Math.min(5, Math.floor(cardCount)));
  const desired =
    visibleCards * SWITCHER_CARD_WIDTH +
    (visibleCards - 1) * SWITCHER_CARD_GAP +
    SWITCHER_CONTAINER_PADDING;
  return Math.max(floorWidth, Math.min(safeMax, desired));
}

export function filterSwitcherWindows(
  windows: RunningApp[],
  query: string,
): RunningApp[] {
  const trimmed = query.trim().toLowerCase();
  if (!trimmed) {
    return windows;
  }

  return windows.filter((win) => {
    const title = win.title.toLowerCase();
    const proc = win.processName.toLowerCase();
    const key = win.appKey.toLowerCase();
    return (
      title.includes(trimmed) ||
      proc.includes(trimmed) ||
      key.includes(trimmed)
    );
  });
}

export function stepSelectionIndex(
  currentIndex: number,
  total: number,
  reverse: boolean,
): number {
  if (total <= 0) {
    return 0;
  }
  const normalized = ((currentIndex % total) + total) % total;
  return reverse
    ? (normalized - 1 + total) % total
    : (normalized + 1) % total;
}

export function cleanProcessLabel(processName: string): string {
  return processName.replace(/\.exe$/i, "") || "Window";
}

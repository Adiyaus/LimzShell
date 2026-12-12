import type { RunningApp } from "../../types/ipc.ts";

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

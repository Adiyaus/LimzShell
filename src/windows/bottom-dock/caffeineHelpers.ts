import type { CaffeinePreset, CaffeineStatus } from "../../types/ipc.ts";

export interface CaffeinePresetOption {
  readonly value: CaffeinePreset;
  readonly label: string;
  readonly ariaLabel: string;
}

export const CAFFEINE_PRESET_OPTIONS: ReadonlyArray<CaffeinePresetOption> = Object.freeze([
  { value: "off", label: "Off", ariaLabel: "Keep Awake Off" },
  { value: "m30", label: "30m", ariaLabel: "Keep Awake 30 minutes" },
  { value: "h1", label: "1h", ariaLabel: "Keep Awake 1 hour" },
  { value: "h2", label: "2h", ariaLabel: "Keep Awake 2 hours" },
  { value: "indefinite", label: "∞", ariaLabel: "Keep Awake Indefinitely" },
]);

export function formatCaffeineCountdown(
  status: CaffeineStatus,
  nowMs: number,
): string | null {
  if (!status.active || status.preset === "off") {
    return null;
  }
  if (status.preset === "indefinite" || status.expiresAtMs === null) {
    return "∞";
  }
  const remainingMs = status.expiresAtMs - nowMs;
  if (remainingMs <= 0) {
    return null;
  }
  if (remainingMs < 60_000) {
    return "<1m";
  }
  const totalMinutes = Math.ceil(remainingMs / 60_000);
  const hours = Math.floor(totalMinutes / 60);
  const minutes = totalMinutes % 60;
  if (hours > 0) {
    return minutes > 0 ? `${hours}h ${minutes}m` : `${hours}h`;
  }
  return `${totalMinutes}m`;
}

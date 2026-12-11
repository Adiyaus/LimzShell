export const SHELL_EVENTS = {
  MEDIA_CHANGED: "media-changed",
  FULLSCREEN_CHANGED: "fullscreen-changed",
} as const;

export interface MediaState {
  hasSession: boolean;
  isPlaying: boolean;
  title: string;
  artist: string;
  album: string | null;
  thumbnailBase64: string | null;
  positionSecs: number;
  durationSecs: number;
  sourceApp: string | null;
}

export type PomodoroPhase = "idle" | "focus" | "shortBreak" | "longBreak";

export interface PomodoroState {
  phase: PomodoroPhase;
  isRunning: boolean;
  remainingSecs: number;
  totalSecs: number;
  completedSessions: number;
}

export type BatterySourceKind = "laptop" | "bluetoothLe" | "bluetoothClassic";

export interface BatteryDevice {
  id: string;
  name: string;
  percentage: number;
  isCharging: boolean;
  source: BatterySourceKind;
  estimatedMinutesRemaining: number | null;
  connected: boolean;
}

export interface StashItem {
  id: string;
  name: string;
  path: string;
  sizeBytes: number;
  mimeHint: string | null;
  addedAtMs: number;
}

export interface SystemStats {
  cpuUsagePercent: number;
  memoryUsedMb: number;
  memoryTotalMb: number;
  memoryUsagePercent: number;
  uptimeSecs: number;
}

export interface WindowInfo {
  hwnd: number;
  title: string;
  processName: string;
  executablePath: string | null;
  isMinimized: boolean;
  isFocused: boolean;
  monitorId: string | null;
}

export interface FullscreenEvent {
  isFullscreen: boolean;
  reason: string | null;
  foregroundHwnd: number | null;
  bypassHooks: boolean;
}

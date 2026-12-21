export const SHELL_EVENTS = {
  MEDIA_CHANGED: "media-changed",
  FULLSCREEN_CHANGED: "fullscreen-changed",
  BATTERY_UPDATED: "battery-updated",
  STASH_UPDATED: "stash-updated",
  CLIPBOARD_UPDATED: "clipboard-updated",
  RUNNING_APPS_CHANGED: "running-apps-changed",
  NOTIFICATIONS_UPDATED: "notifications-updated",
  NOTIFICATION_ARRIVED: "notification-arrived",
  SYSTEM_VOLUME_CHANGED: "system-volume-changed",
  SYSTEM_BRIGHTNESS_CHANGED: "system-brightness-changed",
  DOCK_CONTROLS_OPEN_CHANGED: "dock-controls-open-changed",
  TASKBAR_SETTINGS_CHANGED: "taskbar-settings-changed",
  SHELL_CUSTOMIZATION_UPDATED: "shell-customization-updated",
  DOCK_VISIBILITY_CHANGED: "dock-visibility-changed",
  TOP_PILL_PEEK_CHANGED: "top-pill-peek-changed",
  BOTTOM_DOCK_PEEK_CHANGED: "bottom-dock-peek-changed",
  BOTTOM_DOCK_OUTSIDE_CLICK: "bottom-dock-outside-click",
  EMERGENCY_RESTORE_TRIGGERED: "emergency-restore-triggered",
  SEARCH_OPEN: "search-open",
  SEARCH_CLOSE: "search-close",
  SWITCHER_OPEN: "switcher-open",
  SWITCHER_STEP: "switcher-step",
  SWITCHER_COMMIT: "switcher-commit",
  SWITCHER_CANCEL: "switcher-cancel",
  START_POMODORO: "start-pomodoro",
  INSTALLED_APPS_UPDATED: "installed-apps-updated",
  APP_UPDATE_PROGRESS: "app-update-progress",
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
  extension: string;
  isDir: boolean;
  sizeBytes: number;
  mimeHint: string | null;
  thumbnailBase64: string | null;
  addedAtMs: number;
}

export type ClipboardItemKind = "text" | "image" | "files";

export interface ClipboardItem {
  id: string;
  kind: ClipboardItemKind;
  previewText: string;
  thumbnailBase64: string | null;
  timestamp: number;
  pinned: boolean;
}

export interface ProcessUsage {
  pid: number;
  name: string;
  cpuPercent: number;
  memoryMb: number;
}

export interface AppResourceUsage {
  appKey: string;
  name: string;
  iconBase64: string | null;
  memoryMb: number;
  cpuPercent: number;
  processCount: number;
}

export interface SystemStats {
  cpuUsagePercent: number;
  memoryUsedMb: number;
  memoryTotalMb: number;
  memoryUsagePercent: number;
  uptimeSecs: number;
  topProcesses: ProcessUsage[];
  runningApps: AppResourceUsage[];
}

export interface RunningApp {
  hwnd: number;
  title: string;
  processName: string;
  executablePath: string | null;
  iconBase64: string | null;
  isMinimized: boolean;
  isFocused: boolean;
  appKey: string;
}

export interface WindowPreview {
  hwnd: number;
  title: string;
  isMinimized: boolean;
  thumbnailBase64: string | null;
}

export interface QuickControlsState {
  volumePercent: number;
  isMuted: boolean;
  brightnessSupported: boolean;
  brightnessPercent: number | null;
  wifiConnected: boolean;
  wifiEnabled: boolean;
  bluetoothEnabled: boolean;
  networkLabel: string;
}

export interface AudioOutputDevice {
  id: string;
  name: string;
  isDefault: boolean;
}

export interface AudioSessionVolume {
  sessionId: string;
  pid: number;
  appKey: string;
  name: string;
  iconBase64: string | null;
  volumePercent: number;
  isMuted: boolean;
  isSystemSounds: boolean;
}

export type NotificationSource = "internal" | "windows";

export interface ShellNotification {
  id: string;
  appName: string;
  title: string;
  body: string;
  timestampMs: number;
  source: NotificationSource;
  isRead: boolean;
}

export interface NotificationsState {
  items: ShellNotification[];
  unreadCount: number;
  dndEnabled: boolean;
}

export interface WifiNetwork {
  ssid: string;
  signalQuality: number;
  isSecured: boolean;
  securityLabel: string;
  isConnected: boolean;
  hasProfile: boolean;
}

export interface BluetoothDeviceInfo {
  id: string;
  name: string;
  deviceKind: string;
  isConnected: boolean;
  batteryPercent: number | null;
}

export interface DockRect {
  x: number;
  y: number;
  width: number;
  height: number;
}

export interface PinnedAppConfig {
  id: string;
  appKey: string;
  name: string;
  launchPath: string;
  args?: string;
  iconBase64?: string | null;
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

export type FullscreenMode = "none" | "borderlessOrVideo" | "exclusiveGame";

export interface FullscreenEvent {
  isFullscreen: boolean;
  mode?: FullscreenMode;
  reason: string | null;
  foregroundHwnd: number | null;
  bypassHooks: boolean;
}

export interface EdgePeekEvent {
  peeking: boolean;
}

export type MaximizedDockBehavior = "autohide" | "workarea" | "float";

export interface TaskbarSettings {
  hideTaskbar: boolean;
  maximizedBehavior: MaximizedDockBehavior;
  enableCustomHooks: boolean;
  suppressNativeToasts: boolean;
}

export type ShellSizePreset = "compact" | "default" | "large";
export type EdgeIndicatorMode = "off" | "maximize-only" | "always";
export type CursorPeekDelayMs = 150 | 280 | 450;
export type NotificationBannerDurationMs = 3000 | 4500 | 7000;
export type PomodoroChimeVolume = "low" | "medium" | "high";
export type ShellAnimationStyle = "snappy" | "smooth" | "reduced";
export type WeatherLocationMode = "auto" | "manual";

export interface MonitorInfo {
  id: string;
  name: string;
  width: number;
  height: number;
  x: number;
  y: number;
  scaleFactor: number;
  isPrimary: boolean;
}

export interface ShellCustomizationConfig {
  topPillSize: ShellSizePreset;
  bottomDockSize: ShellSizePreset;
  edgeIndicatorMode: EdgeIndicatorMode;
  autoHidePillInFullscreen: boolean;
  topPillIdleAutoHide: boolean;
  bottomDockIdleAutoHide: boolean;
  cursorEdgePeekEnabled: boolean;
  cursorPeekDelayMs: CursorPeekDelayMs;
  showIdleBattery: boolean;
  notificationExpandEnabled: boolean;
  notificationBannerDurationMs: NotificationBannerDurationMs;
  suppressNativeToasts: boolean;
  hardwareHudEnabled: boolean;
  pomodoroChimeEnabled: boolean;
  pomodoroChimeVolume: PomodoroChimeVolume;
  animationStyle: ShellAnimationStyle;
  weatherLocationMode: WeatherLocationMode;
  weatherManualCity: string;
  targetMonitorId: string;
}

export interface InstalledApp {
  id: string;
  name: string;
  launchPath: string;
  args?: string;
  iconBase64: string | null;
  source: string;
}

export type PowerActionCommand = "lock" | "sleep" | "restart" | "shutdown";

export interface SystemCommandResult {
  kind: string;
  message: string;
}

export interface StartPomodoroEvent {
  minutes: number;
  autoStart: boolean;
}

export interface SwitcherOpenEvent {
  windows: RunningApp[];
  initialIndex: number;
  reverse: boolean;
}

export interface SwitcherStepEvent {
  reverse: boolean;
}

export interface DockVisibilityEvent {
  autoHidden: boolean;
  reason: string | null;
}

export interface EmergencyRestoreEvent {
  message: string;
}

export interface SystemVolumeEvent {
  level: number;
  muted: boolean;
}

export interface SystemBrightnessEvent {
  level: number;
}

export interface DockControlsOpenEvent {
  open: boolean;
}

export type LocationSource = "windows_location" | "ip" | "manual";

export interface AccurateLocation {
  city: string;
  latitude: number;
  longitude: number;
  source: LocationSource;
}

export interface AppUpdateInfo {
  available: boolean;
  currentVersion: string;
  latestVersion: string | null;
  releaseDate: string | null;
  releaseNotes: string | null;
}

export type AppUpdateProgressStage =
  | "downloading"
  | "verifying"
  | "installing"
  | "error";

export interface AppUpdateProgressEvent {
  stage: AppUpdateProgressStage;
  downloadedBytes: number;
  totalBytes: number | null;
  percent: number | null;
  message: string | null;
}

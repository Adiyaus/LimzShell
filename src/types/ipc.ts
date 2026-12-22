import type {
  AccurateLocation,
  AppUpdateProgressEvent,
  ShellCustomizationConfig,
} from "./ipc.generated.ts";

export type {
  AccentColorPreset,
  AccurateLocation,
  AppLaunchStat,
  AppResourceUsage,
  AppUpdateInfo,
  AppUpdateProgressEvent,
  AudioOutputDevice,
  AudioSessionVolume,
  BatteryDevice,
  BatterySourceKind,
  BluetoothDeviceInfo,
  BottomDockLayoutMode,
  CaffeinePreset,
  CaffeineStatus,
  ClipboardItem,
  ClipboardItemKind,
  DockControlsOpenEvent,
  DockRect,
  DockVisibilityEvent,
  DropzoneActionResult,
  DropzoneImageFormat,
  DropzoneResizePreset,
  EdgeIndicatorMode,
  EdgePeekEvent,
  EmergencyRestoreEvent,
  FullscreenEvent,
  FullscreenMode,
  InstalledApp,
  MaximizedDockBehavior,
  MediaState,
  MicrophoneStatus,
  MonitorInfo,
  NotificationSource,
  NotificationsState,
  PomodoroChimeVolume,
  PomodoroPhase,
  PomodoroState,
  PrivacyIndicatorState,
  ProcessUsage,
  QuickControlsState,
  RunningApp,
  ShellAnimationStyle,
  ShellBorderStyle,
  ShellCustomizationConfig,
  ShellNotification,
  ShellShapeProfile,
  ShellSizePreset,
  StartPomodoroEvent,
  StashItem,
  SurfaceThemePreset,
  SwitcherOpenEvent,
  SwitcherStepEvent,
  SystemBrightnessEvent,
  SystemCommandResult,
  SystemStats,
  SystemVolumeEvent,
  TaskbarSettings,
  TopPillLayoutMode,
  WeatherLocationMode,
  WifiNetwork,
  WindowInfo,
  WindowPreview,
  WindowsPinnedApp,
} from "./ipc.generated.ts";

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
  CAFFEINE_STATUS_CHANGED: "caffeine-status-changed",
  MIC_STATUS_CHANGED: "mic-status-changed",
  PRIVACY_STATUS_CHANGED: "privacy-status-changed",
} as const;

export interface PinnedAppConfig {
  id: string;
  appKey: string;
  name: string;
  launchPath: string;
  args?: string;
  iconBase64?: string | null;
}

export type CursorPeekDelayMs = ShellCustomizationConfig["cursorPeekDelayMs"];
export type NotificationBannerDurationMs =
  ShellCustomizationConfig["notificationBannerDurationMs"];
export type PowerActionCommand = "lock" | "sleep" | "restart" | "shutdown";
export type LocationSource = AccurateLocation["source"];
export type AppUpdateProgressStage = AppUpdateProgressEvent["stage"];

import { create } from "zustand";
import type {
  AppUpdateInfo,
  BatteryDevice,
  CaffeineStatus,
  ClipboardItem,
  FullscreenMode,
  MediaState,
  MicrophoneStatus,
  PomodoroPhase,
  PomodoroState,
  PrivacyIndicatorState,
  ShellCustomizationConfig,
  StashItem,
  TaskbarSettings,
} from "@/types/ipc";
import {
  applyShellAppearanceToDocument,
  loadShellCustomizationFromStorage,
  saveShellCustomizationToStorage,
} from "./shellCustomization";

export type ShellTheme = "dark" | "light";
export type TopPillTab = "media" | "pomodoro" | "stash" | "battery" | "notifications";

export const DEFAULT_TASKBAR_SETTINGS: TaskbarSettings = {
  hideTaskbar: true,
  maximizedBehavior: "autohide",
  enableCustomHooks: true,
  suppressNativeToasts: true,
};

export const DEFAULT_MEDIA_STATE: MediaState = {
  hasSession: false,
  isPlaying: false,
  title: "",
  artist: "",
  album: null,
  thumbnailBase64: null,
  positionSecs: 0,
  durationSecs: 0,
  positionMs: 0,
  durationMs: 0,
  canSeek: false,
  sourceApp: null,
};

export const DEFAULT_POMODORO_STATE: PomodoroState = {
  phase: "idle",
  isRunning: false,
  remainingSecs: 25 * 60,
  totalSecs: 25 * 60,
  completedSessions: 0,
};

export const DEFAULT_CAFFEINE_STATUS: CaffeineStatus = {
  active: false,
  preset: "off",
  expiresAtMs: null,
};

export const DEFAULT_MIC_STATUS: MicrophoneStatus = {
  available: false,
  muted: false,
  deviceName: null,
};

export const DEFAULT_PRIVACY_STATUS: PrivacyIndicatorState = {
  micActive: false,
  cameraActive: false,
  micApps: [],
  cameraApps: [],
  micMuted: false,
};

interface ShellState {
  isFullscreenHidden: boolean;
  fullscreenMode: FullscreenMode;
  isAutoHidden: boolean;
  isEdgePeeking: boolean;
  taskbarSettings: TaskbarSettings;
  customization: ShellCustomizationConfig;
  activeTheme: ShellTheme;
  isPillExpanded: boolean;
  activePillTab: TopPillTab;
  media: MediaState;
  pomodoro: PomodoroState;
  stashItems: StashItem[];
  clipboardItems: ClipboardItem[];
  batteryDevices: BatteryDevice[];
  caffeineStatus: CaffeineStatus;
  micStatus: MicrophoneStatus;
  privacyStatus: PrivacyIndicatorState;
  availableUpdate: AppUpdateInfo | null;
  setFullscreenHidden: (hidden: boolean) => void;
  setFullscreenMode: (mode: FullscreenMode) => void;
  setAutoHidden: (hidden: boolean) => void;
  setEdgePeeking: (peeking: boolean) => void;
  setTaskbarSettings: (settings: TaskbarSettings) => void;
  setCustomization: (config: ShellCustomizationConfig) => void;
  setActiveTheme: (theme: ShellTheme) => void;
  setPillExpanded: (expanded: boolean) => void;
  togglePillExpanded: () => void;
  setActivePillTab: (tab: TopPillTab) => void;
  setMedia: (media: MediaState) => void;
  setStashItems: (items: StashItem[]) => void;
  setClipboardItems: (items: ClipboardItem[]) => void;
  setBatteryDevices: (devices: BatteryDevice[]) => void;
  setCaffeineStatus: (status: CaffeineStatus) => void;
  setMicStatus: (status: MicrophoneStatus) => void;
  setPrivacyStatus: (status: PrivacyIndicatorState) => void;
  setAvailableUpdate: (info: AppUpdateInfo | null) => void;
  setPomodoro: (
    updater: PomodoroState | ((prev: PomodoroState) => PomodoroState),
  ) => void;
  setPomodoroPreset: (phase: Exclude<PomodoroPhase, "idle">, minutes: number) => void;
}

const INITIAL_CUSTOMIZATION = loadShellCustomizationFromStorage();
applyShellAppearanceToDocument(INITIAL_CUSTOMIZATION);

export const useShellStore = create<ShellState>((set) => ({
  isFullscreenHidden: false,
  fullscreenMode: "none",
  isAutoHidden: false,
  isEdgePeeking: false,
  taskbarSettings: DEFAULT_TASKBAR_SETTINGS,
  customization: INITIAL_CUSTOMIZATION,
  activeTheme: "dark",
  isPillExpanded: false,
  activePillTab: "media",
  media: DEFAULT_MEDIA_STATE,
  pomodoro: DEFAULT_POMODORO_STATE,
  stashItems: [],
  clipboardItems: [],
  batteryDevices: [],
  caffeineStatus: DEFAULT_CAFFEINE_STATUS,
  micStatus: DEFAULT_MIC_STATUS,
  privacyStatus: DEFAULT_PRIVACY_STATUS,
  availableUpdate: null,
  setFullscreenHidden: (hidden) => set({ isFullscreenHidden: hidden }),
  setFullscreenMode: (fullscreenMode) => set({ fullscreenMode }),
  setAutoHidden: (hidden) => set({ isAutoHidden: hidden }),
  setEdgePeeking: (isEdgePeeking) => set({ isEdgePeeking }),
  setTaskbarSettings: (taskbarSettings) => set({ taskbarSettings }),
  setCustomization: (config) => {
    const normalized = saveShellCustomizationToStorage(config);
    applyShellAppearanceToDocument(normalized);
    set({ customization: normalized });
  },
  setActiveTheme: (theme) => set({ activeTheme: theme }),
  setPillExpanded: (expanded) => set({ isPillExpanded: expanded }),
  togglePillExpanded: () =>
    set((state) => ({ isPillExpanded: !state.isPillExpanded })),
  setActivePillTab: (tab) => set({ activePillTab: tab }),
  setMedia: (media) =>
    set({
      media: !media.hasSession
        ? { ...media, thumbnailBase64: null, positionMs: 0, durationMs: 0, canSeek: false }
        : media.durationMs > 0 && media.positionMs > media.durationMs
          ? { ...media, positionMs: media.durationMs }
          : media,
    }),
  setStashItems: (stashItems) => set({ stashItems }),
  setClipboardItems: (clipboardItems) => set({ clipboardItems }),
  setBatteryDevices: (batteryDevices) => set({ batteryDevices }),
  setCaffeineStatus: (caffeineStatus) => set({ caffeineStatus }),
  setMicStatus: (micStatus) => set({ micStatus }),
  setPrivacyStatus: (privacyStatus) => set({ privacyStatus }),
  setAvailableUpdate: (availableUpdate) => set({ availableUpdate }),
  setPomodoro: (updater) =>
    set((state) => ({
      pomodoro:
        typeof updater === "function" ? updater(state.pomodoro) : updater,
    })),
  setPomodoroPreset: (phase, minutes) => {
    const secs = Math.max(1, Math.round(minutes)) * 60;
    set((state) => ({
      pomodoro: {
        ...state.pomodoro,
        phase,
        isRunning: false,
        remainingSecs: secs,
        totalSecs: secs,
      },
    }));
  },
}));

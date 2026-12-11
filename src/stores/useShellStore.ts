import { create } from "zustand";
import type { MediaState, PomodoroPhase, PomodoroState } from "@/types/ipc";

export type ShellTheme = "dark" | "light";
export type TopPillTab = "media" | "pomodoro";

export const DEFAULT_MEDIA_STATE: MediaState = {
  hasSession: false,
  isPlaying: false,
  title: "",
  artist: "",
  album: null,
  thumbnailBase64: null,
  positionSecs: 0,
  durationSecs: 0,
  sourceApp: null,
};

export const DEFAULT_POMODORO_STATE: PomodoroState = {
  phase: "idle",
  isRunning: false,
  remainingSecs: 25 * 60,
  totalSecs: 25 * 60,
  completedSessions: 0,
};

interface ShellState {
  isFullscreenHidden: boolean;
  activeTheme: ShellTheme;
  isPillExpanded: boolean;
  activePillTab: TopPillTab;
  media: MediaState;
  pomodoro: PomodoroState;
  setFullscreenHidden: (hidden: boolean) => void;
  setActiveTheme: (theme: ShellTheme) => void;
  setPillExpanded: (expanded: boolean) => void;
  togglePillExpanded: () => void;
  setActivePillTab: (tab: TopPillTab) => void;
  setMedia: (media: MediaState) => void;
  setPomodoro: (
    updater: PomodoroState | ((prev: PomodoroState) => PomodoroState),
  ) => void;
  setPomodoroPreset: (phase: Exclude<PomodoroPhase, "idle">, minutes: number) => void;
}

export const useShellStore = create<ShellState>((set) => ({
  isFullscreenHidden: false,
  activeTheme: "dark",
  isPillExpanded: false,
  activePillTab: "media",
  media: DEFAULT_MEDIA_STATE,
  pomodoro: DEFAULT_POMODORO_STATE,
  setFullscreenHidden: (hidden) => set({ isFullscreenHidden: hidden }),
  setActiveTheme: (theme) => set({ activeTheme: theme }),
  setPillExpanded: (expanded) => set({ isPillExpanded: expanded }),
  togglePillExpanded: () =>
    set((state) => ({ isPillExpanded: !state.isPillExpanded })),
  setActivePillTab: (tab) => set({ activePillTab: tab }),
  setMedia: (media) => set({ media }),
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

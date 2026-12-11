import { create } from "zustand";

export type ShellTheme = "dark" | "light";

interface ShellState {
  isFullscreenHidden: boolean;
  activeTheme: ShellTheme;
  isPillExpanded: boolean;
  setFullscreenHidden: (hidden: boolean) => void;
  setActiveTheme: (theme: ShellTheme) => void;
  setPillExpanded: (expanded: boolean) => void;
  togglePillExpanded: () => void;
}

export const useShellStore = create<ShellState>((set) => ({
  isFullscreenHidden: false,
  activeTheme: "dark",
  isPillExpanded: false,
  setFullscreenHidden: (hidden) => set({ isFullscreenHidden: hidden }),
  setActiveTheme: (theme) => set({ activeTheme: theme }),
  setPillExpanded: (expanded) => set({ isPillExpanded: expanded }),
  togglePillExpanded: () =>
    set((state) => ({ isPillExpanded: !state.isPillExpanded })),
}));

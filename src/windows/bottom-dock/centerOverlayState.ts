export type CenterOverlayMode = "search" | "switcher" | null;

export type CenterOverlayEvent =
  | "search-open"
  | "search-close"
  | "switcher-open"
  | "switcher-commit"
  | "switcher-cancel";

export interface OverlayTransitionResult {
  nextMode: CenterOverlayMode;
  accepted: boolean;
  shouldResetSwitcher: boolean;
  shouldResetAutoHidden: boolean;
}

export type OverlayBlurCommand =
  | "hide-search"
  | "hide-switcher"
  | "close-all"
  | "ignore";

export interface OverlayBlurParams {
  mode: CenterOverlayMode;
  nowMs: number;
  searchOpenedAtMs: number;
  switcherOpenedAtMs: number;
  searchGraceMs: number;
  switcherGraceMs: number;
}

/** Resolves Search/Switcher overlay mode transitions while enforcing fullscreen and mode-ownership guards. */
export function resolveOverlayEventTransition(
  currentMode: CenterOverlayMode,
  isFullscreenHidden: boolean,
  event: CenterOverlayEvent,
): OverlayTransitionResult {
  switch (event) {
    case "search-open":
      if (isFullscreenHidden) {
        return {
          nextMode: currentMode,
          accepted: false,
          shouldResetSwitcher: false,
          shouldResetAutoHidden: false,
        };
      }
      return {
        nextMode: "search",
        accepted: true,
        shouldResetSwitcher: true,
        shouldResetAutoHidden: true,
      };
    case "search-close":
      if (currentMode !== "search") {
        return {
          nextMode: currentMode,
          accepted: false,
          shouldResetSwitcher: false,
          shouldResetAutoHidden: false,
        };
      }
      return {
        nextMode: null,
        accepted: true,
        shouldResetSwitcher: false,
        shouldResetAutoHidden: false,
      };
    case "switcher-open":
      if (isFullscreenHidden) {
        return {
          nextMode: currentMode,
          accepted: false,
          shouldResetSwitcher: false,
          shouldResetAutoHidden: false,
        };
      }
      return {
        nextMode: "switcher",
        accepted: true,
        shouldResetSwitcher: false,
        shouldResetAutoHidden: true,
      };
    case "switcher-commit":
    case "switcher-cancel":
      if (currentMode !== "switcher") {
        return {
          nextMode: currentMode,
          accepted: false,
          shouldResetSwitcher: false,
          shouldResetAutoHidden: false,
        };
      }
      return {
        nextMode: null,
        accepted: true,
        shouldResetSwitcher: true,
        shouldResetAutoHidden: false,
      };
  }
}

/** Clamps a backend-provided initial switcher index safely into `[0, length - 1]`. */
export function clampSwitcherIndex(index: number, length: number): number {
  if (length <= 0 || !Number.isFinite(index)) {
    return 0;
  }
  return Math.max(0, Math.min(Math.trunc(index), length - 1));
}

/** Determines whether a window blur event should dismiss Search, Switcher, or idle side islands. */
export function resolveOverlayBlurCommand({
  mode,
  nowMs,
  searchOpenedAtMs,
  switcherOpenedAtMs,
  searchGraceMs,
  switcherGraceMs,
}: OverlayBlurParams): OverlayBlurCommand {
  if (mode === "search") {
    return nowMs - searchOpenedAtMs >= searchGraceMs ? "hide-search" : "ignore";
  }
  if (mode === "switcher") {
    return nowMs - switcherOpenedAtMs >= switcherGraceMs
      ? "hide-switcher"
      : "ignore";
  }
  return "close-all";
}

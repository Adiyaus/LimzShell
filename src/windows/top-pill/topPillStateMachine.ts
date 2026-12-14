import type { PomodoroPhase, ShellNotification } from "../../types/ipc.ts";

export const INCOMING_NOTIFICATION_DURATION_MS = 4200;
export const HARDWARE_HUD_DURATION_MS = 1500;
export const SYSTEM_TOAST_DURATION_MS = 3500;

export const TOP_PILL_EXPANDED_WIDTH = 438;
export const TOP_PILL_EXPANDED_MIN_HEIGHT = 186;
export const TOP_PILL_EXPANDED_MAX_HEIGHT = 264;
export const TOP_PILL_POMODORO_ALERT_WIDTH = 344;
export const TOP_PILL_POMODORO_ALERT_HEIGHT = 86;
export const TOP_PILL_INCOMING_NOTIF_WIDTH = 368;
export const TOP_PILL_INCOMING_NOTIF_MIN_HEIGHT = 84;
export const TOP_PILL_INCOMING_NOTIF_MAX_HEIGHT = 128;
export const TOP_PILL_SYSTEM_TOAST_WIDTH = 324;
export const TOP_PILL_SYSTEM_TOAST_MIN_HEIGHT = 84;
export const TOP_PILL_SYSTEM_TOAST_MAX_HEIGHT = 110;
export const TOP_PILL_HUD_WIDTH = 268;
export const TOP_PILL_HUD_HEIGHT = 44;
export const TOP_PILL_DROP_ZONE_WIDTH = 316;
export const TOP_PILL_DROP_ZONE_HEIGHT = 88;
export const TOP_PILL_IDLE_HEIGHT = 36;

export interface PillToastPayload {
  kind: "bt-connected" | "low-battery" | "emergency-restore" | "pomodoro";
  title: string;
  subtitle: string;
  percentage?: number;
  badgeText?: string;
}

export interface PomodoroAlertState {
  finishedPhase: Exclude<PomodoroPhase, "idle">;
  completedSessions: number;
  triggeredAtMs: number;
}

export interface HardwareHudState {
  kind: "volume" | "brightness";
  level: number;
  muted: boolean;
  seq: number;
}

export type TopPillResolvedMode =
  | "dragDrop"
  | "manualExpanded"
  | "pomodoroAlert"
  | "incomingNotification"
  | "systemToast"
  | "hardwareHud"
  | "idle";

export interface TopPillMachineState {
  isDragHovering: boolean;
  manualExpanded: boolean;
  pomodoroAlert: PomodoroAlertState | null;
  incomingNotification: ShellNotification | null;
  systemToast: PillToastPayload | null;
  hardwareHud: HardwareHudState | null;
}

export const INITIAL_TOP_PILL_MACHINE_STATE: TopPillMachineState = {
  isDragHovering: false,
  manualExpanded: false,
  pomodoroAlert: null,
  incomingNotification: null,
  systemToast: null,
  hardwareHud: null,
};

export type TopPillMachineAction =
  | { type: "SET_DRAG_HOVERING"; hovering: boolean }
  | { type: "OPEN_MANUAL" }
  | { type: "CLOSE_MANUAL" }
  | { type: "TRIGGER_POMODORO_ALERT"; alert: PomodoroAlertState }
  | { type: "RESOLVE_POMODORO_ALERT" }
  | {
      type: "RECEIVE_INCOMING_NOTIFICATION";
      notification: ShellNotification;
      pillDndEnabled: boolean;
    }
  | { type: "DISMISS_INCOMING_NOTIFICATION"; id?: string }
  | {
      type: "RECEIVE_SYSTEM_TOAST";
      toast: PillToastPayload;
      pillDndEnabled: boolean;
    }
  | { type: "EXPIRE_SYSTEM_TOAST" }
  | {
      type: "RECEIVE_HARDWARE_HUD";
      hud: HardwareHudState;
      dockControlsOpen: boolean;
    }
  | { type: "EXPIRE_HARDWARE_HUD"; seq?: number }
  | { type: "FULLSCREEN_HIDDEN" };

/**
 * Resolves the highest-priority visible Top Pill mode without collisions:
 * 0. Drag-in file hover
 * 1. ManualExpanded (user-opened tabs)
 * 2. PomodoroAlert (persistent until Start Break/Start Focus or Dismiss)
 * 3. IncomingNotification (4.2s banner) / SystemToast (3.5s live alert)
 * 4. HardwareHud (1.5s volume/brightness bar)
 * 5. Idle
 */
export function resolveTopPillMode(state: TopPillMachineState): TopPillResolvedMode {
  if (state.isDragHovering) return "dragDrop";
  if (state.manualExpanded) return "manualExpanded";
  if (state.pomodoroAlert !== null) return "pomodoroAlert";
  if (state.incomingNotification !== null) return "incomingNotification";
  if (state.systemToast !== null) return "systemToast";
  if (state.hardwareHud !== null) return "hardwareHud";
  return "idle";
}

export function reduceTopPillState(
  state: TopPillMachineState,
  action: TopPillMachineAction,
): TopPillMachineState {
  switch (action.type) {
    case "SET_DRAG_HOVERING":
      return state.isDragHovering === action.hovering
        ? state
        : { ...state, isDragHovering: action.hovering };

    case "OPEN_MANUAL":
      return {
        ...state,
        manualExpanded: true,
        incomingNotification: null,
        systemToast: null,
        hardwareHud: null,
      };

    case "CLOSE_MANUAL":
      return state.manualExpanded ? { ...state, manualExpanded: false } : state;

    case "TRIGGER_POMODORO_ALERT":
      return {
        ...state,
        pomodoroAlert: action.alert,
        incomingNotification: null,
        systemToast: null,
        hardwareHud: null,
      };

    case "RESOLVE_POMODORO_ALERT":
      return state.pomodoroAlert === null ? state : { ...state, pomodoroAlert: null };

    case "RECEIVE_INCOMING_NOTIFICATION": {
      if (action.pillDndEnabled) {
        return state;
      }
      // Never disturb ManualExpanded or PomodoroAlert; notification stays in store/unread badge.
      if (state.manualExpanded || state.pomodoroAlert !== null) {
        return state;
      }
      return {
        ...state,
        incomingNotification: action.notification,
        hardwareHud: null,
      };
    }

    case "DISMISS_INCOMING_NOTIFICATION": {
      if (!state.incomingNotification) return state;
      if (action.id && state.incomingNotification.id !== action.id) {
        return state;
      }
      return { ...state, incomingNotification: null };
    }

    case "RECEIVE_SYSTEM_TOAST": {
      if (action.pillDndEnabled && action.toast.kind !== "emergency-restore") {
        return state;
      }
      if (action.toast.kind === "emergency-restore") {
        return {
          ...state,
          manualExpanded: false,
          pomodoroAlert: null,
          incomingNotification: null,
          hardwareHud: null,
          systemToast: action.toast,
        };
      }
      if (
        state.manualExpanded ||
        state.pomodoroAlert !== null ||
        state.incomingNotification !== null
      ) {
        return state;
      }
      return {
        ...state,
        systemToast: action.toast,
        hardwareHud: null,
      };
    }

    case "EXPIRE_SYSTEM_TOAST":
      return state.systemToast === null ? state : { ...state, systemToast: null };

    case "RECEIVE_HARDWARE_HUD": {
      if (action.dockControlsOpen) {
        return state;
      }
      // Never overwrite ManualExpanded, PomodoroAlert, or higher-priority notification banners.
      if (
        state.manualExpanded ||
        state.pomodoroAlert !== null ||
        state.incomingNotification !== null ||
        state.systemToast !== null
      ) {
        return state;
      }
      return {
        ...state,
        hardwareHud: {
          ...action.hud,
          level: Math.max(0, Math.min(100, Math.round(action.hud.level))),
        },
      };
    }

    case "EXPIRE_HARDWARE_HUD": {
      if (!state.hardwareHud) return state;
      if (action.seq !== undefined && state.hardwareHud.seq !== action.seq) {
        return state;
      }
      return { ...state, hardwareHud: null };
    }

    case "FULLSCREEN_HIDDEN":
      return {
        ...state,
        isDragHovering: false,
        manualExpanded: false,
        hardwareHud: null,
      };
  }
}

export function shouldAutoOpenOnIdleHover(mode: TopPillResolvedMode): boolean {
  return mode === "idle";
}

function clampNumericHeight(raw: number, min: number, max: number, fallback: number): number {
  if (!Number.isFinite(raw) || raw <= 0) return fallback;
  return Math.max(min, Math.min(max, Math.ceil(raw)));
}

export function computeTopPillMorphMetrics(params: {
  mode: TopPillResolvedMode;
  idleWidth: number;
  measuredExpandedHeight: number;
  measuredNotifHeight: number;
  measuredToastHeight: number;
}): { width: number; height: number; borderRadius: number } {
  switch (params.mode) {
    case "dragDrop":
      return {
        width: TOP_PILL_DROP_ZONE_WIDTH,
        height: TOP_PILL_DROP_ZONE_HEIGHT,
        borderRadius: 24,
      };
    case "manualExpanded":
      return {
        width: TOP_PILL_EXPANDED_WIDTH,
        height: clampNumericHeight(
          params.measuredExpandedHeight,
          TOP_PILL_EXPANDED_MIN_HEIGHT,
          TOP_PILL_EXPANDED_MAX_HEIGHT,
          212,
        ),
        borderRadius: 28,
      };
    case "pomodoroAlert":
      return {
        width: TOP_PILL_POMODORO_ALERT_WIDTH,
        height: TOP_PILL_POMODORO_ALERT_HEIGHT,
        borderRadius: 24,
      };
    case "incomingNotification":
      return {
        width: TOP_PILL_INCOMING_NOTIF_WIDTH,
        height: clampNumericHeight(
          params.measuredNotifHeight,
          TOP_PILL_INCOMING_NOTIF_MIN_HEIGHT,
          TOP_PILL_INCOMING_NOTIF_MAX_HEIGHT,
          92,
        ),
        borderRadius: 24,
      };
    case "systemToast":
      return {
        width: TOP_PILL_SYSTEM_TOAST_WIDTH,
        height: clampNumericHeight(
          params.measuredToastHeight,
          TOP_PILL_SYSTEM_TOAST_MIN_HEIGHT,
          TOP_PILL_SYSTEM_TOAST_MAX_HEIGHT,
          86,
        ),
        borderRadius: 22,
      };
    case "hardwareHud":
      return {
        width: TOP_PILL_HUD_WIDTH,
        height: TOP_PILL_HUD_HEIGHT,
        borderRadius: 22,
      };
    case "idle":
      return {
        width: Number.isFinite(params.idleWidth) && params.idleWidth > 0 ? Math.ceil(params.idleWidth) : 200,
        height: TOP_PILL_IDLE_HEIGHT,
        borderRadius: 18,
      };
  }
}

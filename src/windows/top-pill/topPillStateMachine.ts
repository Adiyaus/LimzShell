import type {
  PomodoroPhase,
  ShellNotification,
  ShellShapeProfile,
  ShellSizePreset,
  TopPillLayoutMode,
} from "../../types/ipc.ts";
import { resolveShapeBorderRadius } from "../../stores/shellCustomization.ts";

export const TOP_PILL_CANVAS_MAX_WIDTH = 476;
export const TOP_PILL_CANVAS_MAX_HEIGHT = 276;
export const TOP_PILL_NOTCH_WING_WIDTH = 20;
export const TOP_PILL_NOTCH_WING_HEIGHT = 16;
export const TOP_PILL_NOTCH_IDLE_EXTRA_CHROME = 8;

export const INCOMING_NOTIFICATION_DURATION_MS = 4500;
export const HARDWARE_HUD_DURATION_MS = 1500;
export const SYSTEM_TOAST_DURATION_MS = 3500;

export const TOP_PILL_EXPANDED_WIDTH = 454;
export const TOP_PILL_EXPANDED_MIN_HEIGHT = 210;
export const TOP_PILL_EXPANDED_MAX_HEIGHT = 264;
export const TOP_PILL_POMODORO_ALERT_WIDTH = 382;
export const TOP_PILL_POMODORO_ALERT_HEIGHT = 92;
export const TOP_PILL_INCOMING_NOTIF_WIDTH = 404;
export const TOP_PILL_INCOMING_NOTIF_MIN_HEIGHT = 92;
export const TOP_PILL_INCOMING_NOTIF_MAX_HEIGHT = 142;
export const TOP_PILL_SYSTEM_TOAST_WIDTH = 360;
export const TOP_PILL_SYSTEM_TOAST_MIN_HEIGHT = 92;
export const TOP_PILL_SYSTEM_TOAST_MAX_HEIGHT = 128;
export const TOP_PILL_HUD_WIDTH = 304;
export const TOP_PILL_HUD_HEIGHT = 48;
export const TOP_PILL_DROP_ZONE_WIDTH = 348;
export const TOP_PILL_DROP_ZONE_HEIGHT = 96;
export const TOP_PILL_IDLE_HEIGHT = 34;

export interface TopPillSizeMetrics {
  readonly idleHeight: number;
  readonly idleRadius: number;
  readonly standardIdleMinWidth: number;
  readonly exclusivePomodoroMinWidth: number;
  readonly maxIdleWidth: number;
  readonly idleHorizontalChrome: number;
  readonly expandedWidth: number;
  readonly expandedMinHeight: number;
  readonly expandedMaxHeight: number;
  readonly expandedFallbackHeight: number;
  readonly expandedRadius: number;
  readonly pomodoroAlertWidth: number;
  readonly pomodoroAlertHeight: number;
  readonly pomodoroAlertRadius: number;
  readonly incomingNotifWidth: number;
  readonly incomingNotifMinHeight: number;
  readonly incomingNotifMaxHeight: number;
  readonly incomingNotifFallbackHeight: number;
  readonly incomingNotifRadius: number;
  readonly systemToastWidth: number;
  readonly systemToastMinHeight: number;
  readonly systemToastMaxHeight: number;
  readonly systemToastFallbackHeight: number;
  readonly systemToastRadius: number;
  readonly hudWidth: number;
  readonly hudHeight: number;
  readonly hudRadius: number;
  readonly dropZoneWidth: number;
  readonly dropZoneHeight: number;
  readonly dropZoneRadius: number;
}

const TOP_PILL_SIZE_PRESETS: Record<ShellSizePreset, TopPillSizeMetrics> = {
  compact: {
    idleHeight: 28,
    idleRadius: 14,
    standardIdleMinWidth: 164,
    exclusivePomodoroMinWidth: 118,
    maxIdleWidth: 428,
    idleHorizontalChrome: 20,
    expandedWidth: 432,
    expandedMinHeight: 196,
    expandedMaxHeight: 256,
    expandedFallbackHeight: 222,
    expandedRadius: 24,
    pomodoroAlertWidth: 348,
    pomodoroAlertHeight: 84,
    pomodoroAlertRadius: 22,
    incomingNotifWidth: 368,
    incomingNotifMinHeight: 84,
    incomingNotifMaxHeight: 132,
    incomingNotifFallbackHeight: 96,
    incomingNotifRadius: 22,
    systemToastWidth: 332,
    systemToastMinHeight: 84,
    systemToastMaxHeight: 118,
    systemToastFallbackHeight: 90,
    systemToastRadius: 20,
    hudWidth: 276,
    hudHeight: 42,
    hudRadius: 21,
    dropZoneWidth: 320,
    dropZoneHeight: 88,
    dropZoneRadius: 22,
  },
  default: {
    idleHeight: TOP_PILL_IDLE_HEIGHT,
    idleRadius: 17,
    standardIdleMinWidth: 186,
    exclusivePomodoroMinWidth: 132,
    maxIdleWidth: 452,
    idleHorizontalChrome: 24,
    expandedWidth: TOP_PILL_EXPANDED_WIDTH,
    expandedMinHeight: TOP_PILL_EXPANDED_MIN_HEIGHT,
    expandedMaxHeight: TOP_PILL_EXPANDED_MAX_HEIGHT,
    expandedFallbackHeight: 236,
    expandedRadius: 28,
    pomodoroAlertWidth: TOP_PILL_POMODORO_ALERT_WIDTH,
    pomodoroAlertHeight: TOP_PILL_POMODORO_ALERT_HEIGHT,
    pomodoroAlertRadius: 24,
    incomingNotifWidth: TOP_PILL_INCOMING_NOTIF_WIDTH,
    incomingNotifMinHeight: TOP_PILL_INCOMING_NOTIF_MIN_HEIGHT,
    incomingNotifMaxHeight: TOP_PILL_INCOMING_NOTIF_MAX_HEIGHT,
    incomingNotifFallbackHeight: 106,
    incomingNotifRadius: 24,
    systemToastWidth: TOP_PILL_SYSTEM_TOAST_WIDTH,
    systemToastMinHeight: TOP_PILL_SYSTEM_TOAST_MIN_HEIGHT,
    systemToastMaxHeight: TOP_PILL_SYSTEM_TOAST_MAX_HEIGHT,
    systemToastFallbackHeight: 100,
    systemToastRadius: 22,
    hudWidth: TOP_PILL_HUD_WIDTH,
    hudHeight: TOP_PILL_HUD_HEIGHT,
    hudRadius: 24,
    dropZoneWidth: TOP_PILL_DROP_ZONE_WIDTH,
    dropZoneHeight: TOP_PILL_DROP_ZONE_HEIGHT,
    dropZoneRadius: 24,
  },
  large: {
    idleHeight: 40,
    idleRadius: 20,
    standardIdleMinWidth: 210,
    exclusivePomodoroMinWidth: 148,
    maxIdleWidth: 464,
    idleHorizontalChrome: 28,
    expandedWidth: 466,
    expandedMinHeight: 222,
    expandedMaxHeight: 266,
    expandedFallbackHeight: 246,
    expandedRadius: 30,
    pomodoroAlertWidth: 404,
    pomodoroAlertHeight: 98,
    pomodoroAlertRadius: 26,
    incomingNotifWidth: 428,
    incomingNotifMinHeight: 98,
    incomingNotifMaxHeight: 150,
    incomingNotifFallbackHeight: 114,
    incomingNotifRadius: 26,
    systemToastWidth: 384,
    systemToastMinHeight: 96,
    systemToastMaxHeight: 134,
    systemToastFallbackHeight: 106,
    systemToastRadius: 24,
    hudWidth: 328,
    hudHeight: 52,
    hudRadius: 26,
    dropZoneWidth: 370,
    dropZoneHeight: 102,
    dropZoneRadius: 26,
  },
};

export function getTopPillSizeMetrics(
  preset: ShellSizePreset = "default",
  scalePercent = 100,
): TopPillSizeMetrics {
  const base = TOP_PILL_SIZE_PRESETS[preset] ?? TOP_PILL_SIZE_PRESETS.default;
  const clampedScale = Math.max(
    75,
    Math.min(115, Number.isFinite(scalePercent) ? scalePercent : 100),
  );
  if (clampedScale === 100) {
    return base;
  }
  const factor = clampedScale / 100;
  const idleHeight = Math.max(24, Math.round(base.idleHeight * factor));
  return {
    ...base,
    idleHeight,
    idleRadius: Math.round(idleHeight / 2),
    standardIdleMinWidth: Math.min(
      base.maxIdleWidth,
      Math.round(base.standardIdleMinWidth * factor),
    ),
    exclusivePomodoroMinWidth: Math.min(
      base.maxIdleWidth,
      Math.round(base.exclusivePomodoroMinWidth * factor),
    ),
    idleHorizontalChrome: Math.max(16, Math.round(base.idleHorizontalChrome * factor)),
  };
}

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
  kind: "volume" | "brightness" | "mic";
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
      notificationExpandEnabled?: boolean;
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
      hardwareHudEnabled?: boolean;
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
      if (action.pillDndEnabled || action.notificationExpandEnabled === false) {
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
      if (
        action.hardwareHudEnabled === false ||
        (action.dockControlsOpen && action.hud.kind !== "mic")
      ) {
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

export interface TopPillMorphMetrics {
  width: number;
  height: number;
  borderRadius: number;
  borderTopLeftRadius: number;
  borderTopRightRadius: number;
  borderBottomLeftRadius: number;
  borderBottomRightRadius: number;
}

export function computeTopPillMorphMetrics(params: {
  mode: TopPillResolvedMode;
  idleWidth: number;
  measuredExpandedHeight: number;
  measuredNotifHeight: number;
  measuredToastHeight: number;
  sizePreset?: ShellSizePreset;
  scalePercent?: number;
  shapeProfile?: ShellShapeProfile;
  layoutMode?: TopPillLayoutMode;
  forcedIdleHeightPx?: number;
}): TopPillMorphMetrics {
  const preset = getTopPillSizeMetrics(
    params.sizePreset ?? "default",
    params.scalePercent ?? 100,
  );
  const shape = params.shapeProfile ?? "pill";
  const isNotch = params.layoutMode === "notch";
  const maxWidth = isNotch
    ? TOP_PILL_CANVAS_MAX_WIDTH - TOP_PILL_NOTCH_WING_WIDTH * 2
    : TOP_PILL_CANVAS_MAX_WIDTH;

  const finish = (
    rawWidth: number,
    height: number,
    borderRadius: number,
  ): TopPillMorphMetrics => {
    const width = Math.min(maxWidth, rawWidth);
    const bottomRadius = isNotch
      ? Math.min(borderRadius, Math.max(0, height - TOP_PILL_NOTCH_WING_HEIGHT))
      : borderRadius;
    return {
      width,
      height,
      borderRadius: bottomRadius,
      borderTopLeftRadius: isNotch ? 0 : borderRadius,
      borderTopRightRadius: isNotch ? 0 : borderRadius,
      borderBottomLeftRadius: bottomRadius,
      borderBottomRightRadius: bottomRadius,
    };
  };

  switch (params.mode) {
    case "dragDrop":
      return finish(
        preset.dropZoneWidth,
        preset.dropZoneHeight,
        resolveShapeBorderRadius(shape, preset.dropZoneRadius, "panel"),
      );
    case "manualExpanded":
      return finish(
        preset.expandedWidth,
        clampNumericHeight(
          params.measuredExpandedHeight,
          preset.expandedMinHeight,
          preset.expandedMaxHeight,
          preset.expandedFallbackHeight,
        ),
        resolveShapeBorderRadius(shape, preset.expandedRadius, "panel"),
      );
    case "pomodoroAlert":
      return finish(
        preset.pomodoroAlertWidth,
        preset.pomodoroAlertHeight,
        resolveShapeBorderRadius(shape, preset.pomodoroAlertRadius, "panel"),
      );
    case "incomingNotification":
      return finish(
        preset.incomingNotifWidth,
        clampNumericHeight(
          params.measuredNotifHeight,
          preset.incomingNotifMinHeight,
          preset.incomingNotifMaxHeight,
          preset.incomingNotifFallbackHeight,
        ),
        resolveShapeBorderRadius(shape, preset.incomingNotifRadius, "panel"),
      );
    case "systemToast":
      return finish(
        preset.systemToastWidth,
        clampNumericHeight(
          params.measuredToastHeight,
          preset.systemToastMinHeight,
          preset.systemToastMaxHeight,
          preset.systemToastFallbackHeight,
        ),
        resolveShapeBorderRadius(shape, preset.systemToastRadius, "panel"),
      );
    case "hardwareHud":
      return finish(
        preset.hudWidth,
        preset.hudHeight,
        resolveShapeBorderRadius(shape, preset.hudRadius, "pill"),
      );
    case "idle": {
      const hasForcedHeight =
        params.forcedIdleHeightPx !== undefined &&
        Number.isFinite(params.forcedIdleHeightPx) &&
        params.forcedIdleHeightPx > 0;
      const idleH = hasForcedHeight
        ? Math.max(24, Math.round(params.forcedIdleHeightPx!))
        : preset.idleHeight;
      const idleR = hasForcedHeight ? Math.round(idleH / 2) : preset.idleRadius;
      return finish(
        Number.isFinite(params.idleWidth) && params.idleWidth > 0
          ? Math.min(preset.maxIdleWidth, Math.ceil(params.idleWidth))
          : preset.standardIdleMinWidth + 12,
        idleH,
        resolveShapeBorderRadius(shape, idleR, "pill"),
      );
    }
  }
}

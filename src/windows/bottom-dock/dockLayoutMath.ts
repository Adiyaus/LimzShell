import { resolveShapeBorderRadius } from "../../stores/shellCustomization.ts";
import type {
  BottomDockLayoutMode,
  DockRect,
  EdgeIndicatorMode,
  FullscreenMode,
  ShellShapeProfile,
  ShellSizePreset,
} from "../../types/ipc.ts";

export const BOTTOM_DOCK_CANVAS_MAX_WIDTH = 1380;
export const BOTTOM_DOCK_CANVAS_MAX_HEIGHT = 560;
export const BOTTOM_DOCK_ATTACHED_WING_WIDTH = 18;
export const BOTTOM_DOCK_ATTACHED_WING_HEIGHT = 16;

export function shouldRenderAttachedDockWings(layoutMode: BottomDockLayoutMode): boolean {
  return layoutMode === "attached-island";
}

export function computeTopSplitAppsMaxWidth(params: {
  viewportWidth: number;
  leftIslandWidth: number;
  pillWidth: number;
  rightIslandWidth: number;
  rowGapPx: number;
  edgePadPx?: number;
}): number {
  const safeViewport = Number.isFinite(params.viewportWidth) ? params.viewportWidth : 1380;
  const safeLeft = Number.isFinite(params.leftIslandWidth)
    ? Math.max(0, params.leftIslandWidth)
    : 176;
  const safePill = Number.isFinite(params.pillWidth) ? Math.max(120, params.pillWidth) : 220;
  const safeRight = Number.isFinite(params.rightIslandWidth)
    ? Math.max(0, params.rightIslandWidth)
    : 182;
  const safeGap = Number.isFinite(params.rowGapPx) ? Math.max(4, params.rowGapPx) : 8;
  const edgePad = Number.isFinite(params.edgePadPx) ? Math.max(0, params.edgePadPx!) : 12;
  return Math.max(
    0,
    Math.floor(safeViewport - safeLeft - safePill - safeRight - safeGap * 3 - edgePad * 2),
  );
}

export function computeBottomDockMaxCenterWidth(params: {
  viewportWidth: number;
  leftReserveWidth: number;
  rightReserveWidth: number;
  layoutMode: BottomDockLayoutMode;
}): number {
  const wingReserve = shouldRenderAttachedDockWings(params.layoutMode)
    ? BOTTOM_DOCK_ATTACHED_WING_WIDTH * 6
    : 0;
  return Math.max(
    480,
    Math.min(
      1040,
      params.viewportWidth - params.leftReserveWidth - params.rightReserveWidth - 56 - wingReserve,
    ),
  );
}

export type CenterIslandMode = "idle" | "preview" | "search" | "switcher";

export function computeBottomDockVisibility(params: {
  fullscreenHidden: boolean;
  fullscreenMode: FullscreenMode;
  autoHidden: boolean;
  edgePeeking: boolean;
  alertPeekOnly?: boolean;
  overlayOpen?: boolean;
  edgeIndicatorMode?: EdgeIndicatorMode;
}): {
  isExclusiveGame: boolean;
  isDockVisible: boolean;
  isAlertPeekOnly: boolean;
  showEdgeIndicator: boolean;
} {
  const isExclusiveGame = params.fullscreenMode === "exclusiveGame";
  if (isExclusiveGame) {
    return {
      isExclusiveGame: true,
      isDockVisible: false,
      isAlertPeekOnly: false,
      showEdgeIndicator: false,
    };
  }
  const isBorderlessFullscreen =
    params.fullscreenHidden || params.fullscreenMode === "borderlessOrVideo";
  const hidden = isBorderlessFullscreen || params.autoHidden;
  const isDockVisible = !hidden || params.edgePeeking || Boolean(params.overlayOpen);
  const isAlertPeekOnly = Boolean(
    params.alertPeekOnly && params.edgePeeking && hidden && !params.overlayOpen,
  );
  const indicatorMode = params.edgeIndicatorMode ?? "always";
  const indicatorAllowed =
    indicatorMode === "always" ||
    (indicatorMode === "maximize-only" && params.autoHidden && !isBorderlessFullscreen);
  const showEdgeIndicator =
    hidden && !params.edgePeeking && !params.overlayOpen && indicatorAllowed;
  return {
    isExclusiveGame: false,
    isDockVisible,
    isAlertPeekOnly,
    showEdgeIndicator,
  };
}

export const ISLAND_IDLE_HEIGHT = 50;
export const ISLAND_IDLE_RADIUS = 25;
export const ISLAND_EXPANDED_RADIUS = 20;

export interface BottomDockSizeMetrics {
  readonly islandIdleHeight: number;
  readonly islandIdleRadius: number;
  readonly islandExpandedRadius: number;
  readonly dockButtonSizePx: number;
  readonly dockIconSizePx: number;
  readonly dockGapPx: number;
  readonly dockPadXPx: number;
  readonly sidePillHeightPx: number;
  readonly sideGearSizePx: number;
  readonly sideBarPadXPx: number;
  readonly sideTextPx: number;
  readonly islandRowGapPx: number;
}

const BOTTOM_DOCK_SIZE_PRESETS: Record<ShellSizePreset, BottomDockSizeMetrics> = {
  compact: {
    islandIdleHeight: 44,
    islandIdleRadius: 22,
    islandExpandedRadius: 18,
    dockButtonSizePx: 32,
    dockIconSizePx: 22,
    dockGapPx: 4,
    dockPadXPx: 8,
    sidePillHeightPx: 30,
    sideGearSizePx: 30,
    sideBarPadXPx: 6,
    sideTextPx: 11,
    islandRowGapPx: 10,
  },
  default: {
    islandIdleHeight: ISLAND_IDLE_HEIGHT,
    islandIdleRadius: ISLAND_IDLE_RADIUS,
    islandExpandedRadius: ISLAND_EXPANDED_RADIUS,
    dockButtonSizePx: 36,
    dockIconSizePx: 25,
    dockGapPx: 5,
    dockPadXPx: 10,
    sidePillHeightPx: 34,
    sideGearSizePx: 34,
    sideBarPadXPx: 8,
    sideTextPx: 12,
    islandRowGapPx: 12,
  },
  large: {
    islandIdleHeight: 56,
    islandIdleRadius: 28,
    islandExpandedRadius: 22,
    dockButtonSizePx: 42,
    dockIconSizePx: 29,
    dockGapPx: 6,
    dockPadXPx: 12,
    sidePillHeightPx: 40,
    sideGearSizePx: 40,
    sideBarPadXPx: 10,
    sideTextPx: 13,
    islandRowGapPx: 14,
  },
};

const TOP_SPLIT_SIZE_PRESETS: Record<ShellSizePreset, BottomDockSizeMetrics> = {
  compact: {
    islandIdleHeight: 34,
    islandIdleRadius: 17,
    islandExpandedRadius: 18,
    dockButtonSizePx: 28,
    dockIconSizePx: 20,
    dockGapPx: 3,
    dockPadXPx: 6,
    sidePillHeightPx: 26,
    sideGearSizePx: 26,
    sideBarPadXPx: 5,
    sideTextPx: 11,
    islandRowGapPx: 6,
  },
  default: {
    islandIdleHeight: 38,
    islandIdleRadius: 19,
    islandExpandedRadius: 20,
    dockButtonSizePx: 32,
    dockIconSizePx: 22,
    dockGapPx: 4,
    dockPadXPx: 8,
    sidePillHeightPx: 30,
    sideGearSizePx: 30,
    sideBarPadXPx: 6,
    sideTextPx: 12,
    islandRowGapPx: 8,
  },
  large: {
    islandIdleHeight: 42,
    islandIdleRadius: 21,
    islandExpandedRadius: 22,
    dockButtonSizePx: 36,
    dockIconSizePx: 25,
    dockGapPx: 5,
    dockPadXPx: 10,
    sidePillHeightPx: 34,
    sideGearSizePx: 34,
    sideBarPadXPx: 8,
    sideTextPx: 13,
    islandRowGapPx: 10,
  },
};

export function getBottomDockSizeMetrics(
  preset: ShellSizePreset = "default",
  scalePercent = 100,
  layoutMode?: BottomDockLayoutMode,
): BottomDockSizeMetrics {
  const isTopSplit = layoutMode === "top-floating-split";
  const table = isTopSplit ? TOP_SPLIT_SIZE_PRESETS : BOTTOM_DOCK_SIZE_PRESETS;
  const base = table[preset] ?? table.default;
  const clampedScale = Math.max(
    75,
    Math.min(115, Number.isFinite(scalePercent) ? scalePercent : 100),
  );
  if (clampedScale === 100) {
    return base;
  }
  const factor = clampedScale / 100;
  const heightFloor = isTopSplit ? 28 : 36;
  const iconFloor = isTopSplit ? 16 : 18;
  const buttonFloor = isTopSplit ? 24 : iconFloor + 6;
  const sideFloor = isTopSplit ? 22 : 24;
  const rowGapFloor = isTopSplit ? 4 : 8;
  const islandIdleHeight = Math.max(heightFloor, Math.round(base.islandIdleHeight * factor));
  const dockIconSizePx = Math.max(iconFloor, Math.round(base.dockIconSizePx * factor));
  const dockButtonSizePx = Math.max(
    buttonFloor,
    dockIconSizePx + 6,
    Math.round(base.dockButtonSizePx * factor),
  );
  const sidePillHeightPx = Math.max(sideFloor, Math.round(base.sidePillHeightPx * factor));
  const sideGearSizePx = Math.max(sideFloor, Math.round(base.sideGearSizePx * factor));
  return {
    islandIdleHeight,
    islandIdleRadius: Math.round(islandIdleHeight / 2),
    islandExpandedRadius: Math.max(14, Math.round(base.islandExpandedRadius * factor)),
    dockButtonSizePx,
    dockIconSizePx,
    dockGapPx: Math.max(2, Math.round(base.dockGapPx * factor)),
    dockPadXPx: Math.max(5, Math.round(base.dockPadXPx * factor)),
    sidePillHeightPx,
    sideGearSizePx,
    sideBarPadXPx: Math.max(4, Math.round(base.sideBarPadXPx * factor)),
    sideTextPx: Math.max(10, Math.round(base.sideTextPx * factor)),
    islandRowGapPx: Math.max(rowGapFloor, Math.round(base.islandRowGapPx * factor)),
  };
}

export interface IslandTargetMetrics {
  width: number;
  height: number;
  borderRadius: number;
  borderTopLeftRadius: number;
  borderTopRightRadius: number;
  borderBottomLeftRadius: number;
  borderBottomRightRadius: number;
}

export function computeIslandTargetMetrics(params: {
  isExpanded: boolean;
  idleWidth: number;
  idleHeight?: number;
  expandedMinWidth: number;
  expandedContentHeight: number;
  idleRadius?: number;
  expandedRadius?: number;
  shapeProfile?: ShellShapeProfile;
  layoutMode?: BottomDockLayoutMode;
}): IslandTargetMetrics {
  const shape = params.shapeProfile ?? "pill";
  const layoutMode = params.layoutMode ?? "floating";
  const minIdleH = layoutMode === "top-floating-split" ? 28 : 36;
  const idleH = Math.max(minIdleH, Math.round(params.idleHeight ?? ISLAND_IDLE_HEIGHT));
  const idleW = Math.max(48, Math.ceil(Number.isFinite(params.idleWidth) ? params.idleWidth : 120));
  const idleR = resolveShapeBorderRadius(shape, params.idleRadius ?? ISLAND_IDLE_RADIUS, "dock");
  const expandedR = resolveShapeBorderRadius(
    shape,
    params.expandedRadius ?? ISLAND_EXPANDED_RADIUS,
    "panel",
  );

  const buildCorners = (radius: number) => {
    if (layoutMode === "full-width-bar") {
      return {
        borderRadius: 0,
        borderTopLeftRadius: 0,
        borderTopRightRadius: 0,
        borderBottomLeftRadius: 0,
        borderBottomRightRadius: 0,
      };
    }
    if (layoutMode === "attached-island") {
      return {
        borderRadius: radius,
        borderTopLeftRadius: radius,
        borderTopRightRadius: radius,
        borderBottomLeftRadius: 0,
        borderBottomRightRadius: 0,
      };
    }
    return {
      borderRadius: radius,
      borderTopLeftRadius: radius,
      borderTopRightRadius: radius,
      borderBottomLeftRadius: radius,
      borderBottomRightRadius: radius,
    };
  };

  if (!params.isExpanded) {
    const restingRadius = layoutMode === "attached-island" ? expandedR : idleR;
    return { width: idleW, height: idleH, ...buildCorners(restingRadius) };
  }

  const expW = Math.max(
    idleW,
    Math.ceil(Number.isFinite(params.expandedMinWidth) ? params.expandedMinWidth : idleW),
  );
  const expContentH = Math.max(
    0,
    Math.ceil(Number.isFinite(params.expandedContentHeight) ? params.expandedContentHeight : 0),
  );

  return {
    width: expW,
    height: idleH + expContentH,
    ...buildCorners(expandedR),
  };
}

export interface RawHitTestRect {
  left: number;
  top: number;
  width: number;
  height: number;
  padX?: number;
  padTop?: number;
  padBottom?: number;
}

export function computeBottomDockHitTestRects(params: {
  layoutMode: BottomDockLayoutMode;
  viewportWidth: number;
  viewportHeight: number;
  barHeight: number;
  islandRects: ReadonlyArray<RawHitTestRect>;
  overlayRects?: ReadonlyArray<RawHitTestRect>;
}): DockRect[] {
  const result: DockRect[] = [];
  const vpW = Math.max(1, Math.ceil(params.viewportWidth));
  const vpH = Math.max(1, Math.ceil(params.viewportHeight));

  const pushPadded = (r: RawHitTestRect, extendToBottom: boolean, extendToTop = false) => {
    if (r.width <= 0 || r.height <= 0) return;
    const padX = r.padX ?? 2;
    const padTop = r.padTop ?? 2;
    const padBottom = r.padBottom ?? 3;
    const x = Math.max(0, Math.floor(r.left - padX));
    const y = extendToTop ? 0 : Math.max(0, Math.floor(r.top - padTop));
    const width = Math.ceil(r.width + padX * 2);
    const baseHeight = extendToTop
      ? Math.ceil(r.top + r.height + padBottom)
      : Math.ceil(r.height + padTop + padBottom);
    const height = extendToBottom ? Math.max(baseHeight, vpH - y) : baseHeight;
    result.push({ x, y, width, height });
  };

  if (params.layoutMode === "full-width-bar") {
    const safeBarH = Math.max(36, Math.ceil(params.barHeight));
    const barY = Math.max(0, vpH - safeBarH);
    result.push({
      x: 0,
      y: barY,
      width: vpW,
      height: vpH - barY,
    });
    for (const overlay of params.overlayRects ?? []) {
      pushPadded(
        {
          ...overlay,
          padX: overlay.padX ?? 4,
          padTop: overlay.padTop ?? 4,
          padBottom: overlay.padBottom ?? 4,
        },
        false,
      );
    }
    return result;
  }

  const flushBottom = params.layoutMode === "attached-island";
  const flushTop = params.layoutMode === "top-floating-split";
  for (const island of params.islandRects) {
    pushPadded(island, flushBottom, flushTop);
  }
  for (const overlay of params.overlayRects ?? []) {
    pushPadded(
      {
        ...overlay,
        padX: overlay.padX ?? 4,
        padTop: overlay.padTop ?? 4,
        padBottom: overlay.padBottom ?? 4,
      },
      false,
    );
  }
  return result;
}

export const PREVIEW_CARD_SINGLE_WIDTH = 248;
export const PREVIEW_CARD_MULTI_WIDTH = 204;
export const PREVIEW_CARD_GAP = 8;
export const PREVIEW_MAX_WINDOWS = 4;

export function computePreviewCardWidth(windowCount: number): number {
  const count = Math.max(1, Math.min(PREVIEW_MAX_WINDOWS, Math.floor(windowCount)));
  if (count === 1) {
    return PREVIEW_CARD_SINGLE_WIDTH;
  }
  return count * PREVIEW_CARD_MULTI_WIDTH + (count - 1) * PREVIEW_CARD_GAP;
}

export function clampPreviewOffsetX(
  anchorCenterX: number,
  cardWidth: number,
  containerWidth: number,
  pad = 4,
): number {
  if (cardWidth + pad * 2 > containerWidth) {
    return Math.round((containerWidth - cardWidth) / 2);
  }
  const centered = Math.round(anchorCenterX - cardWidth / 2);
  const maxLeft = Math.floor(containerWidth - cardWidth - pad);
  return Math.max(pad, Math.min(maxLeft, centered));
}

export function formatMemoryMb(memoryMb: number): string {
  if (!Number.isFinite(memoryMb) || memoryMb <= 0) {
    return "0 MB";
  }
  if (memoryMb >= 1024) {
    return `${(memoryMb / 1024).toFixed(1)} GB`;
  }
  return `${Math.round(memoryMb)} MB`;
}

export function computeAppMemoryPercent(memoryMb: number, totalMemoryMb: number): number {
  if (!Number.isFinite(memoryMb) || !Number.isFinite(totalMemoryMb) || totalMemoryMb <= 0) {
    return 0;
  }
  return Math.max(0, Math.min(100, Math.round((memoryMb / totalMemoryMb) * 100)));
}

export function computeAppMemoryBarRatio(memoryMb: number, maxAppMemoryMb: number): number {
  if (!Number.isFinite(memoryMb) || !Number.isFinite(maxAppMemoryMb) || maxAppMemoryMb <= 0) {
    return 0;
  }
  if (memoryMb <= 0) return 0;
  return Math.max(0.05, Math.min(1, memoryMb / maxAppMemoryMb));
}

export function formatNotificationRelativeTime(timestampMs: number, nowMs: number): string {
  if (!Number.isFinite(timestampMs) || timestampMs <= 0) {
    return "now";
  }
  const diffSecs = Math.max(0, Math.floor((nowMs - timestampMs) / 1000));
  if (diffSecs < 60) return "now";
  const mins = Math.floor(diffSecs / 60);
  if (mins < 60) return `${mins}m ago`;
  const hours = Math.floor(mins / 60);
  if (hours < 24) return `${hours}h ago`;
  const days = Math.floor(hours / 24);
  return `${days}d ago`;
}

export function formatUptime(secs: number): string {
  if (!Number.isFinite(secs) || secs <= 0) {
    return "0m";
  }
  const totalMins = Math.floor(secs / 60);
  const days = Math.floor(totalMins / (60 * 24));
  const hours = Math.floor((totalMins % (60 * 24)) / 60);
  const mins = totalMins % 60;
  if (days > 0) {
    return `${days}d ${hours}h`;
  }
  if (hours > 0) {
    return `${hours}h ${mins}m`;
  }
  return `${mins}m`;
}

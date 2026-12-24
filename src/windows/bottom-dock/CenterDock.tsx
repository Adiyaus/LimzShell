import {
  useCallback,
  useEffect,
  useRef,
  useState,
  type MouseEvent,
  type PointerEvent as ReactPointerEvent,
  type ReactNode,
} from "react";
import { invoke } from "@tauri-apps/api/core";
import {
  motion,
  useMotionValue,
  useSpring,
  useTransform,
  type MotionValue,
} from "framer-motion";
import { IconAppWindow } from "@/components/icons/ShellIcons";
import {
  resolveShellSpringPresets,
  type ShellSpringPresetBundle,
} from "@/stores/shellCustomization";
import type {
  BottomDockLayoutMode,
  PinnedAppConfig,
  RunningApp,
  ShellAnimationStyle,
  ShellSizePreset,
} from "@/types/ipc";
import {
  buildDockItems,
  computeDragTargetIndex,
  getBottomDockSizeMetrics,
  type DockDisplayItem,
} from "./dockHelpers";

const PIN_REORDER_SPRING = {
  type: "spring" as const,
  stiffness: 480,
  damping: 34,
  mass: 0.7,
};

const DRAG_THRESHOLD_PX = 6;

interface PinDragState {
  appKey: string;
  fromIndex: number;
  targetIndex: number;
  offsetX: number;
  slotStep: number;
}

interface CenterDockProps {
  pinnedApps: PinnedAppConfig[];
  runningApps: RunningApp[];
  importedIcons: Record<string, string>;
  activePreviewKey: string | null;
  isSearchOpen?: boolean;
  sizePreset?: ShellSizePreset;
  scalePercent?: number;
  layoutMode?: BottomDockLayoutMode;
  animationStyle?: ShellAnimationStyle;
  maxWidthPx?: number;
  onIconHoverStart: (
    item: DockDisplayItem,
    clientCenterX: number,
    resolvedIcon: string | null,
  ) => void;
  onIconHoverEnd: (item: DockDisplayItem) => void;
  onIconAction: () => void;
  onTooltipChange: (tooltip: { label: string; clientCenterX: number } | null) => void;
  onContextMenuOpen: (item: DockDisplayItem | null, clientX: number, clientY: number) => void;
  onReorderPinnedApps: (fromIndex: number, toIndex: number) => void;
}

function WindowsLauncherGlyph({
  iconSizePx,
  active,
}: {
  iconSizePx: number;
  active: boolean;
}) {
  const glyphSize = Math.max(16, iconSizePx - 8);
  return (
    <svg
      viewBox="0 0 18 18"
      fill="currentColor"
      aria-hidden="true"
      style={{
        width: glyphSize,
        height: glyphSize,
        ...(active ? { filter: "drop-shadow(0 0 6px var(--accent-drop-shadow))" } : {}),
      }}
      className={`transition-colors ${
        active
          ? "text-[var(--shell-text-primary)]"
          : "text-[var(--shell-text-secondary)] group-hover:text-[var(--shell-text-primary)]"
      }`}
    >
      <rect x="1.5" y="1.5" width="6.7" height="6.7" rx="1.6" fillOpacity={active ? 0.95 : 0.82} />
      <rect x="9.8" y="1.5" width="6.7" height="6.7" rx="1.6" fillOpacity={active ? 0.78 : 0.56} />
      <rect x="1.5" y="9.8" width="6.7" height="6.7" rx="1.6" fillOpacity={active ? 0.78 : 0.56} />
      <rect x="9.8" y="9.8" width="6.7" height="6.7" rx="1.6" fillOpacity={active ? 0.95 : 0.82} />
    </svg>
  );
}

function DockMotionButton({
  mouseX,
  buttonSizePx,
  springs,
  ariaLabel,
  className,
  onClick,
  onPointerDown,
  onContextMenu,
  onHoverEnter,
  onHoverLeave,
  children,
  indicator,
}: {
  mouseX: MotionValue<number>;
  buttonSizePx: number;
  springs: ShellSpringPresetBundle;
  ariaLabel: string;
  className: string;
  onClick: () => void;
  onPointerDown?: (e: ReactPointerEvent<HTMLButtonElement>) => void;
  onContextMenu?: (e: MouseEvent<HTMLButtonElement>) => void;
  onHoverEnter?: (centerX: number) => void;
  onHoverLeave?: () => void;
  children: ReactNode;
  indicator?: ReactNode;
}) {
  const btnRef = useRef<HTMLButtonElement | null>(null);

  const distance = useTransform(mouseX, (val) => {
    if (!Number.isFinite(val) || !btnRef.current) return 200;
    const rect = btnRef.current.getBoundingClientRect();
    return val - (rect.left + rect.width / 2);
  });

  // Kept within idle capsule headroom across compact (46px), default (52px), and large (58px).
  const rawScale = useTransform(
    distance,
    [-95, -45, 0, 45, 95],
    [
      1,
      springs.dockMagnifyNeighborScale,
      springs.dockMagnifyPeakScale,
      springs.dockMagnifyNeighborScale,
      1,
    ],
  );
  const rawY = useTransform(
    distance,
    [-95, -45, 0, 45, 95],
    [
      0,
      springs.dockMagnifyNeighborLiftPx,
      springs.dockMagnifyPeakLiftPx,
      springs.dockMagnifyNeighborLiftPx,
      0,
    ],
  );
  const scale = useSpring(rawScale, springs.dockMagnify);
  const y = useSpring(rawY, springs.dockMagnify);

  return (
    <div className="relative flex shrink-0 flex-col items-center">
      <motion.button
        ref={btnRef}
        type="button"
        onClick={onClick}
        onPointerDown={onPointerDown}
        onContextMenu={onContextMenu}
        onMouseEnter={(e) => {
          const rect = e.currentTarget.getBoundingClientRect();
          onHoverEnter?.(rect.left + rect.width / 2);
        }}
        onMouseLeave={onHoverLeave}
        whileTap={{ scale: 0.92 }}
        style={{
          width: buttonSizePx,
          height: buttonSizePx,
          scale,
          y,
          transformOrigin: "bottom center",
          willChange: "transform",
        }}
        aria-label={ariaLabel}
        className={className}
      >
        {children}
      </motion.button>

      {indicator}
    </div>
  );
}

function DockAppButton({
  mouseX,
  buttonSizePx,
  iconSizePx,
  springs,
  item,
  resolvedIcon,
  isPreviewActive,
  isDragging = false,
  disableHover = false,
  onPointerDown,
  onHoverStart,
  onHoverEnd,
  onTooltipChange,
  onLeftClick,
  onRightClick,
}: {
  mouseX: MotionValue<number>;
  buttonSizePx: number;
  iconSizePx: number;
  springs: ShellSpringPresetBundle;
  item: DockDisplayItem;
  resolvedIcon: string | null;
  isPreviewActive: boolean;
  isDragging?: boolean;
  disableHover?: boolean;
  onPointerDown?: (e: ReactPointerEvent<HTMLButtonElement>) => void;
  onHoverStart: (
    item: DockDisplayItem,
    clientCenterX: number,
    resolvedIcon: string | null,
  ) => void;
  onHoverEnd: (item: DockDisplayItem) => void;
  onTooltipChange: (tooltip: { label: string; clientCenterX: number } | null) => void;
  onLeftClick: (item: DockDisplayItem) => void;
  onRightClick: (item: DockDisplayItem, e: MouseEvent<HTMLButtonElement>) => void;
}) {
  const iconSrc = item.iconBase64 ?? resolvedIcon;

  return (
    <DockMotionButton
      mouseX={mouseX}
      buttonSizePx={buttonSizePx}
      springs={springs}
      ariaLabel={item.name}
      onClick={() => onLeftClick(item)}
      onPointerDown={onPointerDown}
      onContextMenu={(e) => {
        e.preventDefault();
        e.stopPropagation();
        onRightClick(item, e);
      }}
      onHoverEnter={(centerX) => {
        if (disableHover) return;
        onTooltipChange(item.isRunning ? null : { label: item.name, clientCenterX: centerX });
        onHoverStart(item, centerX, resolvedIcon);
      }}
      onHoverLeave={() => {
        onTooltipChange(null);
        onHoverEnd(item);
      }}
      className={`ui-transition relative flex items-center justify-center rounded-[var(--shell-radius-slot)] ${
        isDragging
          ? "cursor-grabbing bg-[var(--shell-active-bg)] ring-1 ring-[var(--accent-border)]"
          : item.isFocused
            ? "surface-selected cursor-pointer"
            : item.isRunning
              ? isPreviewActive
                ? "cursor-pointer bg-[var(--shell-active-bg)]"
                : "cursor-pointer bg-transparent hover:bg-[var(--shell-hover-bg)]"
              : "cursor-pointer bg-transparent hover:bg-[var(--shell-hover-bg)]"
      }`}
      indicator={
        <span
          style={{ willChange: "transform, opacity" }}
          className={`mt-0.5 origin-center rounded-full transition-all duration-150 ${
            item.isFocused
              ? "h-[3px] w-3 bg-[var(--accent-primary)] opacity-100 shadow-[var(--accent-glow)]"
              : item.isRunning
                ? item.isMinimized
                  ? "h-[3.5px] w-[3.5px] bg-[var(--shell-text-secondary)] opacity-85"
                  : "h-[4px] w-[4px] bg-[var(--shell-text-body)] opacity-95"
                : "h-[3px] w-2 scale-x-0 bg-transparent opacity-0"
          }`}
        />
      }
    >
      {iconSrc ? (
        <img
          src={iconSrc}
          alt={item.name}
          width={iconSizePx}
          height={iconSizePx}
          draggable={false}
          style={{ width: iconSizePx, height: iconSizePx }}
          className={`object-contain transition-opacity ${
            item.isMinimized ? "opacity-55" : "opacity-100"
          }`}
        />
      ) : (
        <IconAppWindow
          active={item.isFocused}
          style={{ width: iconSizePx - 4, height: iconSizePx - 4 }}
          className={
            item.isFocused
              ? "text-[var(--shell-text-primary)]"
              : "text-[var(--shell-text-secondary)]"
          }
        />
      )}
    </DockMotionButton>
  );
}

export function CenterDock({
  pinnedApps,
  runningApps,
  importedIcons,
  activePreviewKey,
  isSearchOpen = false,
  sizePreset = "default",
  scalePercent = 100,
  layoutMode,
  animationStyle = "smooth",
  maxWidthPx,
  onIconHoverStart,
  onIconHoverEnd,
  onIconAction,
  onTooltipChange,
  onContextMenuOpen,
  onReorderPinnedApps,
}: CenterDockProps) {
  const [pinnedIcons, setPinnedIcons] = useState<Record<string, string | null>>({});
  const [dragState, setDragState] = useState<PinDragState | null>(null);
  const mouseX = useMotionValue<number>(Number.POSITIVE_INFINITY);
  const sizeMetrics = getBottomDockSizeMetrics(sizePreset, scalePercent, layoutMode);
  const springs = resolveShellSpringPresets(animationStyle);

  const pinWrapperRefs = useRef<Array<HTMLDivElement | null>>([]);
  const dragSessionRef = useRef<{
    appKey: string;
    fromIndex: number;
    targetIndex: number;
    startX: number;
    startY: number;
    slotCenters: number[];
    slotStep: number;
    active: boolean;
  } | null>(null);
  const dragCleanupRef = useRef<(() => void) | null>(null);
  const suppressClickUntilRef = useRef<number>(0);

  const onReorderRef = useRef(onReorderPinnedApps);
  onReorderRef.current = onReorderPinnedApps;
  const onTooltipRef = useRef(onTooltipChange);
  onTooltipRef.current = onTooltipChange;
  const onIconActionRef = useRef(onIconAction);
  onIconActionRef.current = onIconAction;

  useEffect(() => {
    return () => {
      dragCleanupRef.current?.();
      dragCleanupRef.current = null;
    };
  }, []);

  useEffect(() => {
    let active = true;
    for (const pin of pinnedApps) {
      if (pin.iconBase64 || importedIcons[pin.launchPath] || pin.launchPath in pinnedIcons) {
        continue;
      }
      void invoke<string | null>("get_app_icon", { path: pin.launchPath })
        .then((icon) => {
          if (active) {
            setPinnedIcons((prev) => ({ ...prev, [pin.launchPath]: icon }));
          }
        })
        .catch(() => {
          if (active) {
            setPinnedIcons((prev) => ({ ...prev, [pin.launchPath]: null }));
          }
        });
    }
    return () => {
      active = false;
    };
  }, [pinnedApps, pinnedIcons, importedIcons]);

  const { pinnedItems, runningUnpinnedItems } = buildDockItems(pinnedApps, runningApps);

  const handlePinPointerDown = useCallback(
    (e: ReactPointerEvent<HTMLButtonElement>, item: DockDisplayItem, idx: number) => {
      if (e.button !== 0 || pinnedItems.length <= 1) return;

      const slotCenters = pinnedItems.map((_, i) => {
        const rect = pinWrapperRefs.current[i]?.getBoundingClientRect();
        return rect ? rect.left + rect.width / 2 : 0;
      });
      if (slotCenters.some((c) => c <= 0)) return;

      const slotStep =
        slotCenters.length > 1 ? Math.max(34, slotCenters[1] - slotCenters[0]) : 40;

      dragCleanupRef.current?.();
      dragSessionRef.current = {
        appKey: item.appKey,
        fromIndex: idx,
        targetIndex: idx,
        startX: e.clientX,
        startY: e.clientY,
        slotCenters,
        slotStep,
        active: false,
      };

      const finishDrag = (commit: boolean) => {
        const session = dragSessionRef.current;
        dragSessionRef.current = null;
        dragCleanupRef.current?.();
        dragCleanupRef.current = null;
        setDragState(null);

        if (session?.active) {
          suppressClickUntilRef.current = performance.now() + 200;
          if (commit && session.targetIndex !== session.fromIndex) {
            onReorderRef.current(session.fromIndex, session.targetIndex);
          }
        }
      };

      const onPointerMove = (ev: PointerEvent) => {
        const session = dragSessionRef.current;
        if (!session) return;
        const dx = ev.clientX - session.startX;
        const dy = ev.clientY - session.startY;
        if (!session.active) {
          if (Math.hypot(dx, dy) < DRAG_THRESHOLD_PX) return;
          session.active = true;
          onTooltipRef.current(null);
          onIconActionRef.current();
          mouseX.set(Number.POSITIVE_INFINITY);
        }

        const minX = session.slotCenters[0] - session.slotStep * 0.4;
        const maxX =
          session.slotCenters[session.slotCenters.length - 1] +
          session.slotStep * 0.4;
        const dragCenterX = Math.max(
          minX,
          Math.min(maxX, session.slotCenters[session.fromIndex] + dx),
        );
        const offsetX = dragCenterX - session.slotCenters[session.fromIndex];
        const targetIndex = computeDragTargetIndex(
          session.slotCenters,
          session.fromIndex,
          dragCenterX,
        );
        session.targetIndex = targetIndex;
        setDragState({
          appKey: session.appKey,
          fromIndex: session.fromIndex,
          targetIndex,
          offsetX,
          slotStep: session.slotStep,
        });
      };

      const onPointerUp = () => finishDrag(true);
      const onPointerCancel = () => finishDrag(false);

      window.addEventListener("pointermove", onPointerMove);
      window.addEventListener("pointerup", onPointerUp);
      window.addEventListener("pointercancel", onPointerCancel);
      window.addEventListener("blur", onPointerCancel);
      dragCleanupRef.current = () => {
        window.removeEventListener("pointermove", onPointerMove);
        window.removeEventListener("pointerup", onPointerUp);
        window.removeEventListener("pointercancel", onPointerCancel);
        window.removeEventListener("blur", onPointerCancel);
      };
    },
    [mouseX, pinnedItems],
  );

  const handleLeftClick = (item: DockDisplayItem) => {
    if (performance.now() < suppressClickUntilRef.current) {
      suppressClickUntilRef.current = 0;
      return;
    }
    onTooltipChange(null);
    onIconAction();
    if (item.isRunning && item.hwnd !== null) {
      void invoke("focus_or_toggle_window", { hwnd: item.hwnd }).catch(() => {});
    } else {
      void invoke("launch_app", {
        path: item.launchPath,
        args: item.args ?? null,
      }).catch(() => {});
    }
  };

  const handleRightClick = (item: DockDisplayItem, e: MouseEvent<HTMLButtonElement>) => {
    onTooltipChange(null);
    onIconAction();
    onContextMenuOpen(item, e.clientX, e.clientY);
  };

  const handleToggleLauncher = () => {
    onTooltipChange(null);
    onIconAction();
    void invoke("toggle_search_panel").catch(() => {});
  };

  const isDraggingAny = dragState !== null;
  const scrollStripRef = useRef<HTMLDivElement | null>(null);
  const innerMaxWidthPx =
    maxWidthPx !== undefined ? Math.max(48, maxWidthPx - 2) : undefined;
  const [scrollEdges, setScrollEdges] = useState({ left: false, right: false });

  const updateScrollEdges = useCallback(() => {
    const el = scrollStripRef.current;
    if (!el || innerMaxWidthPx === undefined) {
      setScrollEdges((prev) =>
        prev.left || prev.right ? { left: false, right: false } : prev,
      );
      return;
    }
    const left = el.scrollLeft > 1;
    const right = el.scrollLeft + el.clientWidth < el.scrollWidth - 1;
    setScrollEdges((prev) =>
      prev.left === left && prev.right === right ? prev : { left, right },
    );
  }, [innerMaxWidthPx]);

  useEffect(() => {
    updateScrollEdges();
    const el = scrollStripRef.current;
    if (!el || innerMaxWidthPx === undefined) return;
    const observer = new ResizeObserver(updateScrollEdges);
    observer.observe(el);
    return () => observer.disconnect();
  }, [
    updateScrollEdges,
    innerMaxWidthPx,
    pinnedItems.length,
    runningUnpinnedItems.length,
    sizeMetrics.dockButtonSizePx,
    sizeMetrics.dockGapPx,
    sizeMetrics.dockPadXPx,
  ]);

  const edgeFadeMask =
    scrollEdges.left && scrollEdges.right
      ? "linear-gradient(to right, transparent 0px, black 16px, black calc(100% - 16px), transparent 100%)"
      : scrollEdges.right
        ? "linear-gradient(to right, black 0px, black calc(100% - 16px), transparent 100%)"
        : scrollEdges.left
          ? "linear-gradient(to right, transparent 0px, black 16px, black 100%)"
          : undefined;

  return (
    <div
      ref={scrollStripRef}
      onScroll={updateScrollEdges}
      onWheel={(e) => {
        const el = scrollStripRef.current;
        if (!el || innerMaxWidthPx === undefined || el.scrollWidth <= el.clientWidth) {
          return;
        }
        const delta = Math.abs(e.deltaY) >= Math.abs(e.deltaX) ? e.deltaY : e.deltaX;
        if (delta !== 0) {
          e.preventDefault();
          el.scrollLeft += delta;
        }
      }}
      onMouseMove={(e) => {
        if (!isDraggingAny) {
          mouseX.set(e.clientX);
        }
      }}
      onMouseLeave={() => {
        mouseX.set(Number.POSITIVE_INFINITY);
        onTooltipChange(null);
      }}
      style={{
        gap: sizeMetrics.dockGapPx,
        paddingLeft: sizeMetrics.dockPadXPx,
        paddingRight: sizeMetrics.dockPadXPx,
        ...(innerMaxWidthPx !== undefined ? { maxWidth: innerMaxWidthPx } : {}),
        ...(edgeFadeMask
          ? { maskImage: edgeFadeMask, WebkitMaskImage: edgeFadeMask }
          : {}),
      }}
      className={`flex h-full items-center ${
        layoutMode === "top-floating-split" ? "pt-0.5" : "pt-1"
      } ${
        innerMaxWidthPx !== undefined ? "no-scrollbar overflow-x-auto overflow-y-hidden" : ""
      }`.trim()}
    >
      {/* Leftmost Windows / Search Launcher Trigger */}
      <DockMotionButton
        mouseX={mouseX}
        buttonSizePx={sizeMetrics.dockButtonSizePx}
        springs={springs}
        ariaLabel={isSearchOpen ? "Close Search Launcher" : "Open Search Launcher"}
        onClick={handleToggleLauncher}
        onHoverEnter={(centerX) => {
          if (!isSearchOpen && !isDraggingAny) {
            onTooltipChange({ label: "Search Launcher", clientCenterX: centerX });
          }
          onIconAction();
        }}
        onHoverLeave={() => onTooltipChange(null)}
        className={`group ui-transition relative flex cursor-pointer items-center justify-center rounded-[var(--shell-radius-slot)] ${
          isSearchOpen
            ? "surface-selected"
            : "bg-transparent hover:bg-[var(--shell-hover-bg)]"
        }`}
        indicator={
          <span
            style={{ willChange: "transform, opacity" }}
            className={`mt-0.5 h-[3px] w-3 origin-center rounded-full transition-[transform,opacity] duration-150 ${
              isSearchOpen
                ? "scale-x-100 bg-[var(--accent-primary)] opacity-100 shadow-[var(--accent-glow)]"
                : "scale-x-0 bg-transparent opacity-0"
            }`}
          />
        }
      >
        <WindowsLauncherGlyph iconSizePx={sizeMetrics.dockIconSizePx} active={isSearchOpen} />
      </DockMotionButton>

      {(pinnedItems.length > 0 || runningUnpinnedItems.length > 0) && (
        <span
          aria-hidden="true"
          className="mb-1 h-4 w-px shrink-0 bg-[var(--shell-divider-zone)]"
        />
      )}

      {pinnedItems.map((item, idx) => {
        const isDragged = dragState !== null && dragState.fromIndex === idx;
        let shiftX = 0;
        if (dragState && !isDragged) {
          if (
            dragState.fromIndex < dragState.targetIndex &&
            idx > dragState.fromIndex &&
            idx <= dragState.targetIndex
          ) {
            shiftX = -dragState.slotStep;
          } else if (
            dragState.fromIndex > dragState.targetIndex &&
            idx >= dragState.targetIndex &&
            idx < dragState.fromIndex
          ) {
            shiftX = dragState.slotStep;
          }
        }
        const isTargetSlot =
          dragState !== null &&
          dragState.targetIndex === idx &&
          dragState.targetIndex !== dragState.fromIndex;

        return (
          <div
            key={item.key}
            ref={(el) => {
              pinWrapperRefs.current[idx] = el;
            }}
            className="relative flex shrink-0 items-center"
          >
            {isTargetSlot && (
              <span
                aria-hidden="true"
                style={{
                  width: sizeMetrics.dockButtonSizePx,
                  height: sizeMetrics.dockButtonSizePx,
                }}
                className="recessed-well pointer-events-none absolute top-0 left-0 rounded-[var(--shell-radius-slot)] border border-dashed border-[var(--accent-border)]"
              />
            )}
            <motion.div
              animate={{
                x: isDragged ? dragState.offsetX : shiftX,
                y: isDragged ? -5 : 0,
                scale: isDragged ? 1.12 : 1,
              }}
              transition={
                isDraggingAny
                  ? isDragged
                    ? { duration: 0 }
                    : PIN_REORDER_SPRING
                  : { duration: 0 }
              }
              style={{
                zIndex: isDragged ? 30 : 1,
                willChange: isDraggingAny ? "transform" : undefined,
              }}
            >
              <DockAppButton
                mouseX={mouseX}
                buttonSizePx={sizeMetrics.dockButtonSizePx}
                iconSizePx={sizeMetrics.dockIconSizePx}
                springs={springs}
                item={item}
                resolvedIcon={
                  importedIcons[item.launchPath] ??
                  pinnedIcons[item.launchPath] ??
                  null
                }
                isPreviewActive={activePreviewKey === item.key}
                isDragging={isDragged}
                disableHover={isDraggingAny}
                onPointerDown={(e) => handlePinPointerDown(e, item, idx)}
                onHoverStart={onIconHoverStart}
                onHoverEnd={onIconHoverEnd}
                onTooltipChange={onTooltipChange}
                onLeftClick={handleLeftClick}
                onRightClick={handleRightClick}
              />
            </motion.div>
          </div>
        );
      })}

      {pinnedItems.length > 0 && runningUnpinnedItems.length > 0 && (
        <span className="mb-1 h-4 w-px shrink-0 bg-[var(--shell-divider-zone)]" aria-hidden="true" />
      )}

      {runningUnpinnedItems.map((item) => (
        <DockAppButton
          key={item.key}
          mouseX={mouseX}
          buttonSizePx={sizeMetrics.dockButtonSizePx}
          iconSizePx={sizeMetrics.dockIconSizePx}
          springs={springs}
          item={item}
          resolvedIcon={null}
          isPreviewActive={activePreviewKey === item.key}
          disableHover={isDraggingAny}
          onHoverStart={onIconHoverStart}
          onHoverEnd={onIconHoverEnd}
          onTooltipChange={onTooltipChange}
          onLeftClick={handleLeftClick}
          onRightClick={handleRightClick}
        />
      ))}

      {pinnedItems.length === 0 && runningUnpinnedItems.length === 0 && (
        <span className="px-2.5 text-[13px] text-[var(--shell-text-secondary)]">No open apps</span>
      )}
    </div>
  );
}

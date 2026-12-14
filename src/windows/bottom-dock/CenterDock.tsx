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
import { AppWindow } from "lucide-react";
import {
  resolveShellSpringPresets,
  type ShellSpringPresetBundle,
} from "@/stores/shellCustomization";
import type {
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
  animationStyle?: ShellAnimationStyle;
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

function WindowsLauncherGlyph({ iconSizePx }: { iconSizePx: number }) {
  const glyphSize = Math.max(14, iconSizePx - 4);
  return (
    <svg
      viewBox="0 0 16 16"
      fill="currentColor"
      aria-hidden="true"
      style={{ width: glyphSize, height: glyphSize }}
      className="text-sky-200 transition-colors group-hover:text-white"
    >
      <rect x="1.5" y="1.5" width="5.75" height="5.75" rx="1.2" />
      <rect x="8.75" y="1.5" width="5.75" height="5.75" rx="1.2" />
      <rect x="1.5" y="8.75" width="5.75" height="5.75" rx="1.2" />
      <rect x="8.75" y="8.75" width="5.75" height="5.75" rx="1.2" />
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
    <div className="relative flex flex-col items-center">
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
        whileTap={{ scale: 0.9 }}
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
      className={`relative flex items-center justify-center rounded-xl border transition-colors ${
        isDragging
          ? "cursor-grabbing border-sky-400/65 bg-[#1e222e] shadow-[0_8px_20px_rgba(0,0,0,0.75)]"
          : item.isFocused
            ? "cursor-pointer border-white/30 bg-[#1d1d24] shadow-[0_0_12px_rgba(255,255,255,0.12)]"
            : item.isRunning
              ? isPreviewActive
                ? "cursor-pointer border-white/25 bg-[#1b1b22]"
                : "cursor-pointer border-white/12 bg-[#141419] hover:border-white/24 hover:bg-[#1b1b22]"
              : "cursor-pointer border-transparent bg-[#111115] hover:border-white/16 hover:bg-[#191920]"
      }`}
      indicator={
        <span
          style={{ willChange: "transform, opacity" }}
          className={`mt-0.5 h-[3px] w-3 origin-center rounded-full transition-[transform,opacity] duration-200 ${
            item.isFocused
              ? "scale-x-100 bg-sky-300 opacity-100 shadow-[0_0_6px_rgba(125,211,252,0.85)]"
              : item.isRunning
                ? "scale-x-[0.38] bg-white/70 opacity-100"
                : "scale-x-0 bg-transparent opacity-0"
          }`}
        />
      }
    >
      {iconSrc ? (
        <img
          src={iconSrc}
          alt={item.name}
          draggable={false}
          style={{ width: iconSizePx, height: iconSizePx }}
          className={`object-contain transition-opacity ${
            item.isMinimized ? "opacity-60" : "opacity-100"
          }`}
        />
      ) : (
        <AppWindow
          style={{ width: iconSizePx - 2, height: iconSizePx - 2 }}
          className="text-white/80"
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
  animationStyle = "smooth",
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
  const sizeMetrics = getBottomDockSizeMetrics(sizePreset);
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
    void invoke("toggle_search_overlay").catch(() => {});
  };

  const isDraggingAny = dragState !== null;

  return (
    <div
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
      }}
      className="flex h-full items-center pt-1"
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
        className={`group relative flex cursor-pointer items-center justify-center rounded-xl border transition-colors ${
          isSearchOpen
            ? "border-sky-400/55 bg-sky-500/20 shadow-[0_0_14px_rgba(56,189,248,0.28)]"
            : "border-white/10 bg-[#121319] hover:border-sky-400/35 hover:bg-[#191c25]"
        }`}
        indicator={
          <span
            style={{ willChange: "transform, opacity" }}
            className={`mt-0.5 h-[3px] w-3 origin-center rounded-full transition-[transform,opacity] duration-200 ${
              isSearchOpen
                ? "scale-x-100 bg-sky-300 opacity-100 shadow-[0_0_6px_rgba(125,211,252,0.85)]"
                : "scale-x-0 bg-transparent opacity-0"
            }`}
          />
        }
      >
        <WindowsLauncherGlyph iconSizePx={sizeMetrics.dockIconSizePx} />
      </DockMotionButton>

      {(pinnedItems.length > 0 || runningUnpinnedItems.length > 0) && (
        <span
          aria-hidden="true"
          className="mb-1 h-5 w-px shrink-0 bg-white/[0.10]"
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
            className="relative flex items-center"
          >
            {isTargetSlot && (
              <span
                aria-hidden="true"
                style={{
                  width: sizeMetrics.dockButtonSizePx,
                  height: sizeMetrics.dockButtonSizePx,
                }}
                className="pointer-events-none absolute top-0 left-0 rounded-xl border border-dashed border-sky-400/50 bg-sky-400/[0.08]"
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
        <span className="mb-1 h-5 w-px shrink-0 bg-white/[0.10]" />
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
        <span className="px-2 text-[11px] text-[#8E8E93]">No open apps</span>
      )}
    </div>
  );
}

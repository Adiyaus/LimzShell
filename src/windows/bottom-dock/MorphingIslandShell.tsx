import {
  useLayoutEffect,
  useRef,
  useState,
  type MouseEvent,
  type ReactNode,
  type RefObject,
} from "react";
import { AnimatePresence, motion, type Transition } from "framer-motion";
import { EdgeConcaveWing } from "@/components/EdgeConcaveWing";
import { useShellStore } from "@/stores/useShellStore";
import type {
  BottomDockLayoutMode,
  ShellShapeProfile,
  ShellSizePreset,
} from "@/types/ipc";
import {
  BOTTOM_DOCK_ATTACHED_WING_HEIGHT,
  BOTTOM_DOCK_ATTACHED_WING_WIDTH,
  computeIslandTargetMetrics,
  getBottomDockSizeMetrics,
  shouldRenderAttachedDockWings,
} from "./dockHelpers";

export const ISLAND_MORPH_SPRING: Transition = {
  type: "spring",
  stiffness: 360,
  damping: 30,
  mass: 0.85,
};

export const ISLAND_CONTENT_REVEAL_TRANSITION: Transition = {
  type: "tween",
  duration: 0.16,
  ease: [0.22, 1, 0.36, 1],
};

export const ISLAND_MICRO_SPRING: Transition = {
  type: "spring",
  stiffness: 460,
  damping: 28,
  mass: 0.65,
};

interface MorphingIslandShellProps {
  islandRef?: RefObject<HTMLDivElement | null>;
  isExpanded: boolean;
  expandedKey: string;
  expandedWidth: number;
  fallbackExpandedHeight?: number;
  sizePreset?: ShellSizePreset;
  scalePercent?: number;
  shapeProfile?: ShellShapeProfile;
  layoutMode?: BottomDockLayoutMode;
  fullBarAlign?: "left" | "center" | "right";
  unfoldDirection?: "up" | "down";
  horizontalAlign?: "left" | "center" | "right";
  morphTransition?: Transition;
  contentRevealTransition?: Transition;
  expandedContent: ReactNode;
  bottomBar: ReactNode;
  className?: string;
  onMouseEnter?: () => void;
  onMouseLeave?: () => void;
  onContextMenu?: (e: MouseEvent<HTMLDivElement>) => void;
  onBoundsChange?: () => void;
  onSettled?: () => void;
}

export function MorphingIslandShell({
  islandRef,
  isExpanded,
  expandedKey,
  expandedWidth,
  fallbackExpandedHeight = 240,
  sizePreset = "default",
  scalePercent: scalePercentProp,
  shapeProfile: shapeProfileProp,
  layoutMode: layoutModeProp,
  fullBarAlign = "center",
  unfoldDirection = "up",
  horizontalAlign = "center",
  morphTransition = ISLAND_MORPH_SPRING,
  contentRevealTransition = ISLAND_CONTENT_REVEAL_TRANSITION,
  expandedContent,
  bottomBar,
  className = "",
  onMouseEnter,
  onMouseLeave,
  onContextMenu,
  onBoundsChange,
  onSettled,
}: MorphingIslandShellProps) {
  const idleMeasureRef = useRef<HTMLDivElement | null>(null);
  const expandedMeasureRef = useRef<HTMLDivElement | null>(null);
  const [idleWidth, setIdleWidth] = useState<number>(160);
  const [expandedContentHeight, setExpandedContentHeight] = useState<number>(
    fallbackExpandedHeight,
  );
  const storeShapeProfile = useShellStore((s) => s.customization.shapeProfile);
  const storeLayoutMode = useShellStore((s) => s.customization.bottomDockLayoutMode);
  const storeScalePercent = useShellStore((s) => s.customization.bottomDockScalePercent);
  const shapeProfile = shapeProfileProp ?? storeShapeProfile;
  const layoutMode = layoutModeProp ?? storeLayoutMode;
  const scalePercent = scalePercentProp ?? storeScalePercent;
  const sizeMetrics = getBottomDockSizeMetrics(sizePreset, scalePercent, layoutMode);

  useLayoutEffect(() => {
    const el = idleMeasureRef.current;
    if (!el) return;

    const measure = () => {
      const rectW = el.getBoundingClientRect().width;
      const contentW = rectW > 0 ? rectW : el.offsetWidth;
      if (contentW <= 0) return;
      const next = Math.max(48, Math.ceil(contentW) + 2);
      setIdleWidth((prev) => (prev === next ? prev : next));
    };

    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(el);
    return () => observer.disconnect();
  }, [sizePreset, scalePercent, layoutMode]);

  useLayoutEffect(() => {
    if (!isExpanded) return;
    const el = expandedMeasureRef.current;
    if (!el) return;

    const measure = () => {
      const h = Math.ceil(el.offsetHeight);
      if (h > 0) {
        setExpandedContentHeight((prev) => (prev === h ? prev : h));
      }
    };

    measure();
    const raf = window.requestAnimationFrame(measure);
    const observer = new ResizeObserver(measure);
    observer.observe(el);
    return () => {
      window.cancelAnimationFrame(raf);
      observer.disconnect();
    };
  }, [isExpanded, expandedKey, expandedWidth]);

  const metrics = computeIslandTargetMetrics({
    isExpanded,
    idleWidth,
    idleHeight: sizeMetrics.islandIdleHeight,
    expandedMinWidth: expandedWidth,
    expandedContentHeight,
    idleRadius: sizeMetrics.islandIdleRadius,
    expandedRadius: sizeMetrics.islandExpandedRadius,
    shapeProfile,
    layoutMode,
  });

  const expandedLayoutWidth = Math.max(idleWidth, Math.ceil(expandedWidth)) - 2;
  const isAttached = shouldRenderAttachedDockWings(layoutMode);
  const isUnfoldDown = unfoldDirection === "down";
  const shellTransformOrigin = `${isUnfoldDown ? "top" : "bottom"} ${horizontalAlign}`;
  const shelfAlignClass =
    horizontalAlign === "left"
      ? "left-0"
      : horizontalAlign === "right"
        ? "right-0"
        : "left-1/2 -translate-x-1/2";

  if (layoutMode === "full-width-bar") {
    const anchorClass =
      fullBarAlign === "left"
        ? "left-3"
        : fullBarAlign === "right"
          ? "right-3"
          : "left-1/2 -translate-x-1/2";

    return (
      <>
        <AnimatePresence initial={false}>
          {isExpanded && (
            <motion.div
              key={`fullbar-panel-${expandedKey}`}
              data-fullbar-overlay="true"
              initial={{ opacity: 0, scale: 0.96, y: 8 }}
              animate={{ opacity: 1, scale: 1, y: 0 }}
              exit={{ opacity: 0, scale: 0.97, y: 6 }}
              transition={contentRevealTransition}
              onUpdate={() => onBoundsChange?.()}
              onAnimationComplete={() => onSettled?.()}
              onMouseEnter={onMouseEnter}
              onMouseLeave={onMouseLeave}
              onClick={(e) => e.stopPropagation()}
              style={{
                width: Math.max(idleWidth, Math.ceil(expandedWidth)),
                bottom: sizeMetrics.islandIdleHeight + 8,
                transformOrigin:
                  fullBarAlign === "left"
                    ? "bottom left"
                    : fullBarAlign === "right"
                      ? "bottom right"
                      : "bottom center",
                willChange: "transform, opacity",
              }}
              className={`glass-surface glass-border pointer-events-auto fixed z-20 overflow-hidden rounded-[var(--shell-radius-panel)] text-[var(--shell-text-primary)] ${anchorClass}`}
            >
              <div ref={expandedMeasureRef}>{expandedContent}</div>
            </motion.div>
          )}
        </AnimatePresence>

        <div
          ref={islandRef}
          onMouseEnter={onMouseEnter}
          onMouseLeave={onMouseLeave}
          onContextMenu={onContextMenu}
          onClick={(e) => e.stopPropagation()}
          style={{ height: sizeMetrics.islandIdleHeight }}
          className={`inline-flex w-max shrink-0 items-center justify-center ${className}`.trim()}
        >
          <div
            ref={idleMeasureRef}
            className="inline-flex h-full w-max shrink-0 items-center justify-center"
          >
            {bottomBar}
          </div>
        </div>
      </>
    );
  }

  const islandBody = (
    <motion.div
      ref={islandRef}
      initial={false}
      animate={{
        width: metrics.width,
        height: metrics.height,
        borderTopLeftRadius: metrics.borderTopLeftRadius,
        borderTopRightRadius: metrics.borderTopRightRadius,
        borderBottomLeftRadius: metrics.borderBottomLeftRadius,
        borderBottomRightRadius: metrics.borderBottomRightRadius,
      }}
      transition={morphTransition}
      onUpdate={() => onBoundsChange?.()}
      onAnimationComplete={() => onSettled?.()}
      onMouseEnter={onMouseEnter}
      onMouseLeave={onMouseLeave}
      onContextMenu={onContextMenu}
      onClick={(e) => e.stopPropagation()}
      style={{
        transformOrigin: shellTransformOrigin,
        willChange: "width, height, border-radius",
      }}
      className={`glass-surface glass-border relative shrink-0 pointer-events-auto overflow-hidden text-[var(--shell-text-primary)] ${
        isAttached ? "shell-attached-island" : ""
      } ${className}`.trim()}
    >
      {/* Expanded Shelf (anchored above the trigger bar when unfolding up, or below when unfolding down) */}
      <AnimatePresence initial={false}>
        {isExpanded && (
          <motion.div
            key="island-expanded-bay"
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{
              opacity: 0,
              transition: { duration: 0.14, ease: [0.22, 1, 0.36, 1] },
            }}
            ref={expandedMeasureRef}
            style={{
              width: expandedLayoutWidth,
              ...(isUnfoldDown
                ? { top: sizeMetrics.islandIdleHeight }
                : { bottom: sizeMetrics.islandIdleHeight }),
            }}
            className={`pointer-events-auto absolute ${shelfAlignClass} ${
              isUnfoldDown
                ? "border-t border-[var(--shell-divider)]"
                : "border-b border-[var(--shell-divider)]"
            }`}
          >
            <AnimatePresence mode="popLayout" initial={false}>
              <motion.div
                key={expandedKey}
                initial={{ opacity: 0, scale: 0.96, y: isUnfoldDown ? -4 : 4 }}
                animate={{ opacity: 1, scale: 1, y: 0 }}
                exit={{ opacity: 0, scale: 0.97, y: isUnfoldDown ? -2 : 2 }}
                transition={contentRevealTransition}
                style={{ willChange: "transform, opacity" }}
              >
                {expandedContent}
              </motion.div>
            </AnimatePresence>
          </motion.div>
        )}
      </AnimatePresence>

      {/* Dock / Trigger Bar (always seated inside the same Surface 0 chassis) */}
      <div
        style={{ height: sizeMetrics.islandIdleHeight }}
        className={`absolute inset-x-0 ${
          isUnfoldDown ? "top-0" : "bottom-0"
        } flex items-center ${
          horizontalAlign === "left"
            ? "justify-start"
            : horizontalAlign === "right"
              ? "justify-end"
              : "justify-center"
        }`}
      >
        <div
          ref={idleMeasureRef}
          className="inline-flex h-full w-max shrink-0 items-center justify-center"
        >
          {bottomBar}
        </div>
      </div>
    </motion.div>
  );

  if (!isAttached) {
    return islandBody;
  }

  return (
    <div className="pointer-events-none flex items-end justify-center">
      <EdgeConcaveWing
        position="bottom-left"
        width={BOTTOM_DOCK_ATTACHED_WING_WIDTH}
        height={BOTTOM_DOCK_ATTACHED_WING_HEIGHT}
      />
      {islandBody}
      <EdgeConcaveWing
        position="bottom-right"
        width={BOTTOM_DOCK_ATTACHED_WING_WIDTH}
        height={BOTTOM_DOCK_ATTACHED_WING_HEIGHT}
      />
    </div>
  );
}

export function PillSwitch({
  checked,
  onToggle,
  ariaLabel,
}: {
  checked: boolean;
  onToggle: () => void;
  ariaLabel: string;
  accent?: "emerald" | "sky" | "indigo";
}) {
  return (
    <motion.button
      type="button"
      role="switch"
      whileTap={{ scale: 0.95 }}
      aria-checked={checked}
      aria-label={ariaLabel}
      onClick={onToggle}
      className={`ui-transition relative flex h-[20px] w-[36px] shrink-0 items-center rounded-full p-[2px] ${
        checked
          ? "bg-[var(--accent-primary)]"
          : "recessed-well ring-1 ring-[var(--shell-border)]"
      }`}
    >
      <motion.span
        animate={{ x: checked ? 16 : 0 }}
        transition={{ type: "spring", stiffness: 480, damping: 32, mass: 0.6 }}
        style={{ willChange: "transform" }}
        className={`block h-[16px] w-[16px] rounded-full shadow-sm transition-colors ${
          checked
            ? "bg-[var(--shell-switch-thumb-on)]"
            : "bg-[var(--shell-switch-thumb-off)]"
        }`}
      />
    </motion.button>
  );
}

export function OledSlider({
  value,
  onChange,
  ariaLabel,
  accentClass,
  min = 0,
  max = 100,
  step = 1,
  disabled = false,
  compact = false,
}: {
  value: number;
  onChange: (nextValue: number) => void;
  ariaLabel: string;
  accentClass: string;
  min?: number;
  max?: number;
  step?: number;
  disabled?: boolean;
  compact?: boolean;
}) {
  const [dragging, setDragging] = useState(false);
  const clamped = Math.max(min, Math.min(max, value));
  const fillRatio = max > min ? (clamped - min) / (max - min) : 0;

  return (
    <div
      className={`ui-transition recessed-well relative w-full overflow-hidden rounded-full ${
        compact ? "h-[7px]" : "h-[8px]"
      } ${
        dragging
          ? "ring-1 ring-[var(--accent-border)]"
          : "hover:ring-1 hover:ring-[var(--shell-border-strong)]"
      } ${disabled ? "opacity-40" : ""}`}
    >
      <motion.div
        animate={{ scaleX: fillRatio }}
        transition={
          dragging
            ? { duration: 0.03 }
            : { type: "spring", stiffness: 360, damping: 32, mass: 0.65 }
        }
        className={`pointer-events-none relative h-full w-full origin-left rounded-full ${accentClass}`}
        style={{ willChange: "transform" }}
      />
      <input
        type="range"
        min={min}
        max={max}
        step={step}
        value={clamped}
        disabled={disabled}
        onPointerDown={() => setDragging(true)}
        onPointerUp={() => setDragging(false)}
        onPointerCancel={() => setDragging(false)}
        onBlur={() => setDragging(false)}
        onChange={(e) => onChange(Number(e.target.value))}
        aria-label={ariaLabel}
        className="absolute inset-0 h-full w-full cursor-pointer opacity-0 disabled:cursor-not-allowed"
      />
    </div>
  );
}

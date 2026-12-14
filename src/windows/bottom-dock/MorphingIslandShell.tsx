import {
  useLayoutEffect,
  useRef,
  useState,
  type MouseEvent,
  type ReactNode,
  type RefObject,
} from "react";
import { AnimatePresence, motion, type Transition } from "framer-motion";
import type { ShellSizePreset } from "@/types/ipc";
import {
  computeIslandTargetMetrics,
  getBottomDockSizeMetrics,
} from "./dockHelpers";

export const ISLAND_MORPH_SPRING: Transition = {
  type: "spring",
  stiffness: 350,
  damping: 30,
  mass: 0.85,
};

export const ISLAND_CONTENT_REVEAL_TRANSITION: Transition = {
  type: "spring",
  stiffness: 380,
  damping: 32,
  mass: 0.8,
};

export const ISLAND_MICRO_SPRING: Transition = {
  type: "spring",
  stiffness: 500,
  damping: 28,
  mass: 0.6,
};

interface MorphingIslandShellProps {
  islandRef?: RefObject<HTMLDivElement | null>;
  isExpanded: boolean;
  expandedKey: string;
  expandedWidth: number;
  fallbackExpandedHeight?: number;
  sizePreset?: ShellSizePreset;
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
  const [idleWidth, setIdleWidth] = useState<number>(140);
  const [expandedContentHeight, setExpandedContentHeight] = useState<number>(
    fallbackExpandedHeight,
  );
  const sizeMetrics = getBottomDockSizeMetrics(sizePreset);

  useLayoutEffect(() => {
    const el = idleMeasureRef.current;
    if (!el) return;

    const measure = () => {
      const next = Math.max(48, Math.ceil(el.offsetWidth) + 2);
      setIdleWidth((prev) => (prev === next ? prev : next));
    };

    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(el);
    return () => observer.disconnect();
  }, [sizePreset]);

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
  });

  const expandedLayoutWidth = Math.max(idleWidth, Math.ceil(expandedWidth)) - 2;

  return (
    <motion.div
      ref={islandRef}
      initial={false}
      animate={{
        width: metrics.width,
        height: metrics.height,
        borderRadius: metrics.borderRadius,
      }}
      transition={morphTransition}
      onUpdate={() => onBoundsChange?.()}
      onAnimationComplete={() => onSettled?.()}
      onMouseEnter={onMouseEnter}
      onMouseLeave={onMouseLeave}
      onContextMenu={onContextMenu}
      onClick={(e) => e.stopPropagation()}
      style={{
        transformOrigin: "bottom center",
        willChange: "width, height, border-radius",
      }}
      className={`glass-surface glass-border relative overflow-hidden text-white/95 ${className}`.trim()}
    >
      {/* Expanded Shelf (anchored seamlessly immediately above the bottom trigger bar) */}
      <AnimatePresence initial={false}>
        {isExpanded && (
          <motion.div
            key="island-expanded-bay"
            initial={{ opacity: 0 }}
            animate={{ opacity: 1 }}
            exit={{
              opacity: 0,
              transition: { duration: 0.13, ease: "easeOut" },
            }}
            ref={expandedMeasureRef}
            style={{
              width: expandedLayoutWidth,
              bottom: sizeMetrics.islandIdleHeight,
            }}
            className="pointer-events-auto absolute left-1/2 -translate-x-1/2 border-b border-white/[0.06]"
          >
            <AnimatePresence mode="popLayout" initial={false}>
              <motion.div
                key={expandedKey}
                initial={{ opacity: 0, y: 10, filter: "blur(4px)" }}
                animate={{ opacity: 1, y: 0, filter: "blur(0px)" }}
                exit={{
                  opacity: 0,
                  y: -4,
                  filter: "blur(3px)",
                  transition: { duration: 0.11, ease: "easeOut" },
                }}
                transition={contentRevealTransition}
                style={{ willChange: "transform, opacity, filter" }}
              >
                {expandedContent}
              </motion.div>
            </AnimatePresence>
          </motion.div>
        )}
      </AnimatePresence>

      {/* Bottom Dock / Trigger Bar (always seated inside the same OLED Black skin) */}
      <div
        style={{ height: sizeMetrics.islandIdleHeight }}
        className="absolute inset-x-0 bottom-0 flex items-center justify-center"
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
}

export function PillSwitch({
  checked,
  onToggle,
  ariaLabel,
  accent = "emerald",
}: {
  checked: boolean;
  onToggle: () => void;
  ariaLabel: string;
  accent?: "emerald" | "sky" | "indigo";
}) {
  const trackStyle =
    accent === "sky"
      ? "border-sky-400/50 bg-sky-500/35"
      : accent === "indigo"
        ? "border-indigo-400/50 bg-indigo-500/35"
        : "border-emerald-400/50 bg-emerald-500/35";
  const thumbColor =
    accent === "sky"
      ? "bg-sky-200 shadow-[0_1px_6px_rgba(56,189,248,0.55)]"
      : accent === "indigo"
        ? "bg-indigo-200 shadow-[0_1px_6px_rgba(129,140,248,0.55)]"
        : "bg-emerald-200 shadow-[0_1px_6px_rgba(52,211,153,0.55)]";

  return (
    <motion.button
      type="button"
      role="switch"
      aria-checked={checked}
      aria-label={ariaLabel}
      onClick={onToggle}
      whileTap={{ scale: 0.94 }}
      transition={ISLAND_MICRO_SPRING}
      className={`relative flex h-[22px] w-[40px] shrink-0 cursor-pointer items-center rounded-full border p-[2px] transition-colors ${
        checked ? trackStyle : "border-white/14 bg-[#1b1b22]"
      }`}
    >
      <motion.span
        animate={{ x: checked ? 18 : 0 }}
        transition={{ type: "spring", stiffness: 520, damping: 32, mass: 0.6 }}
        style={{ willChange: "transform" }}
        className={`block h-4 w-4 rounded-full ${
          checked ? thumbColor : "bg-white/75"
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
  glowShadow,
  disabled = false,
  compact = false,
}: {
  value: number;
  onChange: (nextValue: number) => void;
  ariaLabel: string;
  accentClass: string;
  glowShadow?: string;
  disabled?: boolean;
  compact?: boolean;
}) {
  const [dragging, setDragging] = useState(false);
  const clamped = Math.max(0, Math.min(100, value));

  return (
    <div
      className={`group relative w-full overflow-hidden rounded-full border transition-[border-color,transform] duration-150 ${
        compact ? "h-[18px]" : "h-[26px]"
      } ${
        dragging
          ? "scale-[1.01] border-white/25 bg-[#1b1b22]"
          : "border-white/10 bg-[#17171d] hover:border-white/18"
      } ${disabled ? "opacity-45" : ""}`}
    >
      <div
        className={`pointer-events-none relative h-full rounded-full ${accentClass}`}
        style={{
          width: `${clamped}%`,
          boxShadow: dragging && glowShadow ? glowShadow : undefined,
        }}
      >
        {!compact && clamped > 10 && (
          <span className="absolute top-1/2 right-1.5 h-3 w-0.5 -translate-y-1/2 rounded-full bg-black/35" />
        )}
      </div>
      <input
        type="range"
        min={0}
        max={100}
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

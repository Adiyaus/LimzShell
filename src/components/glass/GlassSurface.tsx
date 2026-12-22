import type { ReactNode } from "react";
import { motion, type HTMLMotionProps, type Transition } from "framer-motion";

export const GLASS_SPRING_TRANSITION: Transition = {
  type: "spring",
  stiffness: 420,
  damping: 32,
  mass: 0.8,
};

export const DOCK_ICON_SPRING_TRANSITION: Transition = {
  type: "spring",
  stiffness: 460,
  damping: 28,
  mass: 0.65,
};

interface GlassSurfaceProps extends HTMLMotionProps<"div"> {
  children: ReactNode;
  className?: string;
}

export function GlassSurface({
  children,
  className = "",
  transition = GLASS_SPRING_TRANSITION,
  style,
  ...rest
}: GlassSurfaceProps) {
  const radiusClass = /(?:^|\s)rounded(?:-\S+)?(?=\s|$)/.test(className)
    ? ""
    : "rounded-[var(--shell-radius-pill)]";

  return (
    <motion.div
      transition={transition}
      style={{ willChange: "transform, opacity", ...style }}
      className={`glass-surface glass-border text-[var(--shell-text-primary)] ${radiusClass} ${className}`.trim()}
      {...rest}
    >
      {children}
    </motion.div>
  );
}

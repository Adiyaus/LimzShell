import type { ReactNode } from "react";
import { motion, type HTMLMotionProps, type Transition } from "framer-motion";

export const GLASS_SPRING_TRANSITION: Transition = {
  type: "spring",
  stiffness: 380,
  damping: 30,
};

interface GlassSurfaceProps extends HTMLMotionProps<"div"> {
  children: ReactNode;
  className?: string;
}

export function GlassSurface({
  children,
  className = "",
  transition = GLASS_SPRING_TRANSITION,
  ...rest
}: GlassSurfaceProps) {
  const radiusClass = /(?:^|\s)rounded(?:-\S+)?(?=\s|$)/.test(className)
    ? ""
    : "rounded-full";

  return (
    <motion.div
      transition={transition}
      className={`glass-surface glass-border text-white/95 ${radiusClass} ${className}`.trim()}
      {...rest}
    >
      {children}
    </motion.div>
  );
}

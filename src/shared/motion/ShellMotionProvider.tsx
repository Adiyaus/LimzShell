import type { ReactNode } from "react";
import { domMax, LazyMotion, MotionConfig } from "framer-motion";

// domMax is required because 17 shell components rely on shared-layout `layoutId` animations.
export function ShellMotionProvider({ children }: { children: ReactNode }) {
  return (
    <MotionConfig reducedMotion="user">
      <LazyMotion features={domMax} strict>
        {children}
      </LazyMotion>
    </MotionConfig>
  );
}

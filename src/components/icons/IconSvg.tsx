import type { CSSProperties, ReactNode } from "react";

export interface ShellIconProps {
  className?: string;
  size?: number;
  active?: boolean;
  glowColor?: string;
  style?: CSSProperties;
}

const DEFAULT_ACTIVE_GLOW = "rgba(139, 157, 255, 0.48)";

export function IconSvg({
  className = "h-4 w-4",
  size,
  active = false,
  glowColor = DEFAULT_ACTIVE_GLOW,
  style,
  strokeWidth = 1.95,
  children,
}: ShellIconProps & { strokeWidth?: number; children: ReactNode }) {
  const mergedStyle: CSSProperties = {
    ...(size !== undefined ? { width: size, height: size } : {}),
    ...(active ? { filter: `drop-shadow(0 0 6px ${glowColor})` } : {}),
    ...style,
  };

  return (
    <svg
      viewBox="0 0 24 24"
      fill="none"
      stroke="currentColor"
      strokeWidth={strokeWidth}
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      style={mergedStyle}
      className={className}
    >
      {children}
    </svg>
  );
}

export function duotoneOpacity(active?: boolean): number {
  return active ? 0.28 : 0.2;
}

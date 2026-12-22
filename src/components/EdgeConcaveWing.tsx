import {
  buildEdgeConcaveWingPaths,
  type EdgeConcaveWingPosition,
} from "./edgeConcaveWingGeometry";

interface EdgeConcaveWingProps {
  position: EdgeConcaveWingPosition;
  width: number;
  height: number;
  fillVar?: string;
}

export function EdgeConcaveWing({
  position,
  width,
  height,
  fillVar,
}: EdgeConcaveWingProps) {
  const { fillPath, strokePath } = buildEdgeConcaveWingPaths(position, width, height);
  const resolvedFill =
    fillVar ??
    (position === "top-left" || position === "top-right"
      ? "var(--shell-notch-wing-fill)"
      : "var(--shell-dock-wing-fill)");

  return (
    <svg
      width={width}
      height={height}
      viewBox={`0 0 ${width} ${height}`}
      aria-hidden="true"
      className="pointer-events-none block shrink-0 select-none"
    >
      <path d={fillPath} fill={resolvedFill} />
      <path
        d={strokePath}
        fill="none"
        stroke="var(--shell-border)"
        strokeWidth="1"
        strokeLinecap="butt"
      />
    </svg>
  );
}

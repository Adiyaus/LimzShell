export type EdgeConcaveWingPosition =
  | "top-left"
  | "top-right"
  | "bottom-left"
  | "bottom-right";

export interface EdgeConcaveWingPaths {
  fillPath: string;
  strokePath: string;
}

/**
 * Generates G1/G2-smooth cubic Bezier concave flare paths that depart flush
 * along the screen edge (horizontal tangent) and land tangentially into the
 * vertical shell wall (vertical tangent) with sub-pixel aligned 1px stroke.
 */
export function buildEdgeConcaveWingPaths(
  position: EdgeConcaveWingPosition,
  width: number,
  height: number,
): EdgeConcaveWingPaths {
  const w = width;
  const h = height;
  const cX = +(w * 0.62).toFixed(2);
  const cXInv = +(w * 0.38).toFixed(2);
  const cY = +(h * 0.32).toFixed(2);
  const cYInv = +(h * 0.68).toFixed(2);
  const wStroke = +(w - 0.5).toFixed(2);
  const hStroke = +(h - 0.5).toFixed(2);

  switch (position) {
    case "top-left":
      return {
        fillPath: `M 0 0 L ${w} 0 L ${w} ${h} C ${w} ${cY} ${cX} 0 0 0 Z`,
        strokePath: `M 0 0.5 C ${cX} 0.5 ${wStroke} ${cY} ${wStroke} ${h}`,
      };
    case "top-right":
      return {
        fillPath: `M 0 0 L ${w} 0 C ${cXInv} 0 0 ${cY} 0 ${h} Z`,
        strokePath: `M ${w} 0.5 C ${cXInv} 0.5 0.5 ${cY} 0.5 ${h}`,
      };
    case "bottom-left":
      return {
        fillPath: `M 0 ${h} L ${w} ${h} L ${w} 0 C ${w} ${cYInv} ${cX} ${h} 0 ${h} Z`,
        strokePath: `M 0 ${hStroke} C ${cX} ${hStroke} ${wStroke} ${cYInv} ${wStroke} 0`,
      };
    case "bottom-right":
      return {
        fillPath: `M 0 ${h} L ${w} ${h} C ${cXInv} ${h} 0 ${cYInv} 0 0 Z`,
        strokePath: `M ${w} ${hStroke} C ${cXInv} ${hStroke} 0.5 ${cYInv} 0.5 0`,
      };
  }
}

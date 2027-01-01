// Shared presentation only. Each chart owns its timestamps, units and domain.
export const chartGrid = {
  vertical: false,
  stroke: "var(--plot-grid)",
  strokeWidth: 1,
};
export const chartGuide = { stroke: "var(--plot-guide)", strokeDasharray: "3 3" };
export const seriesStyle = {
  stroke: "var(--plot-series)",
  strokeWidth: 2.5,
  connectNulls: false,
  isAnimationActive: false,
  activeDot: { r: 5, fill: "var(--plot-mint)", stroke: "var(--plot-surface)", strokeWidth: 2 },
};
export const areaStyle = {
  ...seriesStyle,
  fill: "var(--plot-series)",
  fillOpacity: 0.14,
};

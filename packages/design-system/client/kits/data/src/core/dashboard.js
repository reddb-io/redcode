import { formatCompactNumber } from "../viz-core.js";
import { resolveChartColor } from "./chart-color.js";
const START_ANGLE_DEG = -185;
const SWEEP_DEG = 190;
function polarToCartesian(cx, cy, r, angleDeg) {
  const rad = angleDeg * Math.PI / 180;
  return { x: cx + r * Math.cos(rad), y: cy + r * Math.sin(rad) };
}
function describeArc(cx, cy, r, startDeg, endDeg) {
  const delta = Math.max(0.01, endDeg - startDeg);
  const start = polarToCartesian(cx, cy, r, startDeg);
  const end = polarToCartesian(cx, cy, r, startDeg + delta);
  const largeArc = delta > 180 ? 1 : 0;
  return `M ${start.x.toFixed(2)} ${start.y.toFixed(2)} A ${r.toFixed(2)} ${r.toFixed(2)} 0 ${largeArc} 1 ${end.x.toFixed(2)} ${end.y.toFixed(2)}`;
}
function computeGaugeGeometry(value, min = 0, max = 100, warningAt = 70, dangerAt = 88, target, unit = "percent", cx = 80, cy = 68, radius = 56, color) {
  const safeSpan = Math.max(1e-9, max - min);
  const clampedValue = Number.isFinite(value) ? Math.max(min, Math.min(max, value)) : min;
  const fraction = Math.max(0, Math.min(1, (clampedValue - min) / safeSpan));
  let tone = "success";
  let semanticColor = "var(--reddb-color-feedback-success-fill)";
  if (clampedValue >= dangerAt) {
    tone = "danger";
    semanticColor = "var(--reddb-color-feedback-danger-fill)";
  } else if (clampedValue >= warningAt) {
    tone = "warning";
    semanticColor = "var(--reddb-color-feedback-warning-fill)";
  }
  const fillColor = resolveChartColor(color, semanticColor);
  const endDeg = START_ANGLE_DEG + SWEEP_DEG;
  const valueEndDeg = START_ANGLE_DEG + Math.max(0.01, fraction) * SWEEP_DEG;
  const warnFrac = Math.max(0, Math.min(1, (warningAt - min) / safeSpan));
  const dangerFrac = Math.max(warnFrac, Math.min(1, (dangerAt - min) / safeSpan));
  const warnStartDeg = START_ANGLE_DEG + warnFrac * SWEEP_DEG;
  const dangerStartDeg = START_ANGLE_DEG + dangerFrac * SWEEP_DEG;
  let targetPoint = null;
  if (target !== void 0 && Number.isFinite(target)) {
    const tFrac = Math.max(0, Math.min(1, (target - min) / safeSpan));
    targetPoint = polarToCartesian(cx, cy, radius, START_ANGLE_DEG + tFrac * SWEEP_DEG);
  }
  return {
    fraction,
    clampedValue,
    tone,
    fillColor,
    trackPath: describeArc(cx, cy, radius, START_ANGLE_DEG, endDeg),
    warningTrackPath: dangerFrac - warnFrac > 0.01 ? describeArc(cx, cy, radius, warnStartDeg, dangerStartDeg) : "",
    dangerTrackPath: 1 - dangerFrac > 0.01 ? describeArc(cx, cy, radius, dangerStartDeg, endDeg) : "",
    valuePath: fraction <= 1e-3 ? "" : describeArc(cx, cy, radius, START_ANGLE_DEG, valueEndDeg),
    targetPoint,
    formattedValue: formatCompactNumber(clampedValue, unit)
  };
}
export {
  computeGaugeGeometry
};

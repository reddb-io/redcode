import { jsx, jsxs } from "react/jsx-runtime";
import { useRef, useState } from "react";
import { formatCompactNumber } from "../../src/viz-core.js";
import { computeGaugeGeometry } from "../../src/core/dashboard.js";
import { ChartHoverTooltip } from "./ChartHoverTooltip.js";
function GaugeChart({
  value,
  min = 0,
  max = 100,
  label,
  subtitle,
  unit = "percent",
  warningAt = 70,
  dangerAt = 88,
  target,
  color,
  compact = false,
  className = ""
}) {
  const containerRef = useRef(null);
  const [hovered, setHovered] = useState(null);
  const geom = computeGaugeGeometry(value, min, max, warningAt, dangerAt, target, unit, 80, 68, 56, color);
  const statusTag = geom.tone === "danger" ? "CRIT" : geom.tone === "warning" ? "WARN" : "OK";
  const tooltip = hovered ? {
    x: hovered.x,
    y: hovered.y,
    containerWidth: hovered.w,
    containerHeight: hovered.h,
    title: label,
    subtitle: statusTag,
    items: [
      {
        id: "value",
        label: "Current",
        value: geom.formattedValue,
        detail: unit === "percent" ? void 0 : `${Math.round(geom.fraction * 100)}%`,
        color: geom.fillColor
      },
      {
        id: "warn",
        label: "Warn",
        value: formatCompactNumber(warningAt, unit)
      },
      {
        id: "crit",
        label: "Crit",
        value: formatCompactNumber(dangerAt, unit)
      },
      ...target !== void 0 ? [{ id: "target", label: "Target", value: formatCompactNumber(target, unit) }] : []
    ]
  } : null;
  function onMove(event) {
    const rect = containerRef.current?.getBoundingClientRect();
    if (!rect) return;
    setHovered({
      x: event.clientX - rect.left,
      y: event.clientY - rect.top,
      w: rect.width,
      h: rect.height
    });
  }
  return /* @__PURE__ */ jsxs(
    "figure",
    {
      ref: containerRef,
      "data-ds-chart": "",
      "data-chart-kind": "gauge-chart",
      "data-gauge-tone": geom.tone,
      "aria-label": `${label}: ${geom.formattedValue}`,
      className: `relative m-0 flex h-full w-full min-w-0 flex-col justify-between rounded-md border border-muted bg-elevation-raised-surface ${compact ? "gap-[var(--reddb-spatial-gap-sm)] p-[var(--reddb-spatial-inset-sm)]" : "gap-[var(--reddb-spatial-gap-md)] p-[var(--reddb-spatial-inset-md)]"} ${className}`.trim(),
      onPointerEnter: onMove,
      onPointerMove: onMove,
      onPointerLeave: () => setHovered(null),
      children: [
        /* @__PURE__ */ jsxs("div", { className: "flex w-full min-w-0 items-center justify-between gap-[var(--reddb-spatial-gap-sm)]", children: [
          /* @__PURE__ */ jsx("span", { className: "min-w-0 truncate text-caption uppercase tracking-wide text-ink-muted", children: label }),
          /* @__PURE__ */ jsx(
            "span",
            {
              className: "shrink-0 font-code text-caption font-medium numeric text-foreground",
              children: target !== void 0 ? `tgt ${formatCompactNumber(target, unit)}` : statusTag
            }
          )
        ] }),
        /* @__PURE__ */ jsx("div", { className: "flex min-h-0 flex-1 items-center justify-center", children: /* @__PURE__ */ jsxs(
          "svg",
          {
            viewBox: "0 0 160 94",
            preserveAspectRatio: "xMidYMid meet",
            "aria-hidden": "true",
            className: compact ? "h-full max-h-20 w-full overflow-visible" : "h-full max-h-32 w-full overflow-visible",
            children: [
              /* @__PURE__ */ jsx(
                "path",
                {
                  d: geom.trackPath,
                  fill: "none",
                  stroke: "var(--reddb-color-elevation-sunken-surface)",
                  strokeWidth: 11,
                  strokeLinecap: "round"
                }
              ),
              geom.warningTrackPath && /* @__PURE__ */ jsx(
                "path",
                {
                  d: geom.warningTrackPath,
                  fill: "none",
                  stroke: "var(--reddb-color-feedback-warning-fill)",
                  strokeOpacity: 0.22,
                  strokeWidth: 11
                }
              ),
              geom.dangerTrackPath && /* @__PURE__ */ jsx(
                "path",
                {
                  d: geom.dangerTrackPath,
                  fill: "none",
                  stroke: "var(--reddb-color-feedback-danger-fill)",
                  strokeOpacity: 0.25,
                  strokeWidth: 11,
                  strokeLinecap: "round"
                }
              ),
              geom.valuePath && /* @__PURE__ */ jsx(
                "path",
                {
                  "data-gauge-arc": "",
                  d: geom.valuePath,
                  fill: "none",
                  stroke: geom.fillColor,
                  strokeWidth: 11,
                  strokeLinecap: "round",
                  className: "transition-[stroke-dashoffset] duration-[var(--reddb-motion-slide-duration)]"
                }
              ),
              geom.targetPoint && /* @__PURE__ */ jsx(
                "circle",
                {
                  "data-gauge-target": "",
                  cx: geom.targetPoint.x,
                  cy: geom.targetPoint.y,
                  r: 3.8,
                  fill: "var(--reddb-color-foreground)",
                  stroke: "var(--reddb-color-background)",
                  strokeWidth: 1.6
                }
              ),
              /* @__PURE__ */ jsx(
                "text",
                {
                  x: 80,
                  y: 60,
                  textAnchor: "middle",
                  dominantBaseline: "middle",
                  fill: "var(--reddb-color-foreground)",
                  className: "font-code text-title font-bold numeric",
                  children: geom.formattedValue
                }
              ),
              /* @__PURE__ */ jsx(
                "text",
                {
                  x: 24,
                  y: 91,
                  textAnchor: "middle",
                  fill: "var(--reddb-color-ink-muted)",
                  className: "font-code text-caption numeric",
                  children: min
                }
              ),
              /* @__PURE__ */ jsx(
                "text",
                {
                  x: 136,
                  y: 91,
                  textAnchor: "middle",
                  fill: "var(--reddb-color-ink-muted)",
                  className: "font-code text-caption numeric",
                  children: max
                }
              )
            ]
          }
        ) }),
        subtitle && !compact && /* @__PURE__ */ jsx("span", { className: "truncate text-center text-caption text-ink-muted", children: subtitle }),
        /* @__PURE__ */ jsx(ChartHoverTooltip, { payload: tooltip })
      ]
    }
  );
}
var GaugeChart_default = GaugeChart;
export {
  GaugeChart,
  GaugeChart_default as default
};

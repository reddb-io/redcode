"use client";
import { Fragment, jsx, jsxs } from "react/jsx-runtime";
import { Skeleton } from "@reddb-io/design-system/base";
import { tokenColor } from "@reddb-io/design-system/base/recipes";
import { useRef, useState } from "react";
import { formatChartNumber } from "../../src/chart.js";
import { chartFigure } from "../../src/chart.variants.js";
import { ChartHoverTooltip } from "./ChartHoverTooltip.js";
import { useVizSync, useVizSyncSnapshot } from "./viz-sync-context.js";
import {
  useChartEngine,
  useChartLoading,
  useChartRhythm,
  useElementBox
} from "./chart-state.js";
let pending;
const importPlot = () => import("./SparklinePlot.js");
const loadPlot = () => pending ??= importPlot();
function Sparkline({
  values,
  label = "Trend",
  strokeWidth = 2,
  series = 1,
  color,
  variant = "line",
  curve = "smooth",
  width,
  height,
  loading = "lazy",
  showEndpoints = false,
  referenceValue,
  className = ""
}) {
  const sync = useVizSync();
  const syncSnap = useVizSyncSnapshot(sync);
  const figure = useRef(null), probe = useRef(null), box = useElementBox(figure), rhythm = useChartRhythm(probe), wanted = useChartLoading(figure, loading), Plot = useChartEngine(wanted, loadPlot), rows = 1.5;
  const [hoveredIndex, setHoveredIndex] = useState(null);
  const drawingWidth = width ?? (box && box.width > 0 ? Math.floor(box.width) : 160), drawingHeight = height ?? Math.round(rhythm.row * rows);
  const resolvedPaint = tokenColor(color, `var(--reddb-composition-accent, var(--reddb-color-series-${series}))`);
  const bounds = (() => {
    let min = Infinity;
    let max = -Infinity;
    for (const v of values) {
      if (Number.isFinite(v)) {
        if (v < min) min = v;
        if (v > max) max = v;
      }
    }
    if (!Number.isFinite(min)) return { min: 0, max: 1 };
    if (min === max) return { min: min - 1, max: max + 1 };
    return { min: variant === "line" ? min : Math.min(0, min), max };
  })();
  const syncIdx = syncSnap.hoverX !== null ? Math.round(syncSnap.hoverX) : null;
  const activeIndex = hoveredIndex ?? syncIdx;
  const hoveredPoint = activeIndex !== null && values.length > 0 ? (() => {
    const idx = Math.max(0, Math.min(values.length - 1, activeIndex));
    const val = values[idx];
    const fracX = values.length === 1 ? 0.5 : idx / (values.length - 1);
    const pad = 2;
    const x = pad + fracX * Math.max(1, drawingWidth - pad * 2);
    const fracY = (val - bounds.min) / Math.max(1e-9, bounds.max - bounds.min);
    const y = Math.max(pad, Math.min(drawingHeight - pad, drawingHeight - pad - fracY * Math.max(1, drawingHeight - pad * 2)));
    const first = values[0];
    const deltaPct = first !== 0 && idx > 0 ? (val - first) / Math.abs(first) * 100 : null;
    return { idx, val, x, y, deltaPct, local: hoveredIndex !== null };
  })() : null;
  const referenceY = referenceValue !== void 0 && Number.isFinite(referenceValue) ? Math.max(
    2,
    Math.min(
      drawingHeight - 2,
      drawingHeight - 2 - (referenceValue - bounds.min) / Math.max(1e-9, bounds.max - bounds.min) * Math.max(1, drawingHeight - 4)
    )
  ) : null;
  const latestPoint = showEndpoints && values.length > 0 ? {
    x: drawingWidth - 2,
    y: Math.max(
      2,
      Math.min(
        drawingHeight - 2,
        drawingHeight - 2 - (values[values.length - 1] - bounds.min) / Math.max(1e-9, bounds.max - bounds.min) * Math.max(1, drawingHeight - 4)
      )
    )
  } : null;
  const hoverTooltip = hoveredPoint && hoveredPoint.local ? {
    x: hoveredPoint.x,
    y: hoveredPoint.y,
    containerWidth: drawingWidth,
    containerHeight: drawingHeight,
    items: [
      {
        id: String(hoveredPoint.idx),
        label: `${label} #${hoveredPoint.idx + 1}`,
        value: formatChartNumber(hoveredPoint.val),
        detail: hoveredPoint.deltaPct !== null ? `${hoveredPoint.deltaPct >= 0 ? "+" : ""}${hoveredPoint.deltaPct.toFixed(1)}%` : void 0,
        color: resolvedPaint
      }
    ]
  } : null;
  const handlePointerMove = (event) => {
    if (values.length === 0) return;
    const rect = event.currentTarget.getBoundingClientRect();
    const frac = Math.max(0, Math.min(1, (event.clientX - rect.left) / Math.max(1, rect.width)));
    const idx = values.length === 1 ? 0 : Math.round(frac * (values.length - 1));
    setHoveredIndex(idx);
    sync?.setHoverX(idx, label);
  };
  const placeholder = /* @__PURE__ */ jsx(
    "div",
    {
      "data-chart-placeholder": true,
      "aria-hidden": "true",
      className: "max-w-full",
      style: {
        height: height === void 0 ? `calc(var(--reddb-spatial-control-height-md) * ${rows})` : `${height}px`,
        width: width === void 0 ? "100%" : `${width}px`
      },
      children: /* @__PURE__ */ jsx(Skeleton, { shape: variant === "bar" ? "column" : variant, className: "h-full max-w-none" })
    }
  );
  return /* @__PURE__ */ jsxs(
    "figure",
    {
      ref: figure,
      "data-ds-chart": true,
      "aria-busy": !Plot || void 0,
      "data-chart-loaded": Plot ? "" : void 0,
      "data-chart-kind": "sparkline",
      "data-chart-variant": variant,
      "data-chart-series": series,
      "data-chart-width": width === void 0 ? "fluid" : "fixed",
      role: "img",
      "aria-label": label,
      style: { "--color-primary": resolvedPaint },
      className: chartFigure({
        series,
        fluid: width === void 0,
        class: `overflow-visible ${width === void 0 ? "block w-full" : "inline-block max-w-full"} ${className}`
      }),
      onPointerMove: handlePointerMove,
      onPointerLeave: () => {
        setHoveredIndex(null);
        sync?.setHoverX(null, label);
      },
      children: [
        /* @__PURE__ */ jsx(
          "span",
          {
            ref: probe,
            "data-chart-rhythm-probe": true,
            "aria-hidden": "true",
            className: "pointer-events-none invisible absolute start-0 top-0 h-[var(--reddb-spatial-control-height-md)] w-[var(--reddb-spatial-inset-sm)]"
          }
        ),
        Plot ? /* @__PURE__ */ jsxs("div", { className: "relative", style: { width: `${drawingWidth}px`, height: `${drawingHeight}px` }, children: [
          /* @__PURE__ */ jsx(
            Plot,
            {
              strokeWidth,
              data: values.map((y, x) => ({ x, y })),
              curve,
              variant,
              width: drawingWidth,
              height: drawingHeight
            }
          ),
          referenceY !== null && /* @__PURE__ */ jsx(
            "span",
            {
              "data-sparkline-reference": "",
              "aria-hidden": "true",
              className: "pointer-events-none absolute inset-x-0 border-t border-dashed border-ink-muted/60",
              style: { top: `${referenceY}px` }
            }
          ),
          latestPoint && !hoveredPoint && /* @__PURE__ */ jsx(
            "span",
            {
              "data-sparkline-endpoint": "",
              "aria-hidden": "true",
              className: "pointer-events-none absolute size-2 -translate-x-1/2 -translate-y-1/2 rounded-full border border-background",
              style: { left: `${latestPoint.x}px`, top: `${latestPoint.y}px`, background: resolvedPaint }
            }
          ),
          hoveredPoint && /* @__PURE__ */ jsxs(Fragment, { children: [
            /* @__PURE__ */ jsx(
              "span",
              {
                "data-sparkline-crosshair": "",
                "aria-hidden": "true",
                className: "pointer-events-none absolute top-0 bottom-0 w-px bg-foreground/30",
                style: { left: `${hoveredPoint.x}px` }
              }
            ),
            /* @__PURE__ */ jsx(
              "span",
              {
                "data-sparkline-dot": "",
                "aria-hidden": "true",
                className: "pointer-events-none absolute size-2.5 -translate-x-1/2 -translate-y-1/2 rounded-full border-2 border-background shadow-sm",
                style: { left: `${hoveredPoint.x}px`, top: `${hoveredPoint.y}px`, background: resolvedPaint }
              }
            )
          ] })
        ] }) : placeholder,
        /* @__PURE__ */ jsx(ChartHoverTooltip, { payload: hoverTooltip })
      ]
    }
  );
}
var Sparkline_default = Sparkline;
export {
  Sparkline,
  Sparkline_default as default
};

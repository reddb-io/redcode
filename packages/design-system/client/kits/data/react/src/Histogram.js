"use client";
import { Fragment, jsx, jsxs } from "react/jsx-runtime";
import { Skeleton } from "@reddb-io/design-system/base";
import { tokenColor } from "@reddb-io/design-system/base/recipes";
import {
  useState,
  useRef
} from "react";
import {
  CATEGORY_AXIS_GUTTER_PX,
  CHART_ROWS,
  bandLabelCount,
  valueAxisGutter
} from "../../src/chart.js";
import { chartFigure } from "../../src/chart.variants.js";
import {
  useChartEngine,
  useChartLoading,
  useChartRhythm,
  useElementBox
} from "./chart-state.js";
import { ChartHoverTooltip } from "./ChartHoverTooltip.js";
import { computeSummaryStats } from "../../src/viz-core.js";
let pending;
const importPlot = () => import("./HistogramPlot.js");
const loadPlot = () => pending ??= importPlot();
import { histogramBins } from "../../src/core/histogram.js";
export * from "../../src/core/histogram.js";
function Histogram(props) {
  const {
    values,
    bins = 10,
    label = "Histogram",
    format,
    series = 1,
    color,
    width,
    height,
    size = "lg",
    loading = "lazy",
    showMarkers = false,
    className = ""
  } = props;
  const figure = useRef(null), probe = useRef(null), box = useElementBox(figure), rhythm = useChartRhythm(probe), wanted = useChartLoading(figure, loading), chart = { Engine: useChartEngine(wanted, loadPlot) };
  const FALLBACK_WIDTH = 640;
  const ROWS = CHART_ROWS[size];
  const BAND_PADDING = 0.08;
  const COUNT_TICK_SPACING = 50;
  const data = histogramBins(values, bins, format);
  const largestCount = data.reduce(
    (largest, bin) => Math.max(largest, bin.count),
    0
  );
  const drawingWidth = width ?? (box && box.width > 0 ? Math.floor(box.width) : FALLBACK_WIDTH);
  const drawingHeight = height ?? Math.round(rhythm.row * ROWS);
  const padding = {
    top: rhythm.inset,
    right: rhythm.inset,
    bottom: CATEGORY_AXIS_GUTTER_PX,
    left: valueAxisGutter([String(largestCount)])
  };
  const countTickCount = Math.max(
    2,
    Math.round(
      (drawingHeight - padding.top - padding.bottom) / COUNT_TICK_SPACING
    )
  );
  const countTicks = (scale) => (scale.ticks?.(countTickCount) ?? []).filter(
    (tick) => typeof tick === "number" && Number.isInteger(tick)
  );
  const binTicks = bandLabelCount(
    data.map((bin) => bin.label),
    drawingWidth - padding.left - padding.right
  );
  const resolvedPaint = tokenColor(color, `var(--reddb-color-series-${series})`);
  const totalCount = data.reduce((sum, bin) => sum + bin.count, 0);
  const stats = computeSummaryStats(values);
  const [hoveredBin, setHoveredBin] = useState(null);
  const statMarkers = (() => {
    if (!showMarkers || !stats || data.length === 0) return [];
    const minEdge = data[0].x0;
    const maxEdge = data[data.length - 1].x1;
    const span = Math.max(1e-9, maxEdge - minEdge);
    const plotW = Math.max(1, drawingWidth - padding.left - padding.right);
    const xOf = (v) => padding.left + Math.max(0, Math.min(1, (v - minEdge) / span)) * plotW;
    const avgX = xOf(stats.avg);
    const p95X = xOf(stats.p95);
    const close = Math.abs(p95X - avgX) < 116;
    return [
      {
        id: "avg",
        label: `avg ${format ? format(stats.avg) : stats.avg.toFixed(1)}`,
        x: avgX,
        y: padding.top + 10,
        anchor: avgX > drawingWidth * 0.72 ? "end" : "start",
        color: "var(--reddb-color-foreground)"
      },
      {
        id: "p95",
        label: `p95 ${format ? format(stats.p95) : stats.p95.toFixed(1)}`,
        x: p95X,
        y: close ? padding.top + 23 : padding.top + 10,
        anchor: p95X > drawingWidth * 0.68 ? "end" : "start",
        color: "var(--reddb-color-feedback-warning-fill)"
      }
    ];
  })();
  const hoverTooltip = hoveredBin && data[hoveredBin.index] ? (() => {
    const bin = data[hoveredBin.index];
    const cumCount = data.slice(0, hoveredBin.index + 1).reduce((s, b) => s + b.count, 0);
    const pct = totalCount > 0 ? `${(bin.count / totalCount * 100).toFixed(1)}%` : "0%";
    const cumPct = totalCount > 0 ? `${(cumCount / totalCount * 100).toFixed(0)}%` : "0%";
    return {
      x: hoveredBin.x,
      y: hoveredBin.y,
      containerWidth: drawingWidth,
      containerHeight: drawingHeight,
      title: bin.label,
      items: [
        {
          id: String(hoveredBin.index),
          label,
          value: String(bin.count),
          detail: `${pct} \xB7 cum ${cumPct}`,
          color: resolvedPaint
        }
      ]
    };
  })() : null;
  const handleHistogramMove = (event) => {
    if (data.length === 0) return;
    const rect = event.currentTarget.getBoundingClientRect();
    const x = event.clientX - rect.left;
    const y = event.clientY - rect.top;
    const plotW = Math.max(1, drawingWidth - padding.left - padding.right);
    const frac = Math.max(0, Math.min(0.9999, (x - padding.left) / plotW));
    setHoveredBin({ index: Math.floor(frac * data.length), x, y });
  };
  return /* @__PURE__ */ jsx(Fragment, { children: /* @__PURE__ */ jsxs(
    "figure",
    {
      ref: figure,
      "data-ds-chart": true,
      "aria-busy": !chart.Engine || void 0,
      "data-chart-loaded": chart.Engine ? "" : void 0,
      "data-chart-kind": "histogram",
      "data-chart-series": series,
      "data-chart-width": width === void 0 ? "fluid" : "fixed",
      role: "img",
      "aria-label": label,
      style: { "--color-primary": resolvedPaint },
      className: chartFigure({
        series,
        fluid: width === void 0,
        class: `w-full overflow-hidden rounded-lg ${className}`
      }),
      onPointerMove: handleHistogramMove,
      onPointerLeave: () => setHoveredBin(null),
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
        chart.Engine ? (() => {
          const Engine = chart.Engine;
          return /* @__PURE__ */ jsxs(Fragment, { children: [
            /* @__PURE__ */ jsx(
              Engine,
              {
                data,
                width: drawingWidth,
                height: drawingHeight,
                padding,
                bandPadding: BAND_PADDING,
                countTicks,
                binTicks
              }
            ),
            statMarkers.length > 0 && /* @__PURE__ */ jsx(
              "svg",
              {
                "data-histogram-markers": "",
                "aria-hidden": "true",
                width: drawingWidth,
                height: drawingHeight,
                viewBox: `0 0 ${drawingWidth} ${drawingHeight}`,
                className: "pointer-events-none absolute inset-0 h-full w-full",
                children: statMarkers.map((marker) => /* @__PURE__ */ jsxs("g", { children: [
                  /* @__PURE__ */ jsx(
                    "line",
                    {
                      x1: marker.x,
                      x2: marker.x,
                      y1: padding.top,
                      y2: Math.max(padding.top, drawingHeight - padding.bottom),
                      stroke: marker.color,
                      strokeWidth: 1.25,
                      strokeDasharray: "3 2",
                      strokeOpacity: 0.85
                    }
                  ),
                  /* @__PURE__ */ jsx(
                    "text",
                    {
                      x: marker.anchor === "end" ? Math.max(padding.left + 2, marker.x - 4) : Math.min(drawingWidth - padding.right - 2, marker.x + 4),
                      y: marker.y,
                      textAnchor: marker.anchor,
                      fill: marker.color,
                      stroke: "var(--reddb-color-background)",
                      strokeWidth: 3,
                      paintOrder: "stroke",
                      className: "font-code text-caption font-medium numeric",
                      children: marker.label
                    }
                  )
                ] }, marker.id))
              }
            ),
            hoveredBin && data.length > 0 && (() => {
              const plotW = Math.max(1, drawingWidth - padding.left - padding.right);
              const bandW = plotW / data.length;
              return /* @__PURE__ */ jsx(
                "span",
                {
                  "data-histogram-highlight": "",
                  "aria-hidden": "true",
                  className: "pointer-events-none absolute bg-foreground/10",
                  style: {
                    left: `${padding.left + hoveredBin.index * bandW}px`,
                    top: `${padding.top}px`,
                    width: `${bandW}px`,
                    height: `${Math.max(0, drawingHeight - padding.top - padding.bottom)}px`
                  }
                }
              );
            })()
          ] });
        })() : /* @__PURE__ */ jsx(Fragment, { children: /* @__PURE__ */ jsx(
          "div",
          {
            "data-chart-placeholder": true,
            "aria-hidden": "true",
            className: "w-full",
            style: {
              height: height === void 0 ? `calc(var(--reddb-spatial-control-height-md) * ${ROWS})` : `${height}px`
            },
            children: /* @__PURE__ */ jsx(Skeleton, { shape: "column", className: "h-full max-w-none" })
          }
        ) }),
        /* @__PURE__ */ jsx(ChartHoverTooltip, { payload: hoverTooltip })
      ]
    }
  ) });
}
var Histogram_default = Histogram;
export {
  Histogram,
  Histogram_default as default
};

"use client";
import { jsx, jsxs } from "react/jsx-runtime";
import { useRef, useState } from "react";
import { ChartHoverTooltip } from "./ChartHoverTooltip.js";
import {
  buildHorizonBandPaths,
  formatCompactNumber,
  seriesColor
} from "../../src/core/dense-charts.js";
import { useVizSync, useVizSyncSnapshot } from "./viz-sync-context.js";
function HorizonChart({
  series,
  label = "Horizon telemetry",
  bands = 3,
  bandHeight = 30,
  unit = "number",
  format,
  className = ""
}) {
  const fmt = format ?? ((v) => formatCompactNumber(v, unit));
  const STRIP_W = 360;
  const containerRef = useRef(null);
  const sync = useVizSync();
  const syncSnap = useVizSyncSnapshot(sync);
  const [hovered, setHovered] = useState(null);
  const syncIdx = syncSnap.hoverX !== null ? Math.round(syncSnap.hoverX) : null;
  const activeIdx = hovered?.idx ?? syncIdx;
  const globalMax = Math.max(1e-9, ...series.flatMap((s) => s.values.filter(Number.isFinite)));
  const tooltip = (() => {
    if (!hovered) return null;
    const row = series.find((s) => s.id === hovered.seriesId);
    if (!row) return null;
    const val = row.values[hovered.idx];
    if (val === void 0) return null;
    return {
      x: hovered.x,
      y: hovered.y,
      containerWidth: hovered.w,
      containerHeight: hovered.h,
      title: `${row.label} \xB7 ${row.labels?.[hovered.idx] ?? `#${hovered.idx + 1}`}`,
      items: [
        {
          id: row.id,
          label: "Value",
          value: fmt(val),
          color: row.color ?? seriesColor(series.indexOf(row))
        }
      ]
    };
  })();
  function onStripMove(event, row) {
    const stripRect = event.currentTarget.getBoundingClientRect();
    const rootRect = containerRef.current?.getBoundingClientRect();
    if (!rootRect || row.values.length === 0) return;
    const frac = Math.max(0, Math.min(1, (event.clientX - stripRect.left) / Math.max(1, stripRect.width)));
    const idx = Math.round(frac * (row.values.length - 1));
    setHovered({
      seriesId: row.id,
      idx,
      x: event.clientX - rootRect.left,
      y: event.clientY - rootRect.top,
      w: rootRect.width,
      h: rootRect.height
    });
    sync?.setHoverX(idx, label);
  }
  return /* @__PURE__ */ jsxs(
    "figure",
    {
      ref: containerRef,
      "data-ds-chart": "",
      "data-chart-kind": "horizon-chart",
      "aria-label": label,
      className: `relative m-0 flex w-full min-w-0 flex-col gap-[var(--reddb-spatial-gap-sm)] ${className}`.trim(),
      onPointerLeave: () => {
        setHovered(null);
        sync?.setHoverX(null, label);
      },
      children: [
        series.map((row, rIdx) => {
          const paint = row.color ?? seriesColor(rIdx);
          const bandPaths = buildHorizonBandPaths(row.values, STRIP_W, bandHeight, bands, globalMax);
          const curIdx = activeIdx !== null ? Math.max(0, Math.min(row.values.length - 1, activeIdx)) : row.values.length - 1;
          const curVal = row.values[curIdx] ?? 0;
          return /* @__PURE__ */ jsxs("div", { className: "grid grid-cols-[minmax(96px,140px)_1fr_64px] items-center gap-[var(--reddb-spatial-gap-md)] min-w-0", children: [
            /* @__PURE__ */ jsx("span", { className: "truncate text-caption font-medium text-foreground", children: row.label }),
            /* @__PURE__ */ jsx(
              "div",
              {
                className: "relative w-full overflow-hidden rounded-sm bg-elevation-sunken-surface",
                style: { height: `${bandHeight}px` },
                onPointerMove: (e) => onStripMove(e, row),
                children: /* @__PURE__ */ jsxs(
                  "svg",
                  {
                    viewBox: `0 0 ${STRIP_W} ${bandHeight}`,
                    preserveAspectRatio: "none",
                    className: "block h-full w-full",
                    "aria-hidden": "true",
                    children: [
                      bandPaths.map((d, bIdx) => /* @__PURE__ */ jsx("path", { d, fill: paint, fillOpacity: Math.min(0.95, 0.22 + bIdx * 0.26) }, bIdx)),
                      activeIdx !== null && row.values.length > 1 && /* @__PURE__ */ jsx(
                        "line",
                        {
                          x1: curIdx / (row.values.length - 1) * STRIP_W,
                          x2: curIdx / (row.values.length - 1) * STRIP_W,
                          y1: 0,
                          y2: bandHeight,
                          stroke: "var(--reddb-color-foreground)",
                          strokeWidth: 1.2,
                          strokeOpacity: 0.7
                        }
                      )
                    ]
                  }
                )
              }
            ),
            /* @__PURE__ */ jsx("span", { className: "text-right font-code text-caption numeric text-foreground", children: fmt(curVal) })
          ] }, row.id);
        }),
        /* @__PURE__ */ jsx(ChartHoverTooltip, { payload: tooltip })
      ]
    }
  );
}
var HorizonChart_default = HorizonChart;
export {
  HorizonChart,
  HorizonChart_default as default
};

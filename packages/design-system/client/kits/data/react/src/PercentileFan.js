"use client";
import { Fragment, jsx, jsxs } from "react/jsx-runtime";
import { useEffect, useRef, useState } from "react";
import { ChartHoverTooltip } from "./ChartHoverTooltip.js";
import {
  buildPercentileFanGeometry,
  formatCompactNumber
} from "../../src/core/dense-charts.js";
import { niceTicks, projectValue } from "../../src/viz-core.js";
import { useVizSync, useVizSyncSnapshot } from "./viz-sync-context.js";
function PercentileFan({
  data,
  label = "Latency percentiles",
  color = "var(--reddb-color-series-1)",
  height = 220,
  unit = "duration-ms",
  format,
  className = ""
}) {
  const fmt = format ?? ((v) => formatCompactNumber(v, unit));
  const stageRef = useRef(null);
  const [width, setWidth] = useState(640);
  const [hovered, setHovered] = useState(null);
  const sync = useVizSync();
  const syncSnap = useVizSyncSnapshot(sync);
  useEffect(() => {
    const el = stageRef.current;
    if (!el || typeof ResizeObserver === "undefined") return;
    const obs = new ResizeObserver(([entry]) => {
      if (entry && entry.contentRect.width > 0) setWidth(Math.floor(entry.contentRect.width));
    });
    obs.observe(el);
    return () => obs.disconnect();
  }, []);
  const geom = buildPercentileFanGeometry(data, width, height);
  const yTicks = niceTicks(geom.yDomain, 4);
  const activeIdx = (() => {
    if (hovered) return hovered.idx;
    if (syncSnap.hoverX === null || data.length === 0) return null;
    let best = 0;
    let bestDist = Infinity;
    for (let i = 0; i < data.length; i++) {
      const dist = Math.abs(data[i].x - syncSnap.hoverX);
      if (dist < bestDist) {
        bestDist = dist;
        best = i;
      }
    }
    return best;
  })();
  const tooltip = hovered && data[hovered.idx] ? {
    x: hovered.x,
    y: hovered.y,
    containerWidth: width,
    containerHeight: height,
    title: data[hovered.idx].label ?? `#${hovered.idx + 1}`,
    items: [
      { id: "p99", label: "p99", value: fmt(data[hovered.idx].p99), color },
      { id: "p95", label: "p95", value: fmt(data[hovered.idx].p95), color },
      { id: "p90", label: "p90", value: fmt(data[hovered.idx].p90), color },
      { id: "p50", label: "p50 (median)", value: fmt(data[hovered.idx].p50), color: "var(--reddb-color-foreground)" }
    ]
  } : null;
  function onPointerMove(event) {
    if (data.length === 0) return;
    const rect = event.currentTarget.getBoundingClientRect();
    const x = event.clientX - rect.left;
    const y = event.clientY - rect.top;
    let best = 0;
    let bestDist = Infinity;
    for (let i = 0; i < geom.xs.length; i++) {
      const d = Math.abs(geom.xs[i] - x);
      if (d < bestDist) {
        bestDist = d;
        best = i;
      }
    }
    setHovered({ idx: best, x, y });
    sync?.setHoverX(data[best].x, label);
  }
  return /* @__PURE__ */ jsxs(
    "figure",
    {
      "data-ds-chart": "",
      "data-chart-kind": "percentile-fan",
      "aria-label": label,
      className: `relative m-0 flex w-full min-w-0 flex-col gap-[var(--reddb-spatial-gap-md)] ${className}`.trim(),
      children: [
        /* @__PURE__ */ jsxs(
          "div",
          {
            ref: stageRef,
            style: { height: `${height}px` },
            role: "img",
            "aria-label": label,
            className: "relative w-full min-w-0 select-none rounded-md",
            onPointerMove,
            onPointerLeave: () => {
              setHovered(null);
              sync?.setHoverX(null, label);
            },
            children: [
              /* @__PURE__ */ jsxs("svg", { width, height, viewBox: `0 0 ${width} ${height}`, className: "block h-full w-full", children: [
                yTicks.map((tick) => {
                  const ty = projectValue(tick, geom.yDomain, height - geom.padBottom, geom.padTop);
                  if (ty < geom.padTop - 2 || ty > height - geom.padBottom + 2) return null;
                  return /* @__PURE__ */ jsxs("g", { children: [
                    /* @__PURE__ */ jsx(
                      "line",
                      {
                        x1: geom.padLeft,
                        x2: width - geom.padRight,
                        y1: ty,
                        y2: ty,
                        stroke: "var(--reddb-color-border-muted)",
                        strokeOpacity: 0.5,
                        strokeDasharray: "2 3"
                      }
                    ),
                    /* @__PURE__ */ jsx(
                      "text",
                      {
                        x: geom.padLeft - 6,
                        y: ty + 3,
                        textAnchor: "end",
                        fill: "var(--reddb-color-ink-muted)",
                        className: "font-code text-caption numeric",
                        children: fmt(tick)
                      }
                    )
                  ] }, tick);
                }),
                geom.band99Path && /* @__PURE__ */ jsx("path", { d: geom.band99Path, fill: color, fillOpacity: 0.14 }),
                geom.band95Path && /* @__PURE__ */ jsx("path", { d: geom.band95Path, fill: color, fillOpacity: 0.26 }),
                geom.band90Path && /* @__PURE__ */ jsx("path", { d: geom.band90Path, fill: color, fillOpacity: 0.4 }),
                geom.medianPath && /* @__PURE__ */ jsx("path", { d: geom.medianPath, fill: "none", stroke: color, strokeWidth: 2, strokeLinejoin: "round" }),
                activeIdx !== null && geom.xs[activeIdx] !== void 0 && /* @__PURE__ */ jsxs(Fragment, { children: [
                  /* @__PURE__ */ jsx(
                    "line",
                    {
                      x1: geom.xs[activeIdx],
                      x2: geom.xs[activeIdx],
                      y1: geom.padTop,
                      y2: height - geom.padBottom,
                      stroke: "var(--reddb-color-ink-muted)",
                      strokeWidth: 1,
                      strokeDasharray: "3 2"
                    }
                  ),
                  /* @__PURE__ */ jsx(
                    "circle",
                    {
                      cx: geom.xs[activeIdx],
                      cy: geom.ys50[activeIdx],
                      r: 4,
                      fill: color,
                      stroke: "var(--reddb-color-background)",
                      strokeWidth: 1.5
                    }
                  ),
                  /* @__PURE__ */ jsx(
                    "circle",
                    {
                      cx: geom.xs[activeIdx],
                      cy: geom.ys99[activeIdx],
                      r: 3,
                      fill: color,
                      fillOpacity: 0.7,
                      stroke: "var(--reddb-color-background)",
                      strokeWidth: 1.2
                    }
                  )
                ] })
              ] }),
              /* @__PURE__ */ jsx(ChartHoverTooltip, { payload: tooltip })
            ]
          }
        ),
        /* @__PURE__ */ jsxs("div", { className: "flex flex-wrap items-center gap-[var(--reddb-spatial-gap-lg)] text-caption text-ink-muted", children: [
          /* @__PURE__ */ jsxs("span", { className: "inline-flex items-center gap-1.5", children: [
            /* @__PURE__ */ jsx("span", { className: "inline-block h-2 w-3 rounded-sm", style: { background: color, opacity: 0.18 } }),
            "p95\u2013p99"
          ] }),
          /* @__PURE__ */ jsxs("span", { className: "inline-flex items-center gap-1.5", children: [
            /* @__PURE__ */ jsx("span", { className: "inline-block h-2 w-3 rounded-sm", style: { background: color, opacity: 0.34 } }),
            "p90\u2013p95"
          ] }),
          /* @__PURE__ */ jsxs("span", { className: "inline-flex items-center gap-1.5", children: [
            /* @__PURE__ */ jsx("span", { className: "inline-block h-2 w-3 rounded-sm", style: { background: color, opacity: 0.52 } }),
            "p50\u2013p90"
          ] }),
          /* @__PURE__ */ jsxs("span", { className: "inline-flex items-center gap-1.5", children: [
            /* @__PURE__ */ jsx("span", { className: "inline-block h-0.5 w-3", style: { background: color } }),
            "p50 median"
          ] })
        ] })
      ]
    }
  );
}
var PercentileFan_default = PercentileFan;
export {
  PercentileFan,
  PercentileFan_default as default
};

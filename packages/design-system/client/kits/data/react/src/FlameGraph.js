"use client";
import { jsx, jsxs } from "react/jsx-runtime";
import { useEffect, useRef, useState } from "react";
import { quietControl } from "@reddb-io/design-system/base";
import { chartActionTarget } from "../../src/internal/frame-control-classes.js";
import { ChartHoverTooltip } from "./ChartHoverTooltip.js";
import {
  chartLabelSurface,
  chartRowSize,
  formatCompactNumber,
  layoutFlameGraph
} from "../../src/core/dense-charts.js";
function FlameGraph({
  root,
  label = "Execution flame graph",
  highlightQuery = "",
  rowHeight = 16,
  unit = "duration-ms",
  format,
  onZoom,
  className = ""
}) {
  const fmt = format ?? ((v) => formatCompactNumber(v, unit));
  const [zoomedId, setZoomedId] = useState(null);
  const containerRef = useRef(null);
  const stageRef = useRef(null);
  const [stageWidth, setStageWidth] = useState(640);
  const [hovered, setHovered] = useState(null);
  useEffect(() => {
    const el = stageRef.current;
    if (!el || typeof ResizeObserver === "undefined") return;
    const obs = new ResizeObserver(([entry]) => {
      if (entry && entry.contentRect.width > 0) setStageWidth(Math.floor(entry.contentRect.width));
    });
    obs.observe(el);
    return () => obs.disconnect();
  }, []);
  const layout = layoutFlameGraph(root, zoomedId);
  const query = highlightQuery.trim().toLowerCase();
  const rowSize = chartRowSize(rowHeight);
  const stageHeight = `calc(${layout.maxDepth + 1} * (${rowSize} + 1px) + 4px)`;
  const matchSummary = (() => {
    if (!query) return null;
    let count = 0;
    let selfSum = 0;
    for (const f of layout.frames) {
      if (f.name.toLowerCase().includes(query) || (f.category?.toLowerCase().includes(query) ?? false)) {
        count += 1;
        selfSum += f.selfValue;
      }
    }
    return { count, selfSum, pct: selfSum / layout.totalValue * 100 };
  })();
  function zoomTo(id) {
    const next = id === root.id ? null : id;
    setZoomedId(next);
    onZoom?.(next);
  }
  const tooltip = hovered ? {
    x: hovered.x,
    y: hovered.y,
    containerWidth: hovered.w,
    containerHeight: hovered.h,
    title: hovered.frame.name,
    subtitle: `${hovered.frame.category ? `${hovered.frame.category} \xB7 ` : ""}${fmt(hovered.frame.startTime)} \u2192 ${fmt(hovered.frame.endTime)}`,
    items: [
      {
        id: "total",
        label: "Total",
        value: fmt(hovered.frame.value),
        detail: `${hovered.frame.percentOfRoot.toFixed(1)}%`,
        color: hovered.frame.color
      },
      {
        id: "self",
        label: "Self",
        value: fmt(hovered.frame.selfValue),
        detail: `${(hovered.frame.selfValue / layout.totalValue * 100).toFixed(1)}%`
      }
    ]
  } : null;
  function onFrameMove(event, frame) {
    const rect = containerRef.current?.getBoundingClientRect();
    if (!rect) return;
    setHovered({
      frame,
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
      "data-chart-kind": "flame-graph",
      "aria-label": label,
      className: `relative m-0 flex w-full min-w-0 flex-col gap-[var(--reddb-spatial-gap-sm)] ${className}`.trim(),
      onPointerLeave: () => setHovered(null),
      onKeyDown: (e) => {
        if (e.key === "Escape" && zoomedId !== null) zoomTo(null);
      },
      children: [
        /* @__PURE__ */ jsxs("div", { className: "flex flex-wrap items-center justify-between gap-[var(--reddb-spatial-gap-sm)] rounded-sm border border-muted bg-elevation-sunken-surface px-[var(--reddb-spatial-inset-sm)] py-1 text-caption text-ink-muted", children: [
          /* @__PURE__ */ jsx("nav", { "aria-label": "Flame stack path", className: "flex min-w-0 flex-wrap items-center gap-[var(--reddb-spatial-gap-sm)] font-code", children: layout.breadcrumbs.map((crumb, idx) => /* @__PURE__ */ jsxs("span", { className: "inline-flex items-center gap-[var(--reddb-spatial-gap-sm)]", children: [
            idx > 0 && /* @__PURE__ */ jsx("span", { "aria-hidden": "true", className: "text-ink-muted", children: "\u203A" }),
            /* @__PURE__ */ jsx(
              "button",
              {
                type: "button",
                className: quietControl({
                  ink: idx === layout.breadcrumbs.length - 1 ? "foreground" : "muted",
                  class: `${chartActionTarget} rounded-sm px-1 py-0 text-caption font-code`
                }),
                onClick: () => zoomTo(crumb.id),
                children: crumb.name
              }
            )
          ] }, crumb.id)) }),
          /* @__PURE__ */ jsxs("div", { className: "flex items-center gap-[var(--reddb-spatial-gap-md)] font-code numeric", children: [
            matchSummary ? /* @__PURE__ */ jsxs("span", { "data-flame-matches": "", className: "text-foreground", children: [
              matchSummary.count,
              " match",
              matchSummary.count === 1 ? "" : "es",
              " \xB7 ",
              fmt(matchSummary.selfSum),
              " (",
              matchSummary.pct.toFixed(1),
              "%)"
            ] }) : /* @__PURE__ */ jsxs("span", { children: [
              layout.frames.length,
              " frames \xB7 ",
              fmt(layout.totalValue)
            ] }),
            zoomedId !== null && /* @__PURE__ */ jsx(
              "button",
              {
                type: "button",
                className: quietControl({ ink: "foreground", class: `${chartActionTarget} rounded-sm px-1.5 py-0 text-caption font-medium` }),
                onClick: () => zoomTo(null),
                children: "Reset zoom"
              }
            )
          ] })
        ] }),
        zoomedId !== null && /* @__PURE__ */ jsx(
          "button",
          {
            type: "button",
            "data-flame-minimap": "",
            "aria-label": "Reset flame graph zoom to full trace",
            onClick: () => zoomTo(null),
            className: quietControl({ ink: "muted", class: "relative min-h-[var(--reddb-spatial-target-min)] w-full overflow-hidden rounded-sm border border-muted bg-elevation-sunken-surface p-0" }),
            children: /* @__PURE__ */ jsx(
              "span",
              {
                "aria-hidden": "true",
                style: {
                  left: `${layout.windowStartFrac * 100}%`,
                  width: `${layout.windowWidthFrac * 100}%`
                },
                className: "absolute inset-y-0 bg-primary/40 border-x border-primary"
              }
            )
          }
        ),
        /* @__PURE__ */ jsx(
          "div",
          {
            "data-flame-ruler": "",
            "aria-hidden": "true",
            className: "relative flex h-4 w-full items-end justify-between border-b border-muted font-code text-caption numeric text-ink-muted",
            children: layout.ticks.map((tick) => /* @__PURE__ */ jsx("span", { children: fmt(tick.time) }, tick.frac))
          }
        ),
        /* @__PURE__ */ jsxs(
          "div",
          {
            ref: stageRef,
            className: "relative w-full overflow-hidden rounded-sm bg-elevation-sunken-surface",
            style: { height: stageHeight },
            children: [
              [0.25, 0.5, 0.75].map((gridFrac) => /* @__PURE__ */ jsx(
                "div",
                {
                  "aria-hidden": "true",
                  style: { left: `${gridFrac * 100}%` },
                  className: "pointer-events-none absolute inset-y-0 w-px bg-muted/60"
                },
                gridFrac
              )),
              layout.frames.map((frame) => {
                const pxWidth = frame.width * stageWidth;
                const matchesQuery = !query || frame.name.toLowerCase().includes(query) || (frame.category?.toLowerCase().includes(query) ?? false);
                const isHovered = hovered?.frame.id === frame.id;
                const dimmed = Boolean(query) && !matchesQuery || hovered !== null && !isHovered && hovered.frame.depth === frame.depth;
                return /* @__PURE__ */ jsxs(
                  "button",
                  {
                    type: "button",
                    "aria-label": frame.name,
                    "data-flame-frame": frame.id,
                    "data-flame-wait": frame.isWait ? "" : void 0,
                    style: {
                      left: `${frame.x0 * 100}%`,
                      width: `max(1px, calc(${frame.width * 100}% - 1px))`,
                      top: `calc(${frame.depth} * (${rowSize} + 1px) + 2px)`,
                      height: rowSize,
                      background: frame.isWait ? `repeating-linear-gradient(-45deg, ${chartLabelSurface(frame.color)}, ${chartLabelSurface(frame.color)} 3px, var(--reddb-color-elevation-sunken-surface) 3px, var(--reddb-color-elevation-sunken-surface) 6px)` : chartLabelSurface(frame.color),
                      opacity: dimmed ? 0.28 : isHovered ? 1 : frame.isWait ? 0.78 : 0.92
                    },
                    className: quietControl({
                      ink: "foreground",
                      class: "absolute flex items-center overflow-hidden rounded-none border-b border-background/50 px-1 text-left font-code text-caption leading-tight text-foreground"
                    }),
                    onPointerEnter: (e) => onFrameMove(e, frame),
                    onPointerMove: (e) => onFrameMove(e, frame),
                    onClick: () => zoomTo(frame.id),
                    children: [
                      pxWidth >= 38 && /* @__PURE__ */ jsx("span", { className: "truncate font-medium", children: frame.name }),
                      frame.selfRatio > 0.25 && !frame.isWait && /* @__PURE__ */ jsx(
                        "span",
                        {
                          "aria-hidden": "true",
                          style: { width: `${Math.min(100, frame.selfRatio * 100)}%` },
                          className: "pointer-events-none absolute bottom-0 left-0 h-0.5 bg-background/60"
                        }
                      )
                    ]
                  },
                  frame.id
                );
              })
            ]
          }
        ),
        /* @__PURE__ */ jsx(ChartHoverTooltip, { payload: tooltip })
      ]
    }
  );
}
var FlameGraph_default = FlameGraph;
export {
  FlameGraph,
  FlameGraph_default as default
};

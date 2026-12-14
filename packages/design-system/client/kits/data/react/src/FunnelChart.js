"use client";
import { jsx, jsxs } from "react/jsx-runtime";
import { useEffect, useRef, useState } from "react";
import { quietControl } from "@reddb-io/design-system/base";
import { ChartHoverTooltip } from "./ChartHoverTooltip.js";
import {
  chartRowSize,
  buildFunnelModel,
  buildFunnelTrapezoids,
  formatCompactNumber
} from "../../src/core/dense-charts.js";
import { useVizSync, useVizSyncSnapshot } from "./viz-sync-context.js";
function FunnelChart({
  stages,
  label = "Conversion funnel",
  stageHeight = 36,
  unit = "number",
  format,
  onSelect,
  className = ""
}) {
  const fmt = format ?? ((v) => formatCompactNumber(v, unit));
  const model = buildFunnelModel(stages);
  const sync = useVizSync();
  const syncSnap = useVizSyncSnapshot(sync);
  const containerRef = useRef(null);
  const stageRef = useRef(null);
  const [figureWidth, setFigureWidth] = useState(420);
  const [funnelWidth, setFunnelWidth] = useState(220);
  const [hovered, setHovered] = useState(null);
  useEffect(() => {
    if (typeof ResizeObserver === "undefined") return;
    const obs = new ResizeObserver((entries) => {
      for (const entry of entries) {
        const w = Math.floor(entry.contentRect.width);
        if (w <= 0) continue;
        if (entry.target === containerRef.current) setFigureWidth(w);
        if (entry.target === stageRef.current) setFunnelWidth(w);
      }
    });
    if (containerRef.current) obs.observe(containerRef.current);
    if (stageRef.current) obs.observe(stageRef.current);
    return () => obs.disconnect();
  }, []);
  const compact = figureWidth > 0 && figureWidth < 360;
  const trapezoids = buildFunnelTrapezoids(model, funnelWidth, stageHeight, fmt);
  const rowSize = chartRowSize(stageHeight);
  const totalHeight = Math.max(stageHeight, model.length * stageHeight);
  const activeId = hovered?.stage.id ?? syncSnap.selectedCategory;
  const tooltip = hovered ? {
    x: hovered.x,
    y: hovered.y,
    containerWidth: hovered.w,
    containerHeight: hovered.h,
    title: hovered.stage.label,
    items: [
      {
        id: "vol",
        label: "Volume",
        value: fmt(hovered.stage.value),
        detail: `${(hovered.stage.ratioOfTop * 100).toFixed(1)}% of total`,
        color: hovered.stage.color
      },
      {
        id: "conv",
        label: "Step conversion",
        value: `${hovered.stage.stepConversion.toFixed(1)}%`,
        detail: hovered.stage.dropOffPercent > 0 ? `\u2212${hovered.stage.dropOffPercent.toFixed(1)}% drop` : void 0
      }
    ]
  } : null;
  function onStagePointer(event, stage) {
    const rect = containerRef.current?.getBoundingClientRect();
    if (!rect) return;
    setHovered({
      stage,
      x: event.clientX - rect.left,
      y: event.clientY - rect.top,
      w: rect.width,
      h: rect.height
    });
  }
  function selectStage(id) {
    sync?.toggleCategory(id);
    onSelect?.(id);
  }
  return /* @__PURE__ */ jsxs(
    "figure",
    {
      ref: containerRef,
      "data-ds-chart": "",
      "data-chart-kind": "funnel-chart",
      "data-funnel-compact": compact ? "" : void 0,
      "aria-label": label,
      className: `relative m-0 grid w-full min-w-0 items-start gap-[var(--reddb-spatial-gap-md)] ${compact ? "grid-cols-[minmax(82px,112px)_1fr]" : "grid-cols-[minmax(88px,120px)_1fr_76px]"} ${className}`.trim(),
      onPointerLeave: () => setHovered(null),
      children: [
        /* @__PURE__ */ jsx("div", { className: "flex min-w-0 flex-col", children: model.map((stage) => {
          const dimmed = activeId !== null && activeId !== stage.id;
          return /* @__PURE__ */ jsxs(
            "button",
            {
              type: "button",
              "data-funnel-stage": stage.id,
              "aria-pressed": syncSnap.selectedCategory === stage.id,
              style: { height: rowSize, opacity: dimmed ? 0.42 : 1 },
              className: quietControl({
                ink: "foreground",
                class: "flex w-full flex-col justify-center rounded-sm px-[var(--reddb-spatial-gap-sm)] text-left"
              }),
              onPointerEnter: (e) => onStagePointer(e, stage),
              onPointerMove: (e) => onStagePointer(e, stage),
              onClick: () => selectStage(stage.id),
              children: [
                /* @__PURE__ */ jsx("span", { className: "truncate text-caption font-medium text-foreground", children: stage.label }),
                compact && /* @__PURE__ */ jsxs("span", { className: "font-code text-caption numeric text-ink-muted", children: [
                  (stage.ratioOfTop * 100).toFixed(1),
                  "%"
                ] })
              ]
            },
            stage.id
          );
        }) }),
        /* @__PURE__ */ jsx(
          "div",
          {
            ref: stageRef,
            style: { height: `calc(${Math.max(1, model.length)} * ${rowSize})` },
            className: "relative min-w-0 w-full overflow-hidden rounded-sm bg-elevation-sunken-surface",
            children: /* @__PURE__ */ jsx(
              "svg",
              {
                width: funnelWidth,
                preserveAspectRatio: "none",
                height: totalHeight,
                viewBox: `0 0 ${funnelWidth} ${totalHeight}`,
                role: "group",
                "aria-label": `${label} silhouette`,
                className: "block h-full w-full",
                children: trapezoids.map((trap) => {
                  const isFocused = activeId === trap.stage.id;
                  const dimmed = activeId !== null && !isFocused;
                  return /* @__PURE__ */ jsxs(
                    "g",
                    {
                      "data-funnel-trapezoid": trap.stage.id,
                      "data-label-placement": trap.labelPlacement,
                      style: { opacity: dimmed ? 0.36 : 1 },
                      className: "cursor-pointer transition-opacity duration-[var(--reddb-motion-press-duration)]",
                      onPointerEnter: (e) => onStagePointer(e, trap.stage),
                      onPointerMove: (e) => onStagePointer(e, trap.stage),
                      onClick: () => selectStage(trap.stage.id),
                      children: [
                        /* @__PURE__ */ jsx(
                          "path",
                          {
                            d: trap.path,
                            fill: trap.stage.color,
                            stroke: isFocused ? "var(--reddb-color-foreground)" : "var(--reddb-color-background)",
                            strokeWidth: isFocused ? 1.75 : 1.5,
                            strokeLinejoin: "round"
                          }
                        ),
                        trap.labelPlacement === "outside" && /* @__PURE__ */ jsx(
                          "line",
                          {
                            x1: trap.leaderStartX,
                            x2: trap.leaderEndX,
                            y1: trap.midY,
                            y2: trap.midY,
                            stroke: trap.stage.color,
                            strokeWidth: 1.25,
                            strokeOpacity: 0.8,
                            className: "pointer-events-none"
                          }
                        ),
                        /* @__PURE__ */ jsx(
                          "text",
                          {
                            "data-funnel-value": trap.stage.id,
                            x: trap.labelX,
                            y: trap.midY,
                            textAnchor: trap.labelPlacement === "inside" ? "middle" : "start",
                            dominantBaseline: "middle",
                            fill: trap.labelPlacement === "inside" ? "var(--reddb-color-background)" : "var(--reddb-color-foreground)",
                            className: "pointer-events-none font-code text-caption font-medium numeric",
                            children: trap.valueText
                          }
                        )
                      ]
                    },
                    trap.stage.id
                  );
                })
              }
            )
          }
        ),
        !compact && /* @__PURE__ */ jsx("div", { className: "flex min-w-0 flex-col", children: model.map((stage) => {
          const dimmed = activeId !== null && activeId !== stage.id;
          return /* @__PURE__ */ jsxs(
            "div",
            {
              style: { height: rowSize, opacity: dimmed ? 0.42 : 1 },
              className: "flex flex-col justify-center text-right font-code text-caption numeric transition-opacity duration-[var(--reddb-motion-press-duration)]",
              children: [
                /* @__PURE__ */ jsxs("span", { className: "font-medium text-foreground", children: [
                  (stage.ratioOfTop * 100).toFixed(1),
                  "%"
                ] }),
                /* @__PURE__ */ jsxs("span", { className: "text-ink-muted", children: [
                  "step ",
                  stage.stepConversion.toFixed(0),
                  "%"
                ] })
              ]
            },
            stage.id
          );
        }) }),
        /* @__PURE__ */ jsx(ChartHoverTooltip, { payload: tooltip })
      ]
    }
  );
}
var FunnelChart_default = FunnelChart;
export {
  FunnelChart,
  FunnelChart_default as default
};

"use client";
import { jsx, jsxs } from "react/jsx-runtime";
import { useRef, useState } from "react";
import { ChartHoverTooltip } from "./ChartHoverTooltip.js";
import {
  dumbbellDomain,
  formatCompactNumber
} from "../../src/core/dense-charts.js";
import { projectValue } from "../../src/viz-core.js";
function DumbbellChart({
  items,
  label = "Before vs after comparison",
  beforeLabel = "Before",
  afterLabel = "After",
  lowerIsBetter = false,
  unit = "number",
  format,
  className = ""
}) {
  const fmt = format ?? ((v) => formatCompactNumber(v, unit));
  const dom = dumbbellDomain(items);
  const containerRef = useRef(null);
  const [hovered, setHovered] = useState(null);
  function isImproved(item) {
    return lowerIsBetter ? item.after <= item.before : item.after >= item.before;
  }
  const tooltip = (() => {
    if (!hovered) return null;
    const item = hovered.item;
    const delta = item.after - item.before;
    const pct = Math.abs(item.before) > 1e-9 ? delta / Math.abs(item.before) * 100 : null;
    const toneColor = isImproved(item) ? "var(--reddb-color-feedback-success-fill)" : "var(--reddb-color-feedback-danger-fill)";
    return {
      x: hovered.x,
      y: hovered.y,
      containerWidth: hovered.w,
      containerHeight: hovered.h,
      title: item.label,
      subtitle: pct !== null ? `${delta >= 0 ? "+" : ""}${fmt(delta)} (${pct >= 0 ? "+" : ""}${pct.toFixed(1)}%)` : void 0,
      items: [
        { id: "before", label: beforeLabel, value: fmt(item.before), color: "var(--reddb-color-ink-muted)" },
        { id: "after", label: afterLabel, value: fmt(item.after), color: toneColor }
      ]
    };
  })();
  function onRowMove(event, item) {
    const rect = containerRef.current?.getBoundingClientRect();
    if (!rect) return;
    setHovered({
      item,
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
      "data-chart-kind": "dumbbell-chart",
      "aria-label": label,
      className: `relative m-0 flex w-full min-w-0 flex-col gap-[var(--reddb-spatial-gap-md)] ${className}`.trim(),
      onPointerLeave: () => setHovered(null),
      children: [
        /* @__PURE__ */ jsxs("div", { className: "flex flex-wrap items-center gap-[var(--reddb-spatial-layout-gap-sm)] text-caption text-ink-muted", children: [
          /* @__PURE__ */ jsxs("span", { className: "inline-flex items-center gap-1.5", children: [
            /* @__PURE__ */ jsx("span", { className: "inline-block size-2.5 rounded-full border-2 border-ink-muted bg-background" }),
            beforeLabel
          ] }),
          /* @__PURE__ */ jsxs("span", { className: "inline-flex items-center gap-1.5", children: [
            /* @__PURE__ */ jsx("span", { className: "inline-block size-2.5 rounded-full bg-feedback-success-fill" }),
            afterLabel,
            " (improved)"
          ] }),
          /* @__PURE__ */ jsxs("span", { className: "inline-flex items-center gap-1.5", children: [
            /* @__PURE__ */ jsx("span", { className: "inline-block size-2.5 rounded-full bg-feedback-danger-fill" }),
            afterLabel,
            " (regressed)"
          ] })
        ] }),
        items.map((item) => {
          const pBefore = projectValue(item.before, dom, 4, 96);
          const pAfter = projectValue(item.after, dom, 4, 96);
          const left = Math.min(pBefore, pAfter);
          const span = Math.max(0.5, Math.abs(pAfter - pBefore));
          const improved = isImproved(item);
          const toneColor = improved ? "var(--reddb-color-feedback-success-fill)" : "var(--reddb-color-feedback-danger-fill)";
          const pct = Math.abs(item.before) > 1e-9 ? (item.after - item.before) / Math.abs(item.before) * 100 : null;
          const dimmed = hovered !== null && hovered.item.id !== item.id;
          return /* @__PURE__ */ jsxs(
            "div",
            {
              "data-dumbbell-row": item.id,
              style: { opacity: dimmed ? 0.38 : 1 },
              className: "grid grid-cols-[minmax(100px,148px)_1fr_68px] items-center gap-2.5 min-w-0 transition-opacity duration-[var(--reddb-motion-press-duration)]",
              onPointerEnter: (e) => onRowMove(e, item),
              onPointerMove: (e) => onRowMove(e, item),
              children: [
                /* @__PURE__ */ jsx("span", { className: "truncate text-caption font-medium text-foreground", children: item.label }),
                /* @__PURE__ */ jsxs("div", { className: "relative h-[var(--reddb-spatial-control-height-sm)] w-full", children: [
                  /* @__PURE__ */ jsx("div", { className: "absolute inset-x-0 top-1/2 h-px -translate-y-1/2 bg-muted" }),
                  /* @__PURE__ */ jsx(
                    "div",
                    {
                      className: "absolute top-1/2 h-0.5 -translate-y-1/2 rounded-full",
                      style: { left: `${left}%`, width: `${span}%`, background: toneColor }
                    }
                  ),
                  /* @__PURE__ */ jsx(
                    "span",
                    {
                      className: "absolute top-1/2 size-2.5 -translate-x-1/2 -translate-y-1/2 rounded-full border-2 border-ink-muted bg-background",
                      style: { left: `${pBefore}%` }
                    }
                  ),
                  /* @__PURE__ */ jsx(
                    "span",
                    {
                      className: "absolute top-1/2 size-3 -translate-x-1/2 -translate-y-1/2 rounded-full border-2 border-background",
                      style: { left: `${pAfter}%`, background: toneColor }
                    }
                  )
                ] }),
                /* @__PURE__ */ jsx(
                  "span",
                  {
                    className: "text-right font-code text-caption font-medium numeric text-foreground",
                    children: pct !== null ? `${pct >= 0 ? "+" : ""}${pct.toFixed(1)}%` : fmt(item.after)
                  }
                )
              ]
            },
            item.id
          );
        }),
        /* @__PURE__ */ jsx(ChartHoverTooltip, { payload: tooltip })
      ]
    }
  );
}
var DumbbellChart_default = DumbbellChart;
export {
  DumbbellChart,
  DumbbellChart_default as default
};

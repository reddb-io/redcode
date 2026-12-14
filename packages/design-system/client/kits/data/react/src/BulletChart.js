"use client";
import { jsx, jsxs } from "react/jsx-runtime";
import { useRef, useState } from "react";
import { ChartHoverTooltip } from "./ChartHoverTooltip.js";
import {
  bulletItemPercent,
  formatCompactNumber,
  seriesColor
} from "../../src/core/dense-charts.js";
function BulletChart({
  items,
  label = "Bullet metrics",
  format,
  className = ""
}) {
  const containerRef = useRef(null);
  const [hovered, setHovered] = useState(null);
  function fmt(value, item) {
    return format ? format(value, item) : formatCompactNumber(value, item.unit ?? "number");
  }
  const tooltip = (() => {
    if (!hovered) return null;
    const { item, color } = hovered;
    const diff = item.value - item.target;
    const pct = Math.abs(item.target) > 1e-9 ? diff / Math.abs(item.target) * 100 : null;
    return {
      x: hovered.x,
      y: hovered.y,
      containerWidth: hovered.w,
      containerHeight: hovered.h,
      title: item.label,
      subtitle: item.subtitle,
      items: [
        {
          id: "actual",
          label: "Actual",
          value: fmt(item.value, item),
          detail: pct !== null ? `${pct >= 0 ? "+" : ""}${pct.toFixed(1)}% vs target` : void 0,
          color
        },
        {
          id: "target",
          label: "Target",
          value: fmt(item.target, item),
          color: "var(--reddb-color-foreground)"
        }
      ]
    };
  })();
  function onRowMove(event, item, color) {
    const rect = containerRef.current?.getBoundingClientRect();
    if (!rect) return;
    setHovered({
      item,
      color,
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
      "data-chart-kind": "bullet-chart",
      "aria-label": label,
      className: `relative m-0 flex w-full min-w-0 flex-col gap-2.5 ${className}`.trim(),
      onPointerLeave: () => setHovered(null),
      children: [
        items.map((item, idx) => {
          const maxVal = item.max ?? Math.max(item.value, item.target, item.ranges?.[2] ?? 0, 1);
          const [r1, r2, r3] = item.ranges ?? [maxVal * 0.5, maxVal * 0.8, maxVal];
          const valPct = bulletItemPercent(item.value, maxVal);
          const targetPct = bulletItemPercent(item.target, maxVal);
          const paint = item.color ?? seriesColor(idx);
          const dimmed = hovered !== null && hovered.item.id !== item.id;
          return /* @__PURE__ */ jsxs(
            "div",
            {
              "data-bullet-row": item.id,
              style: { opacity: dimmed ? 0.42 : 1 },
              className: "grid grid-cols-[minmax(100px,150px)_1fr_72px] items-center gap-2.5 min-w-0 transition-opacity duration-[var(--reddb-motion-press-duration)]",
              onPointerEnter: (e) => onRowMove(e, item, paint),
              onPointerMove: (e) => onRowMove(e, item, paint),
              children: [
                /* @__PURE__ */ jsxs("div", { className: "flex min-w-0 flex-col", children: [
                  /* @__PURE__ */ jsx("span", { className: "truncate text-caption font-medium text-foreground", children: item.label }),
                  item.subtitle && /* @__PURE__ */ jsx("span", { className: "truncate text-caption text-ink-muted", children: item.subtitle })
                ] }),
                /* @__PURE__ */ jsxs("div", { className: "relative h-[var(--reddb-spatial-control-height-sm)] w-full overflow-hidden rounded-sm bg-elevation-sunken-surface", children: [
                  /* @__PURE__ */ jsx("div", { className: "absolute inset-y-0 left-0 bg-foreground/8", style: { width: `${bulletItemPercent(r3, maxVal)}%` } }),
                  /* @__PURE__ */ jsx("div", { className: "absolute inset-y-0 left-0 bg-foreground/12", style: { width: `${bulletItemPercent(r2, maxVal)}%` } }),
                  /* @__PURE__ */ jsx("div", { className: "absolute inset-y-0 left-0 bg-foreground/18", style: { width: `${bulletItemPercent(r1, maxVal)}%` } }),
                  /* @__PURE__ */ jsx(
                    "div",
                    {
                      className: "absolute top-1.5 bottom-1.5 left-0 rounded-r-sm transition-[width] duration-[var(--reddb-motion-slide-duration)] ease-[var(--reddb-easing-spring)]",
                      style: { width: `${valPct}%`, background: paint }
                    }
                  ),
                  /* @__PURE__ */ jsx(
                    "div",
                    {
                      "aria-hidden": "true",
                      className: "absolute top-0.5 bottom-0.5 w-0.5 rounded-full bg-foreground",
                      style: { left: `calc(${targetPct}% - 1px)` }
                    }
                  )
                ] }),
                /* @__PURE__ */ jsx("span", { className: "text-right font-code text-caption font-medium numeric text-foreground", children: fmt(item.value, item) })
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
var BulletChart_default = BulletChart;
export {
  BulletChart,
  BulletChart_default as default
};

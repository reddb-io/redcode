"use client";
import { jsx, jsxs } from "react/jsx-runtime";
import { useRef, useState, useLayoutEffect } from "react";
import { RadialContent } from "@reddb-io/design-system/base";
import { circularFocus, circularModel } from "../../src/core/circular-chart.js";
import { ChartHoverTooltip } from "./ChartHoverTooltip.js";
import Mark from "./VisualizationMark.js";
function CircularPlot({ data, label, thickness, selected, palette, labels, format, height, center, onSelect }) {
  const ref = useRef(null), [box, setBox] = useState({ width: 640, height: 320 });
  const [hovered, setHovered] = useState(null);
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const measure = ({ width: width2, height: height2 }) => {
      if (width2 > 0 && height2 > 0) {
        setBox((previous) => previous.width === width2 && previous.height === height2 ? previous : { width: width2, height: height2 });
      }
    };
    measure(el.getBoundingClientRect());
    if (typeof ResizeObserver === "undefined") return;
    const observer = new ResizeObserver(([entry]) => {
      if (entry) measure(entry.contentRect);
    });
    observer.observe(el);
    return () => observer.disconnect();
  }, []);
  const { width, height: h } = box, diameter = Math.max(1, Math.min(width, h) - 16), centerSize = diameter * (1 - (thickness ?? 1)) * 0.9;
  const model = circularModel(data, thickness, selected, palette);
  const activeSliceId = hovered?.id ?? selected ?? null;
  const hoveredSlice = hovered ? model.slices.find((s) => s.id === hovered.id) ?? null : null;
  const activeReading = hoveredSlice ? { total: model.reading.total, value: hoveredSlice.value, percent: hoveredSlice.fraction * 100, selected: hoveredSlice } : model.reading;
  const tooltipPayload = hovered && hoveredSlice ? {
    x: hovered.x,
    y: hovered.y,
    containerWidth: width,
    containerHeight: h,
    title: hoveredSlice.label,
    items: [
      {
        id: hoveredSlice.id,
        label,
        value: format(hoveredSlice.value),
        detail: `${(hoveredSlice.fraction * 100).toFixed(1)}%`,
        color: hoveredSlice.paint
      }
    ]
  } : null;
  const pointerCoords = (event) => {
    const rect = ref.current?.getBoundingClientRect();
    if (!rect) return { x: width / 2, y: h / 2 };
    return { x: event.clientX - rect.left, y: event.clientY - rect.top };
  };
  return /* @__PURE__ */ jsxs("div", { ref, role: "group", "aria-label": `${label} slices`, onKeyDown: (event) => circularFocus(event.nativeEvent), onPointerLeave: () => setHovered(null), "data-circular-plot": true, className: `relative grid min-h-0 min-w-0 place-items-center ${height === "100%" ? "flex-1" : "shrink-0"}`, style: { height }, children: [
    /* @__PURE__ */ jsx("svg", { width, height: h, viewBox: `0 0 ${width} ${h}`, role: "group", "aria-label": label, children: model.slices.filter((slice) => slice.path).map((slice) => {
      const isFocused = activeSliceId === slice.id;
      const isDimmed = activeSliceId !== null && !isFocused;
      const sliceScale = hovered?.id === slice.id ? diameter * 1.035 / 200 : diameter / 200;
      return /* @__PURE__ */ jsxs("g", { children: [
        /* @__PURE__ */ jsx(Mark, { id: slice.id, label: `${slice.label}: ${format(slice.value)} (${(slice.fraction * 100).toFixed(1)}%)`, selected: selected ?? "", onSelect, children: /* @__PURE__ */ jsx(
          "path",
          {
            "data-slice": slice.id,
            d: slice.path,
            transform: `translate(${width / 2} ${h / 2}) scale(${sliceScale})`,
            fill: slice.paint,
            stroke: isFocused ? "var(--reddb-color-foreground)" : "var(--reddb-color-background)",
            strokeWidth: isFocused ? 2 : 1,
            style: { opacity: isDimmed ? 0.36 : 1 },
            className: "transition-[transform,opacity] duration-[var(--reddb-motion-press-duration)] ease-[var(--reddb-easing-spring)]",
            onPointerEnter: (event) => {
              const { x, y } = pointerCoords(event);
              setHovered({ id: slice.id, x, y });
            },
            onPointerMove: (event) => {
              const { x, y } = pointerCoords(event);
              setHovered({ id: slice.id, x, y });
            },
            onPointerLeave: () => setHovered((prev) => prev?.id === slice.id ? null : prev)
          }
        ) }),
        labels !== "none" && slice.fraction >= 0.08 && diameter >= 160 && /* @__PURE__ */ jsx("text", { x: width / 2 + slice.centroid[0] * diameter / 200, y: h / 2 + slice.centroid[1] * diameter / 200, textAnchor: "middle", dominantBaseline: "middle", fill: "var(--reddb-color-foreground)", stroke: "var(--reddb-color-background)", strokeWidth: 3, paintOrder: "stroke", className: "pointer-events-none text-caption", children: labels === "percent" ? `${(slice.fraction * 100).toFixed(0)}%` : format(slice.value) })
      ] }, slice.id);
    }) }),
    thickness !== void 0 && /* @__PURE__ */ jsx("div", { "data-donut-center": true, className: "pointer-events-none absolute grid place-items-center overflow-hidden", style: { width: centerSize, height: centerSize }, children: center ? center(activeReading) : /* @__PURE__ */ jsx(RadialContent, { title: activeReading.total ? activeReading.selected?.label ?? "Total" : "No contributions", value: format(activeReading.value) }) }),
    !model.reading.total && thickness === void 0 && /* @__PURE__ */ jsx("span", { "data-circular-empty": true, className: "absolute text-caption text-ink-muted", children: "No contributions" }),
    /* @__PURE__ */ jsx(ChartHoverTooltip, { payload: tooltipPayload })
  ] });
}
export {
  CircularPlot as default
};

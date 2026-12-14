"use client";
import { Fragment, jsx, jsxs } from "react/jsx-runtime";
import { Fragment as Fragment2, useState } from "react";
import { useControllableValue } from "@reddb-io/design-system/base";
import Frame from "./VisualizationFrame.js";
import Mark from "./VisualizationMark.js";
import {
  edge,
  mutedInk,
  seriesColor,
  tint,
  short
} from "../../src/visualization.js";
import Canvas from "./ChartCanvas.js";
import {
  radarData,
  radarPoint,
  radarFraction
} from "../../src/radar.js";
function Radar(props) {
  const {
    axes,
    data,
    label = "Radar",
    description,
    width,
    height,
    size = "lg",
    selected: initialSelected = "",
    onSelectedChange,
    interactive = true,
    detailHref,
    className = ""
  } = props;
  const [selected, setSelected] = useControllableValue(
    props.selected,
    initialSelected,
    props.onSelectedChange
  );
  const [hoveredSeries, setHoveredSeries] = useState(null);
  function select(id) {
    setSelected(id);
  }
  const series = radarData(axes, data);
  const rows = series.map((s) => ({
    ...s,
    value: axes.map((a) => `${a.label}: ${s.values[a.id] ?? "unavailable"}`).join(" \xB7 ")
  }));
  return /* @__PURE__ */ jsx(Fragment, { children: /* @__PURE__ */ jsx(
    Frame,
    {
      kind: "Radar",
      label,
      description,
      width,
      height,
      widthUnits: 5,
      size,
      selected,
      detailHref,
      rows,
      legend: series,
      onSelect: interactive ? select : void 0,
      className,
      children: ({ width: w, height: h }) => {
        const cx = w / 2;
        const cy = h / 2;
        const hPad = w < 360 ? 58 : 78;
        const radius = Math.max(24, Math.min(w / 2 - hPad, h / 2 - 34));
        return /* @__PURE__ */ jsx(Fragment, { children: /* @__PURE__ */ jsxs(Canvas, { width: w, height: h, label, children: [
          [0.25, 0.5, 0.75, 1].map((fraction, index) => {
            return /* @__PURE__ */ jsxs(Fragment2, { children: [
              /* @__PURE__ */ jsx(
                "polygon",
                {
                  points: axes.map((_, i) => {
                    const p = radarPoint(
                      i,
                      axes.length,
                      fraction,
                      cx,
                      cy,
                      radius
                    );
                    return `${p.x},${p.y}`;
                  }).join(" "),
                  fill: "none",
                  stroke: edge,
                  strokeOpacity: fraction === 1 ? 0.9 : 0.55
                }
              ),
              /* @__PURE__ */ jsx(
                "text",
                {
                  x: cx + 4,
                  y: cy - radius * fraction + 3,
                  fill: mutedInk,
                  className: "pointer-events-none font-code text-caption numeric",
                  children: Math.round(fraction * 100)
                }
              )
            ] }, index);
          }),
          axes.map((axis, i) => {
            const p = radarPoint(i, axes.length, 1, cx, cy, radius);
            const l = radarPoint(i, axes.length, w < 360 ? 1.12 : 1.14, cx, cy, radius);
            return /* @__PURE__ */ jsxs(Fragment2, { children: [
              /* @__PURE__ */ jsx("line", { x1: cx, y1: cy, x2: p.x, y2: p.y, stroke: edge, strokeOpacity: 0.65 }),
              /* @__PURE__ */ jsx(
                "text",
                {
                  x: l.x,
                  y: l.y,
                  textAnchor: Math.abs(l.x - cx) < 1 ? "middle" : l.x > cx ? "start" : "end",
                  dominantBaseline: "middle",
                  fill: mutedInk,
                  className: "text-caption",
                  children: short(axis.label, w < 360 ? 12 : 22)
                }
              )
            ] }, i);
          }),
          series.map((s) => {
            const complete = axes.every((a) => s.values[a.id] != null);
            const path = axes.map((a, i) => {
              const v = s.values[a.id];
              if (v == null) return "";
              const p = radarPoint(
                i,
                axes.length,
                radarFraction(v, a),
                cx,
                cy,
                radius
              );
              return `${i === 0 || s.values[axes[i - 1].id] == null ? "M" : "L"}${p.x},${p.y}`;
            }).join(" ") + (complete ? " Z" : "");
            const activeId = hoveredSeries ?? (selected || null);
            const isFocused = activeId === s.id;
            const isDimmed = activeId !== null && !isFocused;
            return /* @__PURE__ */ jsx(Fragment2, { children: /* @__PURE__ */ jsx(
              Mark,
              {
                id: s.id,
                label: rows.find((r) => r.id === s.id).value,
                selected,
                onSelect: interactive ? select : void 0,
                children: /* @__PURE__ */ jsxs(
                  "g",
                  {
                    style: { opacity: isDimmed ? 0.26 : 1 },
                    className: "transition-opacity duration-[var(--reddb-motion-press-duration)]",
                    onPointerEnter: () => setHoveredSeries(s.id),
                    onPointerLeave: () => setHoveredSeries((prev) => prev === s.id ? null : prev),
                    children: [
                      /* @__PURE__ */ jsx(
                        "path",
                        {
                          d: path,
                          fill: complete ? tint(seriesColor(s.series, s.color), 14) : "none",
                          fillOpacity: complete ? isFocused ? 0.68 : 0.45 : 0,
                          stroke: seriesColor(s.series, s.color),
                          strokeWidth: isFocused ? 2.75 : 1.75
                        }
                      ),
                      axes.map((a, i) => {
                        return /* @__PURE__ */ jsx(Fragment2, { children: s.values[a.id] != null ? (() => {
                          const p = radarPoint(
                            i,
                            axes.length,
                            radarFraction(s.values[a.id], a),
                            cx,
                            cy,
                            radius
                          );
                          return /* @__PURE__ */ jsx(
                            "circle",
                            {
                              cx: p.x,
                              cy: p.y,
                              r: isFocused ? 4 : 3,
                              fill: seriesColor(s.series, s.color),
                              stroke: "var(--reddb-color-background)",
                              strokeWidth: 1
                            }
                          );
                        })() : null }, i);
                      })
                    ]
                  }
                )
              }
            ) }, s.id);
          })
        ] }) });
      }
    }
  ) });
}
var Radar_default = Radar;
export {
  Radar,
  Radar_default as default
};

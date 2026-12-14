"use client";
import { Fragment, jsx, jsxs } from "react/jsx-runtime";
import { useState } from "react";
import { quietControl } from "@reddb-io/design-system/base";
import { ChartHoverTooltip } from "./ChartHoverTooltip.js";
import {
  buildSmallMultiplesModel,
  formatCompactNumber
} from "../../src/core/dense-charts.js";
import { useVizSync, useVizSyncSnapshot } from "./viz-sync-context.js";
function SmallMultiples({
  series,
  label = "Small multiples",
  sharedScale = true,
  minTileWidth = 172,
  unit = "number",
  format,
  onSelect,
  className = ""
}) {
  const fmt = format ?? ((v) => formatCompactNumber(v, unit));
  const TILE_W = 180;
  const TILE_H = 56;
  const model = buildSmallMultiplesModel(series, TILE_W, TILE_H, sharedScale);
  const sync = useVizSync();
  const syncSnap = useVizSyncSnapshot(sync);
  const [hoveredTile, setHoveredTile] = useState(null);
  const syncIndex = syncSnap.hoverX !== null ? Math.round(syncSnap.hoverX) : null;
  const activeIdx = hoveredTile?.pointIdx ?? syncIndex;
  const tooltip = (() => {
    if (!hoveredTile) return null;
    const tile = model.tiles.find((t) => t.id === hoveredTile.id);
    const pt = tile?.points[hoveredTile.pointIdx];
    if (!tile || !pt) return null;
    return {
      x: hoveredTile.x,
      y: hoveredTile.y,
      containerWidth: hoveredTile.w,
      containerHeight: hoveredTile.h,
      title: `${tile.label} \xB7 ${pt.label}`,
      items: [{ id: tile.id, label: tile.subtitle ?? "Value", value: fmt(pt.value), color: tile.color }]
    };
  })();
  function onTileMove(event, tileId, count) {
    if (count === 0) return;
    const rect = event.currentTarget.getBoundingClientRect();
    const x = event.clientX - rect.left;
    const y = event.clientY - rect.top;
    const frac = Math.max(0, Math.min(1, x / Math.max(1, rect.width)));
    const idx = Math.round(frac * (count - 1));
    setHoveredTile({ id: tileId, pointIdx: idx, x, y, w: rect.width, h: rect.height });
    sync?.setHoverX(idx, label);
  }
  return /* @__PURE__ */ jsx(
    "div",
    {
      "data-ds-chart": "",
      "data-chart-kind": "small-multiples",
      role: "region",
      "aria-label": label,
      style: { gridTemplateColumns: `repeat(auto-fill, minmax(${minTileWidth}px, 1fr))` },
      className: `grid gap-[var(--reddb-spatial-gap-sm)] w-full min-w-0 ${className}`.trim(),
      children: model.tiles.map((tile) => {
        const isDimmed = syncSnap.selectedCategory !== null && syncSnap.selectedCategory !== tile.id;
        const activePt = activeIdx !== null ? tile.points[Math.max(0, Math.min(tile.points.length - 1, activeIdx))] : null;
        return /* @__PURE__ */ jsxs(
          "div",
          {
            "data-small-multiple-tile": tile.id,
            role: "button",
            tabIndex: 0,
            "aria-pressed": syncSnap.selectedCategory === tile.id,
            style: { opacity: isDimmed ? 0.42 : 1 },
            className: quietControl({ ink: "foreground", class: "relative flex flex-col gap-1.5 rounded-md border border-muted bg-elevation-sunken-surface p-[var(--reddb-spatial-inset-sm)] text-left" }),
            onPointerMove: (e) => onTileMove(e, tile.id, tile.points.length),
            onPointerLeave: () => {
              setHoveredTile((prev) => prev?.id === tile.id ? null : prev);
              sync?.setHoverX(null, label);
            },
            onClick: () => {
              sync?.toggleCategory(tile.id);
              onSelect?.(tile.id);
            },
            onKeyDown: (e) => {
              if (e.key === "Enter" || e.key === " ") {
                e.preventDefault();
                sync?.toggleCategory(tile.id);
                onSelect?.(tile.id);
              }
            },
            children: [
              /* @__PURE__ */ jsxs("div", { className: "flex items-baseline justify-between gap-[var(--reddb-spatial-gap-md)] min-w-0", children: [
                /* @__PURE__ */ jsx("span", { className: "truncate text-caption font-medium text-foreground", children: tile.label }),
                /* @__PURE__ */ jsx("span", { className: "shrink-0 font-code text-caption font-medium numeric text-foreground", children: fmt(activePt ? activePt.value : tile.latest) })
              ] }),
              (tile.subtitle || tile.deltaPercent !== null) && /* @__PURE__ */ jsxs("div", { className: "flex items-center justify-between gap-[var(--reddb-spatial-gap-md)] text-caption text-ink-muted", children: [
                /* @__PURE__ */ jsx("span", { className: "truncate", children: tile.subtitle ?? "" }),
                tile.deltaPercent !== null && /* @__PURE__ */ jsxs(
                  "span",
                  {
                    className: "shrink-0 font-code numeric",
                    style: {
                      color: tile.deltaPercent >= 0 ? "var(--reddb-color-feedback-success-foreground)" : "var(--reddb-color-feedback-danger-foreground)"
                    },
                    children: [
                      tile.deltaPercent >= 0 ? "+" : "",
                      tile.deltaPercent.toFixed(1),
                      "%"
                    ]
                  }
                )
              ] }),
              /* @__PURE__ */ jsxs("svg", { viewBox: `0 0 ${TILE_W} ${TILE_H}`, className: "h-14 w-full overflow-visible", "aria-hidden": "true", children: [
                tile.areaPath && /* @__PURE__ */ jsx("path", { d: tile.areaPath, fill: tile.color, fillOpacity: 0.14 }),
                tile.linePath && /* @__PURE__ */ jsx(
                  "path",
                  {
                    d: tile.linePath,
                    fill: "none",
                    stroke: tile.color,
                    strokeWidth: 1.75,
                    strokeLinejoin: "round",
                    strokeLinecap: "round"
                  }
                ),
                activePt && /* @__PURE__ */ jsxs(Fragment, { children: [
                  /* @__PURE__ */ jsx(
                    "line",
                    {
                      x1: activePt.x,
                      x2: activePt.x,
                      y1: 2,
                      y2: TILE_H - 2,
                      stroke: "var(--reddb-color-ink-muted)",
                      strokeWidth: 1,
                      strokeDasharray: "2 2"
                    }
                  ),
                  /* @__PURE__ */ jsx(
                    "circle",
                    {
                      cx: activePt.x,
                      cy: activePt.y,
                      r: 3.5,
                      fill: tile.color,
                      stroke: "var(--reddb-color-background)",
                      strokeWidth: 1.5
                    }
                  )
                ] })
              ] }),
              hoveredTile?.id === tile.id && /* @__PURE__ */ jsx(ChartHoverTooltip, { payload: tooltip })
            ]
          },
          tile.id
        );
      })
    }
  );
}
var SmallMultiples_default = SmallMultiples;
export {
  SmallMultiples,
  SmallMultiples_default as default
};

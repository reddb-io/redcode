"use client";
import { jsx, jsxs } from "react/jsx-runtime";
import { useRef, useState } from "react";
import { ChartHoverTooltip } from "./ChartHoverTooltip.js";
import {
  chartLabelSurface,
  formatCompactNumber,
  stateSegmentColor,
  stateTimelineDomain
} from "../../src/core/dense-charts.js";
import { projectValue } from "../../src/viz-core.js";
import { useVizSync, useVizSyncSnapshot } from "./viz-sync-context.js";
function StateTimeline({
  rows,
  label = "State timeline",
  rowHeight = 24,
  formatTime = (t) => formatCompactNumber(t, "duration-ms"),
  className = ""
}) {
  const domain = stateTimelineDomain(rows);
  const containerRef = useRef(null);
  const sync = useVizSync();
  const syncSnap = useVizSyncSnapshot(sync);
  const [hovered, setHovered] = useState(null);
  const syncCursorPercent = syncSnap.hoverX !== null && syncSnap.hoverX >= domain.min && syncSnap.hoverX <= domain.max ? projectValue(syncSnap.hoverX, domain, 0, 100) : null;
  const tooltip = hovered ? {
    x: hovered.x,
    y: hovered.y,
    containerWidth: hovered.w,
    containerHeight: hovered.h,
    title: hovered.rowLabel,
    items: [
      {
        id: "state",
        label: hovered.seg.state,
        value: formatTime(Math.max(0, hovered.seg.end - hovered.seg.start)),
        detail: hovered.seg.detail,
        color: stateSegmentColor(hovered.seg)
      }
    ]
  } : null;
  function onSegmentMove(event, rowLabel, seg) {
    const rect = containerRef.current?.getBoundingClientRect();
    if (!rect) return;
    setHovered({
      rowLabel,
      seg,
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
      "data-chart-kind": "state-timeline",
      "aria-label": label,
      className: `relative m-0 flex w-full min-w-0 flex-col gap-1.5 ${className}`.trim(),
      onPointerLeave: () => {
        setHovered(null);
        sync?.setHoverX(null, label);
      },
      children: [
        rows.map((row) => /* @__PURE__ */ jsxs("div", { className: "grid grid-cols-[minmax(88px,132px)_1fr] items-center gap-[var(--reddb-spatial-gap-md)] min-w-0", children: [
          /* @__PURE__ */ jsx("span", { className: "truncate font-code text-caption text-ink-muted", children: row.label }),
          /* @__PURE__ */ jsxs(
            "div",
            {
              className: "relative w-full overflow-hidden rounded-sm bg-elevation-sunken-surface",
              style: { height: `${rowHeight}px` },
              children: [
                row.segments.map((seg, idx) => {
                  const leftPct = projectValue(seg.start, domain, 0, 100);
                  const rightPct = projectValue(seg.end, domain, 0, 100);
                  const widthPct = Math.max(0.5, rightPct - leftPct);
                  const active = hovered?.seg === seg;
                  const dimmed = hovered !== null && hovered.seg.state !== seg.state;
                  return /* @__PURE__ */ jsx(
                    "div",
                    {
                      "data-timeline-segment": seg.state,
                      style: {
                        left: `${leftPct}%`,
                        width: `${widthPct}%`,
                        background: chartLabelSurface(stateSegmentColor(seg)),
                        opacity: dimmed ? 0.35 : active ? 1 : 0.88
                      },
                      className: "absolute inset-y-0.5 flex items-center overflow-hidden rounded-sm px-1.5 text-caption font-medium text-foreground transition-opacity duration-[var(--reddb-motion-press-duration)]",
                      onPointerMove: (e) => onSegmentMove(e, row.label, seg),
                      children: widthPct >= 14 && /* @__PURE__ */ jsx("span", { className: "truncate", children: seg.state })
                    },
                    `${row.id}-${idx}`
                  );
                }),
                syncCursorPercent !== null && /* @__PURE__ */ jsx(
                  "div",
                  {
                    "aria-hidden": "true",
                    style: { left: `${syncCursorPercent}%` },
                    className: "pointer-events-none absolute inset-y-0 w-px bg-foreground/70"
                  }
                )
              ]
            }
          )
        ] }, row.id)),
        /* @__PURE__ */ jsx(ChartHoverTooltip, { payload: tooltip })
      ]
    }
  );
}
var StateTimeline_default = StateTimeline;
export {
  StateTimeline,
  StateTimeline_default as default
};

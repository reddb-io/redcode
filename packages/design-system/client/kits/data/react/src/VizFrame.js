import { Fragment, jsx, jsxs } from "react/jsx-runtime";
import { useEffect, useRef, useState } from "react";
import { ControlSizeReactContext, LoadingIndicator, quietControl } from "@reddb-io/design-system/base";
import { chartActionTarget } from "../../src/internal/frame-control-classes.js";
import { vizFrame } from "../../src/viz-frame.variants.js";
import {
  formatCompactNumber
} from "../../src/viz-core.js";
import {
  downloadTextFile,
  exportStageSvg,
  serializeVizCsv,
  slugifyFilename,
  vizTableColumns
} from "../../src/core/viz-export.js";
import { useVizSync, useVizSyncSnapshot } from "./viz-sync-context.js";
function defaultStateMessage(state) {
  switch (state) {
    case "loading":
      return "Loading visualization\u2026";
    case "empty":
      return "No data available for this query.";
    case "error":
      return "Unable to render visualization.";
    case "truncated":
      return "Showing downsampled view for large dataset.";
    default:
      return "";
  }
}
function VizFrame({
  title,
  subtitle,
  surface = "card",
  state = "ready",
  stateMessage,
  showScaleToggle = false,
  scaleMode,
  onScaleModeChange,
  tableRows,
  exportable = false,
  live = false,
  streamPaused = false,
  pendingCount = 0,
  onStreamPausedChange,
  onTogglePause,
  stats = null,
  statsUnit = "number",
  compact = false,
  expandable = false,
  expanded,
  onExpandedChange,
  className = "",
  toolbar,
  legend,
  footer,
  children
}) {
  const sync = useVizSync();
  const syncSnap = useVizSyncSnapshot(sync);
  const [localScale, setLocalScale] = useState("linear");
  const [localExpanded, setLocalExpanded] = useState(false);
  const [viewMode, setViewMode] = useState("chart");
  const stageRef = useRef(null);
  const activeScale = scaleMode ?? (sync ? syncSnap.scaleMode : localScale);
  const isExpanded = expanded ?? localExpanded;
  const styles = vizFrame({ surface, compact: compact && !isExpanded });
  const message = stateMessage ?? defaultStateMessage(state);
  const hasTable = Boolean(tableRows && tableRows.length > 0);
  const tableColumns = hasTable && tableRows ? vizTableColumns(tableRows) : [];
  const hasBuiltInControls = live || showScaleToggle || hasTable || exportable || expandable;
  function toggleExpanded(next) {
    const value = next ?? !isExpanded;
    setLocalExpanded(value);
    onExpandedChange?.(value);
  }
  useEffect(() => {
    if (!isExpanded) return;
    const onKey = (e) => {
      if (e.key === "Escape") toggleExpanded(false);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [isExpanded]);
  function selectScale(next) {
    setLocalScale(next);
    sync?.setScaleMode(next);
    onScaleModeChange?.(next);
  }
  return /* @__PURE__ */ jsxs(ControlSizeReactContext.Provider, { value: "sm", children: [
    isExpanded && /* @__PURE__ */ jsx(
      "button",
      {
        type: "button",
        "aria-label": `Close expanded ${title}`,
        onClick: () => toggleExpanded(false),
        className: quietControl({ class: "fixed inset-0 z-[var(--reddb-layer-modal)] border-0 bg-scrim p-0" })
      }
    ),
    /* @__PURE__ */ jsxs(
      "section",
      {
        "data-viz-frame": "",
        "data-viz-surface": surface,
        "data-viz-compact": compact ? "" : void 0,
        "data-viz-expanded": isExpanded ? "" : void 0,
        "data-viz-state": state,
        "data-viz-scale": activeScale,
        "data-viz-view": viewMode,
        "aria-label": title,
        className: styles.root({
          class: isExpanded ? `fixed inset-[var(--reddb-spatial-inset-md)] z-[var(--reddb-layer-modal)] h-auto w-auto shadow-elevation-overlay ${className}` : className
        }),
        children: [
          /* @__PURE__ */ jsxs("header", { className: styles.header(), children: [
            /* @__PURE__ */ jsxs("div", { className: styles.heading(), children: [
              /* @__PURE__ */ jsxs("div", { className: "flex flex-row items-center gap-[var(--reddb-spatial-gap-sm)] min-w-0", children: [
                /* @__PURE__ */ jsx("h3", { className: styles.title(), children: title }),
                live && /* @__PURE__ */ jsxs(
                  "button",
                  {
                    type: "button",
                    "data-viz-live-pill": "",
                    "data-paused": streamPaused ? "" : void 0,
                    "aria-pressed": streamPaused,
                    onClick: () => onStreamPausedChange ? onStreamPausedChange(!streamPaused) : onTogglePause?.(),
                    className: quietControl({
                      ink: "foreground",
                      class: `${chartActionTarget} inline-flex items-center gap-1.5 rounded-full border px-[var(--reddb-spatial-inset-sm)] py-0.5 text-caption font-medium numeric ${streamPaused ? "border-feedback-warning-border bg-feedback-warning-surface text-feedback-warning-foreground" : "border-feedback-success-border bg-feedback-success-surface text-feedback-success-foreground"}`
                    }),
                    children: [
                      /* @__PURE__ */ jsx(
                        "span",
                        {
                          "aria-hidden": "true",
                          className: `inline-block size-1.5 rounded-full ${streamPaused ? "bg-feedback-warning-fill" : "bg-feedback-success-fill motion-safe:animate-pulse reddb-motion-loop"}`
                        }
                      ),
                      streamPaused ? `Paused${pendingCount > 0 ? ` \xB7 +${pendingCount}` : ""}` : "Live"
                    ]
                  }
                )
              ] }),
              subtitle && /* @__PURE__ */ jsx("p", { className: styles.subtitle(), children: subtitle })
            ] }),
            (toolbar || hasBuiltInControls) && /* @__PURE__ */ jsxs("div", { className: styles.toolbar(), children: [
              showScaleToggle && /* @__PURE__ */ jsx(
                "div",
                {
                  role: "group",
                  "aria-label": "Scale mode",
                  className: "inline-flex items-center rounded-md border border-muted bg-elevation-sunken-surface p-0.5 text-caption",
                  children: [
                    ["linear", "Lin"],
                    ["log", "Log"],
                    ["normalized", "%"]
                  ].map(([mode, label]) => /* @__PURE__ */ jsx(
                    "button",
                    {
                      type: "button",
                      "aria-pressed": activeScale === mode,
                      onClick: () => selectScale(mode),
                      className: quietControl({
                        ink: activeScale === mode ? "foreground" : "muted",
                        class: `${chartActionTarget} rounded-sm px-1.5 py-0.5 font-code text-caption ${activeScale === mode ? "bg-elevation-raised-surface" : ""}`
                      }),
                      children: label
                    },
                    mode
                  ))
                }
              ),
              hasTable && /* @__PURE__ */ jsxs(
                "div",
                {
                  role: "group",
                  "aria-label": "Visualization view",
                  className: "inline-flex items-center rounded-md border border-muted bg-elevation-sunken-surface p-0.5 text-caption",
                  children: [
                    /* @__PURE__ */ jsx(
                      "button",
                      {
                        type: "button",
                        "aria-pressed": viewMode === "chart",
                        onClick: () => setViewMode("chart"),
                        className: quietControl({
                          ink: viewMode === "chart" ? "foreground" : "muted",
                          class: `${chartActionTarget} rounded-sm px-1.5 py-0.5 text-caption ${viewMode === "chart" ? "bg-elevation-raised-surface" : ""}`
                        }),
                        children: "Chart"
                      }
                    ),
                    /* @__PURE__ */ jsx(
                      "button",
                      {
                        type: "button",
                        "aria-pressed": viewMode === "table",
                        onClick: () => setViewMode("table"),
                        className: quietControl({
                          ink: viewMode === "table" ? "foreground" : "muted",
                          class: `${chartActionTarget} rounded-sm px-1.5 py-0.5 text-caption ${viewMode === "table" ? "bg-elevation-raised-surface" : ""}`
                        }),
                        children: "Table"
                      }
                    )
                  ]
                }
              ),
              exportable && /* @__PURE__ */ jsxs("div", { className: "inline-flex items-center gap-[var(--reddb-spatial-gap-sm)] text-caption", children: [
                /* @__PURE__ */ jsx(
                  "button",
                  {
                    type: "button",
                    onClick: () => exportStageSvg(stageRef.current, slugifyFilename(title, "svg")),
                    className: quietControl({ ink: "muted", class: `${chartActionTarget} rounded-sm border border-muted bg-elevation-sunken-surface px-1.5 py-0.5 text-caption` }),
                    "aria-label": `Export ${title} as SVG`,
                    children: "SVG"
                  }
                ),
                hasTable && tableRows && /* @__PURE__ */ jsx(
                  "button",
                  {
                    type: "button",
                    onClick: () => downloadTextFile(
                      slugifyFilename(title, "csv"),
                      serializeVizCsv(tableRows),
                      "text/csv;charset=utf-8"
                    ),
                    className: quietControl({ ink: "muted", class: `${chartActionTarget} rounded-sm border border-muted bg-elevation-sunken-surface px-1.5 py-0.5 text-caption` }),
                    "aria-label": `Export ${title} as CSV`,
                    children: "CSV"
                  }
                )
              ] }),
              toolbar,
              expandable && /* @__PURE__ */ jsx(
                "button",
                {
                  type: "button",
                  "data-viz-expand": "",
                  "aria-pressed": isExpanded,
                  "aria-label": isExpanded ? `Collapse ${title}` : `Expand ${title} to full screen`,
                  onClick: () => toggleExpanded(),
                  className: quietControl({
                    ink: isExpanded ? "foreground" : "muted",
                    class: `${chartActionTarget} rounded-sm border border-muted bg-elevation-sunken-surface px-1.5 py-0.5 font-code text-caption leading-tight`
                  }),
                  children: isExpanded ? "\xD7" : "\u2922"
                }
              )
            ] })
          ] }),
          /* @__PURE__ */ jsx("div", { ref: stageRef, className: styles.stage(), children: state === "ready" || state === "truncated" ? /* @__PURE__ */ jsxs(Fragment, { children: [
            state === "truncated" && /* @__PURE__ */ jsx("div", { role: "status", className: styles.notice(), children: /* @__PURE__ */ jsx("span", { children: message }) }),
            viewMode === "table" && tableRows && tableRows.length > 0 ? /* @__PURE__ */ jsx("div", { className: "max-h-72 overflow-auto rounded-md border border-muted bg-elevation-sunken-surface", children: /* @__PURE__ */ jsxs("table", { className: "w-full border-collapse text-left text-caption numeric", children: [
              /* @__PURE__ */ jsx("thead", { className: "sticky top-0 bg-elevation-raised-surface text-ink-muted", children: /* @__PURE__ */ jsxs("tr", { children: [
                /* @__PURE__ */ jsx("th", { className: "border-b border-muted px-2.5 py-1.5 font-medium", children: "Label" }),
                tableColumns.map((col) => /* @__PURE__ */ jsx("th", { className: "border-b border-muted px-2.5 py-1.5 text-right font-medium", children: col }, col))
              ] }) }),
              /* @__PURE__ */ jsx("tbody", { children: tableRows.map((row, idx) => /* @__PURE__ */ jsxs(
                "tr",
                {
                  className: "border-b border-muted/60 last:border-b-0 hover:bg-state-hover",
                  children: [
                    /* @__PURE__ */ jsx("td", { className: "px-2.5 py-1 font-medium text-foreground", children: row.label }),
                    tableColumns.map((col) => /* @__PURE__ */ jsx("td", { className: "px-2.5 py-1 text-right font-code text-ink-muted", children: row.values[col] ?? "\u2014" }, col))
                  ]
                },
                `${row.label}-${idx}`
              )) })
            ] }) }) : children
          ] }) : state === "loading" ? /* @__PURE__ */ jsx("div", { role: "status", "aria-busy": "true", className: styles.state(), children: /* @__PURE__ */ jsx(LoadingIndicator, { label: message, size: "sm" }) }) : /* @__PURE__ */ jsx("div", { role: state === "error" ? "alert" : "status", className: styles.state(), children: /* @__PURE__ */ jsx("span", { children: message }) }) }),
          legend && /* @__PURE__ */ jsx("div", { className: styles.legend(), children: legend }),
          (footer || stats) && /* @__PURE__ */ jsxs("footer", { className: styles.footer(), children: [
            stats && /* @__PURE__ */ jsxs(
              "div",
              {
                "data-viz-stats-footer": "",
                className: "flex flex-row flex-wrap items-center gap-[var(--reddb-spatial-gap-lg)] font-code text-caption numeric text-ink-muted",
                children: [
                  /* @__PURE__ */ jsxs("span", { children: [
                    "min ",
                    /* @__PURE__ */ jsx("strong", { className: "text-foreground", children: formatCompactNumber(stats.min, statsUnit) })
                  ] }),
                  /* @__PURE__ */ jsxs("span", { children: [
                    "avg ",
                    /* @__PURE__ */ jsx("strong", { className: "text-foreground", children: formatCompactNumber(stats.avg, statsUnit) })
                  ] }),
                  /* @__PURE__ */ jsxs("span", { children: [
                    "p95 ",
                    /* @__PURE__ */ jsx("strong", { className: "text-foreground", children: formatCompactNumber(stats.p95, statsUnit) })
                  ] }),
                  /* @__PURE__ */ jsxs("span", { children: [
                    "max ",
                    /* @__PURE__ */ jsx("strong", { className: "text-foreground", children: formatCompactNumber(stats.max, statsUnit) })
                  ] })
                ]
              }
            ),
            footer
          ] })
        ]
      }
    )
  ] });
}
export {
  VizFrame
};

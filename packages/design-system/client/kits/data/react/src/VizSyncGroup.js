import { jsx, jsxs } from "react/jsx-runtime";
import { useEffect, useRef } from "react";
import { quietControl } from "@reddb-io/design-system/base";
import { chartActionTarget } from "../../src/internal/frame-control-classes.js";
import {
  createVizSyncStore
} from "../../src/core/viz-sync.js";
import { VizSyncContext, useVizSyncSnapshot } from "./viz-sync-context.js";
function VizSyncGroup({
  store: externalStore,
  label = "Synchronized visualizations",
  showBar = true,
  initialScaleMode = "linear",
  onSnapshotChange,
  onChange,
  className = "",
  children
}) {
  const internalRef = useRef(null);
  if (!internalRef.current) {
    internalRef.current = createVizSyncStore({ scaleMode: initialScaleMode });
  }
  const syncStore = externalStore ?? internalRef.current;
  const snapshot = useVizSyncSnapshot(syncStore);
  const reportSnapshot = onSnapshotChange ?? onChange;
  useEffect(() => {
    if (reportSnapshot) return syncStore.subscribe(reportSnapshot);
  }, [syncStore, reportSnapshot]);
  const hasActiveState = snapshot.brushRange !== null || snapshot.selectedCategory !== null || snapshot.pinnedPoint !== null || snapshot.scaleMode !== "linear";
  return /* @__PURE__ */ jsx(VizSyncContext.Provider, { value: syncStore, children: /* @__PURE__ */ jsxs(
    "div",
    {
      "data-viz-sync-group": "",
      "data-viz-sync-active": hasActiveState ? "" : void 0,
      role: "group",
      "aria-label": label,
      className: `flex flex-col gap-[var(--reddb-spatial-gap-md)] min-w-0 w-full ${className}`.trim(),
      children: [
        showBar && hasActiveState && /* @__PURE__ */ jsxs(
          "div",
          {
            "data-viz-sync-bar": "",
            role: "status",
            className: "flex flex-row flex-wrap items-center justify-between gap-[var(--reddb-spatial-gap-sm)] rounded-md border border-muted bg-elevation-sunken-surface px-[var(--reddb-spatial-inset-sm)] py-[var(--reddb-spatial-gap-sm)] text-caption text-ink-muted",
            children: [
              /* @__PURE__ */ jsxs("div", { className: "flex flex-row flex-wrap items-center gap-[var(--reddb-spatial-gap-sm)]", children: [
                snapshot.brushRange && /* @__PURE__ */ jsxs("span", { className: "inline-flex items-center gap-[var(--reddb-spatial-gap-sm)] rounded-sm bg-elevation-raised-surface px-[var(--reddb-spatial-inset-sm)] py-0.5 font-code numeric text-foreground border border-muted", children: [
                  "Zoomed window",
                  /* @__PURE__ */ jsx(
                    "button",
                    {
                      type: "button",
                      className: quietControl({ ink: "muted", class: `${chartActionTarget} rounded-sm px-1` }),
                      "aria-label": "Clear zoom",
                      onClick: () => syncStore.setBrushRange(null),
                      children: "\xD7"
                    }
                  )
                ] }),
                snapshot.selectedCategory && /* @__PURE__ */ jsxs("span", { className: "inline-flex items-center gap-[var(--reddb-spatial-gap-sm)] rounded-sm bg-elevation-raised-surface px-[var(--reddb-spatial-inset-sm)] py-0.5 text-foreground border border-muted", children: [
                  "Filter: ",
                  /* @__PURE__ */ jsx("strong", { className: "font-medium", children: snapshot.selectedCategory }),
                  /* @__PURE__ */ jsx(
                    "button",
                    {
                      type: "button",
                      className: quietControl({ ink: "muted", class: `${chartActionTarget} rounded-sm px-1` }),
                      "aria-label": "Clear category filter",
                      onClick: () => syncStore.toggleCategory(null),
                      children: "\xD7"
                    }
                  )
                ] }),
                snapshot.pinnedPoint && /* @__PURE__ */ jsxs("span", { className: "inline-flex items-center gap-[var(--reddb-spatial-gap-sm)] rounded-sm bg-elevation-raised-surface px-[var(--reddb-spatial-inset-sm)] py-0.5 font-code numeric text-foreground border border-muted", children: [
                  "Pin A: ",
                  snapshot.pinnedPoint.label,
                  /* @__PURE__ */ jsx(
                    "button",
                    {
                      type: "button",
                      className: quietControl({ ink: "muted", class: `${chartActionTarget} rounded-sm px-1` }),
                      "aria-label": "Unpin comparison anchor",
                      onClick: () => syncStore.setPinnedPoint(null),
                      children: "\xD7"
                    }
                  )
                ] }),
                snapshot.scaleMode !== "linear" && /* @__PURE__ */ jsxs("span", { className: "inline-flex items-center gap-[var(--reddb-spatial-gap-sm)] rounded-sm bg-elevation-raised-surface px-[var(--reddb-spatial-inset-sm)] py-0.5 font-code text-foreground border border-muted", children: [
                  "Scale: ",
                  snapshot.scaleMode
                ] })
              ] }),
              /* @__PURE__ */ jsx(
                "button",
                {
                  type: "button",
                  className: quietControl({ ink: "foreground", class: `${chartActionTarget} rounded-sm px-[var(--reddb-spatial-inset-sm)] py-0.5 text-caption font-medium` }),
                  onClick: () => syncStore.resetAll(),
                  children: "Reset all"
                }
              )
            ]
          }
        ),
        typeof children === "function" ? children(snapshot, syncStore) : children
      ]
    }
  ) });
}
export {
  VizSyncGroup
};

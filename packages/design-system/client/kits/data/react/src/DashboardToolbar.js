import { jsx, jsxs } from "react/jsx-runtime";
import { quietControl } from "@reddb-io/design-system/base";
import { ControlSizeReactContext, Heading } from "@reddb-io/design-system/base";
import { dashboardToolbar } from "../../src/dashboard-toolbar.variants.js";
function formatRefresh(ms) {
  return ms < 1e3 ? `${ms}ms` : `${ms / 1e3}s`;
}
function DashboardToolbar({
  title,
  level = 1,
  subtitle,
  live = false,
  paused = false,
  onPausedChange,
  onTogglePause,
  refreshMs = 1e3,
  refreshOptions = [500, 1e3, 2e3, 5e3],
  onRefreshChange,
  facets = [],
  activeFacets = {},
  onFacetChange,
  onClear,
  onClearFilters,
  fullscreen = false,
  onFullscreenChange,
  onToggleFullscreen,
  className = "",
  actions
}) {
  const styles = dashboardToolbar();
  const activeFilterCount = Object.values(activeFacets).filter(Boolean).length;
  return /* @__PURE__ */ jsx(ControlSizeReactContext.Provider, { value: "sm", children: /* @__PURE__ */ jsxs(
    "header",
    {
      "data-dashboard-toolbar": "",
      "data-live": live ? "" : void 0,
      "data-paused": paused ? "" : void 0,
      className: styles.root({ class: className }),
      children: [
        /* @__PURE__ */ jsxs("div", { className: styles.identity(), children: [
          /* @__PURE__ */ jsxs("div", { className: "flex min-w-0 items-baseline gap-[var(--reddb-spatial-gap-sm)]", children: [
            /* @__PURE__ */ jsx(Heading, { level, role: "heading", className: "m-0 truncate text-label font-bold text-foreground", children: title }),
            subtitle && /* @__PURE__ */ jsx("span", { className: "truncate font-code text-caption text-ink-muted", children: subtitle })
          ] }),
          live && /* @__PURE__ */ jsxs(
            "button",
            {
              type: "button",
              "data-dashboard-live-toggle": "",
              "aria-pressed": paused,
              onClick: () => onPausedChange ? onPausedChange(!paused) : onTogglePause?.(),
              className: quietControl({
                ink: "foreground",
                class: `${styles.live()} inline-flex shrink-0 items-center justify-center gap-[var(--reddb-spatial-gap-sm)] rounded-full border px-[var(--reddb-spatial-inset-sm)] font-code text-caption font-medium numeric ${paused ? "border-feedback-warning-border bg-feedback-warning-surface text-feedback-warning-foreground" : "border-feedback-success-border bg-feedback-success-surface text-feedback-success-foreground"}`
              }),
              children: [
                /* @__PURE__ */ jsx(
                  "span",
                  {
                    "aria-hidden": "true",
                    className: `inline-block size-1.5 rounded-full ${paused ? "bg-feedback-warning-fill" : "bg-feedback-success-fill motion-safe:animate-pulse reddb-motion-loop"}`
                  }
                ),
                paused ? "Paused" : "Live"
              ]
            }
          )
        ] }),
        facets.length > 0 && /* @__PURE__ */ jsxs("div", { className: styles.facets(), children: [
          facets.map((facet) => {
            const current = activeFacets[facet.id] ?? null;
            return /* @__PURE__ */ jsxs(
              "div",
              {
                role: "group",
                "aria-label": facet.label,
                className: styles.group({ class: "gap-[var(--reddb-spatial-gap-sm)]" }),
                children: [
                  /* @__PURE__ */ jsx("span", { className: "px-[var(--reddb-spatial-inset-sm)] font-code text-caption text-ink-muted", children: facet.label }),
                  facet.options.map((opt) => {
                    const active = current === opt.id;
                    return /* @__PURE__ */ jsxs(
                      "button",
                      {
                        type: "button",
                        "data-facet": facet.id,
                        "data-facet-option": opt.id,
                        "aria-pressed": active,
                        onClick: () => onFacetChange?.(facet.id, active ? null : opt.id),
                        className: quietControl({
                          ink: active ? "foreground" : "muted",
                          class: `${styles.action()} ${active ? "bg-elevation-raised-surface font-medium" : ""}`
                        }),
                        children: [
                          opt.label,
                          opt.count !== void 0 && /* @__PURE__ */ jsxs("span", { className: "text-ink-muted", children: [
                            " ",
                            opt.count
                          ] })
                        ]
                      },
                      opt.id
                    );
                  })
                ]
              },
              facet.id
            );
          }),
          activeFilterCount > 0 && /* @__PURE__ */ jsxs(
            "button",
            {
              type: "button",
              "data-dashboard-clear-filters": "",
              onClick: () => (onClear ?? onClearFilters)?.(),
              className: quietControl({
                ink: "foreground",
                class: styles.action({ class: "border border-muted bg-elevation-sunken-surface" })
              }),
              children: [
                "Clear (",
                activeFilterCount,
                ")"
              ]
            }
          )
        ] }),
        /* @__PURE__ */ jsxs("div", { className: styles.actions(), children: [
          live && onRefreshChange && refreshOptions.length > 0 && /* @__PURE__ */ jsx(
            "div",
            {
              role: "group",
              "aria-label": "Refresh interval",
              className: styles.group(),
              children: refreshOptions.map((ms) => {
                const active = refreshMs === ms;
                return /* @__PURE__ */ jsx(
                  "button",
                  {
                    type: "button",
                    "aria-pressed": active,
                    onClick: () => onRefreshChange?.(ms),
                    className: quietControl({
                      ink: active ? "foreground" : "muted",
                      class: `${styles.action()} ${active ? "bg-elevation-raised-surface font-medium" : ""}`
                    }),
                    children: formatRefresh(ms)
                  },
                  ms
                );
              })
            }
          ),
          actions,
          (onFullscreenChange || onToggleFullscreen) && /* @__PURE__ */ jsx(
            "button",
            {
              type: "button",
              "data-dashboard-fullscreen-toggle": "",
              "aria-pressed": fullscreen,
              onClick: () => onFullscreenChange ? onFullscreenChange(!fullscreen) : onToggleFullscreen?.(),
              className: quietControl({
                ink: fullscreen ? "foreground" : "muted",
                class: `${styles.action()} border border-muted font-medium ${fullscreen ? "bg-elevation-raised-surface" : "bg-elevation-sunken-surface"}`
              }),
              children: fullscreen ? "Exit TV" : "TV (F)"
            }
          )
        ] })
      ]
    }
  ) });
}
var DashboardToolbar_default = DashboardToolbar;
export {
  DashboardToolbar,
  DashboardToolbar_default as default
};

"use client";
import { Fragment, jsx, jsxs } from "react/jsx-runtime";
import { Button, ControlSizeReactContext } from "@reddb-io/design-system/base";
import { kpiCard } from "../../src/kpi-card.variants.js";
import {
  kpiDeltaDirection,
  kpiDeltaSentiment,
  formatKpiDelta
} from "../../src/core/kpi-card.js";
export * from "../../src/core/kpi-card.js";
function KpiCard(props) {
  const {
    label,
    value,
    delta,
    deltaSuffix = "%",
    deltaLabel = "versus previous period",
    description,
    polarity = "higher-is-better",
    tone = "neutral",
    layout = "default",
    progress = null,
    tick,
    action,
    sparkline,
    className = ""
  } = props;
  const direction = delta == null ? void 0 : kpiDeltaDirection(delta);
  const sentiment = delta == null ? void 0 : kpiDeltaSentiment(delta, polarity);
  const clampedProgress = progress != null && Number.isFinite(progress) ? Math.max(0, Math.min(100, progress)) : null;
  const styles = kpiCard({
    tone,
    sentiment,
    layout,
    trend: sparkline != null && sparkline !== false
  });
  return /* @__PURE__ */ jsx(ControlSizeReactContext.Provider, { value: "sm", children: /* @__PURE__ */ jsxs(
    "section",
    {
      "data-kpi-card": true,
      "data-tone": tone,
      "data-layout": layout,
      "data-kpi-tick": tick,
      "data-delta-direction": direction,
      "data-delta-sentiment": sentiment,
      "data-polarity": polarity,
      "aria-label": label,
      className: styles.root({ class: className }),
      children: [
        layout === "compact" ? /* @__PURE__ */ jsxs(Fragment, { children: [
          /* @__PURE__ */ jsxs("div", { className: "col-span-full flex min-w-0 flex-wrap items-center justify-between gap-x-[var(--reddb-spatial-gap-sm)] gap-y-0", children: [
            /* @__PURE__ */ jsx("p", { "data-kpi-label": true, className: styles.label(), children: label }),
            delta != null && /* @__PURE__ */ jsxs("p", { "data-kpi-delta": true, className: styles.delta(), children: [
              /* @__PURE__ */ jsx("span", { "aria-hidden": "true", children: direction === "increase" ? "\u2191" : direction === "decrease" ? "\u2193" : "\u2192" }),
              /* @__PURE__ */ jsx("span", { "data-kpi-change": true, children: formatKpiDelta(delta, deltaSuffix) }),
              /* @__PURE__ */ jsx("span", { className: "sr-only", children: deltaLabel })
            ] })
          ] }),
          /* @__PURE__ */ jsx("div", { "data-kpi-reading": true, className: styles.reading(), children: /* @__PURE__ */ jsxs("div", { className: "flex min-w-0 items-baseline gap-[var(--reddb-spatial-gap-sm)]", children: [
            /* @__PURE__ */ jsx("p", { "data-kpi-value": true, className: styles.value(), children: value }),
            tick && tick !== "flat" && /* @__PURE__ */ jsx(
              "span",
              {
                "aria-hidden": "true",
                className: `inline-block size-1.5 shrink-0 rounded-full ${tick === "up" ? "bg-feedback-success-fill" : "bg-feedback-warning-fill"}`
              }
            )
          ] }) })
        ] }) : /* @__PURE__ */ jsxs("div", { "data-kpi-reading": true, className: styles.reading(), children: [
          /* @__PURE__ */ jsx("p", { "data-kpi-label": true, className: styles.label(), children: label }),
          /* @__PURE__ */ jsxs("div", { className: "flex min-w-0 items-baseline gap-[var(--reddb-spatial-gap-sm)]", children: [
            /* @__PURE__ */ jsx("p", { "data-kpi-value": true, className: styles.value(), children: value }),
            tick && tick !== "flat" && /* @__PURE__ */ jsx(
              "span",
              {
                "aria-hidden": "true",
                className: `inline-block size-1.5 shrink-0 rounded-full ${tick === "up" ? "bg-feedback-success-fill" : "bg-feedback-warning-fill"}`
              }
            )
          ] })
        ] }),
        (layout !== "compact" && delta != null || description) && /* @__PURE__ */ jsxs("div", { "data-kpi-details": true, className: styles.details(), children: [
          layout !== "compact" && delta != null ? /* @__PURE__ */ jsx(Fragment, { children: /* @__PURE__ */ jsxs("div", { "data-kpi-context": true, className: styles.context(), children: [
            delta != null ? /* @__PURE__ */ jsx(Fragment, { children: /* @__PURE__ */ jsxs("p", { "data-kpi-delta": true, className: styles.delta(), children: [
              /* @__PURE__ */ jsx("span", { "aria-hidden": "true", children: direction === "increase" ? "\u2191" : direction === "decrease" ? "\u2193" : "\u2192" }),
              /* @__PURE__ */ jsx("span", { "data-kpi-change": true, children: formatKpiDelta(delta, deltaSuffix) }),
              /* @__PURE__ */ jsx("span", { className: "sr-only", children: deltaLabel })
            ] }) }) : null,
            /* @__PURE__ */ jsx(
              "p",
              {
                "data-kpi-comparison": true,
                "aria-hidden": "true",
                className: styles.description(),
                children: deltaLabel
              }
            )
          ] }) }) : null,
          description ? /* @__PURE__ */ jsx(Fragment, { children: /* @__PURE__ */ jsx(
            "p",
            {
              "data-kpi-description": true,
              className: [styles.description(), "col-span-full"].filter(Boolean).join(" "),
              children: description
            }
          ) }) : null
        ] }),
        sparkline != null && sparkline !== false ? /* @__PURE__ */ jsx(Fragment, { children: /* @__PURE__ */ jsx("div", { "data-kpi-sparkline": true, className: styles.sparkline(), children: sparkline }) }) : null,
        action && /* @__PURE__ */ jsx("div", { "data-kpi-action": true, className: styles.action(), children: /* @__PURE__ */ jsx(Button, { size: "sm", variant: "secondary", onClick: action.onselect, children: action.label }) }),
        clampedProgress !== null && /* @__PURE__ */ jsx(
          "div",
          {
            "data-kpi-progress": "",
            "aria-hidden": "true",
            className: "col-span-full h-0.5 w-full overflow-hidden rounded-full bg-elevation-sunken-surface",
            children: /* @__PURE__ */ jsx(
              "span",
              {
                className: "block h-full rounded-full transition-[width] duration-[var(--reddb-motion-slide-duration)]",
                style: {
                  width: `${clampedProgress}%`,
                  background: tone === "danger" ? "var(--reddb-color-feedback-danger-fill)" : tone === "warning" ? "var(--reddb-color-feedback-warning-fill)" : tone === "success" ? "var(--reddb-color-feedback-success-fill)" : "var(--reddb-color-series-1)"
                }
              }
            )
          }
        )
      ]
    }
  ) });
}
var KpiCard_default = KpiCard;
export {
  KpiCard,
  KpiCard_default as default
};

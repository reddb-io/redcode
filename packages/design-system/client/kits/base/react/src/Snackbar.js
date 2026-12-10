"use client";
import { Fragment, jsx, jsxs } from "react/jsx-runtime";
import { feedbackAnnouncement } from "../../src/core/feedback.js";
import { snackbarMotion } from "../../src/core/contracts/snackbar.js";
import { snackbar, snackbarMarks, snackbarPrimaryEye } from "../../src/snackbar.variants.js";
import { Button } from "./Button.js";
import { Icon } from "./Icon.js";
function Snackbar({ message, tone = "neutral", presentation = "discreet", visible = true, position, motion = "auto", action, leading, actionVisual }) {
  const hasVisual = actionVisual != null && typeof actionVisual !== "boolean";
  const graphical = hasVisual || Boolean(action?.icon);
  const slots = snackbar({ tone, presentation, visible, position, motion: snackbarMotion(position, motion), eye: graphical });
  return /* @__PURE__ */ jsxs(Fragment, { children: [
    /* @__PURE__ */ jsx("span", { className: "sr-only", role: feedbackAnnouncement(tone), children: visible ? message : "" }),
    /* @__PURE__ */ jsxs("div", { "data-snackbar": "", "data-tone": tone, "data-presentation": presentation, inert: !visible, className: slots.root(), children: [
      /* @__PURE__ */ jsx("span", { "aria-hidden": "true", className: slots.mark(), children: leading != null && typeof leading !== "boolean" ? /* @__PURE__ */ jsx("span", { className: slots.visual(), children: leading }) : snackbarMarks[tone] }),
      /* @__PURE__ */ jsx("span", { "aria-hidden": "true", className: slots.message(), children: message }),
      action && /* @__PURE__ */ jsx(
        Button,
        {
          size: "sm",
          variant: action.variant ?? "secondary",
          "aria-label": action.label,
          title: graphical ? action.label : void 0,
          className: slots.action({ class: graphical && action.variant === "primary" ? snackbarPrimaryEye : void 0 }),
          onClick: action.onaction,
          children: hasVisual ? /* @__PURE__ */ jsx("span", { "aria-hidden": "true", className: slots.visual(), children: actionVisual }) : action.icon ? /* @__PURE__ */ jsx(Icon, { icon: action.icon, size: "md", "aria-hidden": "true" }) : action.label
        }
      )
    ] })
  ] });
}
export {
  Snackbar
};

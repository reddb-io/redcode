"use client";
import { jsx, jsxs } from "react/jsx-runtime";
import { ScrollArea } from "@reddb-io/design-system/base";
import { inspectorPanel } from "../../src/composites/settings.variants.js";
function InspectorPanel({ label, scrollLabel, heading, actions, views, children, className }) {
  const s = inspectorPanel();
  return /* @__PURE__ */ jsx(ScrollArea, { label: scrollLabel, variant: "plain", className: s.root({ class: className }), children: /* @__PURE__ */ jsxs("section", { "aria-label": label, "data-inspector-panel": "", className: s.section(), children: [
    /* @__PURE__ */ jsxs("div", { className: s.header(), children: [
      /* @__PURE__ */ jsx("div", { className: s.identity(), children: heading }),
      actions && /* @__PURE__ */ jsx("div", { className: s.actions(), children: actions }),
      views
    ] }),
    children
  ] }) });
}
export {
  InspectorPanel
};

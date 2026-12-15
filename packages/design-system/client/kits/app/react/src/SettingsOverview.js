"use client";
import { jsx, jsxs } from "react/jsx-runtime";
import { useState } from "react";
import { Button, ScrollArea } from "@reddb-io/design-system/base";
import { settingsOverview } from "../../src/composites/settings.variants.js";
import { toggleSections } from "../../src/core/settings.js";
function SettingsOverview({
  label,
  sections,
  collapsed,
  expandLabel = "Expand all",
  collapseLabel = "Collapse all",
  onCollapsedChange,
  toolbar,
  children,
  className
}) {
  const [local, setLocal] = useState([]);
  const closed = collapsed ?? local;
  const s = settingsOverview();
  return /* @__PURE__ */ jsxs("div", { className: s.root({ class: className }), "data-settings-workspace": "", children: [
    /* @__PURE__ */ jsxs("div", { className: s.toolbar(), children: [
      toolbar,
      /* @__PURE__ */ jsx(
        Button,
        {
          variant: "ghost",
          size: "sm",
          className: s.toggle(),
          disabled: !sections.length,
          onClick: () => {
            const next = toggleSections(closed, sections);
            setLocal(next);
            onCollapsedChange?.(next);
          },
          children: sections.every((id) => closed.includes(id)) ? expandLabel : collapseLabel
        }
      )
    ] }),
    /* @__PURE__ */ jsx(ScrollArea, { "data-settings-scroll": "", label, variant: "plain", className: s.scroll(), children: /* @__PURE__ */ jsx("div", { className: s.body(), children }) })
  ] });
}
export {
  SettingsOverview
};

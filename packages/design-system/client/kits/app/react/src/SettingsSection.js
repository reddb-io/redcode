"use client";
import { jsx, jsxs } from "react/jsx-runtime";
import { useId, useState } from "react";
import { Button, Icon } from "@reddb-io/design-system/base";
import { settingsSection } from "../../src/composites/settings.variants.js";
function SettingsSection({ title, count, open, onOpenChange, icon, children, actions, className }) {
  const uid = useId();
  const [local, setLocal] = useState(true);
  const expanded = open ?? local;
  const s = settingsSection({ open: expanded });
  return /* @__PURE__ */ jsxs("section", { "aria-labelledby": uid, "data-settings-group": "", className: s.root({ class: className }), children: [
    /* @__PURE__ */ jsx("h2", { className: s.heading(), children: /* @__PURE__ */ jsxs(
      Button,
      {
        id: uid,
        variant: "ghost",
        "aria-expanded": expanded,
        "aria-controls": uid + "-body",
        className: s.trigger(),
        onClick: () => {
          setLocal(!expanded);
          onOpenChange?.(!expanded);
        },
        children: [
          icon,
          title,
          count !== void 0 && /* @__PURE__ */ jsx("span", { className: s.count(), "aria-hidden": "true", children: count }),
          /* @__PURE__ */ jsx(Icon, { icon: "chevron-down", size: "text", color: "ink-muted", className: s.arrow() })
        ]
      }
    ) }),
    /* @__PURE__ */ jsxs("div", { id: uid + "-body", hidden: !expanded, children: [
      children,
      actions && /* @__PURE__ */ jsx("div", { role: "group", "aria-label": title + " actions", className: s.actions(), children: actions })
    ] })
  ] });
}
export {
  SettingsSection
};

"use client";
import { jsx } from "react/jsx-runtime";
import { useState } from "react";
import { SidebarPanel } from "./SidebarPanel.js";
import { CategoryFilter } from "./CategoryFilter.js";
function FilterPanel({ title, groups, value, resizable = false, search, footer, onValueChange, className }) {
  const [local, setLocal] = useState({});
  const checked = value ?? local;
  return /* @__PURE__ */ jsx(SidebarPanel, { title, titleHidden: true, resizable, controls: search, footer, className, children: groups.map((group) => /* @__PURE__ */ jsx(
    CategoryFilter,
    {
      collapsible: true,
      legend: group.legend,
      options: group.options,
      value: checked[group.key] ?? [],
      onValueChange: (next) => {
        const selection = { ...checked, [group.key]: next };
        setLocal(selection);
        onValueChange?.(selection);
      }
    },
    group.key
  )) });
}
export {
  FilterPanel
};

"use client";
import { Fragment, jsx, jsxs } from "react/jsx-runtime";
import { useId, useState } from "react";
import { Button, Input, Icon } from "@reddb-io/design-system/base";
import { filterSummary } from "../../src/core/filter-panel.js";
import { filterPanel } from "../../src/composites/filter-panel.variants.js";
import { SidebarPanel } from "./SidebarPanel.js";
import { CategoryFilter } from "./CategoryFilter.js";
function FilterPanel({
  title,
  groups,
  value,
  resizable = false,
  search,
  footer,
  onValueChange,
  className,
  searchLabel,
  placeholder,
  query,
  onQueryChange,
  showActive,
  criteria = [],
  onRemoveCriterion,
  removeLabel = "Remove",
  clearable,
  clearLabel = "Clear filters",
  resultLabel,
  onClear,
  navigation,
  trigger,
  actions,
  afterGroup,
  placement = "below",
  defaultOpen = false,
  open,
  onOpenChange,
  filterLabel = "Filters",
  grouped,
  activeCount
}) {
  const [local, setLocal] = useState({});
  const [visible, setVisible] = useState(defaultOpen);
  const id = useId();
  const checked = value ?? local;
  const [term, setTerm] = useState("");
  const text = query ?? term;
  const { count, tags } = filterSummary({ groups, activeCount, showActive, criteria }, checked, text);
  function select(next) {
    setLocal(next);
    onValueChange?.(next);
  }
  function find(next) {
    setTerm(next);
    onQueryChange?.(next);
  }
  function reset() {
    if (onClear) {
      setTerm("");
      setLocal({});
      onClear();
    } else {
      if (text) find("");
      select({});
    }
  }
  const shown = !navigation || (open ?? visible);
  const contained = !!navigation && placement === "below";
  const s = filterPanel({ contained });
  const inputs = searchLabel || search || tags.length || criteria.length ? /* @__PURE__ */ jsxs("div", { "data-filter-controls": true, className: s.controls({ class: s.scope() }), children: [
    searchLabel && /* @__PURE__ */ jsx(
      Input,
      {
        type: "search",
        "aria-label": searchLabel,
        placeholder: placeholder ?? searchLabel,
        value: text,
        onValueChange: find
      }
    ),
    search,
    (tags.length > 0 || criteria.length > 0) && /* @__PURE__ */ jsxs("div", { "data-filter-tags": true, className: s.tags(), children: [
      tags.map((tag) => /* @__PURE__ */ jsxs(
        Button,
        {
          className: s.tag(),
          disabled: tag.disabled,
          "aria-label": removeLabel + " " + tag.label,
          onClick: () => select(tag.remove()),
          children: [
            /* @__PURE__ */ jsx("span", { className: s.tagLabel(), children: tag.label }),
            /* @__PURE__ */ jsx(Icon, { icon: "x", size: "text" })
          ]
        },
        tag.id
      )),
      criteria.map((item) => /* @__PURE__ */ jsxs(
        Button,
        {
          className: s.tag(),
          disabled: !onRemoveCriterion,
          "aria-label": removeLabel + " " + item.label,
          onClick: () => onRemoveCriterion?.(item.id),
          children: [
            /* @__PURE__ */ jsx("span", { className: s.tagLabel(), children: item.label }),
            /* @__PURE__ */ jsx(Icon, { icon: "x", size: "text" })
          ]
        },
        item.id
      ))
    ] })
  ] }) : null;
  const commandsBelow = footer || clearable || resultLabel ? /* @__PURE__ */ jsxs("div", { className: s.controls({ class: s.scope() }), children: [
    (resultLabel || clearable) && /* @__PURE__ */ jsxs("div", { className: s.summary(), children: [
      resultLabel && /* @__PURE__ */ jsx("span", { role: "status", className: s.count(), children: resultLabel }),
      clearable && /* @__PURE__ */ jsx(Button, { variant: "ghost", disabled: !count, onClick: reset, children: clearLabel })
    ] }),
    footer
  ] }) : void 0;
  return /* @__PURE__ */ jsx(
    SidebarPanel,
    {
      title: navigation && shown && !contained ? filterLabel : title,
      titleHidden: !navigation && !actions,
      resizable,
      footer: commandsBelow,
      className,
      actions: navigation ? /* @__PURE__ */ jsxs(Fragment, { children: [
        /* @__PURE__ */ jsxs(
          Button,
          {
            "data-filter-trigger": true,
            size: "sm",
            variant: "ghost",
            className: s.toggle(),
            "aria-label": filterLabel + (count ? " (" + count + ")" : ""),
            "aria-controls": id,
            "aria-expanded": shown,
            "aria-pressed": shown,
            onClick: () => {
              setVisible(!shown);
              onOpenChange?.(!shown);
            },
            children: [
              trigger ?? filterLabel,
              count > 0 && /* @__PURE__ */ jsx("span", { className: s.count(), children: count })
            ]
          }
        ),
        actions
      ] }) : actions,
      controls: navigation ? /* @__PURE__ */ jsxs(Fragment, { children: [
        (!shown || contained) && /* @__PURE__ */ jsx("div", { className: s.navigation(), children: navigation }),
        !contained && shown && inputs
      ] }) : inputs,
      children: /* @__PURE__ */ jsxs("section", { id, "data-filter-groups": true, "aria-label": filterLabel, hidden: !shown, className: s.body({ class: s.scope() }), children: [
        contained && /* @__PURE__ */ jsxs("div", { className: s.header(), children: [
          /* @__PURE__ */ jsxs("div", { className: s.label(), children: [
            filterLabel,
            count > 0 && /* @__PURE__ */ jsx("span", { className: s.count(), children: count })
          ] }),
          inputs
        ] }),
        groups.map((group) => /* @__PURE__ */ jsxs("div", { children: [
          /* @__PURE__ */ jsx(
            CategoryFilter,
            {
              collapsible: true,
              grouped: grouped ?? !!navigation,
              legend: group.legend,
              options: group.options,
              defaultCollapsed: !!group.defaultCollapsed && !checked[group.key]?.length,
              value: checked[group.key] ?? [],
              onValueChange: (next) => select({ ...checked, [group.key]: next })
            }
          ),
          afterGroup?.(group.key)
        ] }, group.key))
      ] })
    }
  );
}
export {
  FilterPanel
};

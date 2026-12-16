"use client";
import { Fragment, jsx, jsxs } from "react/jsx-runtime";
import { useId, useImperativeHandle, useRef, useState } from "react";
import { Checkbox, Fieldset, Icon, quietControl, useControllableValue, useNativeFormReset } from "@reddb-io/design-system/base";
import { categoryValues } from "../../src/core/category-filter.js";
import { categoryFilter } from "../../src/composites/category-filter.variants.js";
function CategoryFilter(props) {
  const { legend, grouped = false, collapsible = false, defaultCollapsed = false, options, value, name, disabled = false, className, listClass, optionClass, onValueChange, ref, ...rest } = props;
  const [active, setActive, resetActive] = useControllableValue(props.value, value ?? [], onValueChange), root = useRef(null), initial = useRef(value ?? []), styles = categoryFilter({ collapsible, grouped });
  const listId = useId();
  const [collapsed, setCollapsed] = useState(defaultCollapsed);
  const selected = options.filter((option) => active.includes(option.value)).length;
  useImperativeHandle(ref, () => root.current, []);
  useNativeFormReset(root, () => resetActive(props.value ?? initial.current));
  return /* @__PURE__ */ jsx(Fieldset, { ...rest, ref: root, legend, legendClass: collapsible ? "sr-only" : void 0, disabled, "data-category-filter": true, className: styles.root({ class: className }), children: () => /* @__PURE__ */ jsxs(Fragment, { children: [
    collapsible && /* @__PURE__ */ jsxs(
      "button",
      {
        type: "button",
        className: quietControl({ ink: "foreground", focus: "inset", class: styles.trigger() }),
        "aria-expanded": !collapsed,
        "aria-controls": listId,
        onClick: () => setCollapsed((current) => !current),
        children: [
          legend,
          selected > 0 && /* @__PURE__ */ jsxs("span", { className: styles.count(), children: [
            selected,
            "/",
            options.length
          ] }),
          /* @__PURE__ */ jsx("span", { "aria-hidden": "true", className: styles.indicator(), children: /* @__PURE__ */ jsx(Icon, { icon: "chevron-down", size: "sm" }) })
        ]
      }
    ),
    /* @__PURE__ */ jsx("div", { id: listId, "data-category-filter-list": true, hidden: collapsible && collapsed, className: styles.list({ class: listClass }), children: options.map((option, index) => {
      const countId = option.count === void 0 ? void 0 : `${listId}-count-${index}`;
      return /* @__PURE__ */ jsxs("div", { className: styles.row(), children: [
        /* @__PURE__ */ jsx(
          Checkbox,
          {
            label: option.label,
            name,
            value: option.value,
            checked: active.includes(option.value),
            disabled: disabled || option.disabled,
            "aria-describedby": countId,
            fieldClass: styles.option({ class: optionClass }),
            onCheckedChange: (checked) => setActive(categoryValues(active, option.value, checked))
          }
        ),
        countId && /* @__PURE__ */ jsxs("span", { id: countId, className: styles.count(), children: [
          "(",
          option.count,
          ")"
        ] })
      ] }, option.value);
    }) })
  ] }) });
}
export {
  CategoryFilter
};

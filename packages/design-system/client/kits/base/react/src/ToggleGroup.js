"use client";
import { Fragment, jsx, jsxs } from "react/jsx-runtime";
import { useEffect, useImperativeHandle, useRef, useState } from "react";
import { Fieldset } from "./Fieldset.js";
import { ToggleButton } from "./ToggleButton.js";
import { toggleGroup } from "../../src/toggle-group.variants.js";
import { revealToggle, toggleGroupTarget, toggleGroupValue } from "../../src/core/toggle-group.js";
import { resolveControlSize } from "../../src/core/control-size.js";
import { afterFormReset, associatedForm } from "../../src/core/native-controls.js";
import { useControlSizeContext } from "./control-size-context.js";
function ToggleGroup({ legend, options, value, defaultValue, name, disabled = false, help, error, size: ownSize, className, overflow = "scroll", listClass, optionClass, optionContent, onValueChange, ref, ...rest }) {
  const resolvedSize = resolveControlSize(ownSize, useControlSizeContext());
  const [local, setLocal] = useState(defaultValue);
  const initial = useRef(defaultValue);
  const currentValue = useRef(value);
  currentValue.current = value;
  const selected = toggleGroupValue(options, value ?? local), styles = toggleGroup({ invalid: Boolean(error), size: resolvedSize, overflow });
  const element = useRef(null), list = useRef(null);
  useImperativeHandle(ref, () => element.current, []);
  useEffect(() => afterFormReset(associatedForm(element.current, rest.form), () => {
    if (currentValue.current === void 0) setLocal(initial.current);
  }), [rest.form]);
  function choose(index) {
    const option = options[index];
    if (!option || disabled || element.current?.matches(":disabled") || option.disabled || option.value === selected) return;
    if (value === void 0) setLocal(option.value);
    onValueChange?.(option.value);
  }
  return /* @__PURE__ */ jsx(Fieldset, { ...rest, ref: element, legend, disabled, help, error, className: styles.root({ class: className }), "data-toggle-group": true, children: (control) => /* @__PURE__ */ jsxs(Fragment, { children: [
    /* @__PURE__ */ jsx("div", { ref: list, className: styles.list({ class: listClass }), role: "group", "aria-label": legend, "data-overflow": overflow, children: options.map((option, index) => /* @__PURE__ */ jsx(
      ToggleButton,
      {
        ...control,
        label: option.label,
        pressed: option.value === selected,
        allowUnpress: false,
        disabled: disabled || option.disabled,
        className: styles.option({ class: optionClass }),
        tabIndex: option.value === selected ? 0 : -1,
        "data-toggle-value": option.value,
        onClick: () => choose(index),
        onKeyDown: (event) => {
          if (disabled || element.current?.matches(":disabled")) return;
          const next = toggleGroupTarget(options, index, event.key, getComputedStyle(list.current).direction === "rtl");
          if (next === void 0) return;
          event.preventDefault();
          choose(next);
          if (list.current) revealToggle(list.current, next);
        },
        title: optionContent ? option.label : void 0,
        children: optionContent?.(option)
      },
      option.value
    )) }),
    name && selected !== void 0 && /* @__PURE__ */ jsx("input", { type: "hidden", name, value: selected, disabled, form: rest.form })
  ] }) });
}
export {
  ToggleGroup
};

"use client";
import { Fragment, jsx, jsxs } from "react/jsx-runtime";
import { afterFormReset } from "../../src/core/native-controls.js";
import { comboboxValue, mergeChoices, requestChoices, searchChoices, validateCombobox } from "../../src/core/choice-search.js";
import { useEffect, useLayoutEffect, useRef, useState } from "react";
import { Combobox as Managed } from "@base-ui/react/combobox";
import { Field } from "./Field.js";
import { input } from "../../src/input.variants.js";
import { combobox } from "../../src/combobox.variants.js";
import { popover } from "../../src/popover.variants.js";
import { usePortalAppearance, useValue } from "./state.js";
import { useControlSizeContext } from "./control-size-context.js";
import { resolveControlSize } from "../../src/core/control-size.js";
import { floatingLayer } from "../../src/popover.variants.js";
function Combobox(props) {
  const { label, options, searchOptions, name, help, error, required = false, disabled = false, placeholder, open = false, size: ownSize, className, inputClass, contentClass, itemClass, onValueChange, onInputValueChange, onOpenChange } = props;
  const {
    value = "",
    inputValue = options.find((option) => option.value === value)?.label ?? ""
  } = props;
  const fieldSize = resolveControlSize(ownSize, useControlSizeContext());
  const [selected, setSelected, resetSelected] = useValue(props.value, value, onValueChange);
  const [text, setText, resetText] = useValue(props.inputValue, inputValue, onInputValueChange);
  const [active, setActive, resetActive] = useValue(props.open, open, onOpenChange), anchor = useRef(null), portal = usePortalAppearance(anchor, active), styles = combobox({ size: fieldSize });
  const [remote, setRemote] = useState();
  const [remembered, setRemembered] = useState();
  useEffect(() => {
    setRemote(void 0);
    if (active && !disabled && searchOptions) return requestChoices(searchOptions, text, setRemote);
  }, [active, disabled, searchOptions, text]);
  const result = remote?.query === text ? remote : void 0;
  const filtered = searchOptions ? result?.options ?? [] : searchChoices(options, text);
  const available = searchOptions ? mergeChoices(remembered ? [remembered] : [], options, result?.options ?? []) : options;
  const committed = comboboxValue(available, selected, text);
  const editing = useRef(false);
  const defaults = useRef({ value, inputValue });
  const controlled = useRef(props);
  controlled.current = props;
  const controlledLabel = options.find((option) => option.value === props.value)?.label ?? (remembered?.value === props.value ? remembered?.label : void 0);
  useEffect(() => {
    if (disabled) resetActive(false);
  }, [disabled, resetActive]);
  useLayoutEffect(() => {
    if (props.value === void 0) return;
    if (props.value || !editing.current) resetText(controlledLabel ?? "");
    editing.current = false;
  }, [props.value, controlledLabel, resetText]);
  useLayoutEffect(() => {
    if (anchor.current) validateCombobox(anchor.current, committed);
  }, [committed, required, disabled, text]);
  useEffect(() => afterFormReset(anchor.current?.form, () => {
    const current = controlled.current;
    const next = current.value ?? defaults.current.value;
    const label2 = current.options.find((option) => option.value === next)?.label ?? (remembered?.value === next ? remembered.label : void 0);
    const query = current.inputValue ?? label2 ?? (next === defaults.current.value ? defaults.current.inputValue : "");
    editing.current = false;
    resetActive(false);
    resetSelected(next);
    resetText(query);
    if (anchor.current) anchor.current.value = query;
  }), [remembered, resetActive, resetSelected, resetText]);
  const status = searchOptions && !result ? "Searching\u2026" : result?.failed ? "Could not load options" : "No matching options";
  return /* @__PURE__ */ jsx(Field, { label, help, error, required, className: styles.root({ class: className }), children: (control) => /* @__PURE__ */ jsxs(Fragment, { children: [
    name && /* @__PURE__ */ jsx("input", { type: "hidden", name, value: committed, disabled }),
    /* @__PURE__ */ jsxs(
      Managed.Root,
      {
        filter: null,
        items: filtered.map((option) => option.value),
        value: selected || null,
        onValueChange: (next) => {
          const choice = available.find((option) => option.value === next);
          editing.current = false;
          if (searchOptions) setRemembered(choice);
          setSelected(next ?? "");
          setText(choice?.label ?? "");
        },
        inputValue: text,
        onInputValueChange: (next, details) => {
          if (details.reason === "input-change" && next && selected && !comboboxValue(available, selected, next)) {
            editing.current = true;
            setSelected("");
          }
          setText(next);
        },
        open: active && !disabled,
        onOpenChange: setActive,
        disabled,
        itemToStringLabel: (value2) => available.find((option) => option.value === value2)?.label ?? "",
        children: [
          /* @__PURE__ */ jsx("div", { className: styles.control(), "data-combobox": true, children: /* @__PURE__ */ jsx(Managed.Input, { ...control, ref: anchor, "aria-required": required || void 0, "aria-busy": active && !disabled && searchOptions && !result ? true : void 0, placeholder, className: input({ size: fieldSize, class: styles.input({ class: inputClass }) }) }) }),
          /* @__PURE__ */ jsx(Managed.Portal, { container: portal.container, children: /* @__PURE__ */ jsx(Managed.Positioner, { className: floatingLayer(), ...portal.attributes, sideOffset: 8, collisionPadding: 8, children: /* @__PURE__ */ jsxs(Managed.Popup, { "data-combobox-surface": true, "data-avoid-collisions": "true", className: popover({ class: styles.content({ class: contentClass }) }), children: [
            /* @__PURE__ */ jsx(Managed.List, { children: filtered.map((option) => /* @__PURE__ */ jsxs(Managed.Item, { value: option.value, disabled: option.disabled, className: styles.item({ class: itemClass }), children: [
              /* @__PURE__ */ jsx("span", { className: "min-w-0 wrap-break-word", children: option.label }),
              option.value === selected && /* @__PURE__ */ jsxs(Fragment, { children: [
                /* @__PURE__ */ jsx("span", { "aria-hidden": "true", className: styles.indicator(), children: "\u2713" }),
                /* @__PURE__ */ jsx("span", { className: "sr-only", children: "Selected" })
              ] })
            ] }, option.value)) }),
            filtered.length === 0 && /* @__PURE__ */ jsx("span", { role: "status", "data-combobox-empty": true, className: styles.empty(), children: status })
          ] }) }) })
        ]
      }
    )
  ] }) });
}
export {
  Combobox
};

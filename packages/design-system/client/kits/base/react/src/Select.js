"use client";
import { Fragment, jsx, jsxs } from "react/jsx-runtime";
import { useCallback, useEffect, useId, useLayoutEffect, useRef, useState } from "react";
import { flushSync } from "react-dom";
import { useAccessibleControl } from "./use-accessible-control.js";
import { useControlSizeContext } from "./control-size-context.js";
import { resolveControlSize } from "../../src/core/control-size.js";
import { select } from "../../src/select.variants.js";
import { commitSelectValue, emptySelectOptions, focusSelectTrigger, isFirstInvalidSelect, readSelectOptions, readSelectValue, selectLabel, writeSelectValue } from "../../src/core/choices.js";
import { afterFormReset } from "../../src/core/native-controls.js";
import { SearchSelect } from "./SearchSelect.js";
function Select({ options = emptySelectOptions, searchOptions, placeholder, searchPlaceholder, emptyText, value, size, htmlSize, className, children, onChange, onValueChange, ref, ...rest }) {
  const element = useAccessibleControl("Select", ref);
  const [choices, setChoices] = useState();
  const [added, setAdded] = useState([]);
  const [current, setCurrent] = useState("");
  const [label, setLabel] = useState("");
  const [invalid, setInvalid] = useState(false);
  const fetched = useRef([]);
  const triggerId = `${useId()}-trigger`;
  const supplied = useRef(value);
  supplied.current = value;
  const enhanced = choices !== void 0;
  const search = useCallback(async (query, signal) => {
    const results = await (searchOptions?.(query, signal) ?? []);
    if (!signal.aborted) fetched.current = results;
    return results;
  }, [searchOptions]);
  useLayoutEffect(() => {
    if (element.current && value !== void 0) writeSelectValue(element.current, value);
  });
  useEffect(() => {
    const native = element.current;
    if (!native) return;
    const refresh = () => {
      if (value !== void 0) writeSelectValue(native, value);
      setChoices(readSelectOptions(native, [...added, ...options]));
      setCurrent(readSelectValue(native));
      if (native.validity.valid || !native.willValidate) setInvalid(false);
    };
    refresh();
    const observer = new MutationObserver(refresh);
    observer.observe(native, { subtree: true, childList: true, characterData: true, attributes: true, attributeFilter: ["disabled", "label", "value"] });
    return () => observer.disconnect();
  }, [value, options, added, children, rest.multiple, rest.disabled, rest.required, element]);
  useEffect(() => {
    if (element.current) setLabel(selectLabel(element.current));
  }, [rest.id, rest["aria-label"], rest["aria-labelledby"], element]);
  useEffect(() => {
    const native = element.current;
    if (enhanced && native && native === document.activeElement) focusSelectTrigger(native);
  }, [enhanced, element]);
  useEffect(() => afterFormReset(element.current?.form, () => {
    if (!element.current) return;
    if (supplied.current !== void 0) writeSelectValue(element.current, supplied.current);
    setCurrent(readSelectValue(element.current));
    setInvalid(false);
  }), [rest.form]);
  function choose(next) {
    if (!element.current) return;
    const ids = Array.isArray(next) ? next : [next];
    const missing = fetched.current.filter((option) => ids.includes(option.value) && !choices?.some((choice) => choice.value === option.value));
    if (missing.length) flushSync(() => setAdded([...added, ...missing]));
    commitSelectValue(element.current, next);
  }
  const fieldControl = {
    id: triggerId,
    "aria-describedby": rest["aria-describedby"],
    "aria-errormessage": rest["aria-errormessage"],
    "aria-invalid": rest["aria-invalid"] === true || rest["aria-invalid"] === "true" ? "true" : void 0
  };
  const resolvedSize = resolveControlSize(size ?? void 0, useControlSizeContext());
  const picker = {
    label,
    placeholder: placeholder ?? void 0,
    searchPlaceholder,
    emptyText,
    options: choices ?? emptySelectOptions,
    searchOptions: searchOptions ? search : void 0,
    size: resolvedSize,
    disabled: rest.disabled,
    required: rest.required,
    clearable: false,
    triggerClass: className,
    form: false,
    error: invalid ? "Choose an option." : void 0,
    fieldControl
  };
  return /* @__PURE__ */ jsxs(Fragment, { children: [
    /* @__PURE__ */ jsxs(
      "select",
      {
        ...rest,
        size: htmlSize,
        ref: element,
        value,
        className: enhanced ? "sr-only" : select({ size: resolvedSize, class: className }),
        tabIndex: enhanced ? -1 : rest.tabIndex,
        "aria-hidden": enhanced ? true : rest["aria-hidden"],
        onFocus: (event) => {
          rest.onFocus?.(event);
          if (enhanced) focusSelectTrigger(event.currentTarget);
        },
        onInvalid: (event) => {
          rest.onInvalid?.(event);
          if (enhanced && !event.defaultPrevented) {
            setInvalid(true);
            if (isFirstInvalidSelect(event.currentTarget)) focusSelectTrigger(event.currentTarget);
          }
        },
        onChange: (event) => {
          const next = event.currentTarget.value;
          if (value === void 0) setCurrent(readSelectValue(event.currentTarget));
          setInvalid(false);
          onChange?.(event);
          onValueChange?.(next);
        },
        children: [
          options.map((option) => /* @__PURE__ */ jsx("option", { value: option.value, disabled: option.disabled, children: option.label }, option.value)),
          children,
          added.filter((option) => !options.some((choice) => choice.value === option.value)).map((option) => /* @__PURE__ */ jsx("option", { value: option.value, disabled: option.disabled, children: option.label }, option.value))
        ]
      }
    ),
    choices && (rest.multiple ? /* @__PURE__ */ jsx(SearchSelect, { ...picker, multiple: true, value: Array.isArray(current) ? current : [], onValueChange: choose }) : /* @__PURE__ */ jsx(SearchSelect, { ...picker, value: typeof current === "string" ? current : "", placeholder: placeholder ?? choices.find((option) => option.value === "")?.label, onValueChange: choose }))
  ] });
}
export {
  Select
};

"use client";
import { jsx } from "react/jsx-runtime";
import { input } from "../../src/input.variants.js";
import { resolveControlSize } from "../../src/core/control-size.js";
import { inputValue } from "../../src/core/input.js";
import { useControlSizeContext } from "./control-size-context.js";
import { useAccessibleControl } from "./use-accessible-control.js";
function Input({ size, htmlSize, type, value, className, onChange, onValueChange, ref, ...rest }) {
  const element = useAccessibleControl("Input", ref);
  const resolvedSize = resolveControlSize(size ?? void 0, useControlSizeContext());
  return /* @__PURE__ */ jsx(
    "input",
    {
      ...rest,
      size: htmlSize,
      ref: element,
      type,
      value: value === null ? "" : value,
      className: input({ size: resolvedSize, class: className }),
      onChange: (event) => {
        const next = inputValue(event.currentTarget);
        onChange?.(event);
        onValueChange?.(next);
      }
    }
  );
}
export {
  Input
};

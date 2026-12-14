"use client";
import { Fragment, jsx, jsxs } from "react/jsx-runtime";
import { useAccessibleControl } from "./use-accessible-control.js";
import { useControlSizeContext } from "./control-size-context.js";
import { resolveControlSize } from "../../src/core/control-size.js";
import { BuiltinIcon } from "./internal/BuiltinIcon.js";
import { safeRel } from "../../src/core/link.js";
import { button, buttonSpinner } from "../../src/button.variants.js";
function Button({ variant = "secondary", tone, size, icon, loading = false, block = false, disabled = false, children, className, ref, ...rest }) {
  const element = useAccessibleControl("Button", ref, true);
  const groupSize = useControlSizeContext();
  const resolvedSize = resolveControlSize(size, groupSize);
  const inert = disabled || loading;
  const spinner = buttonSpinner({ size: resolvedSize });
  const content = /* @__PURE__ */ jsxs(Fragment, { children: [
    loading ? /* @__PURE__ */ jsxs("svg", { className: spinner.root(), viewBox: "0 0 24 24", "aria-hidden": "true", children: [
      /* @__PURE__ */ jsx("circle", { className: spinner.track(), cx: "12", cy: "12", r: "9", strokeWidth: "3" }),
      /* @__PURE__ */ jsx("path", { className: spinner.head(), d: "M21 12a9 9 0 0 0-9-9", strokeWidth: "3", strokeLinecap: "round" })
    ] }) : icon ? /* @__PURE__ */ jsx(BuiltinIcon, { icon, size: "text", "data-button-icon": "", "aria-hidden": "true", className: "size-[var(--reddb-glyph-size)] shrink-0" }) : null,
    children
  ] });
  if (rest.href !== void 0) {
    const { href, rel, target, ...anchor } = rest;
    return /* @__PURE__ */ jsx(
      "a",
      {
        ...anchor,
        ref: element,
        href: inert ? void 0 : href,
        target,
        rel: safeRel(target, rel),
        tabIndex: inert ? -1 : anchor.tabIndex,
        onClick: inert ? void 0 : anchor.onClick,
        "aria-disabled": inert || anchor["aria-disabled"],
        "aria-busy": loading || anchor["aria-busy"],
        className: button({ variant, tone, size: resolvedSize, block, class: className }),
        children: content
      }
    );
  }
  const native = rest;
  return /* @__PURE__ */ jsx(
    "button",
    {
      ...native,
      ref: element,
      type: native.type ?? "button",
      disabled: inert,
      "aria-busy": loading || native["aria-busy"],
      className: button({ variant, tone, size: resolvedSize, block, class: className }),
      children: content
    }
  );
}
export {
  Button
};

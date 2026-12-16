"use client";
import { Fragment, jsx, jsxs } from "react/jsx-runtime";
import { callout, calloutHeading } from "../../src/editorial.variants.js";
import { CALLOUT_LABELS } from "../../src/core/contracts/editorial.js";
import { useValue } from "./state.js";
import { Disclosure } from "./Disclosure.js";
function Callout(props) {
  const { tone = "neutral", title, icon = true, filled = true, rule = true, collapsible = false, open = false, onOpenChange, className, children, ...rest } = props;
  const [active, setActive] = useValue(props.open, open, onOpenChange);
  const label = title?.trim() || CALLOUT_LABELS[tone].title;
  const s = callout({ tone, filled, rule });
  const body = /* @__PURE__ */ jsx("div", { className: s.content(), children });
  return /* @__PURE__ */ jsx("aside", { ...rest, "data-callout": tone, className: s.root({ class: className }), children: /* @__PURE__ */ jsxs("div", { className: "flex min-w-0 items-start gap-[var(--reddb-spatial-gap-md)]", children: [
    icon && /* @__PURE__ */ jsx("span", { "aria-hidden": "true", className: calloutHeading({ tone, class: collapsible ? "min-h-[var(--reddb-spatial-control-height-sm)]" : "" }), children: CALLOUT_LABELS[tone].symbol }),
    /* @__PURE__ */ jsx("div", { className: "min-w-0 flex-1", children: collapsible ? /* @__PURE__ */ jsx(Disclosure, { label, open: active, onOpenChange: setActive, className: s.disclosure(), triggerClass: s.trigger(), contentClass: s.panel(), children: body }) : /* @__PURE__ */ jsxs(Fragment, { children: [
      /* @__PURE__ */ jsx("div", { className: calloutHeading({ tone }), children: label }),
      body
    ] }) })
  ] }) });
}
export {
  Callout
};

import { jsx } from "react/jsx-runtime";
import { highlight } from "../../src/editorial.variants.js";
import { highlightTone } from "../../src/core/contracts/editorial.js";
function Highlight({ variant = "underline", tone, className, children, ...rest }) {
  const Tag = variant === "mark" ? "mark" : "strong";
  return /* @__PURE__ */ jsx(Tag, { ...rest, "data-highlight": variant, className: highlight({ variant, tone: tone ?? highlightTone(variant), class: className }), children });
}
export {
  Highlight
};

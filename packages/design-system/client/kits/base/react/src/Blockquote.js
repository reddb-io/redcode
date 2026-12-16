import { jsx, jsxs } from "react/jsx-runtime";
import { blockquote } from "../../src/editorial.variants.js";
function Blockquote({ tone = "neutral", attribution, cite, className, children, ...rest }) {
  const s = blockquote({ tone });
  return /* @__PURE__ */ jsxs("figure", { ...rest, "data-blockquote": true, className: s.root({ class: className }), children: [
    /* @__PURE__ */ jsx("blockquote", { cite, className: s.quote(), children }),
    attribution && /* @__PURE__ */ jsx("figcaption", { className: s.credit(), children: attribution })
  ] });
}
export {
  Blockquote
};

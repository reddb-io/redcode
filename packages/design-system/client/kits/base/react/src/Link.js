import { jsx } from "react/jsx-runtime";
import { safeRel } from "../../src/core/link.js";
import { link } from "../../src/link.variants.js";
function Link({ href, target, rel, className, children, ...rest }) {
  return /* @__PURE__ */ jsx("a", { ...rest, href, target, rel: safeRel(target, rel), "data-link": true, className: link({ class: className }), children });
}
export {
  Link
};

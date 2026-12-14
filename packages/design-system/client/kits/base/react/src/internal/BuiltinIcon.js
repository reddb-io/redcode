import { jsx } from "react/jsx-runtime";
import { BUILTIN_GLYPHS } from "../../../src/core/builtin-glyphs.js";
import { iconColor, iconDimension } from "../../../src/core/icon.js";
function BuiltinIcon({ icon, size, color = "current", ...rest }) {
  const dimension = iconDimension(size);
  return /* @__PURE__ */ jsx("svg", { ...rest, "data-icon": true, width: dimension, height: dimension, viewBox: "0 0 24 24", fill: "none", stroke: iconColor(color), strokeWidth: 2, strokeLinecap: "round", strokeLinejoin: "round", children: BUILTIN_GLYPHS[icon].map((node, i) => "d" in node ? /* @__PURE__ */ jsx("path", { ...node }, i) : "r" in node ? /* @__PURE__ */ jsx("circle", { ...node }, i) : /* @__PURE__ */ jsx("rect", { ...node }, i)) });
}
export {
  BuiltinIcon
};

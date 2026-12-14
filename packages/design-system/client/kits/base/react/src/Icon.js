"use client";
import { jsx } from "react/jsx-runtime";
import { BuiltinIcon } from "./internal/BuiltinIcon.js";
import { iconColor, iconDimension } from "../../src/core/icon.js";
import { ICON_SIZES, ICON_COLORS } from "../../src/core/icon.js";
function Icon({ icon: Glyph, size = "md", color = "current", className, ...rest }) {
  const dimension = iconDimension(size);
  const resolvedColor = iconColor(color);
  if (typeof Glyph !== "string") return /* @__PURE__ */ jsx(Glyph, { ...rest, "data-icon": true, size: dimension, color: resolvedColor, strokeWidth: 2, className });
  return /* @__PURE__ */ jsx(BuiltinIcon, { ...rest, icon: Glyph, size, color, className });
}
export {
  ICON_COLORS,
  ICON_SIZES,
  Icon
};

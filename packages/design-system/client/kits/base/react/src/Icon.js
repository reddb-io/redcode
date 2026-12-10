"use client";
import { Fragment, jsx, jsxs } from "react/jsx-runtime";
import { iconColor, iconDimension } from "../../src/core/icon.js";
import { ICON_SIZES, ICON_COLORS } from "../../src/core/icon.js";
function Icon({ icon: Glyph, size = "md", color = "current", className, ...rest }) {
  const dimension = iconDimension(size);
  const resolvedColor = iconColor(color);
  if (typeof Glyph !== "string") return /* @__PURE__ */ jsx(Glyph, { ...rest, "data-icon": true, size: dimension, color: resolvedColor, strokeWidth: 2, className });
  /*! @license Built-in icon geometry: Copyright (c) 2026 Lucide Icons and Contributors.
   * Permission to use, copy, modify, and/or distribute this software for any
   * purpose with or without fee is hereby granted, provided that the above
   * copyright notice and this permission notice appear in all copies.
   * THE SOFTWARE IS PROVIDED "AS IS" AND THE AUTHOR DISCLAIMS ALL WARRANTIES
   * WITH REGARD TO THIS SOFTWARE INCLUDING ALL IMPLIED WARRANTIES OF
   * MERCHANTABILITY AND FITNESS. IN NO EVENT SHALL THE AUTHOR BE LIABLE FOR
   * ANY SPECIAL, DIRECT, INDIRECT, OR CONSEQUENTIAL DAMAGES OR ANY DAMAGES
   * WHATSOEVER RESULTING FROM LOSS OF USE, DATA OR PROFITS, WHETHER IN AN
   * ACTION OF CONTRACT, NEGLIGENCE OR OTHER TORTIOUS ACTION, ARISING OUT OF
   * OR IN CONNECTION WITH THE USE OR PERFORMANCE OF THIS SOFTWARE.
   */
  return /* @__PURE__ */ jsx("svg", { ...rest, "data-icon": true, width: dimension, height: dimension, viewBox: "0 0 24 24", fill: "none", stroke: resolvedColor, strokeWidth: 2, strokeLinecap: "round", strokeLinejoin: "round", className, children: Glyph === "eye" ? /* @__PURE__ */ jsxs(Fragment, { children: [
    /* @__PURE__ */ jsx("path", { d: "M2.062 12.348a1 1 0 0 1 0-.696 10.75 10.75 0 0 1 19.876 0 1 1 0 0 1 0 .696 10.75 10.75 0 0 1-19.876 0" }),
    /* @__PURE__ */ jsx("circle", { cx: "12", cy: "12", r: "3" })
  ] }) : Glyph === "mic" ? /* @__PURE__ */ jsxs(Fragment, { children: [
    /* @__PURE__ */ jsx("rect", { x: "9", y: "2", width: "6", height: "12", rx: "3" }),
    /* @__PURE__ */ jsx("path", { d: "M5 10a7 7 0 0 0 14 0M12 17v5M8 22h8" })
  ] }) : Glyph === "chevron-down" ? /* @__PURE__ */ jsx("path", { d: "m6 9 6 6 6-6" }) : Glyph === "maximize" ? /* @__PURE__ */ jsxs(Fragment, { children: [
    /* @__PURE__ */ jsx("path", { d: "M15 3h6v6" }),
    /* @__PURE__ */ jsx("path", { d: "m21 3-7 7" }),
    /* @__PURE__ */ jsx("path", { d: "m3 21 7-7" }),
    /* @__PURE__ */ jsx("path", { d: "M9 21H3v-6" })
  ] }) : Glyph === "restore" ? /* @__PURE__ */ jsxs(Fragment, { children: [
    /* @__PURE__ */ jsx("path", { d: "M14 10 21 3" }),
    /* @__PURE__ */ jsx("path", { d: "M20 10h-6V4" }),
    /* @__PURE__ */ jsx("path", { d: "m3 21 7-7" }),
    /* @__PURE__ */ jsx("path", { d: "M4 14h6v6" })
  ] }) : Glyph === "x" ? /* @__PURE__ */ jsxs(Fragment, { children: [
    /* @__PURE__ */ jsx("path", { d: "M18 6 6 18" }),
    /* @__PURE__ */ jsx("path", { d: "m6 6 12 12" })
  ] }) : /* @__PURE__ */ jsxs(Fragment, { children: [
    /* @__PURE__ */ jsx("path", { d: "M4 5h16" }),
    /* @__PURE__ */ jsx("path", { d: "M4 12h16" }),
    /* @__PURE__ */ jsx("path", { d: "M4 19h16" })
  ] }) });
}
export {
  ICON_COLORS,
  ICON_SIZES,
  Icon
};

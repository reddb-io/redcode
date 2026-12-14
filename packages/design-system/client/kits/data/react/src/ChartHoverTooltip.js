import { jsx, jsxs } from "react/jsx-runtime";
import { chartHoverTooltipClasses as styles } from "../../src/chart-tooltip.variants.js";
import { computeTooltipPlacement } from "../../src/core/chart-tooltip.js";
function ChartHoverTooltip({ payload }) {
  if (!payload || !payload.title && payload.items.length === 0) return null;
  const placement = computeTooltipPlacement(
    payload.x,
    payload.y,
    payload.containerWidth,
    payload.containerHeight
  );
  return /* @__PURE__ */ jsxs(
    "div",
    {
      "data-chart-hover-tooltip": "",
      "aria-hidden": "true",
      className: styles.root,
      style: {
        left: `${placement.left}px`,
        top: `${placement.top}px`,
        transform: `translate(${placement.flipX ? "-100%" : "0"}, ${placement.flipY ? "-100%" : "0"})`
      },
      children: [
        (payload.title || payload.subtitle) && /* @__PURE__ */ jsxs("div", { className: styles.header, children: [
          payload.title && /* @__PURE__ */ jsx("span", { className: styles.title, children: payload.title }),
          payload.subtitle && /* @__PURE__ */ jsx("span", { className: styles.subtitle, children: payload.subtitle })
        ] }),
        payload.items.length > 0 && /* @__PURE__ */ jsx("ul", { className: styles.list, children: payload.items.map((item, idx) => /* @__PURE__ */ jsxs("li", { className: styles.row, children: [
          /* @__PURE__ */ jsxs("span", { className: styles.labelGroup, children: [
            item.color && /* @__PURE__ */ jsx("span", { className: styles.swatch, style: { background: item.color } }),
            /* @__PURE__ */ jsx("span", { className: styles.label, children: item.label })
          ] }),
          (item.value || item.detail) && /* @__PURE__ */ jsxs("span", { className: styles.valueGroup, children: [
            item.value && /* @__PURE__ */ jsx("strong", { className: styles.value, children: item.value }),
            item.detail && /* @__PURE__ */ jsx("span", { className: styles.detail, children: item.detail })
          ] })
        ] }, item.id ?? idx)) })
      ]
    }
  );
}
export {
  ChartHoverTooltip
};

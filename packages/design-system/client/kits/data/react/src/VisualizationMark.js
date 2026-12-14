"use client";
import { jsx, jsxs } from "react/jsx-runtime";
import { useVisualizationHover } from "./visualization-hover-context.js";
function VisualizationMark({
  id,
  label,
  selected,
  onSelect,
  children
}) {
  const hover = useVisualizationHover();
  const activeHover = hover?.hoveredId ?? null;
  const dimmed = activeHover !== null && activeHover !== id;
  return /* @__PURE__ */ jsxs(
    "g",
    {
      "data-mark-id": id,
      "data-selected": selected === id ? "" : void 0,
      "data-hovered": activeHover === id ? "" : void 0,
      role: onSelect ? "button" : "group",
      tabIndex: onSelect ? 0 : void 0,
      "aria-pressed": onSelect ? selected === id : void 0,
      onClick: onSelect ? () => onSelect(id) : void 0,
      onPointerEnter: (event) => hover?.enter(id, label, event),
      onPointerMove: (event) => hover?.move(event),
      onPointerLeave: () => hover?.leave(id),
      onKeyDown: onSelect ? (event) => {
        if (event.key === "Enter" || event.key === " ") {
          event.preventDefault();
          onSelect(id);
        }
      } : void 0,
      className: "outline-offset-2 transition-opacity duration-[var(--reddb-motion-press-duration)] ease-[var(--reddb-easing-spring)] focus-visible:outline-2 focus-visible:outline-focus",
      style: { cursor: onSelect ? "pointer" : void 0, opacity: dimmed ? 0.36 : 1 },
      children: [
        /* @__PURE__ */ jsx("title", { children: label }),
        children
      ]
    }
  );
}
export {
  VisualizationMark as default
};

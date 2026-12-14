import { jsx } from "react/jsx-runtime";
import { dashboardContainer, dashboardTracks } from "../../src/dashboard-grid.js";
import { chartPresetStyleObject } from "../../src/core/chart-color.js";
function DashboardGrid({
  columns = 12,
  dense = false,
  fullscreen = false,
  palette = "series",
  label = "Dashboard",
  className = "",
  children
}) {
  const presetStyle = chartPresetStyleObject(palette);
  return /* @__PURE__ */ jsx("div", { className: dashboardContainer(fullscreen), children: /* @__PURE__ */ jsx(
    "div",
    {
      "data-dashboard-grid": "",
      "data-dense": dense ? "" : void 0,
      "data-fullscreen": fullscreen ? "" : void 0,
      "data-palette": palette,
      style: presetStyle,
      role: "region",
      "aria-label": label,
      className: `grid w-full min-w-0 ${dashboardTracks[columns]} ${dense ? "gap-[var(--reddb-spatial-gap-sm)] [--reddb-composition-inset:0px]" : "gap-[var(--reddb-spatial-gap-md)]"} ${className}`.trim(),
      children
    }
  ) });
}
var DashboardGrid_default = DashboardGrid;
export {
  DashboardGrid,
  DashboardGrid_default as default
};

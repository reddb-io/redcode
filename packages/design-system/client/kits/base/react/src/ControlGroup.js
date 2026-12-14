import { jsx } from "react/jsx-runtime";
import { controlGroup } from "../../src/control-group.variants.js";
import { ControlSizeReactContext } from "./control-size-context.js";
function ControlGroup({ label, orientation = "horizontal", size, className, ...rest }) {
  const group = /* @__PURE__ */ jsx("div", { ...rest, role: "group", "aria-label": label, "data-orientation": orientation, className: controlGroup({ orientation, class: className }) });
  return size !== void 0 ? /* @__PURE__ */ jsx(ControlSizeReactContext.Provider, { value: size, children: group }) : group;
}
export {
  ControlGroup
};

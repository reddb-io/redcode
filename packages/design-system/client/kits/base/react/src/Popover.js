"use client";
import { jsx, jsxs } from "react/jsx-runtime";
import { useCallback, useRef } from "react";
import { Popover as Managed } from "@base-ui/react/popover";
import { trapScopeTab } from "../../src/core/focus-scope.js";
import { Button } from "./Button.js";
import { popover } from "../../src/popover.variants.js";
import { usePortalAppearance, useValue } from "./state.js";
import { floatingLayer } from "../../src/popover.variants.js";
function Popover(props) {
  const { triggerId, trapFocus = true, triggerLabel, contentLabel, open = false, disabled = false, variant = "secondary", size = "md", side = "bottom", align = "start", sideOffset = 8, collisionPadding = 8, trigger, children, className, triggerClass, onOpenChange } = props;
  const [active, setActive] = useValue(props.open, open, onOpenChange), anchor = useRef(null), portal = usePortalAppearance(anchor, active);
  const bindSurface = useCallback((node) => node ? trapScopeTab(node) : void 0, []);
  return /* @__PURE__ */ jsxs(Managed.Root, { open: active, onOpenChange: setActive, modal: trapFocus ? "trap-focus" : false, children: [
    /* @__PURE__ */ jsx(Managed.Trigger, { id: triggerId, ref: anchor, render: /* @__PURE__ */ jsx(Button, { variant, size, disabled, className: triggerClass }), "data-popover-trigger": true, "aria-label": triggerLabel, children: trigger ?? triggerLabel }),
    /* @__PURE__ */ jsx(Managed.Portal, { container: portal.container, children: /* @__PURE__ */ jsx(Managed.Positioner, { className: floatingLayer(), ...portal.attributes, side, align, sideOffset, collisionPadding, children: /* @__PURE__ */ jsx(Managed.Popup, { ref: trapFocus ? bindSurface : void 0, "data-popover-surface": true, "data-ds-focus-scope": trapFocus || void 0, "data-avoid-collisions": "true", "data-collision-padding": collisionPadding, "aria-label": contentLabel, className: popover({ class: className }), children }) }) })
  ] });
}
export {
  Popover
};

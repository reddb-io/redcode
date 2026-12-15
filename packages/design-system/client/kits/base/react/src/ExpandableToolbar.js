"use client";
import { jsx, jsxs } from "react/jsx-runtime";
import { Fragment, useEffect, useId, useLayoutEffect, useRef, useState } from "react";
import { Button } from "./Button.js";
import { Icon } from "./Icon.js";
import { Tooltip } from "./Tooltip.js";
import { useValue } from "./state.js";
import { connectToolbar, partitionActions, toolbarLayout } from "../../src/core/expandable-toolbar.js";
import { expandableToolbar } from "../../src/expandable-toolbar.variants.js";
function ExpandableToolbar(props) {
  const {
    label,
    actions,
    direction = "auto",
    mode = "overlay",
    radius = "theme",
    visibleActions = 0,
    triggerIcon = "plus",
    closeIcon = "x",
    pinLabel = "Pin toolbar",
    collapseLabel = "Collapse toolbar",
    pinned = false,
    onPinnedChange,
    onOpenChange
  } = props;
  const root = useRef(null);
  const id = useId();
  const [active, setPinned] = useValue(props.pinned, pinned, onPinnedChange);
  const [preview, setPreview] = useState(false);
  const [autoSide, setSide] = useState("left");
  const side = direction === "auto" ? autoSide : direction;
  const [fixed, extra] = partitionActions(actions, visibleActions);
  const open = extra.length > 0 && (preview || active);
  const layout = toolbarLayout(fixed, extra, side, open, mode);
  const styles = expandableToolbar({ side, mode, radius, open, pinned: active });
  useLayoutEffect(() => connectToolbar(root.current, setPreview, setPinned, setSide), [setPinned]);
  useEffect(() => {
    onOpenChange?.(open);
  }, [open, onOpenChange]);
  function commands(items, offset) {
    return items.map((action, index) => /* @__PURE__ */ jsxs(Fragment, { children: [
      index > 0 && items[index - 1]?.group !== action.group && /* @__PURE__ */ jsx("span", { "aria-hidden": "true", className: styles.divider() }),
      /* @__PURE__ */ jsx(
        Tooltip,
        {
          label: action.label,
          content: action.tooltip ?? action.label,
          "aria-pressed": action.pressed,
          disabled: action.disabled,
          className: styles.control({ cap: layout.cap(offset + index) }),
          onClick: () => action.run(),
          children: /* @__PURE__ */ jsx(Icon, { icon: action.icon, size: "md" })
        }
      )
    ] }, action.id));
  }
  return /* @__PURE__ */ jsx(
    "div",
    {
      ref: root,
      role: "group",
      "aria-label": label,
      className: styles.root(),
      "data-expandable-toolbar": "",
      style: { width: layout.width },
      "data-radius": radius,
      "data-direction": side,
      "data-mode": mode,
      "data-open": open,
      "data-pinned": active,
      children: /* @__PURE__ */ jsxs("div", { "data-toolbar-surface": "", className: styles.surface(), children: [
        commands(fixed, 0),
        /* @__PURE__ */ jsx(
          Button,
          {
            "data-trigger": "",
            variant: "ghost",
            size: "md",
            "aria-expanded": open,
            "aria-controls": id,
            "aria-label": active ? collapseLabel : pinLabel,
            "aria-pressed": active,
            className: styles.control({ cap: layout.cap(fixed.length), class: !extra.length && "hidden" }),
            disabled: !extra.length,
            children: /* @__PURE__ */ jsx(Icon, { icon: active ? closeIcon : triggerIcon, size: "md" })
          }
        ),
        /* @__PURE__ */ jsx("div", { id, className: styles.reveal(), inert: !open, "aria-hidden": !open, children: /* @__PURE__ */ jsx("div", { className: styles.row(), children: commands(extra, fixed.length + 1) }) })
      ] })
    }
  );
}
export {
  ExpandableToolbar
};

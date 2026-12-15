"use client";
import { Fragment, jsx, jsxs } from "react/jsx-runtime";
import { useId, useState } from "react";
import { Badge, Button, ControlSizeReactContext, Icon, ScrollArea, StatusIndicator, quietControl } from "@reddb-io/design-system/base";
import { panelWidth, resizePanel } from "../../src/core/sidebar-panel.js";
import { navigationBadge, navigationMarkerLabel } from "../../src/composites/navigation.behavior.js";
import { sidebarPanel } from "../../src/composites/sidebar-panel.variants.js";
function SidebarPanel({ title, titleHidden = false, resizable = false, badge, badgeLabel, badgeTone = "neutral", status, headingLevel = 2, backHref, backLabel = "Back", onDismiss, toolbar, actions, controls, children, footer, className, ...rest }) {
  const styles = sidebarPanel({ controlsFirst: titleHidden && !actions && badge === void 0 && !status }), Tag = `h${headingLevel}`;
  const contentId = useId();
  const [collapsed, setCollapsed] = useState(false);
  const [width, setWidth] = useState(panelWidth.initial);
  const [resize] = useState(() => resizePanel(setWidth));
  const panel = /* @__PURE__ */ jsx(ControlSizeReactContext.Provider, { value: "sm", children: /* @__PURE__ */ jsxs("section", { ...rest, "data-sidebar-panel": true, "aria-label": navigationMarkerLabel({ badge, badgeLabel, status }, title), className: styles.root({ class: className }), children: [
    (toolbar || backHref || onDismiss) && /* @__PURE__ */ jsx("div", { "data-sidebar-panel-toolbar": true, className: styles.toolbar(), children: toolbar ?? /* @__PURE__ */ jsxs(Fragment, { children: [
      backHref ? /* @__PURE__ */ jsx(Button, { href: backHref, variant: "ghost", size: "sm", children: backLabel }) : /* @__PURE__ */ jsx("span", {}),
      onDismiss && /* @__PURE__ */ jsx(Button, { variant: "ghost", size: "sm", "aria-label": `Close ${title}`, onClick: onDismiss, children: "Close" })
    ] }) }),
    /* @__PURE__ */ jsxs("div", { className: styles.header(), children: [
      /* @__PURE__ */ jsxs("div", { className: "flex min-w-0 flex-wrap items-center gap-[var(--reddb-spatial-gap-sm)]", children: [
        /* @__PURE__ */ jsx(Tag, { className: titleHidden ? "sr-only" : "m-0 min-w-0 wrap-break-word text-heading", children: title }),
        badge !== void 0 && /* @__PURE__ */ jsx(Badge, { tone: badgeTone, variant: "filled", role: "img", "aria-label": badgeLabel ?? `${badge} notifications`, children: navigationBadge(badge) }),
        status && /* @__PURE__ */ jsx(StatusIndicator, { label: status.label, tone: status.tone, showLabel: false })
      ] }),
      actions != null && actions !== false && /* @__PURE__ */ jsx("div", { "data-sidebar-panel-actions": true, className: styles.actions(), children: actions })
    ] }),
    controls && /* @__PURE__ */ jsx("div", { "data-sidebar-panel-controls": true, className: styles.controls(), children: controls }),
    /* @__PURE__ */ jsx(ScrollArea, { label: `${title} items`, variant: "plain", className: styles.body(), children }),
    footer != null && footer !== false && /* @__PURE__ */ jsx("div", { "data-sidebar-panel-footer": true, className: styles.footer(), children: footer })
  ] }) });
  if (!resizable) return panel;
  return /* @__PURE__ */ jsxs("div", { "data-sidebar-dock": true, className: styles.dock(), style: { width: collapsed ? void 0 : width }, children: [
    /* @__PURE__ */ jsx("div", { id: contentId, className: styles.content(), hidden: collapsed, children: panel }),
    /* @__PURE__ */ jsxs("div", { className: styles.edge(), children: [
      /* @__PURE__ */ jsx(
        "button",
        {
          type: "button",
          "data-sidebar-toggle": true,
          className: quietControl({ ink: "muted", class: styles.toggle() }),
          "aria-label": `${collapsed ? "Show" : "Hide"} ${title}`,
          "aria-expanded": !collapsed,
          "aria-controls": contentId,
          onClick: () => setCollapsed((value) => !value),
          children: /* @__PURE__ */ jsx("span", { className: styles.tab(), "aria-hidden": "true", children: /* @__PURE__ */ jsx(Icon, { icon: "arrow-left-from-line", size: "sm", className: collapsed ? styles.showIcon() : styles.hideIcon() }) })
        }
      ),
      !collapsed && /* @__PURE__ */ jsx(
        "div",
        {
          role: "separator",
          tabIndex: 0,
          className: styles.grip(),
          "aria-label": `Resize ${title}`,
          "aria-controls": contentId,
          "aria-orientation": "vertical",
          "aria-valuemin": panelWidth.min,
          "aria-valuemax": panelWidth.max,
          "aria-valuenow": width,
          "aria-valuetext": `${width} px`,
          onPointerDown: (e) => {
            if (e.button === 0) resize.start(e.currentTarget, e.pointerId, e.clientX, width);
          },
          onPointerMove: (e) => resize.move(e.pointerId, e.clientX),
          onLostPointerCapture: (e) => resize.end(e.pointerId),
          onDoubleClick: () => setWidth(panelWidth.initial),
          onKeyDown: (e) => {
            if (resize.key(e.currentTarget, e.key, width)) e.preventDefault();
          }
        }
      )
    ] })
  ] });
}
export {
  SidebarPanel
};

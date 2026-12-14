import { Fragment, jsx, jsxs } from "react/jsx-runtime";
import { Breadcrumbs, ControlGroup } from "@reddb-io/design-system/base";
import { pageFrame } from "../../src/composites/page-frame.variants.js";
import { PageHeading } from "./PageHeading.js";
function PageFrame({
  title,
  description,
  layout = "settings",
  breadcrumbs,
  breadcrumbsLabel = "Breadcrumb",
  context,
  actions,
  children,
  aside,
  className,
  ...rest
}) {
  const hasAside = aside != null && aside !== false;
  const styles = pageFrame({ layout, hasAside });
  const headerContext = context ?? (breadcrumbs && breadcrumbs.length > 0 ? /* @__PURE__ */ jsx(Breadcrumbs, { items: breadcrumbs, label: breadcrumbsLabel }) : void 0);
  return /* @__PURE__ */ jsx(
    "div",
    {
      ...rest,
      "data-page-frame": "",
      "data-page-layout": layout,
      className: styles.root({ class: className }),
      children: /* @__PURE__ */ jsxs("div", { className: styles.inner(), children: [
        /* @__PURE__ */ jsx("header", { "data-page-frame-header": "", className: styles.header(), children: /* @__PURE__ */ jsx(
          PageHeading,
          {
            title,
            description,
            context: headerContext,
            actions: actions != null && actions !== false ? /* @__PURE__ */ jsx(ControlGroup, { label: `${title} actions`, size: "sm", children: actions }) : void 0
          }
        ) }),
        /* @__PURE__ */ jsx("div", { "data-page-frame-body": "", className: styles.body(), children: hasAside ? /* @__PURE__ */ jsxs(Fragment, { children: [
          /* @__PURE__ */ jsx("div", { "data-page-frame-main": "", className: styles.main(), children }),
          /* @__PURE__ */ jsx(
            "aside",
            {
              "data-page-frame-aside": "",
              "aria-label": `${title} details`,
              className: styles.aside(),
              children: aside
            }
          )
        ] }) : children })
      ] })
    }
  );
}
export {
  PageFrame
};

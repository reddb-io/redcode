import { jsx } from "react/jsx-runtime";
import { Card, DescriptionList } from "@reddb-io/design-system/base";
import { operational } from "../../src/operational.variants.js";
function PropertyPanel({
  title,
  items,
  description,
  actions,
  className
}) {
  const s = operational();
  return /* @__PURE__ */ jsx(
    Card,
    {
      "data-property-panel": true,
      role: "region",
      "aria-label": title,
      title,
      description,
      headerActions: actions,
      className,
      children: /* @__PURE__ */ jsx(
        DescriptionList,
        {
          gap: "sm",
          className: s.properties(),
          items: items.map((item) => ({
            term: item.label,
            detail: String(item.value)
          }))
        }
      )
    }
  );
}
export {
  PropertyPanel
};

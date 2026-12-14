import { jsx, jsxs } from "react/jsx-runtime";
import { Alert, Button, LoadingIndicator } from "@reddb-io/design-system/base";
function ListFeedback({ view, errorMessage, refreshingLabel, retryLabel, onRetry }) {
  if (view.stale) return /* @__PURE__ */ jsxs(Alert, { tone: "danger", className: "mb-[var(--reddb-spatial-gap-md)]", children: [
    errorMessage,
    onRetry && /* @__PURE__ */ jsx("div", { className: "mt-[var(--reddb-spatial-gap-sm)]", children: /* @__PURE__ */ jsx(Button, { size: "sm", variant: "secondary", onClick: onRetry, children: retryLabel }) })
  ] });
  return view.busy && !view.placeholder ? /* @__PURE__ */ jsx(LoadingIndicator, { size: "sm", className: "mb-[var(--reddb-spatial-gap-md)]", label: refreshingLabel }) : null;
}
export {
  ListFeedback
};

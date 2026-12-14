import { jsx, jsxs } from "react/jsx-runtime";
import { paginationPageRel, paginationStepHrefs, paginationSteps, validatePagination } from "../../src/core/pagination.js";
import { pagination } from "../../src/pagination.variants.js";
import { quietControl } from "../../src/quiet-control.variants.js";
import { Link } from "./Link.js";
function Pagination({ pages, label = "Pagination", onPageChange, previousLabel, nextLabel, previousHref, nextHref, pageCount, status, className }) {
  validatePagination(pages, onPageChange !== void 0);
  const steps = paginationSteps(pages, pageCount);
  const stepHrefs = paginationStepHrefs(pages, steps, { previousHref, nextHref });
  const stepping = previousLabel !== void 0 || nextLabel !== void 0;
  const styles = pagination({ stepped: stepping || status !== void 0 });
  const name = (item) => item.current ? `Page ${item.page}, current page` : `Go to page ${item.page}`;
  return /* @__PURE__ */ jsxs("nav", { "aria-label": label, "data-pagination": true, className: styles.root({ class: className }), children: [
    previousLabel !== void 0 && (onPageChange ? /* @__PURE__ */ jsx(
      "button",
      {
        type: "button",
        "data-pagination-previous": true,
        className: quietControl({ ink: "foreground", class: styles.page() }),
        disabled: steps.previous === null,
        onClick: () => {
          if (steps.previous !== null) onPageChange(steps.previous);
        },
        children: previousLabel
      }
    ) : stepHrefs.previousHref ? /* @__PURE__ */ jsx(Link, { href: stepHrefs.previousHref, rel: "prev", "data-pagination-previous": true, className: quietControl({ ink: "foreground", class: styles.page() }), children: previousLabel }) : /* @__PURE__ */ jsx("span", { "data-pagination-previous": true, "aria-disabled": "true", className: styles.page(), children: previousLabel })),
    /* @__PURE__ */ jsx("ul", { className: styles.list(), children: pages.map((item) => /* @__PURE__ */ jsx("li", { children: onPageChange ? /* @__PURE__ */ jsx(
      "button",
      {
        type: "button",
        "aria-label": name(item),
        "aria-current": item.current ? "page" : void 0,
        className: quietControl({ ink: "foreground", class: styles.page() }),
        onClick: () => {
          if (!item.current) onPageChange(item.page);
        },
        children: item.page
      }
    ) : /* @__PURE__ */ jsx(Link, { href: item.href ?? "", rel: paginationPageRel(item.page, steps), "aria-label": name(item), "aria-current": item.current ? "page" : void 0, className: quietControl({ ink: "foreground", class: styles.page() }), children: item.page }) }, item.page)) }),
    nextLabel !== void 0 && (onPageChange ? /* @__PURE__ */ jsx(
      "button",
      {
        type: "button",
        "data-pagination-next": true,
        className: quietControl({ ink: "foreground", class: styles.page() }),
        disabled: steps.next === null,
        onClick: () => {
          if (steps.next !== null) onPageChange(steps.next);
        },
        children: nextLabel
      }
    ) : stepHrefs.nextHref ? /* @__PURE__ */ jsx(Link, { href: stepHrefs.nextHref, rel: "next", "data-pagination-next": true, className: quietControl({ ink: "foreground", class: styles.page() }), children: nextLabel }) : /* @__PURE__ */ jsx("span", { "data-pagination-next": true, "aria-disabled": "true", className: styles.page(), children: nextLabel })),
    status !== void 0 && /* @__PURE__ */ jsx("span", { "aria-live": "polite", children: status })
  ] });
}
export {
  Pagination
};

function summaryColumns(columns, tier) {
  const visible = columns.filter((column) => !column.priority || tier === "wide" || column.priority === tier);
  return visible.length || !columns.length ? visible : [columns[0]];
}
function observeSummary(node, update) {
  if (typeof ResizeObserver === "undefined") return () => {
  };
  const style = getComputedStyle(node);
  const observer = new ResizeObserver(([entry]) => {
    if (!entry) return;
    const rem = parseFloat(getComputedStyle(node.ownerDocument.documentElement).fontSize);
    const width = entry.contentRect.width;
    update(width < parseFloat(style.getPropertyValue("--reddb-container-xl")) * rem ? "narrow" : width < parseFloat(style.getPropertyValue("--reddb-container-4xl")) * rem ? "medium" : "wide");
  });
  observer.observe(node);
  return () => observer.disconnect();
}
const summaryStyles = {
  root: "@container/summary min-w-0",
  table: "table-fixed whitespace-nowrap"
};
export {
  observeSummary,
  summaryColumns,
  summaryStyles
};

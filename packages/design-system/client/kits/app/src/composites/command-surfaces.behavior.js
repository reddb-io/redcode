function toolbarOverflow(orientation, overflow) {
  return orientation === "horizontal" ? overflow : "wrap";
}
function toolbarMenuItems(items) {
  return items.map((item) => ({
    id: item.id,
    label: item.label,
    ...item.href !== void 0 && !item.disabled ? { href: item.href } : {},
    ...item.disabled ? { disabled: true } : {},
    ...item.onselect !== void 0 ? { onselect: item.onselect } : {}
  }));
}
function toolbarFocusAfterCollapse(root, hidden) {
  const doc = root.ownerDocument;
  const focused = doc.activeElement;
  if (!focused) return;
  const item = focused.closest("[data-overflow-item]");
  const more = root.querySelector("[data-overflow-more] button");
  const popupId = more?.getAttribute("aria-controls");
  const losingItem = item && root.contains(item) && hidden.includes(item.dataset.overflowItem);
  const losingMenu = !hidden.length && more && (more === focused || popupId && doc.getElementById(popupId)?.contains(focused));
  if (!losingItem && !losingMenu) return;
  const visibleBefore = new Set(root.querySelectorAll("[data-overflow-item]"));
  return () => {
    if (!root.isConnected || doc.activeElement !== doc.body && doc.activeElement !== focused) return;
    const items = Array.from(root.querySelectorAll("[data-overflow-item]:not(:disabled)"));
    const target = losingItem ? root.querySelector("[data-overflow-more] button") : items.find((element) => !visibleBefore.has(element)) ?? items.at(-1);
    target?.focus();
  };
}
export {
  toolbarFocusAfterCollapse,
  toolbarMenuItems,
  toolbarOverflow
};

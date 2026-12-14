function createTableInspection() {
  let current = null;
  let report;
  function clear() {
    const notify = report;
    current = null;
    report = void 0;
    notify?.(null);
  }
  return {
    enter(event, key, notify) {
      if (event.pointerType === "touch" || current === event.currentTarget) return;
      current = event.currentTarget;
      report = notify;
      notify(key);
    },
    leave(event) {
      if (!current || current !== event.currentTarget || event.pointerType === "touch") return;
      const next = event.relatedTarget;
      if (next instanceof Element && next.closest("tr[data-table-row]")?.closest("table") === current.closest("table")) return;
      clear();
    },
    // A removed row may never dispatch pointerout or focusout.
    reconcile(grid, notify) {
      if (!current) return;
      if (!notify || !grid?.contains(current)) clear();
      else report = notify;
    },
    clear
  };
}
function tableTabRow(entries, active) {
  const at = entries[active];
  if (at?.kind === "row" && at.rowPosition === active) return active;
  let first = -1;
  for (const entry of entries) {
    if (entry.kind !== "row") continue;
    if (entry.rowPosition === active) return active;
    if (first < 0) first = entry.rowPosition;
  }
  return first;
}
export {
  createTableInspection,
  tableTabRow
};

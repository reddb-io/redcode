"use client";
import { Fragment, jsx, jsxs } from "react/jsx-runtime";
import {
  Fragment as Fragment2,
  useEffect,
  useLayoutEffect,
  useRef,
  useState
} from "react";
import {
  Alert,
  Button,
  ControlSizeReactContext,
  Checkbox,
  ContentState,
  Input,
  LoadingIndicator,
  Pagination,
  collectionView,
  paginationWindow,
  quietControl
} from "@reddb-io/design-system/base";
import {
  dataTableClasses as appearance,
  dataTableAlignment,
  dataTableCellClass,
  dataTableHeadClass,
  dataTableHeaderClass,
  dataTableRowClass,
  dataTableScrollClass
} from "../../src/table-appearance.js";
import {
  initialTableSort,
  configureTableColumns,
  tableQueryField,
  filterByFacets,
  filterRows,
  groupTableRows,
  paginateRows,
  sortRows,
  stageChange,
  valueWithChanges,
  virtualWindow
} from "../../src/table.js";
import { createTableInspection, tableTabRow } from "../../src/core/table-inspection.js";
export * from "../../src/table.js";
function DataTable(props) {
  const {
    caption,
    columns: declaredColumns,
    sortableFields,
    filterableFields,
    columnOrder,
    rows,
    rowKey,
    editable = false,
    changes: controlledChanges,
    onChangesChange,
    sort: controlledSort,
    defaultSort,
    onSortChange,
    onQueryChange,
    totalRows,
    filters: controlledFilters,
    onFiltersChange,
    page: controlledPage,
    pageSize = 25,
    onPageChange,
    virtualize = false,
    captionHidden = false,
    columnVisibility = true,
    actions,
    cell,
    empty,
    emptyMessage = "No rows",
    dividers = "horizontal",
    striped = false,
    searchable = false,
    searchQuery: controlledSearch,
    searchPlaceholder = "Search\u2026",
    onSearchChange,
    expandable = false,
    expandedRows: controlledExpanded,
    onExpandedChange,
    expandedRow,
    selectionMode = "none",
    selectedRows: controlledSelectedRows,
    onSelectedRowsChange,
    bulkActions,
    rowActions,
    actionsReveal = "always",
    actionsLabel = "Actions",
    bulkBarPosition = "inline",
    rowHref,
    rowMenuItems,
    rowMenuLabel = "Row actions",
    tableActions,
    tableActionsLabel = "Actions",
    facets,
    activeFacets: controlledFacets,
    onFacetsChange,
    groupBy = null,
    groupSummary,
    selectedRow = null,
    inspectedRow = null,
    onInspectedRowChange,
    onSelect,
    state,
    errorMessage = "Could not load rows.",
    retryLabel = "Retry",
    loadingRows = 5,
    onretry,
    className = "",
    containerClass = ""
  } = props;
  const [localChanges, setLocalChanges] = useState([]);
  const columns = configureTableColumns(declaredColumns, sortableFields, filterableFields, columnOrder);
  const [localSort, setLocalSort] = useState(() => initialTableSort(columns, defaultSort, totalRows !== void 0));
  const [localFilters, setLocalFilters] = useState({});
  const [localSearch, setLocalSearch] = useState("");
  const [localExpanded, setLocalExpanded] = useState([]);
  const [localSelectedRows, setLocalSelectedRows] = useState([]);
  const [localFacets, setLocalFacets] = useState({});
  const [openToolbarMenu, setOpenToolbarMenu] = useState(null);
  const [rowMenuState, setRowMenuState] = useState(null);
  const [collapsedGroups, setCollapsedGroups] = useState({});
  const rootEl = useRef(null);
  const [localPage, setLocalPage] = useState(1);
  const [visibility, setVisibility] = useState({});
  const [scrollTop, setScrollTop] = useState(0);
  const [measuredRowHeight, setMeasuredRowHeight] = useState(void 0);
  const [active, setActive] = useState({ row: 0, column: 0 });
  const [editing, setEditingState] = useState(null);
  const grid = useRef(null), editor = useRef(null), editingSession = useRef(null);
  function setEditing(next) {
    editingSession.current = next;
    setEditingState(next);
  }
  useLayoutEffect(() => {
    if (editing) {
      editor.current?.focus();
      editor.current?.select();
    }
  }, [editing?.rowKey, editing?.columnKey]);
  function reportPage(page) {
    onPageChange?.(page);
  }
  const activeChanges = controlledChanges ?? localChanges;
  const activeSort = controlledSort === void 0 ? localSort : controlledSort;
  const activeFilters = controlledFilters ?? localFilters;
  const activeSearch = controlledSearch ?? localSearch;
  const activeExpanded = controlledExpanded ?? localExpanded;
  const activeSelectedRows = controlledSelectedRows ?? localSelectedRows;
  const activeFacetSelection = controlledFacets ?? localFacets;
  const requestedPage = controlledPage ?? localPage;
  const visibleColumns = columns.filter(
    (column) => visibility[column.key] !== false
  );
  const hasExpandCol = expandable || expandedRow !== void 0;
  const hasSelectCol = selectionMode === "multi";
  const hasActionsCol = rowActions !== void 0 || rowMenuItems !== void 0;
  const primaryLinkKey = visibleColumns.find((col) => col.primaryLink)?.key ?? visibleColumns[0]?.key;
  const totalColSpan = Math.max(
    1,
    visibleColumns.length + (hasExpandCol ? 1 : 0) + (hasSelectCol ? 1 : 0) + (hasActionsCol ? 1 : 0)
  );
  const columnFilteredRows = totalRows === void 0 ? filterRows(rows, columns, activeFilters) : rows;
  const facetFilteredRows = totalRows === void 0 ? filterByFacets(columnFilteredRows, facets, activeFacetSelection) : columnFilteredRows;
  const trimmedSearch = activeSearch.trim().toLowerCase();
  const filteredRows = trimmedSearch && totalRows === void 0 ? facetFilteredRows.filter(
    (row) => columns.some((col) => {
      const raw = row[col.key];
      const formatted = col.format ? col.format(raw, row) : String(raw ?? "");
      return formatted.toLowerCase().includes(trimmedSearch) || String(raw ?? "").toLowerCase().includes(trimmedSearch);
    })
  ) : facetFilteredRows;
  const sortedRows = totalRows === void 0 ? sortRows(filteredRows, columns, activeSort) : filteredRows;
  const activeFacetCount = Object.values(activeFacetSelection).reduce(
    (sum, values) => sum + values.length,
    0
  );
  const activeFacetChips = [];
  if (facets?.length) {
    for (const facet of facets) {
      const selected = activeFacetSelection[facet.key] ?? [];
      for (const value of selected) {
        const opt = facet.options.find((o) => o.value === value);
        activeFacetChips.push({
          facetKey: facet.key,
          facetLabel: facet.label,
          value,
          label: opt?.label ?? value
        });
      }
    }
  }
  function toggleFacetValue(facetKey, value) {
    const current = activeFacetSelection[facetKey] ?? [];
    const nextValues = current.includes(value) ? current.filter((v) => v !== value) : [...current, value];
    const next = { ...activeFacetSelection };
    if (nextValues.length === 0) delete next[facetKey];
    else next[facetKey] = nextValues;
    setLocalFacets(next);
    setLocalPage(1);
    onFacetsChange?.(next);
  }
  function clearAllFacets() {
    setLocalFacets({});
    setLocalPage(1);
    onFacetsChange?.({});
  }
  function facetOptionCount(facetKey, value, explicit) {
    if (explicit !== void 0) return explicit;
    const facet = facets?.find((f) => f.key === facetKey);
    if (!facet) return 0;
    return columnFilteredRows.filter(
      (row) => facet.match ? facet.match(row, [value]) : String(row[facetKey] ?? "") === value
    ).length;
  }
  function toggleGroupCollapsed(groupKey) {
    setCollapsedGroups((prev) => ({ ...prev, [groupKey]: !prev[groupKey] }));
  }
  function openRowMenuAt(key, row, x, y) {
    if (!rowMenuItems) return;
    setOpenToolbarMenu(null);
    const menuW = 220;
    const menuH = 260;
    const clampedX = typeof window !== "undefined" ? Math.min(window.innerWidth - menuW - 8, Math.max(8, x)) : x;
    const clampedY = typeof window !== "undefined" ? Math.min(window.innerHeight - menuH - 8, Math.max(8, y)) : y;
    setRowMenuState({ key, row, x: clampedX, y: clampedY });
  }
  function openRowMenuFromTrigger(event, key, row) {
    event.stopPropagation();
    if (rowMenuState?.key === key) {
      setRowMenuState(null);
      return;
    }
    const rect = event.currentTarget.getBoundingClientRect();
    const x = rect.right - 220;
    const y = typeof window !== "undefined" && rect.bottom + 260 > window.innerHeight ? rect.top - 240 : rect.bottom + 4;
    openRowMenuAt(key, row, x, y);
  }
  function activateActionItem(item) {
    if (item.disabled) return;
    setOpenToolbarMenu(null);
    setRowMenuState(null);
    item.onSelect?.();
  }
  function pinClass(column) {
    if (column.pin === "start") return appearance.pinnedStart;
    if (column.pin === "end") return appearance.pinnedEnd;
    return "";
  }
  function setSearch(next) {
    setLocalSearch(next);
    setLocalPage(1);
    onSearchChange?.(next);
  }
  function isRowExpanded(key) {
    return activeExpanded.includes(key);
  }
  function toggleRowExpanded(key) {
    const next = activeExpanded.includes(key) ? activeExpanded.filter((k) => k !== key) : [...activeExpanded, key];
    setLocalExpanded(next);
    onExpandedChange?.(next);
  }
  function isRowChecked(key) {
    return activeSelectedRows.includes(key);
  }
  function toggleRowChecked(key) {
    const next = activeSelectedRows.includes(key) ? activeSelectedRows.filter((k) => k !== key) : [...activeSelectedRows, key];
    setLocalSelectedRows(next);
    onSelectedRowsChange?.(next);
  }
  function clearMultiSelection() {
    setLocalSelectedRows([]);
    onSelectedRowsChange?.([]);
  }
  const pagination = paginateRows(sortedRows, {
    page: requestedPage,
    pageSize
  }, totalRows);
  const windowed = virtualize ? virtualWindow(pagination.rows, {
    ...virtualize,
    rowHeight: measuredRowHeight ?? virtualize.rowHeight,
    scrollTop
  }) : {
    items: pagination.rows,
    start: 0,
    end: pagination.rows.length,
    offsetTop: 0,
    offsetBottom: 0,
    totalHeight: pagination.rows.length
  };
  const renderedEntries = [];
  if (!groupBy || virtualize) {
    windowed.items.forEach((row, rowPosition) => {
      renderedEntries.push({ kind: "row", row, rowPosition });
    });
  } else {
    const groups = groupTableRows(windowed.items, groupBy);
    let pos = 0;
    for (const grp of groups) {
      const collapsed = Boolean(collapsedGroups[grp.key]);
      renderedEntries.push({ kind: "group", key: grp.key, label: grp.label, rows: grp.rows, collapsed });
      for (const row of grp.rows) {
        if (!collapsed) renderedEntries.push({ kind: "row", row, rowPosition: pos });
        pos += 1;
      }
    }
  }
  useEffect(() => {
    if (!openToolbarMenu && !rowMenuState) return;
    if (typeof window === "undefined") return;
    const onPointerDown = (event) => {
      const target = event.target;
      if (rootEl.current && target && rootEl.current.contains(target)) {
        const insidePopover = target.closest?.("[data-table-popover]");
        if (insidePopover) return;
      }
      setOpenToolbarMenu(null);
      setRowMenuState(null);
    };
    const onKeyDown = (event) => {
      if (event.key === "Escape") {
        setOpenToolbarMenu(null);
        setRowMenuState(null);
      }
    };
    window.addEventListener("mousedown", onPointerDown);
    window.addEventListener("keydown", onKeyDown);
    return () => {
      window.removeEventListener("mousedown", onPointerDown);
      window.removeEventListener("keydown", onKeyDown);
    };
  }, [openToolbarMenu, rowMenuState]);
  function keyFor(row, index) {
    if (typeof rowKey === "function") return rowKey(row, index);
    if (typeof rowKey === "string") {
      const value = row[rowKey];
      if (typeof value === "string" || typeof value === "number") return value;
    }
    return index;
  }
  const allPageChecked = hasSelectCol && pagination.rows.length > 0 && pagination.rows.every((r, i) => activeSelectedRows.includes(keyFor(r, pagination.start + i)));
  const selectedRowObjects = hasSelectCol ? sortedRows.filter((r, i) => activeSelectedRows.includes(keyFor(r, i))) : [];
  function toggleSelectAllPage() {
    const pageKeys = pagination.rows.map((r, i) => keyFor(r, pagination.start + i));
    const allChecked = pageKeys.length > 0 && pageKeys.every((k) => activeSelectedRows.includes(k));
    const next = allChecked ? activeSelectedRows.filter((k) => !pageKeys.includes(k)) : [.../* @__PURE__ */ new Set([...activeSelectedRows, ...pageKeys])];
    setLocalSelectedRows(next);
    onSelectedRowsChange?.(next);
  }
  const view = collectionView(state, rows.length);
  const refreshing = state === "refreshing" && !view.placeholder;
  const filterableColumns = columns.filter((column) => column.filterable);
  const selectable = onSelect !== void 0;
  const tabRow = tableTabRow(renderedEntries, active.row);
  const [inspection] = useState(createTableInspection);
  useLayoutEffect(() => inspection.reconcile(grid.current, onInspectedRowChange));
  useLayoutEffect(() => inspection.clear, [inspection]);
  function selectRow(row, rowPosition) {
    const key = keyFor(row, pagination.start + windowed.start + rowPosition);
    onSelect?.(key, row);
  }
  function textFor(column, value, row) {
    return column.format ? column.format(value, row) : String(value ?? "");
  }
  function canEdit(row, column) {
    if (column.editable !== true) return false;
    return typeof editable === "function" ? editable(row, column) : editable;
  }
  function hasChange(rowKeyValue, columnKey) {
    return activeChanges.some(
      (change) => change.rowKey === rowKeyValue && change.columnKey === columnKey
    );
  }
  function queryChanged(page, sort, filters) {
    onQueryChange?.({ page, pageSize: pagination.pageSize, sort, filters });
  }
  function setFilters(columnKey, query) {
    const next = { ...activeFilters, [columnKey]: query };
    setLocalFilters(next);
    setLocalPage(1);
    onFiltersChange?.(next);
    if (controlledPage !== void 0) reportPage(1);
    queryChanged(1, activeSort, next);
  }
  function toggleColumn(columnKey) {
    const next = {
      ...visibility,
      [columnKey]: visibility[columnKey] === false
    };
    setVisibility(next);
    setActive({
      row: active.row,
      column: Math.min(
        active.column,
        columns.filter((column) => next[column.key] !== false).length - 1
      )
    });
  }
  function toggleSort(column) {
    if (!column.sortable) return;
    const key = tableQueryField(column, "sort", totalRows !== void 0);
    let next;
    if (activeSort?.key !== key)
      next = { key, direction: "ascending" };
    else if (activeSort.direction === "ascending") {
      next = { key, direction: "descending" };
    } else next = null;
    setLocalSort(next);
    setLocalPage(1);
    onSortChange?.(next);
    if (controlledPage !== void 0) reportPage(1);
    queryChanged(1, next, activeFilters);
  }
  function sortValue(column) {
    return activeSort?.key === tableQueryField(column, "sort", totalRows !== void 0) ? activeSort.direction : "none";
  }
  function focusCell(row, column) {
    const rowCount = windowed.items.length;
    if (rowCount === 0 || visibleColumns.length === 0) return;
    const next = {
      row: Math.min(rowCount - 1, Math.max(0, row)),
      column: Math.min(visibleColumns.length - 1, Math.max(0, column))
    };
    setActive(next);
    grid.current?.querySelector(
      `[data-cell-row="${next.row}"][data-cell-column="${next.column}"]`
    )?.focus();
  }
  function beginEdit(row, rowPosition, column, columnPosition, value) {
    if (!canEdit(row, column)) return;
    const dataIndex = pagination.start + windowed.start + rowPosition;
    setEditing({
      rowKey: keyFor(row, dataIndex),
      columnKey: column.key,
      row,
      rowPosition,
      columnPosition,
      previous: row[column.key],
      input: textFor(column, value, row)
    });
  }
  function finishEdit(commit, restoreFocus = true) {
    const current = editingSession.current;
    if (!current) return;
    editingSession.current = null;
    if (commit) {
      const column = columns.find(
        (candidate) => candidate.key === current.columnKey
      );
      let value = current.input;
      if (column.parse)
        value = column.parse(current.input, current.previous, current.row);
      else if (typeof current.previous === "number" && current.input.trim() !== "") {
        const numeric = Number(current.input);
        if (Number.isFinite(numeric)) value = numeric;
      }
      const next = stageChange(activeChanges, {
        rowKey: current.rowKey,
        columnKey: current.columnKey,
        previous: current.previous,
        value
      });
      setLocalChanges(next);
      onChangesChange?.(next);
    }
    setEditing(null);
    if (restoreFocus) focusCell(current.rowPosition, current.columnPosition);
  }
  function handleCellKeydown(event, row, rowPosition, column, columnPosition, value) {
    if (event.target !== event.currentTarget) return;
    let destination;
    if (event.key === "ArrowRight")
      destination = { row: rowPosition, column: columnPosition + 1 };
    else if (event.key === "ArrowLeft")
      destination = { row: rowPosition, column: columnPosition - 1 };
    else if (event.key === "ArrowDown")
      destination = { row: rowPosition + 1, column: columnPosition };
    else if (event.key === "ArrowUp")
      destination = { row: rowPosition - 1, column: columnPosition };
    else if (event.key === "Home")
      destination = { row: rowPosition, column: 0 };
    else if (event.key === "End") {
      destination = { row: rowPosition, column: visibleColumns.length - 1 };
    } else if (event.key === "Enter" || event.key === "F2") {
      if (canEdit(row, column)) {
        event.preventDefault();
        beginEdit(row, rowPosition, column, columnPosition, value);
      } else if (event.key === "Enter") {
        const key = keyFor(row, pagination.start + windowed.start + rowPosition);
        const href = rowHref?.(row, key);
        if (href && typeof window !== "undefined") {
          event.preventDefault();
          window.location.assign(href);
        } else if (selectable) {
          event.preventDefault();
          selectRow(row, rowPosition);
        }
      }
      return;
    } else if (event.key === " " && selectable && !canEdit(row, column)) {
      event.preventDefault();
      selectRow(row, rowPosition);
      return;
    } else if ((event.key === "x" || event.key === "X") && hasSelectCol) {
      event.preventDefault();
      const key = keyFor(row, pagination.start + windowed.start + rowPosition);
      toggleRowChecked(key);
      return;
    } else if ((event.key === "e" || event.key === "E") && hasExpandCol) {
      event.preventDefault();
      const key = keyFor(row, pagination.start + windowed.start + rowPosition);
      toggleRowExpanded(key);
      return;
    } else if (event.key === "Escape" && activeSelectedRows.length > 0) {
      event.preventDefault();
      clearMultiSelection();
      return;
    }
    if (destination) {
      event.preventDefault();
      focusCell(destination.row, destination.column);
    }
  }
  function handleEditorKeydown(event) {
    if (event.key === "Enter") {
      event.preventDefault();
      finishEdit(true);
    } else if (event.key === "Escape") {
      event.preventDefault();
      finishEdit(false);
    }
  }
  useEffect(() => {
    void windowed.start;
    if (!virtualize || !grid.current || typeof ResizeObserver === "undefined")
      return;
    const row = grid.current.querySelector("[data-table-row]");
    if (!row) return;
    const measure = () => {
      const height = row.getBoundingClientRect().height;
      if (height > 0) setMeasuredRowHeight(height);
    };
    measure();
    const observer = new ResizeObserver(measure);
    observer.observe(row);
    return () => observer.disconnect();
  }, [virtualize, windowed.start, windowed.items.length]);
  function goToPage(page) {
    const next = Math.min(pagination.pageCount, Math.max(1, page));
    setLocalPage(next);
    setActive({ row: 0, column: 0 });
    reportPage(next);
    queryChanged(next, activeSort, activeFilters);
  }
  return /* @__PURE__ */ jsx(ControlSizeReactContext.Provider, { value: "sm", children: /* @__PURE__ */ jsxs(
    "div",
    {
      ref: rootEl,
      "data-data-table": true,
      "data-dividers": dividers,
      "data-state": state ?? "ready",
      "aria-busy": view.busy ? true : void 0,
      className: `${appearance.root} ${containerClass}`.trim(),
      children: [
        searchable || Boolean(facets?.length) || filterableColumns.length > 0 || columnVisibility || Boolean(tableActions?.length) || actions || refreshing ? /* @__PURE__ */ jsx(Fragment, { children: /* @__PURE__ */ jsxs(
          "div",
          {
            className: appearance.tools,
            "data-table-tools": true,
            children: [
              searchable ? /* @__PURE__ */ jsx("div", { className: "min-w-44 flex-1 max-w-xs", children: /* @__PURE__ */ jsx(
                Input,
                {
                  type: "search",
                  "data-table-search": true,
                  "aria-label": `Search ${caption}`,
                  placeholder: searchPlaceholder,
                  value: activeSearch,
                  onInput: (event) => setSearch(event.currentTarget.value)
                }
              ) }) : null,
              facets?.length ? /* @__PURE__ */ jsxs("div", { className: "relative", "data-table-popover": "", children: [
                /* @__PURE__ */ jsxs(
                  "button",
                  {
                    type: "button",
                    "data-table-facets-trigger": "",
                    "aria-haspopup": "dialog",
                    "aria-expanded": openToolbarMenu === "facets",
                    onClick: () => setOpenToolbarMenu(openToolbarMenu === "facets" ? null : "facets"),
                    className: quietControl({
                      ink: activeFacetCount > 0 ? "foreground" : "muted",
                      class: "inline-flex h-[var(--reddb-spatial-control-height-md)] items-center gap-[var(--reddb-spatial-gap-sm)] rounded-md border border-control-edge px-[var(--reddb-spatial-inset-sm)] text-caption font-medium"
                    }),
                    children: [
                      /* @__PURE__ */ jsx("span", { children: "+ Filter" }),
                      activeFacetCount > 0 ? /* @__PURE__ */ jsx("span", { className: "rounded-sm bg-elevation-raised-surface px-1.5 py-0.5 font-code text-caption numeric text-foreground", children: activeFacetCount }) : null
                    ]
                  }
                ),
                openToolbarMenu === "facets" ? /* @__PURE__ */ jsxs(
                  "div",
                  {
                    role: "dialog",
                    "aria-label": `Filter ${caption}`,
                    "data-table-facets-popover": "",
                    className: `${appearance.popover} start-0 min-w-64`,
                    children: [
                      /* @__PURE__ */ jsxs("div", { className: "mb-1 flex items-center justify-between border-b border-muted/60 px-2 pb-1.5", children: [
                        /* @__PURE__ */ jsx("span", { className: "text-caption font-medium text-ink-muted", children: "Filters" }),
                        activeFacetCount > 0 ? /* @__PURE__ */ jsx(
                          "button",
                          {
                            type: "button",
                            onClick: clearAllFacets,
                            className: quietControl({ ink: "muted", class: "rounded-sm px-1.5 py-0.5 font-code text-caption" }),
                            children: "Reset"
                          }
                        ) : null
                      ] }),
                      /* @__PURE__ */ jsx("div", { className: "flex max-h-72 flex-col gap-[var(--reddb-spatial-gap-md)] overflow-y-auto p-1", children: facets.map((facet) => /* @__PURE__ */ jsxs("div", { className: "flex flex-col gap-0.5", children: [
                        /* @__PURE__ */ jsx("span", { className: "px-1.5 py-0.5 text-caption font-medium uppercase tracking-wide text-ink-muted", children: facet.label }),
                        facet.options.map((opt) => {
                          const checked = (activeFacetSelection[facet.key] ?? []).includes(opt.value);
                          const count = facetOptionCount(facet.key, opt.value, opt.count);
                          return /* @__PURE__ */ jsxs(
                            "button",
                            {
                              type: "button",
                              role: "menuitemcheckbox",
                              "aria-checked": checked,
                              "data-table-facet-option": `${facet.key}:${opt.value}`,
                              onClick: () => toggleFacetValue(facet.key, opt.value),
                              className: quietControl({
                                ink: checked ? "foreground" : "muted",
                                selected: checked,
                                class: "flex w-full items-center justify-between gap-[var(--reddb-spatial-gap-md)] rounded-sm px-2 py-1 text-left text-caption"
                              }),
                              children: [
                                /* @__PURE__ */ jsxs("span", { className: "flex items-center gap-[var(--reddb-spatial-gap-md)]", children: [
                                  /* @__PURE__ */ jsx(
                                    "span",
                                    {
                                      "aria-hidden": "true",
                                      className: `inline-flex size-3.5 items-center justify-center rounded-sm border text-caption leading-tight ${checked ? "border-primary bg-primary text-on-primary" : "border-control-edge"}`,
                                      children: checked ? "\u2713" : ""
                                    }
                                  ),
                                  /* @__PURE__ */ jsx("span", { children: opt.label })
                                ] }),
                                /* @__PURE__ */ jsx("span", { className: "font-code text-caption numeric text-ink-muted", children: count })
                              ]
                            },
                            opt.value
                          );
                        })
                      ] }, facet.key)) })
                    ]
                  }
                ) : null
              ] }) : null,
              filterableColumns.map((column, index) => {
                return /* @__PURE__ */ jsx(Fragment2, { children: /* @__PURE__ */ jsxs(
                  "label",
                  {
                    className: "grid gap-[var(--reddb-spatial-gap-sm)] text-label",
                    children: [
                      /* @__PURE__ */ jsxs("span", { children: [
                        "Filter ",
                        column.header
                      ] }),
                      /* @__PURE__ */ jsx(
                        Input,
                        {
                          type: "search",
                          "aria-label": `Filter ${column.header}`,
                          placeholder: column.filterPlaceholder,
                          value: activeFilters[tableQueryField(column, "filter", totalRows !== void 0)] ?? "",
                          onInput: (event) => setFilters(tableQueryField(column, "filter", totalRows !== void 0), event.currentTarget.value)
                        }
                      )
                    ]
                  }
                ) }, column.key);
              }),
              columnVisibility ? /* @__PURE__ */ jsx(Fragment, { children: /* @__PURE__ */ jsxs(
                "details",
                {
                  className: "relative text-body [&:not([open])>fieldset]:hidden",
                  "data-column-visibility": true,
                  children: [
                    /* @__PURE__ */ jsx(
                      "summary",
                      {
                        className: "inline-flex h-[var(--reddb-spatial-control-height-md)] cursor-pointer list-none items-center rounded-md border border-control-edge px-[var(--reddb-spatial-inset-md)] text-foreground hover:border-foreground focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-focus",
                        children: "Column visibility"
                      }
                    ),
                    /* @__PURE__ */ jsxs(
                      "fieldset",
                      {
                        className: "absolute z-[var(--reddb-layer-raised)] grid min-w-max gap-[var(--reddb-spatial-gap-sm)] rounded-md border border-elevation-overlay-border bg-elevation-overlay-surface p-[var(--reddb-spatial-inset-sm)] text-elevation-overlay-foreground shadow-elevation-overlay",
                        children: [
                          /* @__PURE__ */ jsx("legend", { className: "sr-only", children: "Visible columns" }),
                          columns.map((column, index) => {
                            return /* @__PURE__ */ jsx(Fragment2, { children: /* @__PURE__ */ jsx(
                              Checkbox,
                              {
                                label: column.header,
                                "aria-label": `Show ${column.header} column`,
                                checked: visibility[column.key] !== false,
                                disabled: visibility[column.key] !== false && visibleColumns.length === 1,
                                onCheckedChange: () => toggleColumn(column.key)
                              }
                            ) }, column.key);
                          })
                        ]
                      }
                    )
                  ]
                }
              ) }) : null,
              tableActions?.length ? /* @__PURE__ */ jsxs("div", { className: "relative", "data-table-popover": "", children: [
                /* @__PURE__ */ jsxs(
                  "button",
                  {
                    type: "button",
                    "data-table-actions-dropdown": "",
                    "aria-haspopup": "menu",
                    "aria-expanded": openToolbarMenu === "tableActions",
                    onClick: () => setOpenToolbarMenu(openToolbarMenu === "tableActions" ? null : "tableActions"),
                    className: quietControl({
                      ink: "foreground",
                      class: "inline-flex h-[var(--reddb-spatial-control-height-md)] items-center gap-[var(--reddb-spatial-gap-sm)] rounded-md border border-control-edge px-[var(--reddb-spatial-inset-sm)] text-caption font-medium"
                    }),
                    children: [
                      /* @__PURE__ */ jsx("span", { children: tableActionsLabel }),
                      /* @__PURE__ */ jsx("span", { "aria-hidden": "true", className: "text-ink-muted", children: "\u25BE" })
                    ]
                  }
                ),
                openToolbarMenu === "tableActions" ? /* @__PURE__ */ jsx(
                  "div",
                  {
                    role: "menu",
                    "aria-label": `${caption} ${tableActionsLabel}`,
                    "data-table-actions-menu": "",
                    className: `${appearance.popover} end-0`,
                    children: tableActions.map((item, idx) => {
                      const prevSection = idx > 0 ? tableActions[idx - 1]?.section : void 0;
                      return /* @__PURE__ */ jsxs(Fragment2, { children: [
                        item.section && item.section !== prevSection ? /* @__PURE__ */ jsxs(Fragment, { children: [
                          idx > 0 ? /* @__PURE__ */ jsx("div", { role: "separator", className: "my-1 border-t border-muted/60" }) : null,
                          /* @__PURE__ */ jsx("div", { className: "px-2 py-1 text-caption font-medium uppercase tracking-wide text-ink-muted", children: item.section })
                        ] }) : null,
                        item.href ? /* @__PURE__ */ jsxs(
                          "a",
                          {
                            role: "menuitem",
                            href: item.href,
                            target: item.target,
                            onClick: () => activateActionItem(item),
                            className: quietControl({
                              ink: item.tone === "danger" ? "inherit" : "foreground",
                              class: `flex w-full items-center justify-between gap-[var(--reddb-spatial-gap-lg)] rounded-sm px-2 py-1.5 text-caption no-underline ${item.tone === "danger" ? "text-feedback-danger-foreground" : ""}`
                            }),
                            children: [
                              /* @__PURE__ */ jsx("span", { children: item.label }),
                              item.shortcut ? /* @__PURE__ */ jsx("span", { className: "font-code text-caption text-ink-muted", children: item.shortcut }) : null
                            ]
                          }
                        ) : /* @__PURE__ */ jsxs(
                          "button",
                          {
                            type: "button",
                            role: "menuitem",
                            disabled: item.disabled,
                            onClick: () => activateActionItem(item),
                            className: quietControl({
                              ink: item.tone === "danger" ? "inherit" : "foreground",
                              class: `flex w-full items-center justify-between gap-[var(--reddb-spatial-gap-lg)] rounded-sm px-2 py-1.5 text-left text-caption ${item.tone === "danger" ? "text-feedback-danger-foreground" : ""}`
                            }),
                            children: [
                              /* @__PURE__ */ jsx("span", { children: item.label }),
                              item.shortcut ? /* @__PURE__ */ jsx("span", { className: "font-code text-caption text-ink-muted", children: item.shortcut }) : null
                            ]
                          }
                        )
                      ] }, item.id);
                    })
                  }
                ) : null
              ] }) : null,
              actions ? /* @__PURE__ */ jsx(Fragment, { children: /* @__PURE__ */ jsx(
                "div",
                {
                  "data-table-actions": true,
                  role: "group",
                  "aria-label": `${caption} actions`,
                  className: "ms-auto flex min-w-0 flex-wrap items-center gap-[var(--reddb-spatial-gap-sm)]",
                  children: actions({
                    rows: sortedRows,
                    pageRows: pagination.rows,
                    selectedRow,
                    changes: activeChanges,
                    filters: activeFilters,
                    sort: activeSort
                  })
                }
              ) }) : null,
              refreshing ? /* @__PURE__ */ jsx(
                LoadingIndicator,
                {
                  size: "sm",
                  label: "Refreshing",
                  className: actions ? "" : "ms-auto"
                }
              ) : null
            ]
          }
        ) }) : null,
        activeFacetChips.length > 0 ? /* @__PURE__ */ jsxs("div", { "data-table-facet-chips": "", className: "flex flex-wrap items-center gap-[var(--reddb-spatial-gap-sm)]", children: [
          activeFacetChips.map((chip) => /* @__PURE__ */ jsxs("span", { className: appearance.facetChip, children: [
            /* @__PURE__ */ jsxs("span", { className: "text-ink-muted", children: [
              chip.facetLabel,
              ":"
            ] }),
            /* @__PURE__ */ jsx("span", { className: "font-medium text-foreground", children: chip.label }),
            /* @__PURE__ */ jsx(
              "button",
              {
                type: "button",
                "aria-label": `Remove ${chip.facetLabel} ${chip.label} filter`,
                onClick: () => toggleFacetValue(chip.facetKey, chip.value),
                className: quietControl({ ink: "muted", class: "rounded-sm px-1 text-caption leading-tight" }),
                children: "\xD7"
              }
            )
          ] }, `${chip.facetKey}:${chip.value}`)),
          /* @__PURE__ */ jsx(
            "button",
            {
              type: "button",
              "data-table-facets-reset": "",
              onClick: clearAllFacets,
              className: quietControl({ ink: "muted", class: "rounded-sm px-2 py-0.5 font-code text-caption" }),
              children: "Reset filters"
            }
          )
        ] }) : null,
        hasSelectCol && activeSelectedRows.length > 0 ? /* @__PURE__ */ jsxs(
          "div",
          {
            "data-table-bulk-bar": "",
            "data-position": bulkBarPosition,
            role: "region",
            "aria-label": `${activeSelectedRows.length} rows selected`,
            className: bulkBarPosition === "floating" ? appearance.bulkBarFloating : appearance.bulkBar,
            children: [
              /* @__PURE__ */ jsxs("div", { className: "flex items-center gap-[var(--reddb-spatial-gap-md)]", children: [
                /* @__PURE__ */ jsxs("span", { className: "font-code font-medium numeric text-foreground", children: [
                  activeSelectedRows.length,
                  " selected"
                ] }),
                bulkActions ? /* @__PURE__ */ jsx("div", { className: "flex flex-wrap items-center gap-[var(--reddb-spatial-gap-sm)]", children: bulkActions({
                  selectedKeys: activeSelectedRows,
                  selectedRows: selectedRowObjects,
                  clear: clearMultiSelection
                }) }) : null
              ] }),
              /* @__PURE__ */ jsx(
                "button",
                {
                  type: "button",
                  "data-table-bulk-clear": "",
                  onClick: clearMultiSelection,
                  className: quietControl({ ink: "muted", class: "rounded-sm px-2 py-0.5 font-code text-caption" }),
                  children: bulkBarPosition === "floating" ? "Esc \xB7 Clear" : "Clear"
                }
              )
            ]
          }
        ) : null,
        view.stale ? /* @__PURE__ */ jsxs(Alert, { tone: "danger", children: [
          errorMessage,
          onretry ? /* @__PURE__ */ jsxs(Fragment, { children: [
            " ",
            /* @__PURE__ */ jsx(Button, { size: "sm", variant: "secondary", onClick: onretry, children: retryLabel })
          ] }) : null
        ] }) : null,
        /* @__PURE__ */ jsx(
          "div",
          {
            "data-table-scroll": true,
            "data-row-height": virtualize ? measuredRowHeight : void 0,
            role: "region",
            "aria-label": `${caption} data`,
            tabIndex: 0,
            className: dataTableScrollClass(dividers, Boolean(virtualize)),
            onScroll: (event) => setScrollTop(event.currentTarget.scrollTop),
            style: {
              maxHeight: virtualize ? `${virtualize.viewportHeight}px` : void 0
            },
            children: /* @__PURE__ */ jsxs(
              "table",
              {
                ref: grid,
                role: "grid",
                "aria-rowcount": pagination.total + 1,
                "aria-colcount": totalColSpan,
                className: `w-full text-left text-body ${dividers === "none" ? "border-separate border-spacing-y-0.5" : "border-collapse"} ${className}`.trim(),
                "data-table": true,
                "data-dividers": dividers,
                children: [
                  /* @__PURE__ */ jsx(
                    "caption",
                    {
                      className: captionHidden ? "sr-only" : "caption-top px-[var(--reddb-spatial-inset-md)] pb-[var(--reddb-spatial-inset-sm)] text-left font-medium",
                      children: caption
                    }
                  ),
                  /* @__PURE__ */ jsx("thead", { className: dataTableHeaderClass(dividers), children: /* @__PURE__ */ jsxs("tr", { children: [
                    hasSelectCol ? /* @__PURE__ */ jsx(
                      "th",
                      {
                        scope: "col",
                        className: `${dataTableHeadClass(dividers)} w-10 px-[var(--reddb-spatial-inset-sm)] py-[var(--reddb-spatial-inset-sm)] align-middle`,
                        children: /* @__PURE__ */ jsx(
                          "input",
                          {
                            type: "checkbox",
                            "data-table-select-all": "",
                            "aria-label": "Select all rows on page",
                            checked: allPageChecked,
                            onChange: toggleSelectAllPage,
                            className: "size-4 cursor-pointer rounded-sm border border-control-edge accent-[var(--reddb-color-primary)] focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-focus"
                          }
                        )
                      }
                    ) : null,
                    hasExpandCol ? /* @__PURE__ */ jsx(
                      "th",
                      {
                        scope: "col",
                        className: `${dataTableHeadClass(dividers)} w-9 px-[var(--reddb-spatial-gap-sm)] py-[var(--reddb-spatial-inset-sm)] align-middle`,
                        children: /* @__PURE__ */ jsx("span", { className: "sr-only", children: "Expand row" })
                      }
                    ) : null,
                    visibleColumns.map((column) => {
                      return /* @__PURE__ */ jsx(Fragment2, { children: /* @__PURE__ */ jsx(
                        "th",
                        {
                          scope: "col",
                          "aria-sort": sortValue(column),
                          "data-align": column.align ?? "start",
                          className: `${dataTableHeadClass(dividers)} px-[var(--reddb-spatial-inset-md)] py-[var(--reddb-spatial-inset-sm)] align-middle ${dataTableAlignment(column.align)} ${pinClass(column)}`.trim(),
                          children: column.sortable ? /* @__PURE__ */ jsx(Fragment, { children: /* @__PURE__ */ jsxs(
                            "button",
                            {
                              type: "button",
                              className: quietControl({
                                ink: "inherit",
                                class: appearance.sort
                              }),
                              onClick: () => toggleSort(column),
                              children: [
                                column.header,
                                activeSort?.key === tableQueryField(column, "sort", totalRows !== void 0) ? /* @__PURE__ */ jsx(
                                  "svg",
                                  {
                                    "aria-hidden": "true",
                                    viewBox: "0 0 12 12",
                                    className: "size-3 shrink-0 text-foreground",
                                    fill: "none",
                                    stroke: "currentColor",
                                    strokeWidth: 1.6,
                                    strokeLinecap: "round",
                                    strokeLinejoin: "round",
                                    children: activeSort.direction === "ascending" ? /* @__PURE__ */ jsx("path", { d: "M6 9.5V2.5M3 5.5L6 2.5L9 5.5" }) : /* @__PURE__ */ jsx("path", { d: "M6 2.5V9.5M3 6.5L6 9.5L9 6.5" })
                                  }
                                ) : null
                              ]
                            }
                          ) }) : /* @__PURE__ */ jsx(Fragment, { children: column.header })
                        }
                      ) }, column.key);
                    }),
                    hasActionsCol ? /* @__PURE__ */ jsx(
                      "th",
                      {
                        scope: "col",
                        className: `${dataTableHeadClass(dividers)} px-[var(--reddb-spatial-inset-md)] py-[var(--reddb-spatial-inset-sm)] text-end align-middle`,
                        children: /* @__PURE__ */ jsx("span", { className: "sr-only", children: actionsLabel })
                      }
                    ) : null
                  ] }) }),
                  /* @__PURE__ */ jsxs("tbody", { children: [
                    windowed.offsetTop > 0 ? /* @__PURE__ */ jsx(Fragment, { children: /* @__PURE__ */ jsx("tr", { "aria-hidden": "true", children: /* @__PURE__ */ jsx(
                      "td",
                      {
                        colSpan: totalColSpan,
                        style: { height: `${windowed.offsetTop}px` }
                      }
                    ) }) }) : null,
                    view.placeholder === "loading" || view.placeholder === "error" ? /* @__PURE__ */ jsx("tr", { children: /* @__PURE__ */ jsx(
                      "td",
                      {
                        colSpan: totalColSpan,
                        "data-table-state": true,
                        className: "p-[var(--reddb-spatial-inset-sm)]",
                        children: /* @__PURE__ */ jsx(
                          ContentState,
                          {
                            state: view.placeholder,
                            label: caption,
                            errorMessage,
                            retryLabel,
                            onRetry: onretry,
                            shape: "table",
                            rows: loadingRows,
                            columns: Math.min(12, Math.max(1, visibleColumns.length)),
                            children: /* @__PURE__ */ jsx("span", {})
                          }
                        )
                      }
                    ) }) : renderedEntries.length ? renderedEntries.map((entry) => {
                      if (entry.kind === "group") {
                        return /* @__PURE__ */ jsx("tr", { "data-table-group-row": entry.key, className: appearance.groupRow, children: /* @__PURE__ */ jsx("td", { colSpan: totalColSpan, className: "px-[var(--reddb-spatial-inset-md)] py-[var(--reddb-spatial-gap-sm)]", children: /* @__PURE__ */ jsxs(
                          "button",
                          {
                            type: "button",
                            "aria-expanded": !entry.collapsed,
                            onClick: () => toggleGroupCollapsed(entry.key),
                            className: quietControl({
                              ink: "foreground",
                              class: "flex w-full items-center justify-between gap-[var(--reddb-spatial-gap-md)] rounded-sm px-1 py-0.5 text-left text-caption font-medium"
                            }),
                            children: [
                              /* @__PURE__ */ jsxs("span", { className: "flex items-center gap-[var(--reddb-spatial-gap-sm)]", children: [
                                /* @__PURE__ */ jsx(
                                  "span",
                                  {
                                    "aria-hidden": "true",
                                    className: `inline-block font-code transition-transform duration-[var(--reddb-motion-press-duration)] ${entry.collapsed ? "" : "rotate-90"}`,
                                    children: "\u203A"
                                  }
                                ),
                                /* @__PURE__ */ jsx("span", { children: entry.label }),
                                /* @__PURE__ */ jsx("span", { className: "rounded-sm bg-elevation-raised-surface px-1.5 py-0.5 font-code text-caption numeric text-ink-muted", children: entry.rows.length })
                              ] }),
                              groupSummary ? /* @__PURE__ */ jsx("span", { className: "font-code text-caption numeric text-ink-muted", children: groupSummary(entry.key, entry.rows) }) : null
                            ]
                          }
                        ) }) }, `group:${entry.key}`);
                      }
                      const { row, rowPosition } = entry;
                      const dataIndex = pagination.start + windowed.start + rowPosition;
                      const rowKeyValue = keyFor(row, dataIndex);
                      const rowSelected = selectable && selectedRow !== null && selectedRow === rowKeyValue || hasSelectCol && isRowChecked(rowKeyValue);
                      const rowExpanded = hasExpandCol && isRowExpanded(rowKeyValue);
                      const resolvedHref = rowHref?.(row, rowKeyValue);
                      const rowCtx = {
                        row,
                        key: rowKeyValue,
                        rowIndex: dataIndex,
                        expanded: rowExpanded,
                        selected: rowSelected,
                        href: resolvedHref
                      };
                      return /* @__PURE__ */ jsxs(Fragment2, { children: [
                        /* @__PURE__ */ jsxs(
                          "tr",
                          {
                            "data-table-row": true,
                            "data-table-row-selected": rowSelected ? "" : void 0,
                            "data-table-row-inspected": inspectedRow === rowKeyValue ? "" : void 0,
                            "data-table-row-expanded": rowExpanded ? "" : void 0,
                            "aria-rowindex": dataIndex + 2,
                            "aria-selected": selectable || hasSelectCol ? rowSelected : void 0,
                            className: dataTableRowClass(dataIndex, striped, selectable, rowSelected, dividers, rowExpanded, inspectedRow === rowKeyValue),
                            onPointerOver: onInspectedRowChange && ((event) => inspection.enter(event, rowKeyValue, onInspectedRowChange)),
                            onPointerOut: onInspectedRowChange && inspection.leave,
                            onPointerCancel: onInspectedRowChange && inspection.leave,
                            onFocus: onInspectedRowChange && ((event) => inspection.enter(event, rowKeyValue, onInspectedRowChange)),
                            onBlur: onInspectedRowChange && inspection.leave,
                            onContextMenu: (event) => {
                              if (!rowMenuItems) return;
                              event.preventDefault();
                              openRowMenuAt(rowKeyValue, row, event.clientX, event.clientY);
                            },
                            children: [
                              hasSelectCol ? /* @__PURE__ */ jsx("td", { className: `${dataTableCellClass(dividers)} w-10 px-[var(--reddb-spatial-inset-sm)] py-[var(--reddb-spatial-inset-sm)] align-middle`, children: /* @__PURE__ */ jsx(
                                "input",
                                {
                                  type: "checkbox",
                                  "data-table-select-row": "",
                                  "aria-label": `Select row ${dataIndex + 1}`,
                                  checked: isRowChecked(rowKeyValue),
                                  onClick: (e) => e.stopPropagation(),
                                  onChange: () => toggleRowChecked(rowKeyValue),
                                  className: "size-4 cursor-pointer rounded-sm border border-control-edge accent-[var(--reddb-color-primary)] focus-visible:outline-2 focus-visible:outline-offset-2 focus-visible:outline-focus"
                                }
                              ) }) : null,
                              hasExpandCol ? /* @__PURE__ */ jsx("td", { className: `${dataTableCellClass(dividers)} w-9 px-[var(--reddb-spatial-gap-sm)] py-[var(--reddb-spatial-inset-sm)] align-middle`, children: /* @__PURE__ */ jsx(
                                "button",
                                {
                                  type: "button",
                                  "data-table-expand-toggle": "",
                                  "aria-expanded": rowExpanded,
                                  "aria-label": rowExpanded ? `Collapse row ${dataIndex + 1}` : `Expand row ${dataIndex + 1}`,
                                  onClick: (e) => {
                                    e.stopPropagation();
                                    toggleRowExpanded(rowKeyValue);
                                  },
                                  className: quietControl({
                                    ink: rowExpanded ? "foreground" : "muted",
                                    class: "inline-flex size-6 items-center justify-center rounded-sm font-code text-caption"
                                  }),
                                  children: /* @__PURE__ */ jsx(
                                    "span",
                                    {
                                      "aria-hidden": "true",
                                      className: `inline-block transition-transform duration-[var(--reddb-motion-press-duration)] ${rowExpanded ? "rotate-90" : ""}`,
                                      children: "\u203A"
                                    }
                                  )
                                }
                              ) }) : null,
                              visibleColumns.map((column, columnPosition) => {
                                const original = row[column.key];
                                const value = valueWithChanges(
                                  original,
                                  activeChanges,
                                  rowKeyValue,
                                  column.key
                                );
                                return /* @__PURE__ */ jsx(Fragment2, { children: /* @__PURE__ */ jsx(
                                  "td",
                                  {
                                    "data-table-cell": true,
                                    "data-cell-row": rowPosition,
                                    "data-cell-column": columnPosition,
                                    "aria-colindex": columnPosition + 1,
                                    "aria-readonly": !canEdit(row, column),
                                    "data-align": column.align ?? "start",
                                    tabIndex: tabRow === rowPosition && active.column === columnPosition ? 0 : -1,
                                    className: `${dataTableCellClass(dividers)} px-[var(--reddb-spatial-inset-md)] py-[var(--reddb-spatial-inset-sm)] align-middle focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-focus ${dataTableAlignment(column.align)} ${pinClass(column)}`.trim(),
                                    onClick: (event) => {
                                      setActive({
                                        row: rowPosition,
                                        column: columnPosition
                                      });
                                      event.currentTarget.focus();
                                      if (!canEdit(row, column))
                                        selectRow(row, rowPosition);
                                    },
                                    onDoubleClick: () => beginEdit(
                                      row,
                                      rowPosition,
                                      column,
                                      columnPosition,
                                      value
                                    ),
                                    onKeyDown: (event) => handleCellKeydown(
                                      event,
                                      row,
                                      rowPosition,
                                      column,
                                      columnPosition,
                                      value
                                    ),
                                    children: editing?.rowKey === rowKeyValue && editing.columnKey === column.key ? /* @__PURE__ */ jsx(Fragment, { children: /* @__PURE__ */ jsx(
                                      Input,
                                      {
                                        ref: editor,
                                        onClick: (event) => event.stopPropagation(),
                                        "data-table-editor": true,
                                        "aria-label": `Edit ${column.header} for row ${dataIndex + 1}`,
                                        value: editing.input,
                                        onInput: (event) => {
                                          if (editingSession.current)
                                            setEditing({
                                              ...editingSession.current,
                                              input: event.currentTarget.value
                                            });
                                        },
                                        onKeyDown: handleEditorKeydown,
                                        onBlur: () => finishEdit(true, false),
                                        className: "h-[var(--reddb-spatial-control-height-sm)] w-full px-[var(--reddb-spatial-inset-sm)]"
                                      }
                                    ) }) : /* @__PURE__ */ jsx(Fragment, { children: hasChange(rowKeyValue, column.key) ? /* @__PURE__ */ jsx(Fragment, { children: /* @__PURE__ */ jsx("span", { "data-table-pending": true, children: textFor(column, value, row) }) }) : /* @__PURE__ */ jsx(Fragment, { children: cell ? /* @__PURE__ */ jsx(Fragment, { children: cell({
                                      row,
                                      column,
                                      value,
                                      text: textFor(column, value, row),
                                      href: resolvedHref
                                    }) }) : resolvedHref && column.key === primaryLinkKey ? /* @__PURE__ */ jsx(
                                      "a",
                                      {
                                        href: resolvedHref,
                                        onClick: (e) => e.stopPropagation(),
                                        className: quietControl({
                                          ink: "foreground",
                                          class: "-mx-1 inline-flex items-center rounded-sm px-1 font-medium underline-offset-4 hover:underline"
                                        }),
                                        children: textFor(column, value, row)
                                      }
                                    ) : /* @__PURE__ */ jsx(Fragment, { children: textFor(column, value, row) }) }) })
                                  }
                                ) }, column.key);
                              }),
                              hasActionsCol ? /* @__PURE__ */ jsx(
                                "td",
                                {
                                  "data-table-row-actions": "",
                                  className: `${dataTableCellClass(dividers)} px-[var(--reddb-spatial-inset-sm)] py-[var(--reddb-spatial-inset-sm)] text-end align-middle`,
                                  children: /* @__PURE__ */ jsxs("div", { className: "inline-flex items-center justify-end gap-[var(--reddb-spatial-gap-sm)] whitespace-nowrap", children: [
                                    rowActions ? /* @__PURE__ */ jsx(
                                      "div",
                                      {
                                        className: `inline-flex items-center gap-[var(--reddb-spatial-gap-sm)] transition-opacity duration-[var(--reddb-motion-press-duration)] ${actionsReveal === "hover" && !rowSelected && !rowExpanded && rowMenuState?.key !== rowKeyValue ? "opacity-0 group-hover/row:opacity-100 group-focus-within/row:opacity-100" : "opacity-100"}`,
                                        children: rowActions(rowCtx)
                                      }
                                    ) : null,
                                    rowMenuItems ? /* @__PURE__ */ jsx(
                                      "button",
                                      {
                                        type: "button",
                                        "data-table-row-menu-trigger": "",
                                        "aria-haspopup": "menu",
                                        "aria-expanded": rowMenuState?.key === rowKeyValue,
                                        "aria-label": `${rowMenuLabel} for row ${dataIndex + 1}`,
                                        onClick: (e) => openRowMenuFromTrigger(e, rowKeyValue, row),
                                        className: quietControl({
                                          ink: rowMenuState?.key === rowKeyValue ? "foreground" : "muted",
                                          selected: rowMenuState?.key === rowKeyValue,
                                          class: "inline-flex size-7 items-center justify-center rounded-sm font-code text-label leading-tight"
                                        }),
                                        children: "\u22EF"
                                      }
                                    ) : null
                                  ] })
                                }
                              ) : null
                            ]
                          }
                        ),
                        rowExpanded && expandedRow ? /* @__PURE__ */ jsx(
                          "tr",
                          {
                            "data-table-expanded-row": "",
                            className: dividers === "none" ? appearance.expandedRowBorderless : appearance.expandedRow,
                            children: /* @__PURE__ */ jsx("td", { colSpan: totalColSpan, className: "p-0", children: /* @__PURE__ */ jsx("div", { className: appearance.expandedPanel, children: expandedRow(rowCtx) }) })
                          }
                        ) : null
                      ] }, `row:${rowKeyValue}`);
                    }) : /* @__PURE__ */ jsx(Fragment, { children: /* @__PURE__ */ jsx("tr", { children: /* @__PURE__ */ jsx(
                      "td",
                      {
                        colSpan: totalColSpan,
                        "data-table-empty": true,
                        className: "px-[var(--reddb-spatial-inset-md)] py-[var(--reddb-spatial-inset-md)] text-center text-ink-muted",
                        children: empty ? /* @__PURE__ */ jsx(Fragment, { children: empty }) : /* @__PURE__ */ jsx(Fragment, { children: emptyMessage })
                      }
                    ) }) }),
                    windowed.offsetBottom > 0 ? /* @__PURE__ */ jsx(Fragment, { children: /* @__PURE__ */ jsx("tr", { "aria-hidden": "true", children: /* @__PURE__ */ jsx(
                      "td",
                      {
                        colSpan: totalColSpan,
                        style: { height: `${windowed.offsetBottom}px` }
                      }
                    ) }) }) : null
                  ] })
                ]
              }
            )
          }
        ),
        rowMenuState && rowMenuItems ? (() => {
          const items = rowMenuItems(rowMenuState.row, rowMenuState.key);
          if (!items.length) return null;
          return /* @__PURE__ */ jsx(
            "div",
            {
              role: "menu",
              "aria-label": rowMenuLabel,
              "data-table-popover": "",
              "data-table-row-menu": "",
              style: { left: `${rowMenuState.x}px`, top: `${rowMenuState.y}px` },
              className: "fixed z-[var(--reddb-layer-dropdown)] min-w-52 rounded-md border border-elevation-overlay-border bg-elevation-overlay-surface p-[var(--reddb-spatial-gap-sm)] text-elevation-overlay-foreground shadow-elevation-overlay",
              children: items.map((item, idx) => {
                const prevSection = idx > 0 ? items[idx - 1]?.section : void 0;
                return /* @__PURE__ */ jsxs(Fragment2, { children: [
                  item.section && item.section !== prevSection ? /* @__PURE__ */ jsxs(Fragment, { children: [
                    idx > 0 ? /* @__PURE__ */ jsx("div", { role: "separator", className: "my-1 border-t border-muted/60" }) : null,
                    /* @__PURE__ */ jsx("div", { className: "px-2 py-1 text-caption font-medium uppercase tracking-wide text-ink-muted", children: item.section })
                  ] }) : null,
                  item.href ? /* @__PURE__ */ jsxs(
                    "a",
                    {
                      role: "menuitem",
                      href: item.href,
                      target: item.target,
                      onClick: () => activateActionItem(item),
                      className: quietControl({
                        ink: item.tone === "danger" ? "inherit" : "foreground",
                        class: `flex w-full items-center justify-between gap-[var(--reddb-spatial-gap-lg)] rounded-sm px-2 py-1.5 text-caption no-underline ${item.tone === "danger" ? "text-feedback-danger-foreground" : ""}`
                      }),
                      children: [
                        /* @__PURE__ */ jsx("span", { children: item.label }),
                        item.shortcut ? /* @__PURE__ */ jsx("span", { className: "font-code text-caption text-ink-muted", children: item.shortcut }) : null
                      ]
                    }
                  ) : /* @__PURE__ */ jsxs(
                    "button",
                    {
                      type: "button",
                      role: "menuitem",
                      disabled: item.disabled,
                      onClick: () => activateActionItem(item),
                      className: quietControl({
                        ink: item.tone === "danger" ? "inherit" : "foreground",
                        class: `flex w-full items-center justify-between gap-[var(--reddb-spatial-gap-lg)] rounded-sm px-2 py-1.5 text-left text-caption ${item.tone === "danger" ? "text-feedback-danger-foreground" : ""}`
                      }),
                      children: [
                        /* @__PURE__ */ jsx("span", { children: item.label }),
                        item.shortcut ? /* @__PURE__ */ jsx("span", { className: "font-code text-caption text-ink-muted", children: item.shortcut }) : null
                      ]
                    }
                  )
                ] }, item.id);
              })
            }
          );
        })() : null,
        pagination.pageCount > 1 ? /* @__PURE__ */ jsx(
          Pagination,
          {
            label: `${caption} pages`,
            pages: paginationWindow(pagination.page, pagination.pageCount),
            pageCount: pagination.pageCount,
            onPageChange: goToPage,
            previousLabel: "Previous",
            nextLabel: "Next",
            status: `Page ${pagination.page} of ${pagination.pageCount}`,
            className: appearance.pager
          }
        ) : null
      ]
    }
  ) });
}
var DataTable_default = DataTable;
export {
  DataTable,
  DataTable_default as default
};

function configureTableColumns(columns, sortableFields, filterableFields, columnOrder) {
  if (!sortableFields && !filterableFields && !columnOrder?.length) return columns;
  const sortable = sortableFields && new Set(sortableFields);
  const filterable = filterableFields && new Set(filterableFields);
  const result = columns.map((column) => ({
    ...column,
    sortable: sortable?.has(column.key) ?? column.sortable,
    filterable: filterable?.has(column.key) ?? column.filterable
  }));
  if (columnOrder?.length) {
    const ranks = new Map([...new Set(columnOrder)].map((key, rank) => [key, rank]));
    result.sort((a, b) => (ranks.get(a.key) ?? ranks.size) - (ranks.get(b.key) ?? ranks.size));
  }
  return result;
}
function tableQueryField(column, operation, remote) {
  if (!remote) return column.key;
  const field = operation === "sort" ? column.sortField : column.filterField;
  return field ?? column.key;
}
function initialTableSort(columns, sort, remote) {
  if (!sort) return null;
  const column = columns.find((column2) => column2.key === sort.key && column2.sortable);
  return column ? { key: tableQueryField(column, "sort", remote), direction: sort.direction } : null;
}
const collator = new Intl.Collator(void 0, { numeric: true, sensitivity: "base" });
function defaultCompare(left, right) {
  if (Object.is(left, right)) return 0;
  if (left == null) return 1;
  if (right == null) return -1;
  if (typeof left === "number" && typeof right === "number") return left - right;
  if (left instanceof Date && right instanceof Date) return left.getTime() - right.getTime();
  return collator.compare(String(left), String(right));
}
function sortRows(rows, columns, sort) {
  if (!sort) return [...rows];
  const column = columns.find((candidate) => candidate.key === sort.key);
  if (!column) return [...rows];
  const sign = sort.direction === "descending" ? -1 : 1;
  return rows.map((row, index) => ({ row, index })).sort((left, right) => {
    const leftValue = left.row[column.key];
    const rightValue = right.row[column.key];
    if (leftValue == null || rightValue == null) {
      const compared2 = defaultCompare(leftValue, rightValue);
      return compared2 === 0 ? left.index - right.index : compared2;
    }
    const compared = column.compare ? column.compare(leftValue, rightValue, left.row, right.row) : defaultCompare(leftValue, rightValue);
    return compared === 0 ? left.index - right.index : compared * sign;
  }).map(({ row }) => row);
}
function filterRows(rows, columns, filters) {
  if (!filters) return [...rows];
  const active = columns.map((column) => ({ column, query: filters[column.key]?.trim() ?? "" })).filter(({ query }) => query.length > 0);
  if (active.length === 0) return [...rows];
  return rows.filter(
    (row) => active.every(({ column, query }) => {
      const value = row[column.key];
      if (column.filter) return column.filter(value, query, row);
      return String(value ?? "").toLocaleLowerCase().includes(query.toLocaleLowerCase());
    })
  );
}
function paginateRows(rows, options, totalRows) {
  const pageSize = Math.max(1, Math.floor(options.pageSize) || 1);
  const count = totalRows ?? rows.length;
  const total = Number.isFinite(count) ? Math.max(0, Math.floor(count)) : 0;
  const pageCount = Math.max(1, Math.ceil(total / pageSize));
  const page = Math.min(pageCount, Math.max(1, Math.floor(options.page) || 1));
  const start = (page - 1) * pageSize;
  const end = Math.min(total, start + pageSize);
  return {
    rows: totalRows === void 0 ? rows.slice(start, end) : rows,
    page,
    pageSize,
    pageCount,
    total,
    start,
    end
  };
}
function virtualWindow(rows, options) {
  const rowHeight = Math.max(1, options.rowHeight);
  const viewportHeight = Math.max(0, options.viewportHeight);
  const scrollTop = Math.max(0, options.scrollTop);
  const overscan = Math.max(0, Math.floor(options.overscan ?? 2));
  const visibleStart = Math.floor(scrollTop / rowHeight);
  const visibleEnd = Math.ceil((scrollTop + viewportHeight) / rowHeight);
  const start = Math.min(rows.length, Math.max(0, visibleStart - overscan));
  const end = Math.min(rows.length, Math.max(start, visibleEnd + overscan));
  return {
    items: rows.slice(start, end),
    start,
    end,
    offsetTop: start * rowHeight,
    offsetBottom: (rows.length - end) * rowHeight,
    totalHeight: rows.length * rowHeight
  };
}
function stageChange(changes, next) {
  const index = changes.findIndex(
    (change2) => change2.rowKey === next.rowKey && change2.columnKey === next.columnKey
  );
  const previous = index >= 0 ? changes[index].previous : next.previous;
  const withoutCell = changes.filter((_, candidate) => candidate !== index);
  if (Object.is(previous, next.value)) return withoutCell;
  const change = { ...next, previous };
  return index < 0 ? [...withoutCell, change] : [...withoutCell.slice(0, index), change, ...withoutCell.slice(index)];
}
function valueWithChanges(value, changes, rowKey, columnKey) {
  const change = changes.find(
    (candidate) => candidate.rowKey === rowKey && candidate.columnKey === columnKey
  );
  return change ? change.value : value;
}
function applyChanges(rows, changes, rowKey) {
  if (changes.length === 0) return [...rows];
  return rows.map((row, index) => {
    const key = rowKey(row, index);
    const rowChanges = changes.filter((change) => change.rowKey === key);
    if (rowChanges.length === 0) return row;
    const copy = { ...row };
    for (const change of rowChanges) copy[change.columnKey] = change.value;
    return copy;
  });
}
function filterByFacets(rows, facets, selection) {
  if (!facets?.length || !selection) return rows;
  const active = facets.map((facet) => ({ facet, values: selection[facet.key] ?? [] })).filter(({ values }) => values.length > 0);
  if (active.length === 0) return rows;
  return rows.filter(
    (row) => active.every(({ facet, values }) => {
      if (facet.match) return facet.match(row, values);
      return values.includes(String(row[facet.key] ?? ""));
    })
  );
}
function groupTableRows(rows, groupBy) {
  if (!groupBy) return [];
  const buckets = /* @__PURE__ */ new Map();
  for (const row of rows) {
    const raw = row[groupBy];
    const key = raw == null || String(raw).trim() === "" ? "Other" : String(raw);
    const list = buckets.get(key);
    if (list) list.push(row);
    else buckets.set(key, [row]);
  }
  return [...buckets.entries()].map(([key, bucketRows]) => ({
    key,
    label: key,
    rows: bucketRows
  }));
}
function rowsToCsv(rows, columns) {
  const escape = (raw) => /[",\r\n]/.test(raw) ? `"${raw.replaceAll('"', '""')}"` : raw;
  const header = columns.map((c) => escape(c.header)).join(",");
  const body = rows.map(
    (row) => columns.map((col) => {
      const val = row[col.key];
      return escape(col.format ? col.format(val, row) : String(val ?? ""));
    }).join(",")
  );
  return [header, ...body].join("\n");
}
function rowsToMarkdown(rows, columns) {
  const cell = (raw) => raw.replaceAll("|", "\\|").replaceAll("\n", " ");
  const header = `| ${columns.map((c) => cell(c.header)).join(" | ")} |`;
  const sep = `| ${columns.map((c) => c.align === "end" ? "---:" : "---").join(" | ")} |`;
  const body = rows.map(
    (row) => `| ${columns.map((col) => {
      const val = row[col.key];
      return cell(col.format ? col.format(val, row) : String(val ?? ""));
    }).join(" | ")} |`
  );
  return [header, sep, ...body].join("\n");
}
export {
  applyChanges,
  configureTableColumns,
  filterByFacets,
  filterRows,
  groupTableRows,
  initialTableSort,
  paginateRows,
  rowsToCsv,
  rowsToMarkdown,
  sortRows,
  stageChange,
  tableQueryField,
  valueWithChanges,
  virtualWindow
};

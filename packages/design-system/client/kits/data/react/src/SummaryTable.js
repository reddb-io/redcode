"use client";
import { jsx } from "react/jsx-runtime";
import { useEffect, useRef, useState } from "react";
import { DataTable } from "./DataTable.js";
import { observeSummary, summaryColumns, summaryStyles } from "../../src/summary-table.js";
function SummaryTable({ caption, columns, rows, rowKey, selectionMode, selectedRows, cell, bulkActions, onSelect, onSelectedRowsChange, className }) {
  const root = useRef(null);
  const [tier, setTier] = useState("wide");
  useEffect(() => observeSummary(root.current, setTier), []);
  return /* @__PURE__ */ jsx("div", { ref: root, "data-summary-table": tier, className: [summaryStyles.root, className].filter(Boolean).join(" "), children: /* @__PURE__ */ jsx(
    DataTable,
    {
      caption,
      captionHidden: true,
      columns: summaryColumns(columns, tier),
      rows,
      rowKey,
      selectionMode,
      selectedRows,
      cell: cell ? (context) => cell(context, tier) : void 0,
      bulkActions,
      onSelect,
      onSelectedRowsChange,
      columnVisibility: false,
      summary: true,
      className: summaryStyles.table
    }
  ) });
}
var SummaryTable_default = SummaryTable;
export {
  SummaryTable,
  SummaryTable_default as default
};

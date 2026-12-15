import { type ReactNode } from "react";
import type { SummaryTableContract } from "../../src/core/contracts/summarytable";
import type { TableRow, TableRowKey, TableCellContext, TableBulkActionsContext } from "../../src/table";
import { type SummaryTier } from "../../src/summary-table";
export interface SummaryTableProps extends SummaryTableContract {
    /** Custom content for a summary cell. */
    cell?: (context: TableCellContext, tier: SummaryTier) => ReactNode;
    /** Commands for checked rows. */
    bulkActions?: (context: TableBulkActionsContext) => ReactNode;
    /** Activates a summary row. */
    onSelect?: (key: TableRowKey, row: TableRow) => void;
    /** Reports changes to the checked rows. */
    onSelectedRowsChange?: (keys: readonly TableRowKey[]) => void;
    /** Additional root classes. */
    className?: string;
}
export declare function SummaryTable({ caption, columns, rows, rowKey, selectionMode, selectedRows, cell, bulkActions, onSelect, onSelectedRowsChange, className }: SummaryTableProps): import("react").JSX.Element;
export default SummaryTable;

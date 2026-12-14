import { type ReactNode } from "react";
import { type TableActionsContext, type TableBulkActionsContext, type TableCellContext, type TableChange, type TableFacetSelection, type TableFilters, type TableRow, type TableRowKey, type TableRowRenderContext, type TableQuery, type TableSort } from "../../src/table";
import type { TableContract } from "../../src/core/contracts/table";
export * from "../../src/table";
export interface DataTableProps extends TableContract {
    /** Receives staged immutable edits. */
    onChangesChange?: (changes: readonly TableChange[]) => void;
    /** Reports the complete requested query, including configured API field names in server mode. */
    onQueryChange?: (query: TableQuery) => void;
    /** Reports the sort order. */
    onSortChange?: (sort: TableSort | null) => void;
    /** Reports the column queries. */
    onFiltersChange?: (filters: TableFilters) => void;
    /** Reports a requested page. */
    onPageChange?: (page: number) => void;
    /** Reports changes to the global search query when `searchable` is enabled. */
    onSearchChange?: (query: string) => void;
    /** Reports the updated list of expanded row keys when `expandable` is enabled. */
    onExpandedChange?: (keys: readonly TableRowKey[]) => void;
    /** Reports the updated list of checked row keys when `selectionMode` is `"multi"`. */
    onSelectedRowsChange?: (keys: readonly TableRowKey[]) => void;
    /** Reports changes to the active faceted filter selections. */
    onFacetsChange?: (facets: TableFacetSelection) => void;
    /** Reports row activation. */
    onSelect?: (key: TableRowKey, row: TableRow) => void;
    /** Reports the key under the pointer or keyboard focus, or null when inspection ends. */
    onInspectedRowChange?: (key: TableRowKey | null) => void;
    /** Called when the person retries after a failed load. */
    onretry?: () => void;
    /** Caller-owned toolbar buttons, menus and controls. */
    actions?: (context: TableActionsContext) => ReactNode;
    /** Caller-owned read-only cell. */
    cell?: (context: TableCellContext) => ReactNode;
    /** Caller-owned empty state. */
    empty?: ReactNode;
    /** Caller-owned detail panel rendered smoothly below an expanded row. */
    expandedRow?: (context: TableRowRenderContext) => ReactNode;
    /** Caller-owned quick action buttons rendered at the trailing end of each row. */
    rowActions?: (context: TableRowRenderContext) => ReactNode;
    /** Caller-owned bulk action controls shown when one or more rows are checked in `"multi"` selection mode. */
    bulkActions?: (context: TableBulkActionsContext) => ReactNode;
    /** Additional table classes. */
    className?: string;
}
export declare function DataTable(props: DataTableProps): import("react").JSX.Element;
export default DataTable;

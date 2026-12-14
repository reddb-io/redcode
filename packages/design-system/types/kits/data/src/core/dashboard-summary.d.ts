/** Totals for the whole applied result or for one group in it. */
export interface DashboardTotals {
    /** Number of source rows, including missing readings. */
    readonly count: number;
    /** Number of null, undefined or non-finite readings. */
    readonly missing: number;
    /** Sum of the available readings, or null when none were measured. */
    readonly total: number | null;
}
export interface DashboardGroup<Key> extends DashboardTotals {
    /** Identity shared by the table, chart and filter action. */
    readonly key: Key;
}
export interface DashboardSummary<Key> extends DashboardTotals {
    /** Groups in first occurrence order, including groups without a reading. */
    readonly groups: readonly DashboardGroup<Key>[];
    /** Resolve a stable identity without depending on a chart or table index. */
    group(key: Key): DashboardGroup<Key> | undefined;
}
/**
 * Summarize a measure across all filtered rows before sorting or pagination.
 * Keep raw units until presentation. A measured zero participates in the sum.
 */
export declare function summarizeDashboard<Row, Key>(rows: Iterable<Row>, keyOf: (row: Row) => Key, measure: (row: Row) => number | null | undefined): DashboardSummary<Key>;
/**
 * Pick a KPI drill-down target from distinct choices in report order.
 * Skip absent or non-finite scores, keep the first tie and suppress a sole choice.
 * Return null from score to exclude a candidate, for example when its count is zero.
 */
export declare function dashboardLeader<Item>(choices: readonly Item[], score: (item: Item) => number | null | undefined): Item | undefined;

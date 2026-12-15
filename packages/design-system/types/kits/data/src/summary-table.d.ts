import type { SummaryColumn } from "./core/contracts/summarytable";
export type SummaryTier = "narrow" | "medium" | "wide";
export declare function summaryColumns(columns: readonly SummaryColumn[], tier: SummaryTier): SummaryColumn[];
/** Follow container roles even when the sidebar changes width without a viewport resize. */
export declare function observeSummary(node: HTMLElement, update: (tier: SummaryTier) => void): () => void;
export declare const summaryStyles: {
    root: string;
    table: string;
};

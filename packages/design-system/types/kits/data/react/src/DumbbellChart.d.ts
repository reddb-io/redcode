import { type DumbbellItem } from "../../src/core/dense-charts";
import { type CompactUnit } from "../../src/viz-core";
export type { DumbbellItem };
export interface DumbbellChartProps {
    /** Paired before/after items compared along a shared numeric axis. */
    items: readonly DumbbellItem[];
    /** Accessible chart description. */
    label?: string;
    /** Legend label for the baseline (`before`) dot. */
    beforeLabel?: string;
    /** Legend label for the comparison (`after`) dot. */
    afterLabel?: string;
    /** Whether lower values represent improvement (e.g. latency `true`, throughput `false`). */
    lowerIsBetter?: boolean;
    /** Formatting unit for values (`"number"`, `"bytes"`, `"duration-ms"`, `"percent"`). */
    unit?: CompactUnit;
    /** Optional custom value formatter overriding `unit`. */
    format?: (value: number) => string;
    /** Additional classes merged onto the root figure. */
    className?: string;
}
export declare function DumbbellChart({ items, label, beforeLabel, afterLabel, lowerIsBetter, unit, format, className, }: DumbbellChartProps): import("react").JSX.Element;
export default DumbbellChart;

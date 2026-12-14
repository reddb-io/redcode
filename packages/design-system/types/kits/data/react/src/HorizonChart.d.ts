import { type HorizonSeries } from "../../src/core/dense-charts";
import type { CompactUnit } from "../../src/viz-core";
export type { HorizonSeries };
export interface HorizonChartProps {
    /** Compact telemetry series stacked vertically as horizon strips. */
    series: readonly HorizonSeries[];
    /** Accessible description of the horizon stack. */
    label?: string;
    /** Number of folded intensity bands per strip (defaults to `3`). */
    bands?: number;
    /** Height of each strip in pixels (defaults to `30`). */
    bandHeight?: number;
    /** Formatting unit for values (`"number"`, `"bytes"`, `"duration-ms"`, `"percent"`). */
    unit?: CompactUnit;
    /** Optional custom value formatter overriding `unit`. */
    format?: (value: number) => string;
    /** Additional classes merged onto the root figure. */
    className?: string;
}
export declare function HorizonChart({ series, label, bands, bandHeight, unit, format, className, }: HorizonChartProps): import("react").JSX.Element;
export default HorizonChart;

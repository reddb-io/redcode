import { type PercentilePoint } from "../../src/core/dense-charts";
import { type CompactUnit } from "../../src/viz-core";
export type { PercentilePoint };
export interface PercentileFanProps {
    /** Ordered quantile samples (`p50`, `p90`, `p95`, `p99`) over time or index. */
    data: readonly PercentilePoint[];
    /** Accessible chart description. */
    label?: string;
    /** Base series color token (defaults to series-1). */
    color?: string;
    /** Chart height in pixels. */
    height?: number;
    /** Formatting unit for quantile values (defaults to `"duration-ms"`). */
    unit?: CompactUnit;
    /** Optional custom value formatter overriding `unit`. */
    format?: (value: number) => string;
    /** Additional classes merged onto the root figure. */
    className?: string;
}
export declare function PercentileFan({ data, label, color, height, unit, format, className, }: PercentileFanProps): import("react").JSX.Element;
export default PercentileFan;

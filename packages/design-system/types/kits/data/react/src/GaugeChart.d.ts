import { type CompactUnit } from "../../src/viz-core";
import type { ColorToken } from "../../src/core/chart-color";
export interface GaugeChartProps {
    /** Current scalar reading plotted on the arc. */
    value: number;
    /** Lower bound of the gauge scale. */
    min?: number;
    /** Upper bound of the gauge scale. */
    max?: number;
    /** Accessible and visible metric name. */
    label: string;
    /** Optional short context below the value (e.g. "Target < 80%"). */
    subtitle?: string;
    /** Value formatting unit (`"percent"`, `"number"`, `"duration-ms"`, `"bytes"`). */
    unit?: CompactUnit;
    /** Threshold at which the arc switches to the warning tone. */
    warningAt?: number;
    /** Threshold at which the arc switches to the danger tone. */
    dangerAt?: number;
    /** Optional target/SLA tick rendered directly on the arc. */
    target?: number;
    /** Explicit Theme or Brand CSS custom property (e.g. `"--reddb-color-brand-primary"` or `"--reddb-color-primary"`). Omitted, uses threshold feedback colors. */
    color?: ColorToken;
    /** Tight wallboard layout using `inset-sm` and compact vertical rhythm. */
    compact?: boolean;
    /** Extra classes merged onto the root figure. */
    className?: string;
}
/**
 * High-density radial arc gauge for real-time NOC/TV wallboards (3-way parity).
 * Mirrors `kits/data/src/GaugeChart.svelte` and `native/gpui/src/data/dashboard.rs`.
 */
export declare function GaugeChart({ value, min, max, label, subtitle, unit, warningAt, dangerAt, target, color, compact, className, }: GaugeChartProps): import("react").JSX.Element;
export default GaugeChart;

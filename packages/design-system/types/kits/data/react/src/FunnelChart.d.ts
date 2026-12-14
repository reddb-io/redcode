import { type FunnelStage } from "../../src/core/dense-charts";
import type { CompactUnit } from "../../src/viz-core";
export type { FunnelStage };
export interface FunnelChartProps {
    /** Ordered conversion or pipeline stages from top of funnel to completion. */
    stages: readonly FunnelStage[];
    /** Accessible chart description. */
    label?: string;
    /** Preferred stage height in pixels (default `36`). The interaction target sets the minimum. */
    stageHeight?: number;
    /** Formatting unit for stage counts (`"number"`, `"bytes"`, `"duration-ms"`, `"percent"`). */
    unit?: CompactUnit;
    /** Optional custom value formatter overriding `unit`. */
    format?: (value: number) => string;
    /** Called when a user clicks a stage to inspect or cross-filter. */
    onSelect?: (id: string) => void;
    /** Additional classes merged onto the root figure. */
    className?: string;
}
export declare function FunnelChart({ stages, label, stageHeight, unit, format, onSelect, className, }: FunnelChartProps): import("react").JSX.Element;
export default FunnelChart;

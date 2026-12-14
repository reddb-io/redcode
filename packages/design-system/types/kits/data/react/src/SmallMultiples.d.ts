import { type SmallMultipleSeries } from "../../src/core/dense-charts";
import type { CompactUnit } from "../../src/viz-core";
export type { SmallMultipleSeries };
export interface SmallMultiplesProps {
    /** Series tiles rendered inside the synchronized trellis grid. */
    series: readonly SmallMultipleSeries[];
    /** Accessible region label describing the trellis group. */
    label?: string;
    /** Whether all tiles share the same Y domain for direct visual comparison. */
    sharedScale?: boolean;
    /** Minimum tile column width in CSS pixels; grid auto-fits smoothly to container density. */
    minTileWidth?: number;
    /** Formatting unit for values (`"number"`, `"bytes"`, `"duration-ms"`, `"percent"`). */
    unit?: CompactUnit;
    /** Optional custom value formatter overriding `unit`. */
    format?: (value: number) => string;
    /** Called when a user clicks a tile to focus or cross-filter it. */
    onSelect?: (id: string) => void;
    /** Additional classes merged onto the root container. */
    className?: string;
}
export declare function SmallMultiples({ series, label, sharedScale, minTileWidth, unit, format, onSelect, className, }: SmallMultiplesProps): import("react").JSX.Element;
export default SmallMultiples;

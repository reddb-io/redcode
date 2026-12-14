import { type FlameNode } from "../../src/core/dense-charts";
import type { CompactUnit } from "../../src/viz-core";
export type { FlameNode };
export interface FlameGraphProps {
    /** Root execution or allocation frame containing nested child frames. */
    root: FlameNode;
    /** Accessible chart description. */
    label?: string;
    /** Optional search string highlighting matching frames and dimming non-matches. */
    highlightQuery?: string;
    /** Preferred frame height in pixels (default `16`). The interaction target sets the minimum. */
    rowHeight?: number;
    /** Formatting unit for frame values (defaults to `"duration-ms"`). */
    unit?: CompactUnit;
    /** Optional custom value formatter overriding `unit`. */
    format?: (value: number) => string;
    /** Called when a user zooms into a frame (or resets to root). */
    onZoom?: (frameId: string | null) => void;
    /** Additional classes merged onto the root figure. */
    className?: string;
}
export declare function FlameGraph({ root, label, highlightQuery, rowHeight, unit, format, onZoom, className, }: FlameGraphProps): import("react").JSX.Element;
export default FlameGraph;

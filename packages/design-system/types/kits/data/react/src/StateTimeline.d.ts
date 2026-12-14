import { type StateTimelineRow, type StateTimelineSegment } from "../../src/core/dense-charts";
export type { StateTimelineRow, StateTimelineSegment };
export interface StateTimelineProps {
    /** Named rows (nodes, shards, services) each containing timestamped state segments. */
    rows: readonly StateTimelineRow[];
    /** Accessible chart description. */
    label?: string;
    /** Row bar height in pixels. */
    rowHeight?: number;
    /** Optional formatter for timestamps/offsets shown in hover tooltips. */
    formatTime?: (t: number) => string;
    /** Additional classes merged onto the root figure. */
    className?: string;
}
export declare function StateTimeline({ rows, label, rowHeight, formatTime, className, }: StateTimelineProps): import("react").JSX.Element;
export default StateTimeline;

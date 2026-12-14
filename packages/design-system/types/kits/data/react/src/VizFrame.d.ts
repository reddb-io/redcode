import { type ReactNode } from "react";
import { type VizFrameSurface } from "../../src/viz-frame.variants";
import { type CompactUnit, type VizScaleMode, type VizState, type VizSummaryStats } from "../../src/viz-core";
import { type VizTableRow } from "../../src/core/viz-export";
export interface VizFrameProps {
    /** Visible heading and accessible region name for the visualization. */
    title: string;
    /** Optional supporting context shown below the title. */
    subtitle?: string;
    /** Surface chrome treatment (`"card"` raised panel or `"bare"` embedded layout). */
    surface?: VizFrameSurface;
    /** Lifecycle state controlling whether the stage renders data or a status panel. */
    state?: VizState;
    /** Optional custom message displayed for `loading`, `empty`, `error`, or `truncated` states. */
    stateMessage?: string;
    /** Enables built-in Linear / Log / Normalized scale controls in the header toolbar. */
    showScaleToggle?: boolean;
    /** Active analytical scale mode (`"linear"`, `"log"`, or `"normalized"`). Syncs with VizSyncGroup when omitted. */
    scaleMode?: VizScaleMode;
    /** Called when the user switches analytical scale mode. */
    onScaleModeChange?: (mode: VizScaleMode) => void;
    /** Optional tabular representation enabling a 1-click Chart ↔ Table view toggle and CSV export. */
    tableRows?: readonly VizTableRow[];
    /** Enables 1-click SVG / CSV download actions in the header toolbar. */
    exportable?: boolean;
    /** Displays a live streaming status pill (`Live` / `Paused · +N`) in the header. */
    live?: boolean;
    /** Whether the live stream viewport is currently paused (e.g. during hover inspection). */
    streamPaused?: boolean;
    /** Number of buffered observations waiting while the stream is paused. */
    pendingCount?: number;
    /** Called when the user toggles pause/resume on the live stream pill. */
    onStreamPausedChange?: (streamPaused: boolean) => void;
    /** Previous callback, used only when onStreamPausedChange is absent. @deprecated Use `onStreamPausedChange` instead. */
    onTogglePause?: () => void;
    /** Optional summary statistics (`min`, `avg`, `p95`, `max`) rendered in the frame footer. */
    stats?: VizSummaryStats | null;
    /** Formatting unit applied to `stats` values (`"number"`, `"bytes"`, `"duration-ms"`, `"percent"`). */
    statsUnit?: CompactUnit;
    /** Tight wallboard/NOC chrome with single-line header, `inset-sm`, and zero nested chart inset. */
    compact?: boolean;
    /** Enables a 1-click fullscreen high-resolution expand toggle in the frame toolbar (`Esc` closes). */
    expandable?: boolean;
    /** Controlled expanded state when `expandable` is enabled. */
    expanded?: boolean;
    /** Called when the user toggles the expanded high-resolution view. */
    onExpandedChange?: (expanded: boolean) => void;
    /** Additional utility classes merged onto the frame root. */
    className?: string;
    /** Optional header action controls (layout toggles, zoom, filters). */
    toolbar?: ReactNode;
    /** Optional interactive legend or active focus readout below the stage. */
    legend?: ReactNode;
    /** Optional provenance, sample count, or metadata footer. */
    footer?: ReactNode;
    /** Primary visualization content rendered inside the stage. */
    children?: ReactNode;
}
/**
 * Canonical Data Visualization envelope (ADR 0065).
 * Mirrors `kits/data/src/VizFrame.svelte` and `native/gpui/src/data/viz_frame.rs`.
 */
export declare function VizFrame({ title, subtitle, surface, state, stateMessage, showScaleToggle, scaleMode, onScaleModeChange, tableRows, exportable, live, streamPaused, pendingCount, onStreamPausedChange, onTogglePause, stats, statsUnit, compact, expandable, expanded, onExpandedChange, className, toolbar, legend, footer, children, }: VizFrameProps): import("react").JSX.Element;

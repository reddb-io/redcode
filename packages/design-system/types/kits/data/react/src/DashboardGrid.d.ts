import type { ReactNode } from "react";
import { type ChartColorPreset } from "../../src/core/chart-color";
export interface DashboardGridProps {
    /** Desktop column track count (`4`, `6`, or `12`). Defaults to `12`. */
    columns?: 4 | 6 | 12;
    /** Enables ultra-dense wallboard spacing (`gap-sm` and zero nested chart chrome inset). */
    dense?: boolean;
    /** Promotes the grid to a full-viewport TV/wallboard container (`100vw × 100dvh`). */
    fullscreen?: boolean;
    /** Scoped chart palette preset (`"series"`, `"brand"`, `"theme"`, or `"monochrome"`). */
    palette?: ChartColorPreset;
    /** Accessible region label for screen readers. */
    label?: string;
    /** Extra classes merged onto the grid container. */
    className?: string;
    /** Dashboard tiles and frames placed inside the Bento grid. */
    children?: ReactNode;
}
/**
 * Responsive 12-column Bento grid for high-density real-time dashboards and
 * fullscreen TV/NOC wallboards (3-way Svelte × React × GPUI parity).
 */
export declare function DashboardGrid({ columns, dense, fullscreen, palette, label, className, children, }: DashboardGridProps): import("react").JSX.Element;
export default DashboardGrid;

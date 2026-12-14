import type { ReactNode } from "react";
import { type SectionHeadingLevel } from "@reddb-io/design-system/base";
import type { DashboardFacet } from "../../src/core/dashboard";
export interface DashboardToolbarProps {
    /** Dashboard heading displayed on the leading side of the command bar. */
    title: string;
    /** Semantic heading level for `title` (`1`–`6`). Defaults to `1`; set `2` when nested under another page heading. */
    level?: SectionHeadingLevel;
    /** Optional short cluster/environment badge next to the title. */
    subtitle?: string;
    /** Displays a live streaming status indicator and pause/resume toggle. */
    live?: boolean;
    /** Whether the real-time telemetry clock is currently paused. */
    paused?: boolean;
    /** Called when the operator pauses or resumes the live stream. */
    onPausedChange?: (paused: boolean) => void;
    /** Previous callback, used only when onPausedChange is absent. @deprecated Use `onPausedChange` instead. */
    onTogglePause?: () => void;
    /** Active telemetry refresh interval in milliseconds. */
    refreshMs?: number;
    /** Selectable refresh intervals in milliseconds. */
    refreshOptions?: readonly number[];
    /** Called when the operator changes the refresh cadence. */
    onRefreshChange?: (ms: number) => void;
    /** Faceted filter groups rendered as compact toggleable pills. */
    facets?: readonly DashboardFacet[];
    /** Active facet selections keyed by `facet.id -> option.id`. */
    activeFacets?: Readonly<Record<string, string>>;
    /** Called when a facet option is toggled (`null` clears that facet). */
    onFacetChange?: (facetId: string, optionId: string | null) => void;
    /** Called when the operator clicks `Clear filters`. */
    onClear?: () => void;
    /** Previous callback, used only when onClear is absent. @deprecated Use `onClear` instead. */
    onClearFilters?: () => void;
    /** Whether fullscreen / TV wallboard mode is currently active. */
    fullscreen?: boolean;
    /** Called when the operator toggles fullscreen / TV wallboard mode. */
    onFullscreenChange?: (fullscreen: boolean) => void;
    /** Previous callback, used only when onFullscreenChange is absent. @deprecated Use `onFullscreenChange` instead. */
    onToggleFullscreen?: () => void;
    /** Extra classes merged onto the toolbar root. */
    className?: string;
    /** Optional trailing custom actions (e.g. density switcher, export menu). */
    actions?: ReactNode;
}
/**
 * Responsive command toolbar for real-time NOC/wallboard dashboards
 * (3-way Svelte × React × GPUI parity).
 */
export declare function DashboardToolbar({ title, level, subtitle, live, paused, onPausedChange, onTogglePause, refreshMs, refreshOptions, onRefreshChange, facets, activeFacets, onFacetChange, onClear, onClearFilters, fullscreen, onFullscreenChange, onToggleFullscreen, className, actions, }: DashboardToolbarProps): import("react").JSX.Element;
export default DashboardToolbar;

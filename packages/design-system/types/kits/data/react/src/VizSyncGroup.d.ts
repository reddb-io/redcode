import { type ReactNode } from "react";
import { type VizSyncSnapshot, type VizSyncStore } from "../../src/core/viz-sync";
import type { VizScaleMode } from "../../src/viz-core";
export interface VizSyncGroupProps {
    /** Optional externally owned sync store for programmatic control or persistence. */
    store?: VizSyncStore;
    /** Accessible group label describing the synchronized dashboard or panel set. */
    label?: string;
    /** Whether to display a compact active-filter / zoom / pin status bar when sync state is active. */
    showBar?: boolean;
    /** Initial analytical scale mode shared by descendant charts (`"linear"`, `"log"`, or `"normalized"`). */
    initialScaleMode?: VizScaleMode;
    /** Called whenever any linked synchronization state changes. */
    onSnapshotChange?: (snapshot: VizSyncSnapshot) => void;
    /** Previous callback, used only when onSnapshotChange is absent. @deprecated Use `onSnapshotChange` instead. */
    onChange?: (snapshot: VizSyncSnapshot) => void;
    /** Additional classes merged onto the group root. */
    className?: string;
    /** Synchronized child charts, frames, or dashboard panels. */
    children?: ReactNode | ((snapshot: VizSyncSnapshot, store: VizSyncStore) => ReactNode);
}
export declare function VizSyncGroup({ store: externalStore, label, showBar, initialScaleMode, onSnapshotChange, onChange, className, children, }: VizSyncGroupProps): import("react").JSX.Element;

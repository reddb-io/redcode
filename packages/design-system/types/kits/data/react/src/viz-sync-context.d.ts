import type { VizSyncSnapshot, VizSyncStore } from "../../src/core/viz-sync";
export { createVizSyncStore, type VizSyncSnapshot, type VizSyncStore } from "../../src/core/viz-sync";
export declare const VizSyncContext: import("react").Context<VizSyncStore | null>;
export declare function useVizSync(): VizSyncStore | null;
export declare function useVizSyncSnapshot(store: VizSyncStore | null): VizSyncSnapshot;

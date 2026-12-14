import { createContext, useContext, useSyncExternalStore } from "react";
import { createVizSyncStore } from "../../src/core/viz-sync.js";
const VizSyncContext = createContext(null);
function useVizSync() {
  return useContext(VizSyncContext);
}
const EMPTY_SNAPSHOT = Object.freeze({
  hoverX: null,
  hoverSource: null,
  brushRange: null,
  focusedSeries: null,
  selectedCategory: null,
  pinnedPoint: null,
  scaleMode: "linear"
});
function useVizSyncSnapshot(store) {
  return useSyncExternalStore(
    (cb) => store ? store.subscribe(cb) : () => {
    },
    () => store ? store.getSnapshot() : EMPTY_SNAPSHOT,
    () => store ? store.getSnapshot() : EMPTY_SNAPSHOT
  );
}
export {
  VizSyncContext,
  createVizSyncStore,
  useVizSync,
  useVizSyncSnapshot
};

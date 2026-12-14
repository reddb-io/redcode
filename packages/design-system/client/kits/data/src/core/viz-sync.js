import { normalizedBrush } from "./chart-time.js";
function setVizCategory(store, category) {
  if (store.getSnapshot().selectedCategory !== category) store.toggleCategory(category);
}
const DEFAULT_SNAPSHOT = Object.freeze({
  hoverX: null,
  hoverSource: null,
  brushRange: null,
  focusedSeries: null,
  selectedCategory: null,
  pinnedPoint: null,
  scaleMode: "linear"
});
function createVizSyncStore(initial = {}) {
  const initialScale = initial.scaleMode ?? DEFAULT_SNAPSHOT.scaleMode;
  const hoverX = Number.isFinite(initial.hoverX) ? initial.hoverX : null;
  let state = Object.freeze({
    ...DEFAULT_SNAPSHOT,
    ...initial,
    scaleMode: initialScale,
    hoverX,
    hoverSource: hoverX === null ? null : initial.hoverSource ?? null,
    brushRange: initial.brushRange ? normalizedBrush(initial.brushRange) : null,
    pinnedPoint: initial.pinnedPoint ? Object.freeze({ ...initial.pinnedPoint }) : null
  });
  const listeners = /* @__PURE__ */ new Set();
  function emit(next) {
    const merged = Object.freeze({ ...state, ...next });
    if (merged.hoverX === state.hoverX && merged.hoverSource === state.hoverSource && merged.focusedSeries === state.focusedSeries && merged.selectedCategory === state.selectedCategory && merged.scaleMode === state.scaleMode && merged.brushRange === state.brushRange && merged.pinnedPoint === state.pinnedPoint) {
      return;
    }
    state = merged;
    for (const listener of [...listeners]) {
      if (listeners.has(listener)) listener(state);
    }
  }
  return {
    getSnapshot: () => state,
    subscribe(listener) {
      listeners.add(listener);
      listener(state);
      return () => {
        listeners.delete(listener);
      };
    },
    setHoverX(x, source = null) {
      if (x !== null && !Number.isFinite(x)) return;
      if (x === null && source !== null && state.hoverSource !== source) return;
      emit({ hoverX: x, hoverSource: x === null ? null : source });
    },
    setBrushRange(range) {
      if (range === null) {
        emit({ brushRange: null });
        return;
      }
      const next = normalizedBrush(range);
      if (!next || state.brushRange?.[0] === next[0] && state.brushRange[1] === next[1]) return;
      emit({ brushRange: next });
    },
    setFocusedSeries(seriesId) {
      emit({ focusedSeries: seriesId });
    },
    toggleCategory(category) {
      emit({ selectedCategory: state.selectedCategory === category ? null : category });
    },
    setPinnedPoint(point) {
      if (state.pinnedPoint !== point) emit({ pinnedPoint: point && Object.freeze({ ...point }) });
    },
    togglePinnedPoint(point) {
      if (state.pinnedPoint && Math.abs(state.pinnedPoint.x - point.x) < 1e-6 && state.pinnedPoint.seriesId === point.seriesId) {
        emit({ pinnedPoint: null });
      } else {
        emit({ pinnedPoint: Object.freeze({ ...point }) });
      }
    },
    setScaleMode(mode) {
      emit({ scaleMode: mode });
    },
    resetAll() {
      emit({ ...DEFAULT_SNAPSHOT, scaleMode: initialScale });
    }
  };
}
export {
  createVizSyncStore,
  setVizCategory
};

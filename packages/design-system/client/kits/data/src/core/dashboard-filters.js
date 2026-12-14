function createDashboardFilters(initial) {
  let snapshot = { draft: initial, applied: initial };
  const listeners = /* @__PURE__ */ new Set();
  function publish(draft, applied) {
    if (Object.is(snapshot.draft, draft) && Object.is(snapshot.applied, applied)) return;
    snapshot = { draft, applied };
    for (const listener of listeners) listener(snapshot);
  }
  return {
    getSnapshot: () => snapshot,
    subscribe(listener) {
      listeners.add(listener);
      listener(snapshot);
      return () => {
        listeners.delete(listener);
      };
    },
    /** Stage the next query while the current results stay visible. */
    edit: (draft) => publish(draft, snapshot.applied),
    /** Commit the draft, or an explicit query for an immediate dashboard action. */
    apply: (query = snapshot.draft) => publish(query, query),
    /**
     * Change one dimension immediately without committing or losing other draft edits.
     * Use a pure immutable update. A pending draft and the applied query are updated
     * independently, then published together. Return the input for a no-op.
     */
    refine(update) {
      const { draft, applied } = snapshot;
      const next = update(applied);
      publish(Object.is(draft, applied) ? next : update(draft), next);
    },
    /** Restore this provider's initial query. */
    clear: () => publish(initial, initial)
  };
}
export {
  createDashboardFilters
};

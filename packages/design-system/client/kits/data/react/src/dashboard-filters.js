"use client";
import { jsx } from "react/jsx-runtime";
import { createContext, useContext, useState, useSyncExternalStore } from "react";
import { createDashboardFilters } from "../../src/core/dashboard-filters.js";
function createDashboardFilterScope() {
  const Context = createContext(null);
  function DashboardFilterProvider({ initial, children }) {
    const [store] = useState(() => createDashboardFilters(initial));
    return /* @__PURE__ */ jsx(Context.Provider, { value: store, children });
  }
  function useFilters() {
    const store = useContext(Context);
    if (!store) throw new Error("Dashboard filters require a DashboardFilterProvider.");
    const state = useSyncExternalStore(store.subscribe, store.getSnapshot, store.getSnapshot);
    return { ...state, edit: store.edit, apply: store.apply, refine: store.refine, clear: store.clear };
  }
  return { Provider: DashboardFilterProvider, useFilters };
}
export {
  createDashboardFilterScope
};

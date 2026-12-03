/** Immutable query values under edit and in use by dashboard views. */
export interface DashboardFilterSnapshot<T> {
    /** Query currently being edited by the filter controls. */
    readonly draft: T;
    /** Query used to load or derive all dashboard results. */
    readonly applied: T;
}
/** Own one store per mounted dashboard. Treat query values as immutable. */
export declare function createDashboardFilters<T>(initial: T): {
    getSnapshot: () => DashboardFilterSnapshot<T>;
    subscribe(listener: (state: DashboardFilterSnapshot<T>) => void): () => void;
    /** Stage the next query while the current results stay visible. */
    edit: (draft: T) => void;
    /** Commit the draft, or an explicit query for an immediate dashboard action. */
    apply: (query?: T) => void;
    /** Restore this provider's initial query. */
    clear: () => void;
};
export type DashboardFilterStore<T> = ReturnType<typeof createDashboardFilters<T>>;

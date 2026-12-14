import { type ReactNode } from "react";
/** Declare a typed scope once, then mount a Provider for each dashboard instance. */
export declare function createDashboardFilterScope<T>(): {
    Provider: ({ initial, children }: {
        initial: T;
        children: ReactNode;
    }) => import("react").JSX.Element;
    useFilters: () => {
        edit: (draft: T) => void;
        apply: (query?: T) => void;
        refine: (update: (query: T) => T) => void;
        clear: () => void;
        draft: T;
        applied: T;
    };
};

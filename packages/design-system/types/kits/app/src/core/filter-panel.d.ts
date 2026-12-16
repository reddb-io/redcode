import type { FilterPanelContract } from "./contracts/filterpanel";
type Values = Record<string, string[]>;
/** Selection is independent of the available options, which can change on a server round-trip. */
export declare function filterSummary({ groups, activeCount, showActive, criteria }: Pick<FilterPanelContract, "groups" | "activeCount" | "showActive" | "criteria">, values: Values, query: string): {
    count: number;
    tags: {
        id: string;
        label: string;
        disabled: boolean;
        remove: () => {
            [x: string]: string[];
        };
    }[];
};
export {};

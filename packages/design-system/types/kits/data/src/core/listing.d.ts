type TableSort = {
    key: string;
    direction: "ascending" | "descending";
};
export type Listing = {
    search: string;
    filters: Record<string, string[]>;
    minimum: number;
    sort: TableSort | null;
};
export type ListingSchema = {
    facets: readonly {
        key: string;
        options: readonly {
            value: string;
        }[];
    }[];
    sortable: readonly string[];
    max: number;
};
export declare function emptyListing(): Listing;
/** Only declared fields and values can enter the shared state. Repeated keys mean OR. */
export declare function readListing(params: Pick<URLSearchParams, "get" | "getAll">, schema: ListingSchema): Listing;
export declare function writeListing(source: Pick<URL, "href">, state: Listing, schema: ListingSchema): URL;
export {};

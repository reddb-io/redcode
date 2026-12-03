/** One single-valued dimension shared by a dashboard URL and its report requests. */
export interface DashboardQueryField {
    /** Allowed non-empty values, or a predicate for a calendar value or a dynamic ID. */
    readonly accepts: readonly string[] | ((value: string) => boolean);
    /** URL parameter when the API uses a different name from the dashboard field. */
    readonly param?: string;
}
/** Declare once per dashboard. The schema carries no request or tenant state. */
export declare function defineDashboardQuery<Key extends string>(fields: Record<Key, DashboardQueryField>): {
    /** Read declared fields. An empty value clears that field. Reject ambiguous or invalid input. */
    read(params: URLSearchParams): Partial<Record<Key, string>>;
    /** Build fresh parameters in declaration order. Pass the fields supported by a particular report. */
    params(query: Partial<Record<Key, string>>, supported?: readonly Key[]): URLSearchParams;
};

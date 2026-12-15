/** Preserve unrelated groups when toggling a filtered view. */
export declare function toggleSections(closed: readonly string[], visible: readonly string[]): string[];
/** Search both section names and their saved values without mutating disclosure state. */
export declare function matchesSetting(query: string, values: readonly string[]): boolean;

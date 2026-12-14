/** The enclosing panel, including a fullscreen wallboard, owns the available width. */
export declare const dashboardTracks: {
    readonly 4: "grid-cols-1 @min-[48rem]/dashboard:grid-cols-2 @min-[80rem]/dashboard:grid-cols-4";
    readonly 6: "grid-cols-1 @min-[48rem]/dashboard:grid-cols-3 @min-[80rem]/dashboard:grid-cols-6";
    readonly 12: "grid-cols-1 @min-[48rem]/dashboard:grid-cols-6 @min-[80rem]/dashboard:grid-cols-12";
};
export declare function dashboardContainer(fullscreen: boolean): string;

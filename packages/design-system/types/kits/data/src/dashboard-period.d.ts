/** Stable IDs for persisted filters; translated menu labels are presentation only. */
export declare const dashboardPeriodLabels: {
    readonly last_1h: "Last hour";
    readonly last_6h: "Last 6 hours";
    readonly last_24h: "Last 24 hours";
    readonly last_3d: "Last 3 days";
    readonly last_7d: "Last 7 days";
    readonly last_14d: "Last 14 days";
    readonly last_30d: "Last 30 days";
    readonly last_12m: "Last 12 months";
    readonly today: "Today";
    readonly yesterday: "Yesterday";
    readonly last_week: "Previous week";
    readonly last_month: "Previous month";
    readonly this_quarter: "Quarter to date";
    readonly last_quarter: "Previous quarter";
};
export type PeriodPreset = keyof typeof dashboardPeriodLabels;
export type DashboardPeriod = PeriodPreset | {
    start: string;
    end: string;
};
export declare const periodPresets: PeriodPreset[];
export declare function periodShortcutGroups(presets: readonly PeriodPreset[], labels?: Partial<Record<PeriodPreset, string>>): {
    label: string;
    shortcuts: {
        key: "last_1h" | "last_6h" | "last_24h" | "last_3d" | "last_7d" | "last_14d" | "last_30d" | "last_12m" | "today" | "yesterday" | "last_week" | "last_month" | "this_quarter" | "last_quarter";
        code: string;
        label: string;
    }[];
}[];
/** Resolve on each request. Manual dates are inclusive in the reporting zone. */
export declare function resolveDashboardPeriod(period: DashboardPeriod, now: Date, zone: string): {
    from: string;
    to: string;
};
export interface DashboardPeriodFilterContract {
    /** Visible field name. */
    label: string;
    /** Current selection; null means the whole report. */
    value: DashboardPeriod | null;
    /** Presets supported by this report, in display order within each group. */
    presets?: readonly PeriodPreset[];
    /** Empty field text. */
    placeholder?: string;
    /** Accessible name of the custom date chooser. */
    customLabel?: string;
    /** Override any preset label for the product locale. */
    labels?: Partial<Record<PeriodPreset, string>>;
    /** ISO calendar date to show initially for a custom selection. */
    referenceDate?: string;
    /** Reporting zone and optional frozen ISO instant used to highlight relative dates when opened. Defaults to the current instant in UTC. */
    reportClock?: {
        timeZone: string;
        now?: string;
    };
}
export declare function periodChoices({ value, presets, labels, customLabel }: DashboardPeriodFilterContract): {
    value: string;
    label: string;
}[];
export declare const calendarModes: readonly ["Day", "Week", "Range"];
export type CalendarMode = typeof calendarModes[number];
/** A week covers the Monday through Sunday containing the chosen civil date. */
export declare function periodForDate(date: string, mode: "Day" | "Week"): {
    start: string;
    end: string;
};
/** Dates chosen in the grid, independent of the browsed month. The arrow points to the inclusive end. */
export declare function periodBoundsHeading(start?: string, end?: string): string | undefined;
export declare function periodSummary({ value, labels, placeholder }: DashboardPeriodFilterContract): string;
/** Inclusive civil days touched by the half-open query, evaluated when the chooser opens. */
export declare function periodCalendarRange(value: DashboardPeriod | null, clock?: DashboardPeriodFilterContract["reportClock"]): {
    start: string;
    end: string;
} | undefined;

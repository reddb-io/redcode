/** Stable IDs for persisted filters; translated menu labels are presentation only. */
export declare const dashboardPeriodLabels: {
    readonly last_15min: "Last 15 minutes";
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
    readonly this_week: "Week to date";
    readonly this_month: "Month to date";
    readonly last_week: "Previous week";
    readonly last_month: "Previous month";
    readonly this_quarter: "Quarter to date";
    readonly last_quarter: "Previous quarter";
};
export type PeriodPreset = keyof typeof dashboardPeriodLabels;
export type PeriodDates = {
    start: string;
    end: string;
};
export type MinutePeriod = PeriodDates & {
    startTime: string;
    endTime: string;
};
export type DashboardPeriod = PeriodPreset | PeriodDates | MinutePeriod;
export declare const periodPresets: PeriodPreset[];
export declare function periodShortcutGroups(presets: readonly PeriodPreset[], labels?: Partial<Record<PeriodPreset, string>>): {
    label: string;
    shortcuts: {
        key: "last_15min" | "last_1h" | "last_6h" | "last_24h" | "last_3d" | "last_7d" | "last_14d" | "last_30d" | "last_12m" | "today" | "yesterday" | "this_week" | "this_month" | "last_week" | "last_month" | "this_quarter" | "last_quarter";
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
    /** Custom selection precision. Minute precision includes the entire ending minute in the report time zone. Defaults to day. */
    precision?: "day" | "minute";
    /** Initial display format for minute precision. Defaults to a 24-hour clock. */
    hourCycle?: 12 | 24;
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
export declare function periodBoundLabel(date?: string): string;
export declare const periodPairMedia = "(min-width: 48rem)";
export declare const periodTimeBounds: readonly [{
    readonly key: "startTime";
    readonly date: "start";
    readonly label: "Start time";
    readonly caption: "From";
}, {
    readonly key: "endTime";
    readonly date: "end";
    readonly label: "End time";
    readonly caption: "To";
}];
export declare function periodShortcuts(presets: readonly PeriodPreset[], labels?: Partial<Record<PeriodPreset, string>>): {
    quick: {
        key: "last_15min" | "last_1h" | "last_6h" | "last_24h" | "last_3d" | "last_7d" | "last_14d" | "last_30d" | "last_12m" | "today" | "yesterday" | "this_week" | "this_month" | "last_week" | "last_month" | "this_quarter" | "last_quarter";
        code: string;
        label: string;
    }[];
    extra: {
        key: "last_15min" | "last_1h" | "last_6h" | "last_24h" | "last_3d" | "last_7d" | "last_14d" | "last_30d" | "last_12m" | "today" | "yesterday" | "this_week" | "this_month" | "last_week" | "last_month" | "this_quarter" | "last_quarter";
        code: string;
        label: string;
    }[];
};
export declare function periodChoices({ value, presets, labels, customLabel }: DashboardPeriodFilterContract): {
    value: string;
    label: string;
}[];
export declare const draftPeriodActions: readonly [{
    readonly kind: "Day";
    readonly label: "Only this day";
}, {
    readonly kind: "Week";
    readonly label: "Whole week";
}];
export declare const calendarModes: readonly ["Day", "Week", "Range"];
export type CalendarMode = typeof calendarModes[number];
/** A week covers the Monday through Sunday containing the chosen civil date. */
export declare function periodForDate(date: string, mode: "Day" | "Week"): {
    start: string;
    end: string;
};
/** Dates chosen in the grid, independent of the browsed month. The arrow points to the inclusive end. */
export declare function periodBoundsHeading(start?: string, end?: string): string | undefined;
export declare function periodSummary({ value, labels, hourCycle, placeholder }: DashboardPeriodFilterContract): string;
/** Inclusive civil days touched by the half-open query, evaluated when the chooser opens. */
export declare function periodCalendarRange(value: DashboardPeriod | null, clock?: DashboardPeriodFilterContract["reportClock"]): PeriodDates | undefined;
/** Initializes the editable clock segments from the same instant used for the calendar. */
export declare function periodTimes(value: DashboardPeriod | null, clock?: DashboardPeriodFilterContract["reportClock"]): {
    startTime: string;
    endTime: string;
};
/** Validate the complete draft before publishing it to subscribers. */
export declare function minutePeriodError(period: MinutePeriod, zone: string): string | undefined;

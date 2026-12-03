/** Parse a complete possible Gregorian date without timezone conversion. */
export declare function possibleDate(candidate: string): RegExpMatchArray | null;
export declare function possibleTime(candidate: string): RegExpMatchArray | null;
export type DateSegment = "year" | "month" | "day" | "hour" | "minute";
export declare function segmentDigits(value: string, segment: DateSegment): string;
/** Local clock presentation. Stored values always use 00–23. */
export declare function clockHour(hour: string, cycle: 12 | 24): string;
export declare function readClockHour(text: string, cycle: 12 | 24, pm: boolean): string;
export declare function stepClock(value: string, segment: "hour" | "minute", delta: number): string;

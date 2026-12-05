import { fromAbsolute, getDayOfWeek, parseDate, parseDateTime, toCalendarDate } from "@internationalized/date";
const dashboardPeriodLabels = {
  last_15min: "Last 15 minutes",
  last_1h: "Last hour",
  last_6h: "Last 6 hours",
  last_24h: "Last 24 hours",
  last_3d: "Last 3 days",
  last_7d: "Last 7 days",
  last_14d: "Last 14 days",
  last_30d: "Last 30 days",
  last_12m: "Last 12 months",
  today: "Today",
  yesterday: "Yesterday",
  this_week: "Week to date",
  this_month: "Month to date",
  last_week: "Previous week",
  last_month: "Previous month",
  this_quarter: "Quarter to date",
  last_quarter: "Previous quarter"
};
function localMinute(date, time, zone) {
  if (!/^([01]\d|2[0-3]):[0-5]\d$/.test(time)) throw new RangeError("Enter a time in HH:MM format");
  const civil = parseDateTime(`${date}T${time}`);
  const instant = civil.toDate(zone);
  const local = fromAbsolute(instant.getTime(), zone);
  if (local.hour !== civil.hour || local.minute !== civil.minute || toCalendarDate(local).compare(toCalendarDate(civil)) !== 0) {
    throw new RangeError("This time does not exist in the report time zone");
  }
  return instant;
}
const periodPresets = Object.keys(dashboardPeriodLabels);
const shortCodes = {
  last_15min: "15min",
  this_week: "WTD",
  this_month: "MTD",
  last_1h: "1H",
  last_6h: "6H",
  last_24h: "24H",
  last_3d: "3D",
  last_7d: "7D",
  last_14d: "14D",
  last_30d: "30D",
  last_12m: "12M",
  today: "D0",
  yesterday: "D\u22121",
  last_week: "W\u22121",
  last_month: "M\u22121",
  this_quarter: "QTD",
  last_quarter: "Q\u22121"
};
function periodShortcutGroups(presets, labels) {
  const groups = { Last: [], Calendar: [] };
  for (const preset of presets) {
    groups[/^last_\d/.test(preset) ? "Last" : "Calendar"].push(preset);
  }
  return Object.entries(groups).filter(([, keys]) => keys.length).map(([label, keys]) => ({
    label,
    shortcuts: keys.map((key) => ({ key, code: shortCodes[key], label: labels?.[key] ?? dashboardPeriodLabels[key] }))
  }));
}
function resolveDashboardPeriod(period, now, zone) {
  if (!Number.isFinite(now.getTime())) throw new RangeError("Invalid report clock");
  const local = fromAbsolute(now.getTime(), zone);
  const today = toCalendarDate(local);
  const bounds = (from, to) => ({ from: from.toISOString(), to: to.toISOString() });
  if (typeof period !== "string") {
    if ("startTime" in period || "endTime" in period) {
      if (!("startTime" in period && typeof period.startTime === "string" && "endTime" in period && typeof period.endTime === "string")) throw new RangeError("Both times are required");
      const start2 = localMinute(period.start, period.startTime, zone);
      const end2 = localMinute(period.end, period.endTime, zone);
      if (end2 < start2) throw new RangeError("End time must follow start time");
      return bounds(start2, new Date(end2.getTime() + 6e4));
    }
    const start = parseDate(period.start), end = parseDate(period.end);
    if (start.compare(end) > 0) throw new RangeError("Period ends before its start");
    return bounds(start.toDate(zone), end.add({ days: 1 }).toDate(zone));
  }
  const quarter = today.set({ day: 1, month: 1 + 3 * Math.floor((today.month - 1) / 3) });
  const monday = today.subtract({ days: getDayOfWeek(today, "en-GB", "mon") });
  switch (period) {
    case "last_15min":
      return bounds(new Date(now.getTime() - 15 * 6e4), now);
    case "this_week":
      return bounds(monday.toDate(zone), now);
    case "this_month":
      return bounds(today.set({ day: 1 }).toDate(zone), now);
    case "last_1h":
    case "last_6h":
    case "last_24h": {
      const hours = { last_1h: 1, last_6h: 6, last_24h: 24 }[period];
      return bounds(new Date(now.getTime() - hours * 36e5), now);
    }
    case "last_3d":
    case "last_7d":
    case "last_14d":
    case "last_30d":
      return bounds(local.subtract({ days: { last_3d: 3, last_7d: 7, last_14d: 14, last_30d: 30 }[period] }).toDate(), now);
    case "last_12m":
      return bounds(local.subtract({ months: 12 }).toDate(), now);
    case "today":
      return bounds(today.toDate(zone), now);
    case "yesterday":
      return bounds(today.subtract({ days: 1 }).toDate(zone), today.toDate(zone));
    case "last_week":
      return bounds(monday.subtract({ weeks: 1 }).toDate(zone), monday.toDate(zone));
    case "last_month": {
      const month = today.set({ day: 1 });
      return bounds(month.subtract({ months: 1 }).toDate(zone), month.toDate(zone));
    }
    case "this_quarter":
      return bounds(quarter.toDate(zone), now);
    case "last_quarter":
      return bounds(quarter.subtract({ months: 3 }).toDate(zone), quarter.toDate(zone));
    default:
      throw new RangeError("Unknown dashboard period");
  }
}
const boundFormat = new Intl.DateTimeFormat("en-GB", { day: "2-digit", month: "short", year: "numeric", timeZone: "UTC" });
function periodBoundLabel(date) {
  return date ? boundFormat.format(parseDate(date).toDate("UTC")) : "\u2014";
}
const periodPairMedia = "(min-width: 48rem)";
const periodTimeBounds = [
  { key: "startTime", date: "start", label: "Start time", caption: "From" },
  { key: "endTime", date: "end", label: "End time", caption: "To" }
];
function periodShortcuts(presets, labels) {
  const groups = periodShortcutGroups(presets, labels);
  return {
    quick: groups.find((group) => group.label === "Last")?.shortcuts ?? [],
    extra: groups.find((group) => group.label === "Calendar")?.shortcuts ?? []
  };
}
function periodChoices({ value, presets = periodPresets, labels, customLabel = "Choose dates\u2026" }) {
  const choices = presets.map((key) => ({ value: key, label: labels?.[key] ?? dashboardPeriodLabels[key] }));
  choices.unshift({ value: "custom", label: customLabel });
  if (value && typeof value !== "string") choices.unshift({ value: "range", label: periodSummary({ label: "", value }) });
  return choices;
}
const draftPeriodActions = [
  { kind: "Day", label: "Only this day" },
  { kind: "Week", label: "Whole week" }
];
const calendarModes = ["Day", "Week", "Range"];
function periodForDate(date, mode) {
  const day = parseDate(date);
  const start = mode === "Week" ? day.subtract({ days: getDayOfWeek(day, "en-GB", "mon") }) : day;
  return { start: start.toString(), end: (mode === "Week" ? start.add({ days: 6 }) : day).toString() };
}
function periodBoundsHeading(start, end) {
  return start ? `${start} \u2192 ${end ?? "\u2026"}` : void 0;
}
function periodSummary({ value, labels, hourCycle = 24, placeholder = "Entire period" }) {
  if (!value) return placeholder;
  if (typeof value === "string") return labels?.[value] ?? dashboardPeriodLabels[value];
  if ("startTime" in value) {
    const display = (time) => {
      if (hourCycle === 24) return time;
      const [h, m] = time.split(":");
      return `${String(Number(h) % 12 || 12).padStart(2, "0")}:${m} ${Number(h) >= 12 ? "PM" : "AM"}`;
    };
    return `${value.start} ${display(value.startTime)} \u2013 ${value.end} ${display(value.endTime)}`;
  }
  return value.start === value.end ? value.start : `${value.start} \u2013 ${value.end}`;
}
function periodCalendarRange(value, clock) {
  if (!value) return void 0;
  if (typeof value !== "string") return value;
  const zone = clock?.timeZone ?? "UTC";
  const bounds = resolveDashboardPeriod(value, clock?.now ? new Date(clock.now) : /* @__PURE__ */ new Date(), zone);
  const start = Date.parse(bounds.from), end = Date.parse(bounds.to);
  if (end <= start) return void 0;
  const date = (ms) => toCalendarDate(fromAbsolute(ms, zone)).toString();
  return { start: date(start), end: date(end - 1) };
}
function periodTimes(value, clock) {
  if (value && typeof value !== "string" && "startTime" in value) return { startTime: value.startTime, endTime: value.endTime };
  if (typeof value === "string") {
    const zone = clock?.timeZone ?? "UTC";
    const { from, to } = resolveDashboardPeriod(value, clock?.now ? new Date(clock.now) : /* @__PURE__ */ new Date(), zone);
    const hhmm = (ms) => {
      const { hour, minute } = fromAbsolute(ms, zone);
      return [hour, minute].map((n) => String(n).padStart(2, "0")).join(":");
    };
    if (Date.parse(to) > Date.parse(from)) return { startTime: hhmm(Date.parse(from)), endTime: hhmm(Date.parse(to) - 1) };
  }
  return { startTime: "00:00", endTime: "23:59" };
}
function minutePeriodError(period, zone) {
  try {
    resolveDashboardPeriod(period, /* @__PURE__ */ new Date(0), zone);
  } catch (error) {
    return error instanceof Error ? error.message : "Invalid period";
  }
}
export {
  calendarModes,
  dashboardPeriodLabels,
  draftPeriodActions,
  minutePeriodError,
  periodBoundLabel,
  periodBoundsHeading,
  periodCalendarRange,
  periodChoices,
  periodForDate,
  periodPairMedia,
  periodPresets,
  periodShortcutGroups,
  periodShortcuts,
  periodSummary,
  periodTimeBounds,
  periodTimes,
  resolveDashboardPeriod
};

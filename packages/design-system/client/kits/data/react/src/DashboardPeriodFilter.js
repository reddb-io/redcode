"use client";
import { Fragment, jsx, jsxs } from "react/jsx-runtime";
import { useEffect, useState } from "react";
import { parseDate } from "@internationalized/date";
import { Button, Calendar, ControlGroup, Popover, Field, Icon, RangeCalendar, TimeField, Tooltip } from "@reddb-io/design-system/base";
import { searchSelect } from "@reddb-io/design-system/base/recipes";
import { calendarModes, minutePeriodError, periodTimes, periodBoundsHeading, periodCalendarRange, periodBoundLabel, periodShortcuts, periodPairMedia, periodTimeBounds, periodForDate, periodPresets, periodSummary } from "../../src/dashboard-period.js";
import { dashboardPeriodPicker } from "../../src/dashboard-period.variants.js";
function DashboardPeriodFilter(props) {
  const { label, value, precision = "day", presets = periodPresets, labels, placeholder = "Entire period", customLabel = "Choose dates\u2026", referenceDate, reportClock, onValueChange } = props;
  const [open, setOpen] = useState(false);
  const [mode, setMode] = useState("Range");
  const [shown, setShown] = useState();
  const [range, setRange] = useState({ start: void 0, end: void 0 });
  const [times, setTimes] = useState(() => periodTimes(null));
  const [dates, setDates] = useState();
  const [error, setError] = useState();
  const [wide, setWide] = useState(false);
  useEffect(() => {
    const media = window.matchMedia(periodPairMedia);
    const update = () => setWide(media.matches);
    update();
    media.addEventListener("change", update);
    return () => media.removeEventListener("change", update);
  }, []);
  const [more, setMore] = useState(false);
  const [preferred, setPreferred] = useState();
  const displayCycle = preferred ?? props.hourCycle ?? 24;
  const paired = wide && mode === "Range";
  const styles = dashboardPeriodPicker({ paired });
  const shortcuts = periodShortcuts(presets, labels);
  const field = searchSelect(), summary = periodSummary({ ...props, placeholder, hourCycle: displayCycle });
  const heading = mode === "Range" ? periodBoundsHeading(range.start?.toString(), range.end?.toString()) : void 0;
  function show() {
    const custom = periodCalendarRange(value, reportClock);
    const start = custom && parseDate(custom.start);
    setRange({ start, end: custom && parseDate(custom.end) });
    setShown(start ?? (referenceDate ? parseDate(referenceDate) : void 0));
    setMode("Range");
    setDates(custom);
    setTimes(periodTimes(value, reportClock));
    setError(void 0);
    setMore(false);
    setOpen(true);
  }
  function commit(next) {
    onValueChange(next);
    setOpen(false);
  }
  function publishDates(next, time = times) {
    setDates(next);
    if (!next) {
      setError(void 0);
      return;
    }
    if (precision === "day") {
      commit(next);
      return;
    }
    const period = { ...next, ...time };
    const message = minutePeriodError(period, reportClock?.timeZone ?? "UTC");
    setError(message);
    if (!message) onValueChange(period);
  }
  return /* @__PURE__ */ jsx(Fragment, { children: /* @__PURE__ */ jsx(Field, { label, children: (control) => /* @__PURE__ */ jsxs("div", { className: field.row(), children: [
    /* @__PURE__ */ jsx(
      Popover,
      {
        triggerId: control.id,
        triggerLabel: `${summary}, ${label}`,
        contentLabel: customLabel,
        triggerClass: field.trigger(),
        trapFocus: false,
        open,
        onOpenChange: (next) => next ? show() : setOpen(false),
        className: styles.panel(),
        trigger: /* @__PURE__ */ jsxs(Fragment, { children: [
          /* @__PURE__ */ jsx("span", { className: field.summary(), children: summary }),
          /* @__PURE__ */ jsx(Icon, { icon: "chevron-down", size: "text", className: field.chevron({ withClear: !!value }) })
        ] }),
        children: open && /* @__PURE__ */ jsxs("div", { className: styles.layout(), children: [
          /* @__PURE__ */ jsxs("div", { className: styles.main(), children: [
            precision === "minute" ? /* @__PURE__ */ jsx("div", { className: styles.endpoints(), children: periodTimeBounds.map((bound) => /* @__PURE__ */ jsxs("div", { className: styles.bound(), children: [
              /* @__PURE__ */ jsxs("span", { children: [
                /* @__PURE__ */ jsx("span", { className: "block text-caption text-ink-muted", children: bound.caption }),
                periodBoundLabel(mode === "Range" ? range[bound.date]?.toString() : dates?.[bound.date])
              ] }),
              /* @__PURE__ */ jsx(TimeField, { label: bound.label, value: times[bound.key], hourCycle: displayCycle, onValueChange: (time) => {
                const next = { ...times, [bound.key]: time };
                setTimes(next);
                publishDates(dates, next);
              } })
            ] }, bound.key)) }) : /* @__PURE__ */ jsx("div", { role: "status", "aria-atomic": "true", className: "text-heading tabular-nums", children: heading ?? customLabel }),
            /* @__PURE__ */ jsxs("div", { className: styles.tools(), children: [
              /* @__PURE__ */ jsx(ControlGroup, { label: "Calendar selection", children: calendarModes.map((item) => /* @__PURE__ */ jsx(Button, { size: "sm", variant: "ghost", className: styles.segment(), "aria-pressed": mode === item, onClick: () => setMode(item), children: item }, item)) }),
              precision === "minute" && /* @__PURE__ */ jsx(ControlGroup, { label: "Clock format", children: [12, 24].map((clock) => /* @__PURE__ */ jsxs(Button, { size: "sm", variant: "ghost", className: styles.segment(), "aria-pressed": displayCycle === clock, onClick: () => setPreferred(clock), children: [
                clock,
                "h"
              ] }, clock)) })
            ] }),
            error && /* @__PURE__ */ jsx("span", { role: "status", className: "text-caption text-feedback-danger-foreground", children: error }),
            mode === "Range" ? /* @__PURE__ */ jsx(
              RangeCalendar,
              {
                className: paired ? styles.months() : styles.calendar(),
                numberOfMonths: paired ? 2 : 1,
                fixedWeeks: false,
                dayClass: styles.day(),
                label: customLabel,
                weekStartsOn: 1,
                preventDeselect: true,
                placeholder: shown,
                onPlaceholderChange: setShown,
                value: range,
                onValueChange: (next) => {
                  setRange(next);
                  publishDates(next.start && next.end ? { start: next.start.toString(), end: next.end.toString() } : void 0);
                }
              }
            ) : /* @__PURE__ */ jsx(
              Calendar,
              {
                className: styles.calendar(),
                dayClass: styles.day(),
                label: customLabel,
                weekStartsOn: 1,
                preventDeselect: true,
                placeholder: shown,
                onPlaceholderChange: setShown,
                onValueChange: (date) => {
                  if (date) publishDates(periodForDate(date.toString(), mode));
                }
              }
            ),
            presets.length > 0 && /* @__PURE__ */ jsxs(ControlGroup, { label: "Period shortcuts", className: styles.shortcuts({ class: "gap-x-0" }), children: [
              shortcuts.quick.length > 0 && /* @__PURE__ */ jsx("span", { className: "me-[var(--reddb-spatial-gap-sm)] text-caption text-ink-muted", children: "Last" }),
              shortcuts.quick.map((shortcut) => /* @__PURE__ */ jsx(
                Tooltip,
                {
                  label: `${shortcut.code} \xB7 ${shortcut.label}`,
                  content: shortcut.label,
                  "aria-pressed": value === shortcut.key,
                  className: styles.quick(),
                  onClick: () => commit(shortcut.key),
                  children: shortcut.code
                },
                shortcut.key
              )),
              shortcuts.extra.length > 0 && /* @__PURE__ */ jsx(Button, { size: "sm", variant: "ghost", "aria-label": "More periods", "aria-expanded": more, onClick: () => setMore(!more), children: more ? "\u2212" : "+" })
            ] })
          ] }),
          more && shortcuts.extra.length > 0 && /* @__PURE__ */ jsxs("div", { role: "group", "aria-label": "More periods", className: styles.extras(), children: [
            /* @__PURE__ */ jsx("span", { className: "text-label", children: "More periods" }),
            shortcuts.extra.map((shortcut) => /* @__PURE__ */ jsx(Button, { size: "sm", variant: "ghost", className: styles.choice(), "aria-pressed": value === shortcut.key, onClick: () => commit(shortcut.key), children: shortcut.label }, shortcut.key))
          ] })
        ] })
      }
    ),
    value && /* @__PURE__ */ jsx(Button, { variant: "ghost", className: field.clear(), "aria-label": `Clear ${label}`, onClick: () => {
      document.getElementById(control.id)?.focus();
      onValueChange(null);
    }, children: /* @__PURE__ */ jsx(Icon, { icon: "x", size: "text" }) })
  ] }) }) });
}
var DashboardPeriodFilter_default = DashboardPeriodFilter;
export {
  DashboardPeriodFilter,
  DashboardPeriodFilter_default as default
};

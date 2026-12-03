"use client";
import { Fragment, jsx, jsxs } from "react/jsx-runtime";
import { useState } from "react";
import { parseDate } from "@internationalized/date";
import { Button, Calendar, ControlGroup, Dialog, Field, Icon, RangeCalendar, Stack, Tooltip } from "@reddb-io/design-system/base";
import { dialogClose, searchSelect } from "@reddb-io/design-system/base/recipes";
import { calendarModes, periodBoundsHeading, periodCalendarRange, periodShortcutGroups, periodForDate, periodPresets, periodSummary } from "../../src/dashboard-period.js";
function DashboardPeriodFilter(props) {
  const { label, value, presets = periodPresets, labels, placeholder = "Entire period", customLabel = "Choose dates\u2026", referenceDate, reportClock, onValueChange } = props;
  const [open, setOpen] = useState(false);
  const [mode, setMode] = useState("Range");
  const [shown, setShown] = useState();
  const [range, setRange] = useState({ start: void 0, end: void 0 });
  const field = searchSelect(), summary = periodSummary({ ...props, placeholder });
  const heading = mode === "Range" ? periodBoundsHeading(range.start?.toString(), range.end?.toString()) : void 0;
  function show() {
    const custom = periodCalendarRange(value, reportClock);
    const start = custom && parseDate(custom.start);
    setRange({ start, end: custom && parseDate(custom.end) });
    setShown(start ?? (referenceDate ? parseDate(referenceDate) : void 0));
    setMode("Range");
    setOpen(true);
  }
  function commit(next) {
    onValueChange(next);
    setOpen(false);
  }
  return /* @__PURE__ */ jsxs(Fragment, { children: [
    /* @__PURE__ */ jsx(Field, { label, children: (control) => /* @__PURE__ */ jsxs("div", { className: field.row(), children: [
      /* @__PURE__ */ jsxs(Button, { id: control.id, className: field.trigger(), "aria-label": `${summary}, ${label}`, "aria-haspopup": "dialog", "aria-expanded": open, onClick: show, children: [
        /* @__PURE__ */ jsx("span", { className: field.summary(), children: summary }),
        /* @__PURE__ */ jsx(Icon, { icon: "chevron-down", size: "text", className: field.chevron({ withClear: !!value }) })
      ] }),
      value && /* @__PURE__ */ jsx(Button, { variant: "ghost", className: field.clear(), "aria-label": `Clear ${label}`, onClick: () => {
        document.getElementById(control.id)?.focus();
        onValueChange(null);
      }, children: /* @__PURE__ */ jsx(Icon, { icon: "x", size: "text" }) })
    ] }) }),
    /* @__PURE__ */ jsx(Dialog, { title: customLabel, open, onOpenChange: setOpen, size: "sm", header: ({ close }) => /* @__PURE__ */ jsxs(Fragment, { children: [
      /* @__PURE__ */ jsx("div", { role: "status", "aria-atomic": "true", className: "text-heading tabular-nums pe-[var(--reddb-spatial-control-height-md)]", children: heading ?? customLabel }),
      /* @__PURE__ */ jsx(Button, { variant: "ghost", size: "sm", "aria-label": `Close ${customLabel}`, className: dialogClose(), onClick: close, children: "\xD7" })
    ] }), children: open && /* @__PURE__ */ jsxs(Stack, { gap: "md", className: "mt-[var(--reddb-spatial-gap-lg)]", children: [
      /* @__PURE__ */ jsx(ControlGroup, { label: "Calendar selection", children: calendarModes.map((item) => /* @__PURE__ */ jsx(Button, { size: "sm", variant: mode === item ? "primary" : "secondary", "aria-pressed": mode === item, onClick: () => setMode(item), children: item }, item)) }),
      mode === "Range" ? /* @__PURE__ */ jsx(
        RangeCalendar,
        {
          className: "w-full",
          dayClass: "w-full",
          label: customLabel,
          weekStartsOn: 1,
          preventDeselect: true,
          placeholder: shown,
          onPlaceholderChange: setShown,
          value: range,
          onValueChange: (next) => {
            setRange(next);
            if (next.start && next.end) commit({ start: next.start.toString(), end: next.end.toString() });
          }
        }
      ) : /* @__PURE__ */ jsx(
        Calendar,
        {
          className: "w-full",
          dayClass: "w-full",
          label: customLabel,
          weekStartsOn: 1,
          preventDeselect: true,
          placeholder: shown,
          onPlaceholderChange: setShown,
          onValueChange: (date) => {
            if (date) commit(periodForDate(date.toString(), mode));
          }
        }
      ),
      presets.length > 0 && /* @__PURE__ */ jsx(Stack, { gap: "sm", children: periodShortcutGroups(presets, labels).map((group) => /* @__PURE__ */ jsxs(ControlGroup, { label: group.label, className: "gap-x-0", children: [
        /* @__PURE__ */ jsx("span", { className: "me-[var(--reddb-spatial-gap-sm)] text-caption text-ink-muted", children: group.label }),
        group.shortcuts.map((shortcut) => /* @__PURE__ */ jsx(
          Tooltip,
          {
            label: `${shortcut.code} \xB7 ${shortcut.label}`,
            content: shortcut.label,
            "aria-pressed": value === shortcut.key,
            className: "aria-pressed:bg-state-selected aria-pressed:text-foreground",
            onClick: () => commit(shortcut.key),
            children: shortcut.code
          },
          shortcut.key
        ))
      ] }, group.label)) })
    ] }) })
  ] });
}
var DashboardPeriodFilter_default = DashboardPeriodFilter;
export {
  DashboardPeriodFilter,
  DashboardPeriodFilter_default as default
};

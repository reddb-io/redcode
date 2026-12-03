"use client";
import { jsx, jsxs } from "react/jsx-runtime";
import { useEffect, useRef, useState } from "react";
import { Field } from "./Field.js";
import { Button } from "./Button.js";
import { Input } from "./Input.js";
import { dateField } from "../../src/date-field.variants.js";
import { timeField } from "../../src/time-field.variants.js";
import { clockHour, readClockHour, stepClock, possibleDate, possibleTime, segmentDigits } from "../../src/core/date-segments.js";
import { afterFormReset } from "../../src/core/native-controls.js";
import { useValue } from "./state.js";
function SegmentField({ kind, hourCycle = 24, label, name, value, initialValue, onValueChange, help, error, required = false, disabled = false, id, className, segmentClass }) {
  const [current, setCurrent, resetCurrent] = useValue(value, initialValue, onValueChange);
  const parse = kind === "date" ? possibleDate : possibleTime, separator = kind === "date" ? "-" : ":";
  const segments = kind === "date" ? ["year", "month", "day"] : ["hour", "minute"];
  const initial = useRef(initialValue), [draft, setDraft] = useState(() => segments.map((_, index) => parse(current)?.[index + 1] ?? ""));
  const draftRef = useRef(draft), published = useRef(current), controls = useRef([]), controlled = useRef(value);
  controlled.current = value;
  useEffect(() => {
    if (current === published.current) return;
    const match = parse(current);
    const next = segments.map((_, index) => match?.[index + 1] ?? "");
    draftRef.current = next;
    setDraft(next);
    published.current = current;
  }, [current, kind]);
  useEffect(() => afterFormReset(controls.current[0]?.form, () => {
    const nextValue = controlled.current ?? initial.current, match = parse(nextValue), next = segments.map((_, index) => match?.[index + 1] ?? "");
    draftRef.current = next;
    setDraft(next);
    published.current = nextValue;
    if (controlled.current === void 0) resetCurrent(nextValue);
  }), [kind, resetCurrent]);
  const [lastPm, setLastPm] = useState(false);
  const pm = draft[0]?.length === 2 ? Number(draft[0]) >= 12 : lastPm;
  function edit(index, text) {
    const next = [...draftRef.current];
    next[index] = text;
    draftRef.current = next;
    setDraft(next);
    const candidate = next.join(separator), nextValue = parse(candidate) ? candidate : "";
    published.current = nextValue;
    if (nextValue !== current) setCurrent(nextValue);
  }
  const styles = kind === "date" ? dateField() : timeField();
  return /* @__PURE__ */ jsx(Field, { label, help, error, required, id, className: styles.root({ class: className }), children: (control) => /* @__PURE__ */ jsxs("div", { className: styles.segments(), ...kind === "date" ? { "data-date-field": "", "data-date-segments": "" } : { "data-time-field": "", "data-time-segments": "" }, children: [
    segments.map((segment, index) => /* @__PURE__ */ jsxs("span", { className: "contents", children: [
      index > 0 && /* @__PURE__ */ jsx("span", { className: styles.separator(), "aria-hidden": "true", children: separator }),
      /* @__PURE__ */ jsx(
        Input,
        {
          ...control,
          ref: (node) => {
            controls.current[index] = node;
          },
          id: index === 0 ? control.id : `${control.id}-${segment}`,
          type: "text",
          inputMode: "numeric",
          maxLength: segment === "year" ? 4 : 2,
          value: segment === "hour" ? clockHour(draft[index] ?? "", hourCycle) : draft[index],
          disabled,
          "aria-label": `${label}, ${segment}`,
          ...kind === "date" ? { "data-date-segment": segment } : { "data-time-segment": segment },
          className: kind === "date" && segment === "year" ? dateField().year({ class: segmentClass }) : styles.segment({ class: segmentClass }),
          onInput: (event) => {
            const text = segment === "hour" ? readClockHour(event.currentTarget.value, hourCycle, pm) : segmentDigits(event.currentTarget.value, segment);
            if (segment === "hour") setLastPm(pm);
            event.currentTarget.value = segment === "hour" ? clockHour(text, hourCycle) : text;
            edit(index, text);
            if (text.length === (segment === "year" ? 4 : 2)) controls.current[index + 1]?.focus();
          },
          onKeyDown: (event) => {
            if ((segment === "hour" || segment === "minute") && (event.key === "ArrowUp" || event.key === "ArrowDown")) {
              event.preventDefault();
              edit(index, stepClock(draftRef.current[index] ?? "", segment, event.key === "ArrowUp" ? 1 : -1));
              return;
            }
            const next = event.key === "ArrowLeft" ? index - 1 : event.key === "ArrowRight" ? index + 1 : -1;
            if (next >= 0 && next < segments.length) {
              event.preventDefault();
              controls.current[next]?.focus();
            }
          }
        }
      )
    ] }, segment)),
    kind === "time" && hourCycle === 12 && /* @__PURE__ */ jsx(
      Button,
      {
        size: "sm",
        variant: "ghost",
        disabled,
        "aria-label": `${label}, ${pm ? "PM" : "AM"}`,
        onClick: () => {
          setLastPm(!pm);
          if (draft[0]?.length === 2) edit(0, stepClock(draft[0], "hour", 12));
        },
        children: pm ? "PM" : "AM"
      }
    ),
    name && parse(draft.join(separator)) && parse(current) && !disabled && /* @__PURE__ */ jsx("input", { type: "hidden", name, value: current })
  ] }) });
}
export {
  SegmentField
};

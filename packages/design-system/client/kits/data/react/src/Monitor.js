"use client";
import { Fragment, jsx, jsxs } from "react/jsx-runtime";
import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react";
import { Button, Icon, useControllableValue } from "@reddb-io/design-system/base";
import { fitLegend } from "../../src/internal/fit-legend.js";
import { monitorStyles } from "../../src/monitor.variants.js";
import { monitorAge, monitorFrame, monitorGeometry, monitorIndex, monitorRead, monitorTime } from "../../src/core/monitor.js";
import { formatChartNumber } from "../../src/chart.js";
import { useChartLoading, useChartEngine, useElementBox } from "./chart-state.js";
import { useVizSync, useVizSyncSnapshot } from "./viz-sync-context.js";
const load = () => import("./TimeSeriesPlot.js");
function Monitor(props) {
  const {
    monitor,
    label = "Trend",
    data,
    series = 1,
    format = formatChartNumber,
    formatX = monitorTime,
    valueDomain,
    height,
    strokeWidth = 1.5,
    loading = "lazy",
    className,
    activeX,
    onActiveXChange
  } = props;
  const figure = useRef(null);
  const legend = useRef(null);
  const plot = useRef(null);
  const width = useElementBox(plot)?.width ?? 300;
  const Engine = useChartEngine(useChartLoading(figure, loading), load);
  const sync = useVizSync();
  const snapshot = useVizSyncSnapshot(sync);
  useEffect(() => () => {
    sync?.setHoverX(null, label);
  }, [sync, label]);
  const [local, setLocal] = useControllableValue(activeX == null ? activeX : +activeX, null, onActiveXChange);
  const active = sync && activeX === void 0 ? snapshot.hoverX : local;
  function change(value) {
    setLocal(value);
    sync?.setHoverX(value, label);
  }
  const [paused, pause] = useState(false);
  const [frozen, freeze] = useState();
  const [now, setNow] = useState(0);
  const latest = useMemo(() => monitorFrame(data, monitor, label, series, props.palette, props.color), [data, monitor, label, series, props.palette, props.color]);
  const frame = frozen ?? latest;
  const h = typeof height === "number" ? height : monitor.view === "sparkline" ? 72 : monitor.view === "inspector" ? 120 : 220;
  useLayoutEffect(() => {
    if (legend.current) return fitLegend(legend.current, monitor.legendOverflow).destroy;
  }, [monitor.legendOverflow, !!frame.samples.length]);
  const g = useMemo(() => monitorGeometry(frame, monitor, width, h, valueDomain), [frame, monitor, width, h, valueDomain]);
  const i = monitorIndex(frame.samples, active);
  const stamp = frame.samples[i] ?? 0;
  const rows = monitorRead(frame, stamp, format);
  const count = g.placement === "off" ? "" : (frame.counts.get(stamp) ?? "\u2014") + " " + (monitor.countLabel ?? "units");
  const time = formatX(new Date(stamp));
  const text = [time, count, ...g.placement === "only" ? [] : rows.map((r) => r.label + " " + r.value + " " + (monitor.unit ?? ""))].filter(Boolean).join(", ");
  const s = monitorStyles({ axes: !g.card, overflow: monitor.legendOverflow ?? "scroll" });
  const pos = (stamp - g.domain[0]) / (g.domain[1] - g.domain[0]) * 100;
  function select(value) {
    if (value !== null && !frozen) freeze(frame);
    if (value === null && !paused) freeze(void 0);
    change(value);
  }
  function pointer(event) {
    const rect = event.currentTarget.getBoundingClientRect();
    const x = g.domain[0] + (event.clientX - rect.left) / rect.width * (g.domain[1] - g.domain[0]);
    select(frame.samples[monitorIndex(frame.samples, x)] ?? null);
  }
  useEffect(() => {
    if (!monitor.showPause) pause(false);
    if (!paused && active === null) freeze(void 0);
  }, [paused, active, monitor.showPause]);
  useEffect(() => {
    if (!monitor.showAge || monitor.now !== void 0) return;
    setNow(Date.now());
    const timer = setInterval(() => setNow(Date.now()), 1e3);
    return () => clearInterval(timer);
  }, [monitor.showAge, monitor.now]);
  return /* @__PURE__ */ jsxs("figure", { ref: figure, "data-monitor": monitor.view, "data-chart-kind": "time-series", "aria-label": label, className: s.root({ class: className }), children: [
    /* @__PURE__ */ jsxs("figcaption", { className: s.header(), children: [
      /* @__PURE__ */ jsxs("span", { "data-monitor-title": true, className: s.title(), title: label, children: [
        monitor.titleIcon && /* @__PURE__ */ jsx(Icon, { icon: monitor.titleIcon, size: "text" }),
        /* @__PURE__ */ jsx("span", { className: s.titleText(), children: label })
      ] }),
      !!frame.samples.length && /* @__PURE__ */ jsxs(
        "span",
        {
          ref: legend,
          className: s.legend(),
          "data-monitor-legend": monitor.legendOverflow ?? "scroll",
          role: "region",
          "aria-label": text,
          title: text,
          tabIndex: monitor.legendOverflow === "truncate" ? void 0 : 0,
          children: [
            count && /* @__PURE__ */ jsx("span", { className: s.reading(), title: count, children: monitor.countIcon ? /* @__PURE__ */ jsxs(Fragment, { children: [
              /* @__PURE__ */ jsx(Icon, { icon: monitor.countIcon, size: "text" }),
              frame.counts.get(stamp) ?? "\u2014"
            ] }) : /* @__PURE__ */ jsx("span", { className: s.name(), children: count }) }),
            g.placement !== "only" && /* @__PURE__ */ jsxs(Fragment, { children: [
              rows.map((row) => {
                const icon = monitor.icons?.[row.id];
                return /* @__PURE__ */ jsxs(
                  "span",
                  {
                    "data-chart-reading": row.id,
                    className: s.reading(),
                    style: { color: row.paint },
                    title: row.label + " " + row.value + " " + (monitor.unit ?? ""),
                    children: [
                      icon ? /* @__PURE__ */ jsx(Icon, { icon, size: "text" }) : /* @__PURE__ */ jsx("span", { className: s.name(), children: row.label }),
                      /* @__PURE__ */ jsxs("span", { className: s.name(), children: [
                        row.value,
                        g.card && rows.length <= 2 && monitor.unit ? " " + monitor.unit : ""
                      ] })
                    ]
                  },
                  row.id
                );
              }),
              g.card && rows.length > 2 && monitor.unit && /* @__PURE__ */ jsx("span", { className: s.name(), children: monitor.unit })
            ] }),
            /* @__PURE__ */ jsx("span", { "data-more": true, "aria-hidden": "true", className: s.more(), children: "\u2026" })
          ]
        }
      )
    ] }),
    !frame.samples.length ? /* @__PURE__ */ jsx("span", { className: s.footer(), children: "No samples" }) : /* @__PURE__ */ jsxs(Fragment, { children: [
      !g.card && /* @__PURE__ */ jsx("div", { className: s.footer(), children: g.placement === "only" ? monitor.countLabel : monitor.unit }),
      /* @__PURE__ */ jsxs("div", { ref: plot, className: s.plot(), style: { height: g.total }, children: [
        !g.card && g.placement !== "only" && /* @__PURE__ */ jsx("div", { "aria-hidden": "true", className: s.axis(), children: g.ticks.map((tick) => /* @__PURE__ */ jsx("div", { className: s.line(), style: { top: (1 - tick.fraction) * h }, children: /* @__PURE__ */ jsx("span", { className: s.label(), children: tick.value }) }, tick.fraction)) }),
        g.separate && /* @__PURE__ */ jsx("span", { className: s.lane(), style: { bottom: g.lane }, children: monitor.countLabel }),
        !!g.columns.length && /* @__PURE__ */ jsx("svg", { className: s.matrix(), "aria-hidden": "true", width: "100%", height: g.lane || h, children: g.columns.map((column, j) => /* @__PURE__ */ jsx(
          "path",
          {
            d: column.path,
            "data-devices": column.count,
            transform: "translate(" + column.x + "," + (g.lane || h) + ")",
            fillOpacity: active !== null && column.sample === i ? 1 : g.placement === "overlay" ? 0.23 : 0.62
          },
          j
        )) }),
        Engine && g.placement !== "only" && /* @__PURE__ */ jsx(
          Engine,
          {
            data: frame.datasets.flatMap((d) => d.data),
            datasets: frame.datasets,
            variant: "line",
            curve: "linear",
            presentation: "minimal",
            format,
            strokeWidth,
            baseline: void 0,
            domain: g.domain,
            samples: frame.samples,
            valueDomain: g.y,
            barDomain: g.y,
            width,
            height: h,
            padding: { top: 0, left: 0, right: 0, bottom: 0 }
          }
        ),
        /* @__PURE__ */ jsx(
          "input",
          {
            type: "range",
            className: s.control(),
            "data-chart-explorer": true,
            min: 0,
            max: frame.samples.length - 1,
            value: i,
            "aria-label": "Explore " + label,
            "aria-valuetext": text,
            onPointerMove: pointer,
            onPointerDown: pointer,
            onChange: (e) => select(frame.samples[e.currentTarget.valueAsNumber] ?? null),
            onPointerLeave: (e) => {
              if (e.pointerType === "mouse") select(null);
            },
            onKeyDown: (e) => {
              if (e.key === "Escape") select(null);
            },
            onBlur: () => select(null)
          }
        ),
        active !== null && /* @__PURE__ */ jsx("span", { "aria-hidden": "true", className: s.cursor(), style: { left: pos + "%" } })
      ] }),
      !g.card && /* @__PURE__ */ jsx("div", { className: s.times(), children: [0, 0.25, 0.5, 0.75, 1].map((f) => /* @__PURE__ */ jsx("span", { children: formatX(new Date(g.domain[0] + (g.domain[1] - g.domain[0]) * f)) }, f)) }),
      (monitor.showTime || monitor.showAge || monitor.showPause) && /* @__PURE__ */ jsxs("footer", { className: s.footer(), children: [
        monitor.showTime && /* @__PURE__ */ jsx("span", { "data-clock": true, children: time }),
        monitor.showAge && /* @__PURE__ */ jsxs("span", { "data-age": true, children: [
          monitorAge(monitor.now ?? now, stamp),
          "s ago"
        ] }),
        monitor.showPause && /* @__PURE__ */ jsx(Button, { size: "sm", variant: "ghost", className: "ms-auto", onClick: () => {
          pause(!paused);
          freeze(!paused ? frame : void 0);
          change(null);
        }, children: (monitor.pauseLabels ?? ["Pause", "Resume"])[paused ? 1 : 0] })
      ] })
    ] })
  ] });
}
export {
  Monitor
};

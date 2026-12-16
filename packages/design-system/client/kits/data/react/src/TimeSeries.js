"use client";
import { Fragment, jsx, jsxs } from "react/jsx-runtime";
import { Monitor } from "./Monitor.js";
import { Skeleton } from "@reddb-io/design-system/base";
import { tokenColor } from "@reddb-io/design-system/base/recipes";
import {
  Fragment as Fragment2,
  useEffect,
  useMemo,
  useState,
  useRef
} from "react";
import { useControllableValue } from "@reddb-io/design-system/base";
import { quietControl } from "@reddb-io/design-system/base";
import {
  timeSeriesPadding,
  formatTimeSample,
  nearestTimeIndex,
  timeSeriesBars,
  timeSeriesDatasets,
  timeSeriesDomain,
  timeSeriesSamples,
  timeSeriesValueDomain
} from "../../src/time-series.js";
import {
  formatChartNumber
} from "../../src/chart.js";
import { timeBrushResult, chartTimeRange, inTimeRange, chartTimeIndex, chartCursor } from "../../src/core/chart-time.js";
import { chartSurface, chartReadout, chartRows, chartHeightStyle, chartAdaptiveHeight } from "../../src/chart-layout.variants.js";
import { chartFigure } from "../../src/chart.variants.js";
import {
  useChartEngine,
  useChartLoading,
  useChartRhythm,
  useElementBox
} from "./chart-state.js";
import { ChartHoverTooltip } from "./ChartHoverTooltip.js";
import { useVizSync, useVizSyncSnapshot } from "./viz-sync-context.js";
import {
  buildComparisonPath,
  blurTimeExplorer,
  computeDirectLabels,
  computePlotBox,
  findComparisonValue,
  timeSeriesAnnouncement,
  timeSeriesReadings,
  projectXToPlot,
  projectYToPlot,
  toneStroke
} from "../../src/core/timeseries-overlays.js";
let pending;
const importPlot = () => import("./TimeSeriesPlot.js");
const loadPlot = () => pending ??= importPlot();
function TimeSeries(props) {
  const {
    label = "Time series",
    variant = "line",
    curve = "smooth",
    presentation = "full",
    layout = "roomy",
    readout = "auto",
    hiddenSeries = [],
    format = (value) => formatChartNumber(value),
    strokeWidth = 2,
    series = 1,
    loading = "lazy",
    directLabels = false,
    className = ""
  } = props;
  const defaults = { label, variant, curve, presentation, layout, readout, hiddenSeries, format, strokeWidth, series, loading, directLabels, className };
  return props.monitor ? /* @__PURE__ */ jsx(Monitor, { ...props, ...defaults, monitor: props.monitor }) : /* @__PURE__ */ jsx(StandardTimeSeries, { ...props, ...defaults, controlledHidden: props.hiddenSeries });
}
function StandardTimeSeries(props) {
  const {
    data,
    timeRange,
    activeX: suppliedActiveX,
    onActiveXChange,
    onSelect,
    onBrushChange,
    label,
    variant,
    curve,
    presentation,
    layout,
    readout,
    size,
    hiddenSeries: initialHiddenSeries,
    format,
    formatX,
    valueDomain,
    interactive,
    strokeWidth,
    series,
    color,
    palette,
    width,
    height,
    loading,
    referenceLines,
    thresholdBands,
    annotations,
    comparisonData,
    directLabels,
    brushable,
    pinnable,
    className
  } = props;
  const sync = useVizSync();
  const syncSnap = useVizSyncSnapshot(sync);
  useEffect(() => () => {
    sync?.setHoverX(null, label);
  }, [sync, label]);
  const figure = useRef(null), probe = useRef(null), plot = useRef(null), plotBox = useElementBox(plot), box = useElementBox(figure), rhythm = useChartRhythm(probe), wanted = useChartLoading(figure, loading), chart = { Engine: useChartEngine(wanted, loadPlot) };
  const [activeX, setActiveX] = useControllableValue(suppliedActiveX == null ? suppliedActiveX : +suppliedActiveX, null, onActiveXChange);
  const [keyboard, setKeyboard] = useState(false);
  const [hoverPos, setHoverPos] = useState(null);
  const [localBrush, setLocalBrush] = useState(null);
  const [localPinned, setLocalPinned] = useState(null);
  const [brushDrag, setBrushDrag] = useState(null);
  const canBrush = brushable ?? Boolean(sync);
  const canPin = pinnable ?? Boolean(sync);
  const effectiveActiveX = sync && props.activeX === void 0 ? syncSnap.hoverX : activeX;
  const effectivePinned = sync ? syncSnap.pinnedPoint : localPinned;
  const effectiveTimeRange = timeRange ?? (sync ? syncSnap.brushRange : localBrush) ?? void 0;
  const [hiddenSeries, setHiddenSeries] = useControllableValue(
    props.controlledHidden,
    initialHiddenSeries,
    props.onHiddenSeriesChange
  );
  const FALLBACK_WIDTH = 640;
  const datasets = useMemo(() => timeSeriesDatasets(data, label, series, palette), [data, label, series, palette]);
  const explores = interactive ?? (data.length > 0 && "data" in data[0]);
  const legacyRows = explores ? 6 : 10;
  const ROWS = chartRows(layout, legacyRows, size);
  const visible = datasets.filter(
    (dataset) => !hiddenSeries.includes(dataset.id)
  );
  const points = datasets.flatMap((dataset) => dataset.data);
  const viewport = chartTimeRange(effectiveTimeRange);
  const allSamples = timeSeriesSamples(datasets);
  const samples = viewport ? allSamples.filter((sample2) => inTimeRange(sample2, viewport)) : allSamples;
  const bars = timeSeriesBars(datasets);
  const domain = (() => {
    const domain2 = viewport ?? timeSeriesDomain(allSamples);
    if (viewport || variant !== "bar") return domain2;
    let low = Infinity, high = -Infinity;
    for (const series2 of bars)
      for (const bar of series2.data) {
        low = Math.min(low, bar.x);
        high = Math.max(high, bar.x1);
      }
    return Number.isFinite(low) ? [low, high] : domain2;
  })();
  const fixedValues = timeSeriesValueDomain(valueDomain, variant !== "line");
  const barDomain = (() => {
    let low = 0, high = 0;
    for (const series2 of bars)
      for (const bar of series2.data) {
        low = Math.min(low, bar.y, bar.y1);
        high = Math.max(high, bar.y, bar.y1);
      }
    return [low, high === low ? low + 1 : high];
  })();
  const index = chartTimeIndex(samples, effectiveActiveX, (sample2) => +sample2);
  const sample = samples[index];
  const sampleLabel = sample === void 0 ? "No samples" : (formatX ?? formatTimeSample)(sample);
  const visiblePin = effectivePinned && inTimeRange(effectivePinned.x, domain) ? effectivePinned : null;
  const readings = timeSeriesReadings(visible, sample, visiblePin, format);
  const announcement = timeSeriesAnnouncement(sampleLabel, readings);
  function toggle(id) {
    setHiddenSeries(
      hiddenSeries.includes(id) ? hiddenSeries.filter((value) => value !== id) : [...hiddenSeries, id]
    );
  }
  function pointerDomainX(event) {
    const rect = event.currentTarget.getBoundingClientRect();
    const px = event.clientX - rect.left;
    const py = event.clientY - rect.top;
    const fraction = Math.max(
      0,
      Math.min(
        1,
        (px - padding.left) / Math.max(1, drawingWidth - padding.left - padding.right)
      )
    );
    const domX = domain[0] + fraction * (domain[1] - domain[0]);
    const nearestIdx = nearestTimeIndex(samples, domX);
    return { px, py, domX, nearestIdx };
  }
  function explorePointer(event, commit = false) {
    if (event.isPrimary === false || commit && event.button !== 0) return;
    if (brushDrag && brushDrag.pointerId !== event.pointerId) return;
    if (samples.length === 0) return;
    setKeyboard(false);
    const { px, py, domX, nearestIdx } = pointerDomainX(event);
    setHoverPos({ x: px, y: py, localIndex: nearestIdx });
    if (brushDrag) {
      setBrushDrag({ ...brushDrag, currentPx: px });
      return;
    }
    const value = +samples[nearestIdx];
    if (commit && canBrush) {
      setBrushDrag({ pointerId: event.pointerId, startPx: px, currentPx: px, startX: domX });
    }
    if (explores || sync) {
      setActiveX(value);
      sync?.setHoverX(value, label);
    }
    if (commit && !canBrush) activateSample(nearestIdx);
  }
  function activateSample(index2) {
    const value = +samples[index2];
    onSelect?.(value);
    if (!canPin) return;
    const primary = visible[0];
    const y = primary?.samples.get(value);
    if (y !== void 0) {
      const pin = { x: value, y, label: (formatX ?? formatTimeSample)(samples[index2]), seriesId: primary?.id };
      if (sync) sync.togglePinnedPoint(pin);
      else setLocalPinned((prev) => prev && Math.abs(prev.x - value) < 1e-6 ? null : pin);
    }
  }
  function finishBrush(event) {
    if (!brushDrag || brushDrag.pointerId !== event.pointerId) return;
    const drag = brushDrag;
    setBrushDrag(null);
    if (!samples.length) return;
    const { px, domX } = pointerDomainX(event);
    const next = timeBrushResult(drag, px, domX);
    if (next === "click") {
      activateSample(nearestTimeIndex(samples, drag.startX));
    } else if (next) {
      if (sync) sync.setBrushRange(next);
      else setLocalBrush(next);
      onBrushChange?.(next);
    }
  }
  function clearZoom() {
    if (sync) sync.setBrushRange(null);
    else setLocalBrush(null);
    onBrushChange?.(null);
  }
  function exploreKey(event) {
    if (!explores || samples.length === 0) return;
    if (event.key === "Escape") {
      setBrushDrag(null);
      setHoverPos(null);
      setActiveX(null);
      sync?.setHoverX(null, label);
      return;
    }
    if ((canPin || onSelect) && (event.key === "Enter" || event.key === " ")) {
      event.preventDefault();
      if (event.repeat || brushDrag) return;
      setKeyboard(true);
      activateSample(index);
      return;
    }
    const next = event.key === "Home" ? 0 : event.key === "End" ? samples.length - 1 : ["ArrowRight", "ArrowUp"].includes(event.key) ? index + 1 : ["ArrowLeft", "ArrowDown"].includes(event.key) ? index - 1 : void 0;
    if (next === void 0) return;
    event.preventDefault();
    setKeyboard(true);
    const val = +samples[Math.max(0, Math.min(samples.length - 1, next))];
    setActiveX(val);
    sync?.setHoverX(val, label);
  }
  const drawingWidth = width ?? (box && box.width > 0 ? Math.floor(box.width) : FALLBACK_WIDTH);
  const drawingHeight = Math.max(1, plotBox?.height ? Math.floor(plotBox.height) : typeof height === "number" ? height : Math.round(rhythm.row * ROWS));
  const baseline = variant !== "line" ? 0 : void 0;
  const extremes = (() => {
    let low = baseline ?? Infinity;
    let high = baseline ?? -Infinity;
    for (const point of points) {
      if (!Number.isFinite(point.y)) continue;
      low = Math.min(low, point.y);
      high = Math.max(high, point.y);
    }
    return Number.isFinite(low) ? [low, high] : [];
  })();
  const padding = timeSeriesPadding(samples, domain, (fixedValues ?? (variant === "bar" || variant === "stacked-area" ? barDomain : extremes)).map((value) => format(value)), formatX, rhythm.inset, presentation === "minimal");
  const plotBoxRect = computePlotBox(drawingWidth, drawingHeight, padding);
  const yDomainSrc = fixedValues ?? (variant === "bar" || variant === "stacked-area" ? barDomain : extremes);
  const yDomainMin = yDomainSrc[0] ?? 0;
  const yDomainMax = yDomainSrc[1] ?? yDomainMin + 1;
  const yDomainResolved = { min: yDomainMin, max: yDomainMax === yDomainMin ? yDomainMin + 1 : yDomainMax };
  const comparisonPath = buildComparisonPath(comparisonData, domain, yDomainResolved, plotBoxRect);
  const directLabelItems = directLabels ? computeDirectLabels(visible, yDomainResolved, plotBoxRect, format) : [];
  const pinnedLineX = visiblePin ? projectXToPlot(visiblePin.x, domain, plotBoxRect) : null;
  const hasOverlays = Boolean(
    thresholdBands?.length || referenceLines?.length || annotations?.length || comparisonPath || directLabelItems.length || pinnedLineX !== null || brushDrag !== null
  );
  const hoverTooltip = hoverPos && samples.length > 0 ? (() => {
    const activeSample = explores || sync ? sample : samples[hoverPos.localIndex];
    if (activeSample === void 0) return null;
    const sampleX = +activeSample;
    const items = activeSample === sample ? [...readings] : timeSeriesReadings(visible, activeSample, visiblePin, format);
    const compVal = findComparisonValue(comparisonData, sampleX);
    if (compVal !== void 0) {
      const primaryVal = visible[0]?.samples.get(sampleX);
      const diffPct = primaryVal !== void 0 && Math.abs(compVal) > 1e-9 ? (primaryVal - compVal) / Math.abs(compVal) * 100 : null;
      items.push({
        id: "__comparison",
        label: "Previous period",
        value: format(compVal),
        detail: diffPct !== null ? `${diffPct > 0 ? "+" : ""}${diffPct.toFixed(1)}%` : void 0,
        color: "var(--reddb-color-ink-muted)"
      });
    }
    return {
      x: hoverPos.x,
      y: hoverPos.y,
      containerWidth: drawingWidth,
      containerHeight: drawingHeight,
      title: (formatX ?? formatTimeSample)(activeSample),
      subtitle: visiblePin ? `Compare vs ${visiblePin.label}` : void 0,
      items
    };
  })() : null;
  return /* @__PURE__ */ jsx(Fragment, { children: /* @__PURE__ */ jsxs(
    "figure",
    {
      ref: figure,
      "data-ds-chart": true,
      "aria-busy": !chart.Engine || void 0,
      "data-chart-loaded": chart.Engine ? "" : void 0,
      "data-chart-kind": "time-series",
      "data-chart-variant": variant,
      "data-chart-inspecting": chartCursor(effectiveActiveX, domain) !== void 0 ? "" : void 0,
      "data-chart-presentation": presentation,
      "data-chart-layout": layout,
      "data-chart-readout": readout,
      "data-chart-series": series,
      "data-chart-width": width === void 0 ? "fluid" : "fixed",
      role: explores ? "group" : "img",
      "aria-label": label,
      style: { "--color-primary": tokenColor(color, `var(--reddb-color-series-${series})`) },
      className: chartFigure({
        series,
        fluid: width === void 0,
        class: `w-full overflow-hidden rounded-lg ${chartSurface({ fill: height === "fill" })} ${className}`
      }),
      children: [
        /* @__PURE__ */ jsx(
          "span",
          {
            ref: probe,
            "data-chart-rhythm-probe": true,
            "aria-hidden": "true",
            className: "pointer-events-none invisible absolute start-0 top-0 h-[var(--reddb-spatial-control-height-md)] w-[var(--reddb-spatial-inset-sm)]"
          }
        ),
        /* @__PURE__ */ jsxs(
          "div",
          {
            "data-chart-explorer": true,
            "data-chart-source": sync && explores ? label : void 0,
            ref: plot,
            style: { height: chartHeightStyle(layout, legacyRows, size, height) },
            role: explores ? "slider" : void 0,
            tabIndex: explores && samples.length > 0 ? 0 : void 0,
            "aria-label": explores ? `Explore ${label}` : void 0,
            "aria-orientation": explores ? "horizontal" : void 0,
            "aria-valuemin": explores ? 0 : void 0,
            "aria-valuemax": explores ? Math.max(0, samples.length - 1) : void 0,
            "aria-valuenow": explores ? index : void 0,
            "aria-valuetext": explores ? announcement : void 0,
            className: `relative min-h-0 shrink-0 select-none focus-visible:outline-2 focus-visible:-outline-offset-2 focus-visible:outline-focus ${canBrush ? "cursor-crosshair" : ""} ${height === "fill" ? "flex-1" : chartAdaptiveHeight(layout, legacyRows, size, height)}`,
            onPointerMove: (event) => explorePointer(event),
            onPointerDown: (event) => explorePointer(event, true),
            onPointerUp: finishBrush,
            onPointerCancel: () => {
              setHoverPos(null);
              setBrushDrag(null);
              sync?.setHoverX(null, label);
            },
            onDoubleClick: () => clearZoom(),
            onPointerLeave: () => {
              setHoverPos(null);
              setBrushDrag(null);
              sync?.setHoverX(null, label);
            },
            onKeyDown: exploreKey,
            onBlur: (event) => {
              setKeyboard(false);
              setHoverPos(null);
              setBrushDrag(null);
              blurTimeExplorer(event, sync, label);
            },
            children: [
              chart.Engine ? (() => {
                const Engine = chart.Engine;
                return /* @__PURE__ */ jsx(Fragment, { children: /* @__PURE__ */ jsx(
                  Engine,
                  {
                    strokeWidth,
                    data: points,
                    datasets: visible,
                    variant,
                    curve,
                    presentation,
                    format,
                    formatX,
                    baseline,
                    domain,
                    samples,
                    valueDomain: fixedValues,
                    barDomain,
                    cursor: explores || sync ? chartCursor(effectiveActiveX, domain) : hoverPos && samples[hoverPos.localIndex] !== void 0 ? chartCursor(+samples[hoverPos.localIndex], domain) : void 0,
                    width: drawingWidth,
                    height: drawingHeight,
                    padding
                  }
                ) });
              })() : /* @__PURE__ */ jsx(Fragment, { children: /* @__PURE__ */ jsx(
                "div",
                {
                  "data-chart-placeholder": true,
                  "aria-hidden": "true",
                  className: "h-full w-full",
                  children: /* @__PURE__ */ jsx(Skeleton, { shape: variant === "bar" ? "column" : variant === "line" ? "line" : "area", className: "h-full max-w-none" })
                }
              ) }),
              hasOverlays && /* @__PURE__ */ jsxs(
                "svg",
                {
                  "data-chart-overlays": "",
                  "aria-hidden": "true",
                  width: drawingWidth,
                  height: drawingHeight,
                  viewBox: `0 0 ${drawingWidth} ${drawingHeight}`,
                  className: "pointer-events-none absolute inset-0 h-full w-full overflow-visible",
                  children: [
                    thresholdBands?.map((band) => {
                      const yTop = projectYToPlot(Math.max(band.from, band.to), yDomainResolved, plotBoxRect);
                      const yBot = projectYToPlot(Math.min(band.from, band.to), yDomainResolved, plotBoxRect);
                      return /* @__PURE__ */ jsxs("g", { children: [
                        /* @__PURE__ */ jsx(
                          "rect",
                          {
                            x: plotBoxRect.left,
                            y: Math.max(plotBoxRect.top, yTop),
                            width: plotBoxRect.width,
                            height: Math.max(0, Math.min(plotBoxRect.bottom, yBot) - Math.max(plotBoxRect.top, yTop)),
                            fill: toneStroke(band.tone),
                            fillOpacity: 0.11
                          }
                        ),
                        band.label && /* @__PURE__ */ jsx(
                          "text",
                          {
                            x: plotBoxRect.right - 6,
                            y: Math.max(plotBoxRect.top + 11, yTop + 12),
                            textAnchor: "end",
                            fill: toneStroke(band.tone),
                            className: "font-code text-caption font-medium",
                            children: band.label
                          }
                        )
                      ] }, band.id);
                    }),
                    comparisonPath && /* @__PURE__ */ jsx(
                      "path",
                      {
                        "data-chart-comparison-line": "",
                        d: comparisonPath,
                        fill: "none",
                        stroke: "var(--reddb-color-ink-muted)",
                        strokeWidth: 1.5,
                        strokeDasharray: "4 4",
                        strokeOpacity: 0.65
                      }
                    ),
                    referenceLines?.map((line) => {
                      const y = projectYToPlot(line.value, yDomainResolved, plotBoxRect);
                      if (y < plotBoxRect.top - 4 || y > plotBoxRect.bottom + 4) return null;
                      return /* @__PURE__ */ jsxs("g", { children: [
                        /* @__PURE__ */ jsx(
                          "line",
                          {
                            x1: plotBoxRect.left,
                            x2: plotBoxRect.right,
                            y1: y,
                            y2: y,
                            stroke: toneStroke(line.tone),
                            strokeWidth: 1.25,
                            strokeDasharray: line.dashed === false ? void 0 : "5 4",
                            strokeOpacity: 0.85
                          }
                        ),
                        /* @__PURE__ */ jsx(
                          "text",
                          {
                            x: plotBoxRect.left + 6,
                            y: Math.max(plotBoxRect.top + 10, y - 4),
                            fill: toneStroke(line.tone),
                            className: "font-code text-caption font-medium",
                            children: line.label
                          }
                        )
                      ] }, line.id);
                    }),
                    annotations?.map((note) => {
                      if (note.x < domain[0] || note.x > domain[1]) return null;
                      const ax = projectXToPlot(note.x, domain, plotBoxRect);
                      return /* @__PURE__ */ jsxs("g", { children: [
                        /* @__PURE__ */ jsx(
                          "line",
                          {
                            x1: ax,
                            x2: ax,
                            y1: plotBoxRect.top,
                            y2: plotBoxRect.bottom,
                            stroke: toneStroke(note.tone),
                            strokeWidth: 1,
                            strokeDasharray: "2 3",
                            strokeOpacity: 0.8
                          }
                        ),
                        /* @__PURE__ */ jsx("circle", { cx: ax, cy: plotBoxRect.top + 4, r: 3, fill: toneStroke(note.tone) }),
                        /* @__PURE__ */ jsx(
                          "text",
                          {
                            x: ax + 5,
                            y: plotBoxRect.top + 12,
                            fill: toneStroke(note.tone),
                            className: "font-code text-caption font-medium",
                            children: note.label
                          }
                        )
                      ] }, note.id);
                    }),
                    pinnedLineX !== null && /* @__PURE__ */ jsxs("g", { children: [
                      /* @__PURE__ */ jsx(
                        "line",
                        {
                          "data-chart-pin-line": "",
                          x1: pinnedLineX,
                          x2: pinnedLineX,
                          y1: plotBoxRect.top,
                          y2: plotBoxRect.bottom,
                          stroke: "var(--reddb-color-primary)",
                          strokeWidth: 1.5,
                          strokeDasharray: "3 2"
                        }
                      ),
                      /* @__PURE__ */ jsx(
                        "rect",
                        {
                          x: pinnedLineX - 8,
                          y: plotBoxRect.top,
                          width: 16,
                          height: 14,
                          rx: 3,
                          fill: "var(--reddb-color-primary)"
                        }
                      ),
                      /* @__PURE__ */ jsx(
                        "text",
                        {
                          x: pinnedLineX,
                          y: plotBoxRect.top + 10,
                          textAnchor: "middle",
                          fill: "var(--reddb-color-on-primary)",
                          className: "font-code text-caption font-bold",
                          children: "A"
                        }
                      )
                    ] }),
                    brushDrag && /* @__PURE__ */ jsx(
                      "rect",
                      {
                        "data-chart-brush": "",
                        x: Math.min(brushDrag.startPx, brushDrag.currentPx),
                        y: plotBoxRect.top,
                        width: Math.abs(brushDrag.currentPx - brushDrag.startPx),
                        height: plotBoxRect.height,
                        fill: "var(--reddb-color-primary)",
                        fillOpacity: 0.16,
                        stroke: "var(--reddb-color-primary)",
                        strokeWidth: 1
                      }
                    ),
                    directLabelItems.map((item) => /* @__PURE__ */ jsxs(
                      "text",
                      {
                        x: item.x,
                        y: item.y,
                        textAnchor: "end",
                        dominantBaseline: "middle",
                        fill: item.color,
                        stroke: "var(--reddb-color-background)",
                        strokeWidth: 3,
                        paintOrder: "stroke",
                        className: "font-code text-caption font-medium numeric",
                        children: [
                          item.label,
                          " ",
                          item.valueText
                        ]
                      },
                      item.id
                    ))
                  ]
                }
              ),
              /* @__PURE__ */ jsx(ChartHoverTooltip, { payload: hoverTooltip })
            ]
          }
        ),
        explores ? /* @__PURE__ */ jsxs(Fragment, { children: [
          /* @__PURE__ */ jsx(
            "div",
            {
              "data-chart-legend": true,
              "aria-label": `${label} series`,
              className: "flex flex-wrap gap-[var(--reddb-spatial-gap-sm)]",
              children: datasets.map((dataset, index2) => {
                return /* @__PURE__ */ jsx(Fragment2, { children: /* @__PURE__ */ jsxs(
                  "button",
                  {
                    type: "button",
                    "aria-pressed": !hiddenSeries.includes(dataset.id),
                    "data-chart-legend-item": dataset.id,
                    className: quietControl({
                      ink: "foreground",
                      class: "inline-flex min-h-[var(--reddb-spatial-control-height-sm)] min-w-[var(--reddb-spatial-target-min)] max-w-full items-center justify-center gap-[var(--reddb-spatial-gap-sm)] rounded-md px-[var(--reddb-spatial-gap-sm)] aria-[pressed=false]:text-ink-muted"
                    }),
                    onPointerEnter: () => sync?.setFocusedSeries(dataset.id),
                    onPointerLeave: () => sync?.setFocusedSeries(null),
                    onFocus: () => sync?.setFocusedSeries(dataset.id),
                    onBlur: () => sync?.setFocusedSeries(null),
                    onClick: () => toggle(dataset.id),
                    children: [
                      /* @__PURE__ */ jsx(
                        "span",
                        {
                          "aria-hidden": "true",
                          className: `size-[var(--reddb-spatial-gap-md)] rounded-full border border-current ${hiddenSeries.includes(dataset.id) ? "bg-transparent" : "bg-current"}`,
                          style: { color: dataset.paint }
                        }
                      ),
                      /* @__PURE__ */ jsx("span", { className: "text-caption", children: dataset.label })
                    ]
                  }
                ) }, dataset.id);
              })
            }
          ),
          /* @__PURE__ */ jsxs(
            "div",
            {
              "data-chart-tooltip": true,
              "aria-live": keyboard ? "polite" : "off",
              className: readout === "hidden" ? "sr-only" : `flex shrink-0 min-h-[var(--reddb-spatial-control-height-md)] flex-wrap items-center gap-x-[var(--reddb-spatial-layout-gap-sm)] gap-y-[var(--reddb-spatial-gap-sm)] text-caption text-ink-muted numeric ${chartReadout(layout, readout)}`,
              children: [
                /* @__PURE__ */ jsx("span", { "data-chart-sample": true, children: sampleLabel }),
                readings.map((reading) => /* @__PURE__ */ jsxs("span", { "data-chart-reading": reading.id, className: syncSnap.focusedSeries === reading.id ? "underline" : void 0, children: [
                  reading.label,
                  " ",
                  /* @__PURE__ */ jsx("strong", { className: "font-medium text-foreground", children: reading.value }),
                  reading.detail && /* @__PURE__ */ jsxs(Fragment, { children: [
                    " ",
                    /* @__PURE__ */ jsx("span", { "data-chart-pin-detail": true, children: reading.detail })
                  ] })
                ] }, reading.id)),
                visible.length === 0 ? /* @__PURE__ */ jsx(Fragment, { children: /* @__PURE__ */ jsx("span", { children: "All series hidden. Use the legend to restore them." }) }) : null
              ]
            }
          )
        ] }) : null
      ]
    }
  ) });
}
var TimeSeries_default = TimeSeries;
export {
  TimeSeries,
  TimeSeries_default as default
};

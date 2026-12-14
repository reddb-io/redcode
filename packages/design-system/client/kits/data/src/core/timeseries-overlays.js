import {
  compareSeriesAtPin,
  projectValue,
  solveLabelCollisions
} from "../viz-core.js";
function blurTimeExplorer(event, store, source) {
  if (!store) return;
  const { hoverSource, hoverX } = store.getSnapshot();
  if (hoverSource !== source || hoverX === null) return;
  const { currentTarget, relatedTarget } = event;
  const group = currentTarget instanceof Element && currentTarget.closest("[data-viz-sync-group]");
  if (group && relatedTarget instanceof Element && relatedTarget.matches("[data-chart-explorer]") && relatedTarget.closest("[data-viz-sync-group]") === group) {
    const next = relatedTarget.getAttribute("data-chart-source");
    if (next !== null) {
      store.setHoverX(hoverX, next);
      return;
    }
  }
  store.setHoverX(null, source);
}
function toneStroke(tone = "neutral") {
  switch (tone) {
    case "info":
      return "var(--reddb-color-feedback-info-fill)";
    case "success":
      return "var(--reddb-color-feedback-success-fill)";
    case "warning":
      return "var(--reddb-color-feedback-warning-fill)";
    case "danger":
      return "var(--reddb-color-feedback-danger-fill)";
    default:
      return "var(--reddb-color-ink-muted)";
  }
}
function computePlotBox(width, height, padding) {
  const left = padding.left;
  const right = Math.max(left + 1, width - padding.right);
  const top = padding.top;
  const bottom = Math.max(top + 1, height - padding.bottom);
  return { left, right, top, bottom, width: right - left, height: bottom - top };
}
function projectXToPlot(x, domain, box) {
  return projectValue(x, { min: domain[0], max: domain[1] }, box.left, box.right);
}
function projectYToPlot(y, yDomain, box) {
  return projectValue(y, yDomain, box.bottom, box.top);
}
function buildComparisonPath(points, xDomain, yDomain, box) {
  if (!points || points.length < 2) return "";
  const cmds = [];
  for (let i = 0; i < points.length; i++) {
    const p = points[i];
    const px = projectXToPlot(+p.x, xDomain, box);
    const py = projectYToPlot(p.y, yDomain, box);
    if (!Number.isFinite(px) || !Number.isFinite(py)) continue;
    cmds.push(`${cmds.length === 0 ? "M" : "L"}${px.toFixed(1)},${py.toFixed(1)}`);
  }
  return cmds.join(" ");
}
function computeDirectLabels(datasets, yDomain, box, format) {
  const raw = [];
  for (const ds of datasets) {
    const last = ds.data[ds.data.length - 1];
    if (!last || !Number.isFinite(last.y)) continue;
    raw.push({
      id: ds.id,
      label: ds.label,
      valueText: format(last.y),
      color: ds.paint,
      rawY: projectYToPlot(last.y, yDomain, box)
    });
  }
  if (raw.length === 0) return [];
  const resolved = solveLabelCollisions(
    raw.map((r) => r.rawY),
    15,
    box.top + 8,
    box.bottom - 8
  );
  return raw.map((item, i) => ({
    id: item.id,
    label: item.label,
    valueText: item.valueText,
    color: item.color,
    x: box.right - 4,
    y: resolved[i]
  }));
}
function formatPinDeltaDetail(pinned, currentX, samples, format) {
  if (!pinned) return void 0;
  const d = compareSeriesAtPin(pinned, samples, currentX);
  if (!d) return void 0;
  if (Math.abs(d.deltaX) < 1e-6) return "Pinned A";
  const sign = d.deltaY > 0 ? "+" : "";
  const pct = d.percentChange !== null ? ` (${d.percentChange > 0 ? "+" : ""}${d.percentChange.toFixed(1)}%)` : "";
  return `vs A: ${sign}${format(d.deltaY)}${pct}`;
}
function timeSeriesReadings(datasets, sample, pin, format) {
  return datasets.map(({ id, label, paint, samples }) => {
    const value = sample === void 0 ? void 0 : samples.get(+sample);
    return {
      id,
      label,
      color: paint,
      value: value === void 0 ? "No sample" : format(value),
      detail: sample === void 0 ? void 0 : formatPinDeltaDetail(pin, +sample, samples, format)
    };
  });
}
function timeSeriesAnnouncement(label, readings) {
  return `${label}. ${readings.map(
    (item) => `${item.label}: ${item.value}${item.detail ? ", " + item.detail : ""}`
  ).join(", ")}`;
}
function findComparisonValue(points, targetX) {
  if (!points || points.length === 0) return void 0;
  let best;
  let bestDist = Infinity;
  for (const p of points) {
    const dist = Math.abs(+p.x - targetX);
    if (dist < bestDist) {
      bestDist = dist;
      best = p;
    }
  }
  return best?.y;
}
export {
  blurTimeExplorer,
  buildComparisonPath,
  computeDirectLabels,
  computePlotBox,
  findComparisonValue,
  formatPinDeltaDetail,
  projectXToPlot,
  projectYToPlot,
  timeSeriesAnnouncement,
  timeSeriesReadings,
  toneStroke
};

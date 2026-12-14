const MIN_ZOOM = 0.1;
const MAX_ZOOM = 12;
function vizMotionPolicy(level, reducedMotion = false) {
  switch (reducedMotion ? "calm" : level) {
    case "calm":
      return {
        streamingInterpolation: false,
        layoutMorphMs: 0,
        focusDimOpacity: 0.35,
        panInertia: false
      };
    case "tactile":
      return {
        streamingInterpolation: false,
        layoutMorphMs: 180,
        focusDimOpacity: 0.25,
        panInertia: true
      };
    case "expressive":
      return {
        streamingInterpolation: true,
        layoutMorphMs: 260,
        focusDimOpacity: 0.2,
        panInertia: true
      };
    case "playful":
      return {
        streamingInterpolation: true,
        layoutMorphMs: 320,
        focusDimOpacity: 0.18,
        panInertia: true
      };
  }
}
function finiteDomain(values, explicit) {
  if (explicit && Number.isFinite(explicit.min) && Number.isFinite(explicit.max) && explicit.min < explicit.max) {
    return explicit;
  }
  let low = Infinity;
  let high = -Infinity;
  for (const v of values) {
    if (Number.isFinite(v)) {
      if (v < low) low = v;
      if (v > high) high = v;
    }
  }
  if (!Number.isFinite(low) || !Number.isFinite(high)) return { min: 0, max: 1 };
  if (Math.abs(high - low) < Number.EPSILON) {
    const pad = Math.max(Math.abs(low) * 0.1, 1);
    return { min: low - pad, max: high + pad };
  }
  return { min: low, max: high };
}
function projectValue(value, domain, rangeStart, rangeEnd) {
  const span = domain.max - domain.min;
  if (!Number.isFinite(span) || span === 0) return rangeStart;
  return rangeStart + (value - domain.min) / span * (rangeEnd - rangeStart);
}
function niceTicks(domain, targetCount = 5) {
  const span = domain.max - domain.min;
  const count = Math.max(2, targetCount);
  const rawStep = span / count;
  if (!Number.isFinite(rawStep) || rawStep <= 0) return [domain.min, domain.max];
  const mag = Math.pow(10, Math.floor(Math.log10(rawStep)));
  const norm = rawStep / mag;
  const niceStep = norm <= 1.5 ? 1 * mag : norm <= 3 ? 2 * mag : norm <= 7 ? 5 * mag : 10 * mag;
  const start = Math.floor(domain.min / niceStep) * niceStep;
  const end = Math.ceil(domain.max / niceStep) * niceStep;
  const out = [];
  for (let current = start, guard = 0; current <= end + niceStep * 0.5 && guard < 128; current += niceStep, guard++) {
    out.push(Math.abs(current) < niceStep * 1e-9 ? 0 : current);
  }
  return out;
}
function histogramBins(values, binCount) {
  const finite = values.filter(Number.isFinite);
  if (finite.length === 0) return [];
  const bins = Math.max(1, Math.floor(binCount));
  const dom = finiteDomain(finite);
  const width = (dom.max - dom.min) / bins;
  const counts = new Array(bins).fill(0);
  for (const v of finite) {
    const idx = Math.max(0, Math.min(bins - 1, Math.floor((v - dom.min) / width)));
    counts[idx] += 1;
  }
  return counts.map((count, i) => ({
    x0: dom.min + i * width,
    x1: i + 1 === bins ? dom.max : dom.min + (i + 1) * width,
    count
  }));
}
function lttbDownsample(data, threshold) {
  const n = data.length;
  if (threshold <= 0) return [];
  if (n <= threshold || threshold <= 2) {
    if (threshold === 1 && n >= 1) return [data[0]];
    if (threshold === 2 && n >= 2) return [data[0], data[n - 1]];
    return [...data];
  }
  const sampled = [data[0]];
  const bucketSize = (n - 2) / (threshold - 2);
  let aIndex = 0;
  for (let i = 0; i < threshold - 2; i++) {
    const rangeStart = Math.floor(i * bucketSize) + 1;
    const rangeEnd = Math.min(Math.floor((i + 1) * bucketSize) + 1, n - 1);
    const nextStart = rangeEnd;
    const nextEnd = Math.min(Math.floor((i + 2) * bucketSize) + 1, n);
    let avgX = 0;
    let avgY = 0;
    const nextLen = Math.max(1, nextEnd - nextStart);
    for (let j = nextStart; j < nextEnd; j++) {
      avgX += data[j].x;
      avgY += data[j].y;
    }
    avgX /= nextLen;
    avgY /= nextLen;
    const pointA = data[aIndex];
    let maxArea = -1;
    let bestIndex = rangeStart;
    for (let j = rangeStart; j < rangeEnd; j++) {
      const p = data[j];
      const area = Math.abs((pointA.x - avgX) * (p.y - pointA.y) - (pointA.x - p.x) * (avgY - pointA.y)) * 0.5;
      if (area > maxArea) {
        maxArea = area;
        bestIndex = j;
      }
    }
    sampled.push(data[bestIndex]);
    aIndex = bestIndex;
  }
  sampled.push(data[n - 1]);
  return sampled;
}
function worldToScreen(vp, wx, wy) {
  return [wx * vp.zoom + vp.x, wy * vp.zoom + vp.y];
}
function screenToWorld(vp, sx, sy) {
  const z = Math.max(vp.zoom, MIN_ZOOM);
  return [(sx - vp.x) / z, (sy - vp.y) / z];
}
function fitBounds(bounds, stageW, stageH, padding = 32) {
  const availW = Math.max(1, stageW - padding * 2);
  const availH = Math.max(1, stageH - padding * 2);
  const bw = Math.max(1, bounds.maxX - bounds.minX);
  const bh = Math.max(1, bounds.maxY - bounds.minY);
  const zoom = Math.max(MIN_ZOOM, Math.min(MAX_ZOOM, Math.min(availW / bw, availH / bh)));
  const cx = (bounds.minX + bounds.maxX) * 0.5;
  const cy = (bounds.minY + bounds.maxY) * 0.5;
  return { x: stageW * 0.5 - cx * zoom, y: stageH * 0.5 - cy * zoom, zoom };
}
function zoomAtPoint(vp, factor, anchorX, anchorY) {
  const nextZoom = Math.max(MIN_ZOOM, Math.min(MAX_ZOOM, vp.zoom * factor));
  const [wx, wy] = screenToWorld(vp, anchorX, anchorY);
  return { x: anchorX - wx * nextZoom, y: anchorY - wy * nextZoom, zoom: nextZoom };
}
function computeGraphLayout(nodesIn, edgesIn, layout = "stress", iterations = 48) {
  const n = nodesIn.length;
  const indexById = /* @__PURE__ */ new Map();
  nodesIn.forEach((node, i) => indexById.set(node.id, i));
  const degrees = new Array(n).fill(0);
  const edges = [];
  for (const edge of edgesIn) {
    const si = indexById.get(edge.source);
    const ti = indexById.get(edge.target);
    if (si !== void 0 && ti !== void 0 && si !== ti) {
      degrees[si] += 1;
      degrees[ti] += 1;
      edges.push({
        ...edge,
        sourceIndex: si,
        targetIndex: ti,
        weight: Math.max(0.25, edge.weight)
      });
    }
  }
  if (n === 0) {
    return {
      layout,
      nodes: [],
      edges,
      bounds: { minX: -100, minY: -100, maxX: 100, maxY: 100 }
    };
  }
  const xs = new Array(n).fill(0);
  const ys = new Array(n).fill(0);
  if (layout === "radial") {
    const maxDeg = Math.max(1, ...degrees);
    for (let i = 0; i < n; i++) {
      const ring = 1 - degrees[i] / maxDeg * 0.72;
      const r = 60 + ring * (140 + Math.sqrt(n) * 24);
      const angle = Math.PI * 2 * (i / n) + nodesIn[i].group * 0.12;
      xs[i] = r * Math.cos(angle);
      ys[i] = r * Math.sin(angle);
    }
  } else {
    const golden = 2.399963229728653;
    for (let i = 0; i < n; i++) {
      const r = 34 * Math.sqrt(i + 1);
      const theta = i * golden + nodesIn[i].group * 0.35;
      xs[i] = r * Math.cos(theta);
      ys[i] = r * Math.sin(theta);
    }
    const iters = Math.max(1, Math.min(120, Math.floor(iterations)));
    const kRepel = layout === "force" ? 4800 : 2600;
    const kSpring = layout === "force" ? 0.035 : 0.06;
    const idealLen = layout === "force" ? 110 : 88;
    const dx = new Array(n).fill(0);
    const dy = new Array(n).fill(0);
    for (let step = 0; step < iters; step++) {
      dx.fill(0);
      dy.fill(0);
      const cooling = 1 - step / (iters + 1) * 0.7;
      for (let i = 0; i < n; i++) {
        for (let j = i + 1; j < n; j++) {
          const vx = xs[i] - xs[j];
          const vy = ys[i] - ys[j];
          const distSq = Math.max(16, vx * vx + vy * vy);
          const dist = Math.sqrt(distSq);
          const sameGroup = nodesIn[i].group === nodesIn[j].group;
          const force = kRepel * (sameGroup ? 0.72 : 1.15) / distSq;
          const fx = vx / dist * force;
          const fy = vy / dist * force;
          dx[i] += fx;
          dy[i] += fy;
          dx[j] -= fx;
          dy[j] -= fy;
        }
      }
      for (const edge of edges) {
        const i = edge.sourceIndex;
        const j = edge.targetIndex;
        const vx = xs[j] - xs[i];
        const vy = ys[j] - ys[i];
        const dist = Math.max(1, Math.sqrt(vx * vx + vy * vy));
        const target = idealLen / Math.max(0.6, Math.min(2, Math.sqrt(edge.weight)));
        const force = (dist - target) * kSpring;
        const fx = vx / dist * force;
        const fy = vy / dist * force;
        dx[i] += fx;
        dy[i] += fy;
        dx[j] -= fx;
        dy[j] -= fy;
      }
      for (let i = 0; i < n; i++) {
        dx[i] -= xs[i] * 0.012;
        dy[i] -= ys[i] * 0.012;
        const stepLen = Math.sqrt(dx[i] * dx[i] + dy[i] * dy[i]);
        const cap = 24 * cooling;
        if (stepLen > cap && stepLen > 0) {
          dx[i] = dx[i] / stepLen * cap;
          dy[i] = dy[i] / stepLen * cap;
        }
        xs[i] += dx[i];
        ys[i] += dy[i];
      }
    }
  }
  let minX = Infinity;
  let minY = Infinity;
  let maxX = -Infinity;
  let maxY = -Infinity;
  const nodes = nodesIn.map((node, i) => {
    const r = Math.max(4, node.radius);
    const x = xs[i];
    const y = ys[i];
    minX = Math.min(minX, x - r);
    minY = Math.min(minY, y - r);
    maxX = Math.max(maxX, x + r);
    maxY = Math.max(maxY, y + r);
    return { ...node, radius: r, x, y, degree: degrees[i] };
  });
  return { layout, nodes, edges, bounds: { minX, minY, maxX, maxY } };
}
function focusNeighborhood(scene, focusId) {
  if (!focusId) {
    return { activeNode: null, highlightedNodes: /* @__PURE__ */ new Set(), highlightedEdges: /* @__PURE__ */ new Set() };
  }
  const highlightedNodes = /* @__PURE__ */ new Set([focusId]);
  const highlightedEdges = /* @__PURE__ */ new Set();
  for (const edge of scene.edges) {
    if (edge.source === focusId || edge.target === focusId) {
      highlightedEdges.add(edge.id);
      highlightedNodes.add(edge.source);
      highlightedNodes.add(edge.target);
    }
  }
  return { activeNode: focusId, highlightedNodes, highlightedEdges };
}
class Quadtree {
  bounds;
  capacity;
  entries = [];
  children = null;
  static build(scene) {
    const pad = 32;
    const tree = new Quadtree(
      {
        minX: scene.bounds.minX - pad,
        minY: scene.bounds.minY - pad,
        maxX: scene.bounds.maxX + pad,
        maxY: scene.bounds.maxY + pad
      },
      8
    );
    scene.nodes.forEach((node, i) => tree.insert(i, node.x, node.y, node.radius, 0));
    return tree;
  }
  constructor(bounds, capacity) {
    this.bounds = bounds;
    this.capacity = capacity;
  }
  contains(x, y) {
    return x >= this.bounds.minX && x <= this.bounds.maxX && y >= this.bounds.minY && y <= this.bounds.maxY;
  }
  insert(idx, x, y, r, depth) {
    if (!this.contains(x, y)) return;
    if (!this.children && (this.entries.length < this.capacity || depth >= 10)) {
      this.entries.push({ idx, x, y, r });
      return;
    }
    if (!this.children) {
      const cx = (this.bounds.minX + this.bounds.maxX) * 0.5;
      const cy = (this.bounds.minY + this.bounds.maxY) * 0.5;
      const b = this.bounds;
      this.children = [
        new Quadtree({ minX: b.minX, minY: b.minY, maxX: cx, maxY: cy }, this.capacity),
        new Quadtree({ minX: cx, minY: b.minY, maxX: b.maxX, maxY: cy }, this.capacity),
        new Quadtree({ minX: b.minX, minY: cy, maxX: cx, maxY: b.maxY }, this.capacity),
        new Quadtree({ minX: cx, minY: cy, maxX: b.maxX, maxY: b.maxY }, this.capacity)
      ];
      const existing = this.entries;
      this.entries = [];
      for (const e of existing) this.insertChild(e.idx, e.x, e.y, e.r, depth + 1);
    }
    this.insertChild(idx, x, y, r, depth + 1);
  }
  insertChild(idx, x, y, r, depth) {
    if (!this.children) return;
    for (const child of this.children) {
      if (child.contains(x, y)) {
        child.insert(idx, x, y, r, depth);
        return;
      }
    }
  }
  hitTest(wx, wy, tolerance = 6) {
    const best = { idx: -1, dist: Infinity };
    this.search(wx, wy, Math.max(0, tolerance), best);
    return best.idx >= 0 ? best.idx : null;
  }
  search(wx, wy, pad, best) {
    const margin = pad + 64;
    if (wx < this.bounds.minX - margin || wx > this.bounds.maxX + margin || wy < this.bounds.minY - margin || wy > this.bounds.maxY + margin) {
      return;
    }
    for (const e of this.entries) {
      const d = Math.hypot(wx - e.x, wy - e.y);
      if (d <= e.r + pad && d < best.dist) {
        best.idx = e.idx;
        best.dist = d;
      }
    }
    if (this.children) {
      for (const child of this.children) child.search(wx, wy, pad, best);
    }
  }
}
function vizDensityProfile(tier) {
  switch (tier) {
    case "tiny":
      return { showAxes: false, showGrid: false, showStatsFooter: false, legend: "hidden", maxTicks: 2 };
    case "compact":
      return { showAxes: true, showGrid: true, showStatsFooter: false, legend: "inline-header", maxTicks: 4 };
    case "comfortable":
      return { showAxes: true, showGrid: true, showStatsFooter: true, legend: "bottom", maxTicks: 5 };
    case "spacious":
      return { showAxes: true, showGrid: true, showStatsFooter: true, legend: "bottom", maxTicks: 7 };
  }
}
function computeComparisonDelta(a, bX, bY) {
  const deltaY = bY - a.y;
  const percentChange = Math.abs(a.y) > 1e-9 ? deltaY / Math.abs(a.y) * 100 : null;
  return { deltaY, percentChange, deltaX: bX - a.x };
}
function compareSeriesAtPin(pin, samples, currentX) {
  const y = samples.get(pin.x);
  const currentY = samples.get(currentX);
  if (y === void 0 || currentY === void 0 || !Number.isFinite(y) || !Number.isFinite(currentY)) return null;
  return computeComparisonDelta({ ...pin, y }, currentX, currentY);
}
function downsampleMinMaxAvg(data, buckets) {
  const n = data.length;
  if (n === 0 || buckets <= 0) return [];
  if (n <= buckets) {
    return data.map((p) => ({ x: p.x, x0: p.x, x1: p.x, min: p.y, max: p.y, avg: p.y, count: 1 }));
  }
  const out = [];
  const step = n / buckets;
  for (let i = 0; i < buckets; i++) {
    const start = Math.floor(i * step);
    const end = Math.max(start + 1, Math.min(n, Math.floor((i + 1) * step)));
    let minY = Infinity;
    let maxY = -Infinity;
    let sumY = 0;
    let count = 0;
    for (let j = start; j < end; j++) {
      const y = data[j].y;
      if (Number.isFinite(y)) {
        if (y < minY) minY = y;
        if (y > maxY) maxY = y;
        sumY += y;
        count++;
      }
    }
    if (count === 0) continue;
    const x0 = data[start].x;
    const x1 = data[end - 1].x;
    out.push({ x: (x0 + x1) * 0.5, x0, x1, min: minY, max: maxY, avg: sumY / count, count });
  }
  return out;
}
function solveLabelCollisions(targets, minGap, minY, maxY) {
  if (targets.length === 0) return [];
  const gap = Math.max(1, minGap);
  const order = targets.map((y, idx) => ({ idx, y })).sort((a, b) => a.y - b.y);
  const ys = order.map((item) => Math.max(minY, Math.min(maxY, item.y)));
  for (let i = 1; i < ys.length; i++) {
    if (ys[i] - ys[i - 1] < gap) ys[i] = ys[i - 1] + gap;
  }
  const last = ys[ys.length - 1];
  if (last > maxY) {
    const overflow = last - maxY;
    for (let i = 0; i < ys.length; i++) ys[i] = ys[i] - overflow;
    for (let i = ys.length - 1; i >= 1; i--) {
      if (ys[i] - ys[i - 1] < gap) ys[i - 1] = ys[i] - gap;
    }
  }
  const result = new Array(targets.length).fill(minY);
  order.forEach((item, i) => {
    result[item.idx] = Math.max(minY, Math.min(maxY, ys[i]));
  });
  return result;
}
function formatCompactNumber(value, unit = "number") {
  if (!Number.isFinite(value)) return "\u2014";
  switch (unit) {
    case "percent":
      return `${value.toFixed(1)}%`;
    case "duration-ms": {
      const abs = Math.abs(value);
      if (abs < 1) return `${Math.round(value * 1e3)}\xB5s`;
      if (abs < 1e3) return `${value.toFixed(1)}ms`;
      if (abs < 6e4) return `${(value / 1e3).toFixed(2)}s`;
      return `${(value / 6e4).toFixed(1)}m`;
    }
    case "bytes": {
      const units = ["B", "KiB", "MiB", "GiB", "TiB"];
      let v = value;
      let idx = 0;
      while (Math.abs(v) >= 1024 && idx + 1 < units.length) {
        v /= 1024;
        idx++;
      }
      return idx === 0 ? `${Math.round(v)} B` : `${v.toFixed(1)} ${units[idx]}`;
    }
    case "number": {
      const abs = Math.abs(value);
      if (abs >= 1e9) return `${(value / 1e9).toFixed(2)}B`;
      if (abs >= 1e6) return `${(value / 1e6).toFixed(2)}M`;
      if (abs >= 1e3) return `${(value / 1e3).toFixed(1)}k`;
      return Math.abs(value - Math.round(value)) < 1e-6 ? `${Math.round(value)}` : value.toFixed(2);
    }
  }
}
function createYAxisHysteresis(options = {}) {
  const headroom = Math.max(0, Math.min(0.5, options.headroomRatio ?? 0.1));
  const decay = Math.max(0, Math.min(1, options.decayRate ?? 0.08));
  const floor = options.floor;
  let current = null;
  return {
    update(observed) {
      const span = Math.max(Math.abs(observed.max - observed.min), 1e-6);
      const pad = span * headroom;
      const targetMin = floor !== void 0 ? Math.max(Math.min(floor, observed.min), Math.min(floor, observed.min - pad)) : observed.min - pad;
      const targetMax = observed.max + pad;
      if (!current) {
        current = { min: targetMin, max: targetMax };
        return current;
      }
      const min = observed.min < current.min ? targetMin : current.min + (targetMin - current.min) * decay;
      const max = observed.max > current.max ? targetMax : current.max + (targetMax - current.max) * decay;
      current = { min: Math.min(min, observed.min), max: Math.max(max, observed.max) };
      return current;
    },
    reset() {
      current = null;
    }
  };
}
function transformScaleValue(value, mode, baseline) {
  if (!Number.isFinite(value)) return value;
  if (mode === "log") {
    const sign = value < 0 ? -1 : 1;
    return sign * Math.log10(1 + Math.abs(value));
  }
  if (mode === "normalized") {
    const base = baseline !== void 0 && Math.abs(baseline) > 1e-9 ? baseline : 1;
    return (value - base) / Math.abs(base) * 100;
  }
  return value;
}
function computeSummaryStats(values) {
  const finite = values.filter(Number.isFinite).sort((a, b) => a - b);
  if (finite.length === 0) return null;
  let sum = 0;
  for (const v of finite) sum += v;
  const p95Idx = Math.min(finite.length - 1, Math.floor(0.95 * (finite.length - 1)));
  return {
    min: finite[0],
    avg: sum / finite.length,
    p95: finite[p95Idx],
    max: finite[finite.length - 1],
    count: finite.length
  };
}
export {
  MAX_ZOOM,
  MIN_ZOOM,
  Quadtree,
  compareSeriesAtPin,
  computeComparisonDelta,
  computeGraphLayout,
  computeSummaryStats,
  createYAxisHysteresis,
  downsampleMinMaxAvg,
  finiteDomain,
  fitBounds,
  focusNeighborhood,
  formatCompactNumber,
  histogramBins,
  lttbDownsample,
  niceTicks,
  projectValue,
  screenToWorld,
  solveLabelCollisions,
  transformScaleValue,
  vizDensityProfile,
  vizMotionPolicy,
  worldToScreen,
  zoomAtPoint
};

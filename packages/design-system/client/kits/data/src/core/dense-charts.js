import { finiteDomain, formatCompactNumber, projectValue } from "../viz-core.js";
import { resolveChartColor } from "./chart-color.js";
function chartRowSize(height) {
  return `max(var(--reddb-spatial-target-min), ${Number.isFinite(height) ? height : 0}px)`;
}
function chartLabelSurface(color) {
  return `color-mix(in srgb, ${color} 28%, var(--reddb-color-elevation-raised-surface))`;
}
function seriesColor(index) {
  return `var(--reddb-color-series-${index % 6 + 1})`;
}
function semanticColor(tone = "neutral") {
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
function buildSmallMultiplesModel(series, tileWidth = 180, tileHeight = 56, sharedScale = true) {
  const allVals = series.flatMap((s) => s.values);
  const sharedDomain = finiteDomain(allVals);
  const padX = 4;
  const padY = 6;
  const tiles = series.map((s, idx) => {
    const dom = sharedScale ? sharedDomain : finiteDomain(s.values);
    const n = s.values.length;
    const pts = s.values.map((v, i) => ({
      x: n <= 1 ? tileWidth / 2 : projectValue(i, { min: 0, max: n - 1 }, padX, tileWidth - padX),
      y: projectValue(v, dom, tileHeight - padY, padY),
      value: v,
      label: s.labels?.[i] ?? `#${i + 1}`
    }));
    const linePath = pts.map((p, i) => `${i === 0 ? "M" : "L"}${p.x.toFixed(1)},${p.y.toFixed(1)}`).join(" ");
    const areaPath = pts.length >= 2 ? `${linePath} L${pts[pts.length - 1].x.toFixed(1)},${(tileHeight - padY).toFixed(1)} L${pts[0].x.toFixed(1)},${(tileHeight - padY).toFixed(1)} Z` : "";
    const first = s.values[0] ?? 0;
    const latest = s.values[s.values.length - 1] ?? 0;
    const deltaPercent = Math.abs(first) > 1e-9 ? (latest - first) / Math.abs(first) * 100 : null;
    return {
      id: s.id,
      label: s.label,
      subtitle: s.subtitle,
      color: resolveChartColor(s.color, seriesColor(idx)),
      latest,
      deltaPercent,
      linePath,
      areaPath,
      points: pts
    };
  });
  return { tiles, sharedDomain };
}
function buildBandPolygon(xs, upper, lower) {
  if (xs.length < 2) return "";
  const top = xs.map((x, i) => `${i === 0 ? "M" : "L"}${x.toFixed(1)},${upper[i].toFixed(1)}`).join(" ");
  const bot = xs.map((x, i) => ({ x, y: lower[i] })).reverse().map((p) => `L${p.x.toFixed(1)},${p.y.toFixed(1)}`).join(" ");
  return `${top} ${bot} Z`;
}
function buildPercentileFanGeometry(data, width, height) {
  const padLeft = 58;
  const padRight = 14;
  const padTop = 14;
  const padBottom = 26;
  const vals = data.flatMap((d) => [d.p50, d.p90, d.p95, d.p99]);
  const rawDom = finiteDomain(vals);
  const yDomain = { min: Math.min(0, rawDom.min), max: rawDom.max * 1.08 || 1 };
  const xDom = finiteDomain(data.map((d) => d.x));
  const xs = data.map((d) => projectValue(d.x, xDom, padLeft, Math.max(padLeft + 1, width - padRight)));
  const yOf = (v) => projectValue(v, yDomain, Math.max(padTop + 1, height - padBottom), padTop);
  const ys50 = data.map((d) => yOf(d.p50));
  const ys90 = data.map((d) => yOf(d.p90));
  const ys95 = data.map((d) => yOf(d.p95));
  const ys99 = data.map((d) => yOf(d.p99));
  const yBase = data.map(() => yOf(yDomain.min));
  const medianPath = xs.map((x, i) => `${i === 0 ? "M" : "L"}${x.toFixed(1)},${ys50[i].toFixed(1)}`).join(" ");
  return {
    width,
    height,
    padLeft,
    padRight,
    padTop,
    padBottom,
    yDomain,
    band99Path: buildBandPolygon(xs, ys99, ys95),
    band95Path: buildBandPolygon(xs, ys95, ys90),
    band90Path: buildBandPolygon(xs, ys90, yBase),
    medianPath,
    xs,
    ys50,
    ys99
  };
}
function stateSegmentColor(seg) {
  if (seg.color) return resolveChartColor(seg.color, "var(--reddb-color-ink-muted)");
  if (seg.tone) return semanticColor(seg.tone);
  const key = seg.state.toLowerCase();
  if (key.includes("healthy") || key.includes("leader") || key.includes("ok") || key.includes("online")) {
    return "var(--reddb-color-feedback-success-fill)";
  }
  if (key.includes("degraded") || key.includes("warn") || key.includes("sync")) {
    return "var(--reddb-color-feedback-warning-fill)";
  }
  if (key.includes("offline") || key.includes("error") || key.includes("fail") || key.includes("down")) {
    return "var(--reddb-color-feedback-danger-fill)";
  }
  if (key.includes("follower") || key.includes("standby") || key.includes("replica")) {
    return "var(--reddb-color-feedback-info-fill)";
  }
  return "var(--reddb-color-series-1)";
}
function stateTimelineDomain(rows) {
  const xs = rows.flatMap((r) => r.segments.flatMap((s) => [s.start, s.end]));
  return finiteDomain(xs);
}
function buildHorizonBandPaths(values, width, height, bands, maxVal) {
  const n = values.length;
  if (n < 2 || bands <= 0 || maxVal <= 0) return [];
  const bandStep = maxVal / bands;
  const paths = [];
  for (let b = 0; b < bands; b++) {
    const low = b * bandStep;
    const cmds = [];
    for (let i = 0; i < n; i++) {
      const x = projectValue(i, { min: 0, max: n - 1 }, 0, width);
      const clamped = Math.max(0, Math.min(bandStep, (values[i] ?? 0) - low));
      const y = height - clamped / bandStep * height;
      cmds.push(`${i === 0 ? "M" : "L"}${x.toFixed(1)},${y.toFixed(1)}`);
    }
    cmds.push(`L${width.toFixed(1)},${height.toFixed(1)} L0,${height.toFixed(1)} Z`);
    paths.push(cmds.join(" "));
  }
  return paths;
}
function bulletItemPercent(value, max) {
  if (!Number.isFinite(max) || max <= 0) return 0;
  return Math.max(0, Math.min(100, value / max * 100));
}
function dumbbellDomain(items) {
  return finiteDomain(items.flatMap((i) => [i.before, i.after]));
}
function buildFunnelModel(stages) {
  const top = Math.max(1e-9, stages[0]?.value ?? 1);
  return stages.map((stage, i) => {
    const prev = i === 0 ? stage.value : Math.max(1e-9, stages[i - 1].value);
    const stepConversion = i === 0 ? 100 : stage.value / prev * 100;
    return {
      id: stage.id,
      label: stage.label,
      value: stage.value,
      color: resolveChartColor(stage.color, seriesColor(i)),
      ratioOfTop: Math.max(0.06, Math.min(1, stage.value / top)),
      stepConversion,
      dropOffPercent: Math.max(0, 100 - stepConversion)
    };
  });
}
function buildFunnelTrapezoids(stages, svgWidth, rowHeight, format) {
  const safeW = Math.max(80, svgWidth);
  const cx = safeW / 2;
  const maxHalfW = Math.max(24, (safeW - 12) / 2);
  return stages.map((stage, i) => {
    const y0 = i * rowHeight;
    const y1 = y0 + rowHeight;
    const midY = (y0 + y1) / 2;
    const topRatio = stage.ratioOfTop;
    const nextStage = stages[i + 1];
    const bottomRatio = nextStage ? nextStage.ratioOfTop : Math.max(0.05, topRatio * 0.82);
    const topHalfWidth = topRatio * maxHalfW;
    const bottomHalfWidth = bottomRatio * maxHalfW;
    const midHalfWidth = (topHalfWidth + bottomHalfWidth) / 2;
    const xTopL = cx - topHalfWidth;
    const xTopR = cx + topHalfWidth;
    const xBotR = cx + bottomHalfWidth;
    const xBotL = cx - bottomHalfWidth;
    const path = `M${xTopL.toFixed(1)},${y0.toFixed(1)} L${xTopR.toFixed(1)},${y0.toFixed(1)} L${xBotR.toFixed(1)},${y1.toFixed(1)} L${xBotL.toFixed(1)},${y1.toFixed(1)} Z`;
    const valueText = format(stage.value);
    const rawTextWidth = valueText.length * 7.2;
    const estimatedTextWidth = rawTextWidth + 16;
    const midWidth = midHalfWidth * 2;
    const labelPlacement = midWidth >= estimatedTextWidth ? "inside" : "outside";
    const idealLeaderStart = cx + midHalfWidth + 3;
    const idealLeaderEnd = cx + midHalfWidth + 12;
    const maxLabelStart = Math.max(idealLeaderStart + 4, safeW - rawTextWidth - 4);
    const labelX = labelPlacement === "inside" ? cx : Math.min(idealLeaderEnd + 4, maxLabelStart);
    const leaderStartX = idealLeaderStart;
    const leaderEndX = Math.max(leaderStartX + 2, labelX - 3);
    return {
      stage,
      y0,
      y1,
      midY,
      topHalfWidth,
      bottomHalfWidth,
      midHalfWidth,
      path,
      valueText,
      labelPlacement,
      labelX,
      leaderStartX,
      leaderEndX
    };
  });
}
function findFlameNode(root, id) {
  if (!id || root.id === id) return root;
  const stack = [...root.children ?? []];
  while (stack.length > 0) {
    const curr = stack.pop();
    if (curr.id === id) return curr;
    if (curr.children) stack.push(...curr.children);
  }
  return root;
}
function findFlamePath(root, targetId) {
  if (!targetId || root.id === targetId) return [root];
  const path = [];
  function dfs(node) {
    path.push(node);
    if (node.id === targetId) return true;
    for (const child of node.children ?? []) {
      if (dfs(child)) return true;
    }
    path.pop();
    return false;
  }
  return dfs(root) ? path : [root];
}
function computeAbsoluteStarts(node, parentStart, map) {
  const start = node.start ?? parentStart;
  map.set(node.id, start);
  let cursor = start;
  for (const child of node.children ?? []) {
    const childStart = child.start ?? cursor;
    computeAbsoluteStarts(child, childStart, map);
    cursor = Math.max(cursor, childStart + child.value);
  }
}
function layoutFlameGraph(root, zoomedId = null) {
  const absStarts = /* @__PURE__ */ new Map();
  const rootStart = root.start ?? 0;
  computeAbsoluteStarts(root, rootStart, absStarts);
  const rootTotal = Math.max(1e-9, root.value);
  const path = findFlamePath(root, zoomedId);
  const focus = path[path.length - 1] ?? root;
  const focusStart = absStarts.get(focus.id) ?? rootStart;
  const totalValue = Math.max(1e-9, focus.value);
  const frames = [];
  let maxDepth = 0;
  function resolveColor(node) {
    const cat = (node.category ?? "").toLowerCase();
    if (cat === "wait" || cat === "idle" || cat === "lock") {
      return { color: "var(--reddb-color-ink-muted)", isWait: true };
    }
    if (cat === "gc") {
      return { color: "var(--reddb-color-feedback-warning-fill)", isWait: true };
    }
    if (cat === "io" || cat === "network") {
      return { color: "var(--reddb-color-feedback-info-fill)", isWait: true };
    }
    const key = node.category ?? node.name;
    let h = 0;
    for (let i = 0; i < key.length; i++) h = h * 31 + key.charCodeAt(i) | 0;
    return { color: seriesColor(Math.abs(h)), isWait: false };
  }
  function visit(node, depth) {
    maxDepth = Math.max(maxDepth, depth);
    const nodeStart = absStarts.get(node.id) ?? focusStart;
    const x0 = Math.max(0, Math.min(1, (nodeStart - focusStart) / totalValue));
    const width = Math.max(0, Math.min(1 - x0, node.value / totalValue));
    const childSum = (node.children ?? []).reduce((acc, c) => acc + c.value, 0);
    const selfValue = Math.max(0, node.value - childSum);
    const { color, isWait } = resolveColor(node);
    frames.push({
      id: node.id,
      name: node.name,
      category: node.category,
      value: node.value,
      selfValue,
      selfRatio: node.value > 0 ? selfValue / node.value : 0,
      isWait,
      depth,
      x0,
      width,
      startTime: nodeStart,
      endTime: nodeStart + node.value,
      percentOfRoot: node.value / totalValue * 100,
      color,
      node
    });
    for (const child of node.children ?? []) {
      visit(child, depth + 1);
    }
  }
  visit(focus, 0);
  const ticks = [0, 0.25, 0.5, 0.75, 1].map((frac) => ({
    frac,
    time: focusStart + frac * totalValue
  }));
  return {
    frames,
    maxDepth,
    totalValue,
    startTime: focusStart,
    rootTotal,
    windowStartFrac: Math.max(0, Math.min(1, (focusStart - rootStart) / rootTotal)),
    windowWidthFrac: Math.max(0.01, Math.min(1, totalValue / rootTotal)),
    breadcrumbs: path.map((n) => ({ id: n.id, name: n.name, value: n.value })),
    ticks
  };
}
export {
  buildFunnelModel,
  buildFunnelTrapezoids,
  buildHorizonBandPaths,
  buildPercentileFanGeometry,
  buildSmallMultiplesModel,
  bulletItemPercent,
  chartLabelSurface,
  chartRowSize,
  dumbbellDomain,
  findFlameNode,
  formatCompactNumber,
  layoutFlameGraph,
  semanticColor,
  seriesColor,
  stateSegmentColor,
  stateTimelineDomain
};

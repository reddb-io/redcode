function vizTableColumns(rows) {
  const seen = /* @__PURE__ */ new Set();
  const cols = [];
  for (const row of rows) {
    for (const key of Object.keys(row.values)) {
      if (!seen.has(key)) {
        seen.add(key);
        cols.push(key);
      }
    }
  }
  return cols;
}
function escapeCsvCell(raw) {
  const str = raw === void 0 ? "" : String(raw);
  if (/[",\r\n]/.test(str)) return `"${str.replace(/"/g, '""')}"`;
  return str;
}
function serializeVizCsv(rows, labelHeader = "Label") {
  const cols = vizTableColumns(rows);
  const header = [labelHeader, ...cols].map(escapeCsvCell).join(",");
  const lines = rows.map(
    (row) => [row.label, ...cols.map((col) => row.values[col])].map(escapeCsvCell).join(",")
  );
  return [header, ...lines].join("\n");
}
function downloadTextFile(filename, content, mimeType) {
  if (typeof document === "undefined" || typeof URL === "undefined") return;
  const blob = new Blob([content], { type: mimeType });
  const url = URL.createObjectURL(blob);
  const a = document.createElement("a");
  a.href = url;
  a.download = filename;
  a.click();
  setTimeout(() => URL.revokeObjectURL(url), 1e3);
}
function exportStageSvg(stage, filename) {
  if (!stage) return false;
  const svg = stage.querySelector("svg");
  if (!svg) return false;
  const clone = svg.cloneNode(true);
  if (!clone.getAttribute("xmlns")) {
    clone.setAttribute("xmlns", "http://www.w3.org/2000/svg");
  }
  downloadTextFile(filename, new XMLSerializer().serializeToString(clone), "image/svg+xml;charset=utf-8");
  return true;
}
function slugifyFilename(title, ext) {
  const slug = title.toLowerCase().replace(/[^a-z0-9]+/g, "-").replace(/^-|-$/g, "");
  return `${slug || "visualization"}.${ext}`;
}
export {
  downloadTextFile,
  exportStageSvg,
  serializeVizCsv,
  slugifyFilename,
  vizTableColumns
};

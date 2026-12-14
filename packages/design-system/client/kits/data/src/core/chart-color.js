import { tokenColor } from "@reddb-io/design-system/base/recipes";
const CHART_PALETTE_10 = Object.freeze(Array.from({ length: 10 }, (_, i) => `--reddb-color-chart-${i + 1}`));
const CHART_PALETTE_40 = Object.freeze(Array.from({ length: 40 }, (_, i) => `--reddb-color-chart-${i + 1}`));
function chartPaletteFor(count) {
  if (!Number.isInteger(count) || count < 0) throw new Error("Chart palette count must be a nonnegative integer");
  return count <= 10 ? CHART_PALETTE_10 : CHART_PALETTE_40;
}
function automaticChartPalette(items) {
  const compare = new Intl.Collator("en", { numeric: true }).compare;
  const ids = [...new Set(items.map((item) => item.id))].sort((a, b) => compare(a, b) || (a < b ? -1 : a > b ? 1 : 0));
  const colors = chartPaletteFor(ids.length);
  return Object.fromEntries(ids.map((id, index) => [id, colors[index % colors.length]]));
}
function chartColorToken(item, palette, automatic) {
  return item.color ?? (item.id ? palette?.[item.id] : void 0) ?? (item.series !== void 0 ? void 0 : item.id ? automatic?.[item.id] : void 0);
}
function chartColor(item, palette, automatic) {
  return tokenColor(chartColorToken(item, palette, automatic), `var(--reddb-color-series-${item.series ?? 1})`);
}
function automaticChartColors(items) {
  const automatic = automaticChartPalette(items);
  return items.map((item) => ({ ...item, color: chartColorToken(item, void 0, automatic) }));
}
const BRAND_COLOR_TOKEN = "--reddb-color-brand-primary";
const PRIMARY_COLOR_TOKEN = "--reddb-color-primary";
const SECONDARY_COLOR_TOKEN = "--reddb-color-series-2";
function resolveChartColor(color, fallback) {
  if (!color) return fallback;
  if (color.startsWith("--")) {
    return tokenColor(color, fallback);
  }
  return color;
}
function chartPresetStyleObject(preset = "series") {
  switch (preset) {
    case "brand":
      return {
        "--reddb-color-series-1": "var(--reddb-color-brand-primary)",
        "--reddb-color-series-2": "color-mix(in srgb, var(--reddb-color-brand-primary) 72%, var(--reddb-color-foreground))",
        "--reddb-color-series-3": "var(--reddb-color-brand-hover, var(--reddb-color-brand-primary))",
        "--reddb-color-series-4": "color-mix(in srgb, var(--reddb-color-brand-primary) 58%, var(--reddb-color-feedback-warning-fill))",
        "--reddb-color-series-5": "color-mix(in srgb, var(--reddb-color-brand-primary) 46%, var(--reddb-color-ink-muted))",
        "--reddb-color-series-6": "color-mix(in srgb, var(--reddb-color-brand-primary) 34%, var(--reddb-color-foreground))"
      };
    case "theme":
      return {
        "--reddb-color-series-1": "var(--reddb-color-primary)",
        "--reddb-color-series-2": "var(--reddb-color-feedback-info-fill)",
        "--reddb-color-series-3": "var(--reddb-color-feedback-success-fill)",
        "--reddb-color-series-4": "var(--reddb-color-feedback-warning-fill)",
        "--reddb-color-series-5": "var(--reddb-color-feedback-danger-fill)",
        "--reddb-color-series-6": "var(--reddb-color-ink-muted)"
      };
    case "monochrome":
      return {
        "--reddb-color-series-1": "var(--reddb-color-foreground)",
        "--reddb-color-series-2": "color-mix(in srgb, var(--reddb-color-foreground) 78%, var(--reddb-color-background))",
        "--reddb-color-series-3": "color-mix(in srgb, var(--reddb-color-foreground) 62%, var(--reddb-color-background))",
        "--reddb-color-series-4": "var(--reddb-color-ink-muted)",
        "--reddb-color-series-5": "color-mix(in srgb, var(--reddb-color-ink-muted) 72%, var(--reddb-color-background))",
        "--reddb-color-series-6": "color-mix(in srgb, var(--reddb-color-ink-muted) 52%, var(--reddb-color-background))"
      };
    default:
      return {};
  }
}
function chartPresetStyleVars(preset = "series") {
  const entries = Object.entries(chartPresetStyleObject(preset));
  if (entries.length === 0) return void 0;
  return entries.map(([k, v]) => `${k}:${v}`).join(";");
}
export {
  BRAND_COLOR_TOKEN,
  CHART_PALETTE_10,
  CHART_PALETTE_40,
  PRIMARY_COLOR_TOKEN,
  SECONDARY_COLOR_TOKEN,
  automaticChartColors,
  automaticChartPalette,
  chartColor,
  chartColorToken,
  chartPaletteFor,
  chartPresetStyleObject,
  chartPresetStyleVars,
  resolveChartColor
};

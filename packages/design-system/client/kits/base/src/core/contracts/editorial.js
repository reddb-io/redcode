const CALLOUT_LABELS = {
  neutral: { title: "Note", symbol: "\u24D8" },
  success: { title: "Tip", symbol: "\u2713" },
  info: { title: "Important", symbol: "\u24D8" },
  warning: { title: "Warning", symbol: "\u26A0" },
  danger: { title: "Caution", symbol: "!" }
};
function highlightTone(variant) {
  return variant === "mark" ? "warning" : variant === "strong" ? "neutral" : "info";
}
export {
  CALLOUT_LABELS,
  highlightTone
};

const ICON_SIZES = ["sm", "md", "lg", "text"];
const BUILTIN_ICON_NAMES = [
  "menu",
  "chevron-down",
  "arrow-left-from-line",
  "arrow-right-from-line",
  "x",
  "maximize",
  "restore",
  "mic",
  "eye",
  "pencil",
  "check",
  "copy",
  "trash",
  "plus",
  "refresh",
  "external-link"
];
const ICON_COLORS = ["current", "foreground", "ink-muted", "primary", "on-primary", "feedback-danger-foreground", "feedback-success-foreground", "feedback-warning-foreground", "feedback-info-foreground"];
function iconColor(role) {
  return role === "current" ? "currentColor" : `var(--reddb-color-${role})`;
}
function iconDimension(size) {
  return size === "text" ? "var(--reddb-glyph-size, 1em)" : `var(--reddb-spatial-icon-size-${size})`;
}
export {
  BUILTIN_ICON_NAMES,
  ICON_COLORS,
  ICON_SIZES,
  iconColor,
  iconDimension
};

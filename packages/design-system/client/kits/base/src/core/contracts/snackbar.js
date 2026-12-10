function snackbarMotion(position, motion = "auto") {
  if (motion !== "auto") return motion;
  if (!position) return "fade";
  return position.startsWith("top-") ? "from-top" : "from-bottom";
}
export {
  snackbarMotion
};

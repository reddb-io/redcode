const REDUCED_MOTION_QUERY = "(prefers-reduced-motion: reduce)";
function watchMediaPreference(media, update) {
  if (media?.addEventListener) {
    media.addEventListener("change", update);
    return () => media.removeEventListener?.("change", update);
  }
  media?.addListener?.(update);
  return () => media?.removeListener?.(update);
}
function calmScope(element) {
  return element.closest("[data-motion]")?.getAttribute("data-motion") === "calm";
}
function watchMotion(element, change) {
  const view = element.ownerDocument.defaultView;
  const media = view?.matchMedia?.(REDUCED_MOTION_QUERY);
  let previous;
  const sync = () => {
    const next = Boolean(media?.matches) || calmScope(element);
    if (previous === next) return;
    previous = next;
    change(next);
  };
  const unlisten = watchMediaPreference(media, sync);
  const observer = view?.MutationObserver && new view.MutationObserver(sync);
  for (let node = element; node; node = node.parentElement) {
    observer?.observe(node, { attributes: true, attributeFilter: ["data-motion"] });
  }
  sync();
  return () => {
    unlisten();
    observer?.disconnect();
  };
}
export {
  REDUCED_MOTION_QUERY,
  calmScope,
  watchMediaPreference,
  watchMotion
};

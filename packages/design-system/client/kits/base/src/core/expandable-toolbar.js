function partitionActions(actions, count) {
  const split = Math.max(0, Math.trunc(count));
  return [actions.slice(0, split), actions.slice(split)];
}
function toolbarLayout(fixed, extra, side, open, mode) {
  const slots = fixed.length + Number(extra.length > 0);
  const last = slots + (open ? extra.length : 0) - 1;
  const dividers = fixed.filter((action, i) => i > 0 && action.group !== fixed[i - 1]?.group).length;
  return {
    width: mode === "overlay" ? `calc(var(--toolbar-size) * ${slots} + ${dividers}px)` : void 0,
    cap(index) {
      if (index === 0) return last === 0 ? "both" : side === "left" ? "right" : "left";
      return index === last ? side : "none";
    }
  };
}
function connectToolbar(root, preview, setPinned, orient) {
  const trigger = root.querySelector("[data-trigger]");
  const parent = root.parentElement;
  let inside = false, hovered = false, keyboard = false, dismissed = false;
  let timer;
  const sync = () => preview(!dismissed && (hovered || keyboard));
  function measure() {
    const bounds = parent.getBoundingClientRect();
    const anchor = trigger.getBoundingClientRect();
    orient(anchor.left - bounds.left >= bounds.right - anchor.right ? "left" : "right");
  }
  function enter(event) {
    if (event.pointerType === "touch") return;
    clearTimeout(timer);
    measure();
    inside = hovered = true;
    sync();
  }
  function leave() {
    inside = false;
    clearTimeout(timer);
    if (dismissed) {
      hovered = dismissed = false;
      sync();
      return;
    }
    timer = setTimeout(() => {
      hovered = false;
      sync();
    }, 125);
  }
  function collapse() {
    clearTimeout(timer);
    dismissed = true;
    if (root.contains(document.activeElement)) trigger.focus({ preventScroll: true });
    keyboard = hovered = false;
    dismissed = inside;
    sync();
    if (root.dataset.pinned === "true") setPinned(false);
  }
  function toggle() {
    if (root.dataset.pinned === "true") collapse();
    else {
      measure();
      dismissed = false;
      setPinned(true);
    }
  }
  function pointerDown() {
    keyboard = false;
  }
  function focusIn(event) {
    if (event.target instanceof HTMLElement && event.target.matches(":focus-visible")) {
      measure();
      keyboard = true;
      sync();
    }
  }
  function focusOut(event) {
    if (event.relatedTarget instanceof Node && root.contains(event.relatedTarget)) return;
    keyboard = false;
    sync();
  }
  function key(event) {
    if (event.defaultPrevented || event.isComposing || root.dataset.open !== "true") return;
    const focused = root.contains(document.activeElement);
    if (event.key === "Escape" && (focused || hovered && root.dataset.pinned !== "true")) {
      event.preventDefault();
      collapse();
      return;
    }
    if (!focused || !["ArrowLeft", "ArrowRight", "Home", "End"].includes(event.key)) return;
    event.preventDefault();
    keyboard = true;
    sync();
    const buttons = Array.from(root.querySelectorAll("button:not(:disabled)"));
    if (root.dataset.direction === "left") buttons.reverse();
    const index = buttons.findIndex((button) => button === document.activeElement);
    const next = event.key === "Home" ? 0 : event.key === "End" ? buttons.length - 1 : (index + (event.key === "ArrowRight" ? 1 : -1) + buttons.length) % buttons.length;
    buttons[next]?.focus();
  }
  measure();
  const observer = typeof ResizeObserver === "undefined" ? void 0 : new ResizeObserver(measure);
  observer?.observe(parent);
  const controller = new AbortController();
  const options = { signal: controller.signal };
  root.addEventListener("pointerenter", enter, options);
  root.addEventListener("pointerleave", leave, options);
  root.addEventListener("pointercancel", leave, options);
  root.addEventListener("pointerdown", pointerDown, options);
  root.addEventListener("focusin", focusIn, options);
  root.addEventListener("focusout", focusOut, options);
  trigger.addEventListener("click", toggle, options);
  window.addEventListener("keydown", key, { ...options, capture: true });
  return () => {
    clearTimeout(timer);
    controller.abort();
    observer?.disconnect();
  };
}
export {
  connectToolbar,
  partitionActions,
  toolbarLayout
};

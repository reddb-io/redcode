import { modalFocusable } from "./modal.js";
function trapScopeTab(scope) {
  const keydown = (event) => {
    if (event.defaultPrevented || event.key !== "Tab" || !(event.target instanceof Element) || event.target.closest("[data-ds-focus-scope]") !== scope) return;
    const nodes = [...scope.querySelectorAll(modalFocusable)].filter((element) => !element.closest("[hidden],[inert]") && !element.matches(":disabled") && element.tabIndex >= 0 && getComputedStyle(element).display !== "none");
    const first = nodes[0], last = nodes.at(-1);
    if (!first || !last) {
      event.preventDefault();
      scope.focus();
    } else if (event.shiftKey && document.activeElement === first) {
      event.preventDefault();
      last.focus();
    } else if (!event.shiftKey && document.activeElement === last) {
      event.preventDefault();
      first.focus();
    }
  };
  scope.addEventListener("keydown", keydown, true);
  return () => scope.removeEventListener("keydown", keydown, true);
}
function focusMovedOutside(anchor, popupSelector) {
  const document2 = anchor?.ownerDocument;
  const active = document2?.activeElement;
  return !!active && active !== document2?.body && active !== document2?.documentElement && !anchor?.contains(active) && !active.closest(popupSelector);
}
function watchInlineEditExit(editor, leave) {
  const document2 = editor.ownerDocument;
  let pending;
  function inside(target) {
    if (!(target instanceof Element)) return false;
    if (editor.contains(target)) return true;
    const owner = target.closest("[data-search-select-surface]")?.dataset.searchSelectOwner;
    return Boolean(owner && owner === editor.querySelector("[data-search-select]")?.dataset.searchSelectOwner);
  }
  function onFocusOut(event) {
    if (!inside(event.target) || inside(event.relatedTarget)) return;
    clearTimeout(pending);
    pending = setTimeout(() => {
      if (editor.isConnected && !inside(document2.activeElement)) leave();
    }, 0);
  }
  document2.addEventListener("focusout", onFocusOut, true);
  return () => {
    clearTimeout(pending);
    document2.removeEventListener("focusout", onFocusOut, true);
  };
}
export {
  focusMovedOutside,
  trapScopeTab,
  watchInlineEditExit
};

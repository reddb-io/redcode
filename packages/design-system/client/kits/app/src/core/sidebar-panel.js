function sidebarToggleIcon(expanded) {
  return expanded ? "arrow-left-from-line" : "arrow-right-from-line";
}
const panelWidth = { min: 208, initial: 272, max: 400, step: 8 };
function resizePanel(commit) {
  let drag;
  const constrain = (width) => commit(Math.max(panelWidth.min, Math.min(panelWidth.max, Math.round(width))));
  const direction = (element) => element.matches(":dir(rtl)") ? -1 : 1;
  return {
    start(element, id, x, width) {
      if (drag) return;
      element.setPointerCapture(id);
      drag = { id, start: x, width, direction: direction(element) };
    },
    move(id, x) {
      if (drag?.id === id) constrain(drag.width + (x - drag.start) * drag.direction);
    },
    end(id) {
      if (drag?.id === id) drag = void 0;
    },
    key(element, key, width) {
      if (key === "Enter" || key === " ") commit(panelWidth.initial);
      else if (key === "Home") commit(panelWidth.min);
      else if (key === "End") commit(panelWidth.max);
      else if (key === "ArrowLeft" || key === "ArrowRight") {
        const step = key === "ArrowRight" ? panelWidth.step : -panelWidth.step;
        constrain(width + direction(element) * step);
      } else return false;
      return true;
    }
  };
}
export {
  panelWidth,
  resizePanel,
  sidebarToggleIcon
};

import { enabledChoiceValue } from "./choices.js";
function revealToggle(list, index) {
  const button = list.querySelectorAll("button")[index];
  if (!button) return;
  button.focus();
  const frame = list.getBoundingClientRect();
  const bounds = button.getBoundingClientRect();
  const start = frame.left + list.clientLeft;
  const end = start + list.clientWidth;
  if (bounds.left < start) list.scrollLeft += bounds.left - start;
  else if (bounds.right > end) list.scrollLeft += bounds.right - end;
}
function toggleGroupTarget(options, current, key, rtl = false) {
  const enabled = options.map((option, index) => ({ option, index })).filter(({ option }) => !option.disabled);
  const position = enabled.findIndex(({ index }) => index === current);
  if (position < 0) return void 0;
  let next;
  if (key === "ArrowDown" || key === (rtl ? "ArrowLeft" : "ArrowRight")) next = (position + 1) % enabled.length;
  if (key === "ArrowUp" || key === (rtl ? "ArrowRight" : "ArrowLeft")) next = (position - 1 + enabled.length) % enabled.length;
  if (key === "Home") next = 0;
  if (key === "End") next = enabled.length - 1;
  return next === void 0 ? void 0 : enabled[next].index;
}
export {
  revealToggle,
  toggleGroupTarget,
  enabledChoiceValue as toggleGroupValue
};

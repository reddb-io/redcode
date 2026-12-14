function enabledChoiceValue(options, ...candidates) {
  for (const value of candidates) {
    if (value != null && options.some((option) => !option.disabled && option.value === value)) return value;
  }
  return options.find((option) => !option.disabled)?.value;
}
const emptySelectOptions = Object.freeze([]);
function readSelectValue(element) {
  return element.multiple ? Array.from(element.selectedOptions, (option) => option.value) : element.value;
}
function writeSelectValue(element, value) {
  const values = new Set((Array.isArray(value) ? value : [value]).map(String));
  let matched = false;
  for (const option of element.options) {
    const selected = values.has(option.value) && (element.multiple || !matched);
    option.selected = selected;
    matched ||= selected;
  }
  if (!matched && !element.multiple) element.selectedIndex = -1;
}
function readSelectOptions(element, choices) {
  const metadata = new Map(choices.map((option) => [option.value, option]));
  const unique = /* @__PURE__ */ new Map();
  for (const option of element.options) {
    if (unique.has(option.value)) continue;
    const group = option.closest("optgroup");
    const declared = metadata.get(option.value);
    unique.set(option.value, {
      ...declared,
      value: option.value,
      label: option.label,
      disabled: option.disabled || group?.disabled,
      description: declared?.description ?? group?.label,
      keywords: group?.label ? [...declared?.keywords ?? [], group.label] : declared?.keywords
    });
  }
  return [...unique.values()];
}
function selectLabel(element) {
  const root = element.getRootNode();
  const referenced = element.getAttribute("aria-labelledby")?.trim().split(/\s+/).map((id) => root.getElementById(id)?.textContent?.trim()).filter(Boolean).join(" ");
  const labels = Array.from(element.labels ?? [], (label) => {
    const copy = label.cloneNode(true);
    for (const control of copy.querySelectorAll("select, input, button, .sr-only, [aria-hidden=true], [data-search-select]")) control.remove();
    return copy.textContent?.trim();
  }).filter(Boolean).join(" ");
  return referenced || element.getAttribute("aria-label") || labels || element.title || "Options";
}
function commitSelectValue(element, value) {
  writeSelectValue(element, value);
  element.dispatchEvent(new Event("change", { bubbles: true }));
}
function focusSelectTrigger(element) {
  element.nextElementSibling?.querySelector("[data-search-select-trigger]")?.focus();
}
function isFirstInvalidSelect(element) {
  const form = element.form;
  if (!form) return true;
  return Array.from(form.elements).find((control) => {
    if (!("willValidate" in control)) return false;
    const candidate = control;
    return candidate.willValidate && !candidate.validity.valid;
  }) === element;
}
export {
  commitSelectValue,
  emptySelectOptions,
  enabledChoiceValue,
  focusSelectTrigger,
  isFirstInvalidSelect,
  readSelectOptions,
  readSelectValue,
  selectLabel,
  writeSelectValue
};

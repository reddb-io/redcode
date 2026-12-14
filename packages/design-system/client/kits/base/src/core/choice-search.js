function normalize(text) {
  return text.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase();
}
function withinOneEdit(term, word) {
  if (Math.abs(term.length - word.length) > 1) return false;
  let i = 0;
  while (i < term.length && term[i] === word[i]) i++;
  let j = i;
  if (term.length >= word.length) i++;
  if (word.length >= term.length) j++;
  if (term.length === word.length && term[i - 1] === word[j] && term[i] === word[j - 1]) {
    i++;
    j++;
  }
  while (i < term.length && term[i] === word[j]) {
    i++;
    j++;
  }
  return i >= term.length && j >= word.length;
}
function searchChoices(items, query) {
  const terms = normalize(query).trim().split(/\s+/).filter(Boolean).map((text) => ({ text, chars: Array.from(text) }));
  if (!terms.length) return items;
  const ranked = items.flatMap((item) => {
    const text = normalize([item.label, item.description, item.group, ...item.keywords ?? []].filter(Boolean).join(" "));
    const missed = terms.filter((term) => !text.includes(term.text));
    if (missed.length) {
      if (missed.some((term) => term.chars.length < 4)) return [];
      const words = text.split(/[^\p{L}\p{N}]+/u).filter(Boolean).map((word) => Array.from(word));
      if (!missed.every((term) => words.some((word) => withinOneEdit(term.chars, word)))) return [];
    }
    return [{ item, edits: missed.length }];
  });
  return ranked.sort((a, b) => a.edits - b.edits).map(({ item }) => item);
}
function comboboxValue(options, value, text) {
  const option = options.find((item) => item.value === value);
  return option && !option.disabled && option.label === text ? value : "";
}
function validateCombobox(input, value) {
  input.setCustomValidity(input.required && !input.disabled && input.value && !value ? "Choose an option." : "");
}
function mergeChoices(...sources) {
  return [...new Map(sources.flat().map((option) => [option.value, option])).values()];
}
function requestChoices(search, query, report) {
  const controller = new AbortController();
  const timer = setTimeout(async () => {
    try {
      const options = await search(query.trim(), controller.signal);
      if (!controller.signal.aborted) report({ query, options });
    } catch {
      if (!controller.signal.aborted) report({ query, options: [], failed: true });
    }
  }, query.trim() ? 200 : 0);
  return () => {
    clearTimeout(timer);
    controller.abort();
  };
}
function collectionSearchParams(query, options = {}) {
  const limit = options.limit ?? 25;
  if (!Number.isInteger(limit) || limit < 1 || limit > 100) throw new RangeError("limit must be an integer from 1 to 100");
  const params = new URLSearchParams({ q: query.trim(), limit: String(limit) });
  if (options.cursor) params.set("cursor", options.cursor);
  for (const [name, values] of Object.entries(options.filters ?? {})) {
    if (!/^[a-z][a-z0-9_]*$/.test(name)) throw new TypeError("Invalid search filter name");
    for (const value of typeof values === "string" ? [values] : values) params.append("filter[" + name + "]", value);
  }
  return params;
}
export {
  collectionSearchParams,
  comboboxValue,
  mergeChoices,
  requestChoices,
  searchChoices,
  validateCombobox
};

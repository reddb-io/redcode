function toggleSections(closed, visible) {
  const keys = new Set(visible);
  const rest = closed.filter((id) => !keys.has(id));
  return visible.every((id) => closed.includes(id)) ? rest : [...rest, ...keys];
}
function matchesSetting(query, values) {
  const term = query.trim().toLowerCase();
  return !term || values.some((value) => value.toLowerCase().includes(term));
}
export {
  matchesSetting,
  toggleSections
};

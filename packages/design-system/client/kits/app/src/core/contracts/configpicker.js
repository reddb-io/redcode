function filterConfigPickerItems(items, query) {
  const q = query.trim().toLowerCase();
  if (!q) return items.map((item) => ({ item }));
  const matchesText = (...parts) => parts.some((p) => Boolean(p && p.toLowerCase().includes(q)));
  const results = [];
  for (const item of items) {
    const itemHit = matchesText(item.label, item.group, item.detail, item.badge, item.info, item.subHeading) || Boolean(item.keywords?.some((kw) => kw.toLowerCase().includes(q)));
    const subHits = item.subOptions?.filter(
      (sub) => matchesText(sub.label, sub.description, sub.badge, sub.info) || Boolean(sub.keywords?.some((kw) => kw.toLowerCase().includes(q)))
    );
    if (itemHit) {
      results.push({ item });
    } else if (subHits && subHits.length > 0) {
      results.push({ item, matchedSubOptions: subHits });
    }
  }
  return results;
}
function resolveConfigPickerDetail(item, activeItemId, activeSubValue) {
  const chosenSubId = item.id === activeItemId ? activeSubValue ?? item.subValue : item.subValue;
  if (chosenSubId && item.subOptions?.length) {
    const sub = item.subOptions.find((s) => s.id === chosenSubId);
    if (sub) return sub.label;
  }
  return item.detail;
}
export {
  filterConfigPickerItems,
  resolveConfigPickerDetail
};

function summarizeDashboard(rows, keyOf, measure) {
  const groups = /* @__PURE__ */ new Map();
  let count = 0;
  let missing = 0;
  let total = null;
  for (const row of rows) {
    const key = keyOf(row);
    let group = groups.get(key);
    if (!group) {
      group = { key, count: 0, missing: 0, total: null };
      groups.set(key, group);
    }
    count++;
    group.count++;
    const value = measure(row);
    if (value == null || !Number.isFinite(value)) {
      missing++;
      group.missing++;
    } else {
      total = (total ?? 0) + value;
      group.total = (group.total ?? 0) + value;
    }
  }
  return { count, missing, total, groups: [...groups.values()], group: (key) => groups.get(key) };
}
function dashboardLeader(choices, score) {
  if (choices.length < 2) return;
  let best;
  let highest = -Infinity;
  for (const item of choices) {
    const value = score(item);
    if (value != null && Number.isFinite(value) && value > highest) {
      best = item;
      highest = value;
    }
  }
  return best;
}
export {
  dashboardLeader,
  summarizeDashboard
};

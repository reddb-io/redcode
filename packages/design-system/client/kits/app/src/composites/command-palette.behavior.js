import { searchChoices } from "@reddb-io/design-system/base/interaction";
function commandGroups(commands, query) {
  const matches = searchChoices(commands, query);
  const groups = /* @__PURE__ */ new Map();
  for (const command of matches) {
    const key = command.group ?? "";
    const group = groups.get(key) ?? [];
    group.push(command);
    groups.set(key, group);
  }
  return [...groups].map(([label, items]) => ({ label, items }));
}
export {
  commandGroups
};

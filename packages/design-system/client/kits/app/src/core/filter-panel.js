function filterSummary({ groups, activeCount, showActive, criteria = [] }, values, query) {
  const count = activeCount ?? Object.values(values).reduce((n, items) => n + items.length, 0) + criteria.length + Number(!!query.trim());
  const tags = !showActive ? [] : Object.entries(values).flatMap(([key, items]) => {
    const group = groups.find((item) => item.key === key);
    return items.map((value) => {
      const option = group?.options.find((item) => item.value === value);
      return {
        id: JSON.stringify([key, value]),
        label: (group?.legend ?? key) + " \xB7 " + (option?.label ?? value),
        disabled: !!option?.disabled,
        remove: () => ({ ...values, [key]: items.filter((item) => item !== value) })
      };
    });
  });
  return { count, tags };
}
export {
  filterSummary
};

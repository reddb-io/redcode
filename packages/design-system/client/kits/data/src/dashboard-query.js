function defineDashboardQuery(fields) {
  const keys = Object.keys(fields);
  const names = /* @__PURE__ */ new Set();
  for (const key of keys) {
    const name = fields[key].param ?? key;
    if (!name || names.has(name)) throw new TypeError(`Ambiguous dashboard parameter: ${name}`);
    names.add(name);
  }
  function validate(key, value) {
    const { accepts } = fields[key];
    if (!(typeof accepts === "function" ? accepts(value) : accepts.includes(value))) {
      throw new RangeError(`Invalid dashboard filter: ${key}`);
    }
  }
  return {
    /** Read declared fields. An empty value clears that field. Reject ambiguous or invalid input. */
    read(params) {
      const entries = [];
      for (const key of keys) {
        const values = params.getAll(fields[key].param ?? key);
        if (values.length > 1) throw new RangeError(`Repeated dashboard filter: ${key}`);
        const value = values[0];
        if (value) {
          validate(key, value);
          entries.push([key, value]);
        }
      }
      return Object.fromEntries(entries);
    },
    /** Build fresh parameters in declaration order. Pass the fields supported by a particular report. */
    params(query, supported = keys) {
      const params = new URLSearchParams();
      for (const key of keys) {
        if (!supported.includes(key) || !Object.hasOwn(query, key)) continue;
        const value = query[key];
        if (value) {
          validate(key, value);
          params.set(fields[key].param ?? key, value);
        }
      }
      return params;
    }
  };
}
export {
  defineDashboardQuery
};

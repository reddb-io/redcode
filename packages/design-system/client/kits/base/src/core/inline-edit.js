function availableOption(value, options) {
  return options?.find((option) => option.value === value && !option.disabled);
}
function inlineEditDraftError(value, rules) {
  if (rules.required && inlineEditEmpty(value)) return rules.requiredMessage;
  if (rules.control === "select" && !inlineEditEmpty(value) && !availableOption(value, rules.options)) {
    return rules.unavailableMessage || "Option unavailable.";
  }
  return rules.validate?.(value) ?? "";
}
function createInlineEditSession(value, changed) {
  let state = { draft: value, error: "", saving: false };
  let generation = 0;
  const publish = (next) => {
    state = next;
    changed(state);
  };
  return {
    get state() {
      return state;
    },
    invalidate() {
      generation++;
    },
    reset(value2) {
      generation++;
      publish({ draft: value2, error: "", saving: false });
    },
    change(draft) {
      if (!state.saving) publish({ ...state, draft, error: "" });
    },
    async save(options) {
      if (state.saving) return { status: "busy" };
      const candidate = state.draft;
      const error = inlineEditDraftError(candidate, options);
      if (error) {
        publish({ ...state, error });
        return { status: "invalid" };
      }
      const ticket = ++generation;
      publish({ ...state, saving: true, error: "" });
      try {
        await options.confirm?.(candidate);
      } catch {
        if (ticket !== generation) return { status: "stale" };
        publish({ ...state, error: options.saveErrorMessage, saving: false });
        return { status: "failed" };
      }
      if (ticket !== generation) return { status: "stale" };
      publish({ ...state, saving: false });
      return { status: "committed", value: candidate };
    },
    async clear(options) {
      if (state.saving) return { status: "busy" };
      const ticket = ++generation;
      publish({ ...state, saving: true, error: "" });
      try {
        await options.confirm?.("");
      } catch {
        if (ticket !== generation) return { status: "stale" };
        publish({ ...state, saving: false, error: options.saveErrorMessage });
        return { status: "failed" };
      }
      if (ticket !== generation) return { status: "stale" };
      publish({ draft: "", saving: false, error: "" });
      return { status: "committed", value: "" };
    }
  };
}
function inlineEditEmpty(value) {
  return !value.trim();
}
function inlineEditReadValue(value, inputType, emptyLabel, options, unavailableMessage) {
  if (inlineEditEmpty(value)) return emptyLabel;
  if (inputType === "password") return "\u2022\u2022\u2022\u2022\u2022\u2022\u2022\u2022";
  if (options) return availableOption(value, options)?.label ?? (unavailableMessage || "Option unavailable.");
  return value;
}
export {
  createInlineEditSession,
  inlineEditDraftError,
  inlineEditEmpty,
  inlineEditReadValue
};

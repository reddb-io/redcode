import { Fragment, jsx, jsxs } from "react/jsx-runtime";
import { ListFeedback } from "./internal/ListFeedback.js";
import { TaskCard } from "./TaskCard.js";
import { ContentState, collectionView, EmptyState } from "@reddb-io/design-system/base";
import {
  validateTasks
} from "../../src/composites/task-list.behavior.js";
import { taskList } from "../../src/composites/task-list.variants.js";
function TaskList({
  label,
  items,
  actions,
  empty,
  emptyLabel = "No tasks",
  emptyDescription,
  state,
  errorMessage = "Could not load tasks.",
  refreshingLabel = "Refreshing",
  retryLabel = "Retry",
  loadingRows = 5,
  onRetry,
  className,
  ...rest
}) {
  const tasks = validateTasks(items), styles = taskList();
  const view = collectionView(state, tasks.length);
  return /* @__PURE__ */ jsx("div", { ...rest, "data-task-list": true, "data-collection-state": view.placeholder ?? state ?? "ready", className: styles.root({ class: className }), children: view.placeholder ? /* @__PURE__ */ jsx(
    ContentState,
    {
      state: view.placeholder,
      label,
      emptyTitle: emptyLabel,
      empty: empty ?? /* @__PURE__ */ jsx(EmptyState, { title: emptyLabel, description: emptyDescription, size: "sm" }),
      errorMessage,
      retryLabel,
      onRetry,
      shape: "list",
      rows: loadingRows,
      children: /* @__PURE__ */ jsx("span", {})
    }
  ) : /* @__PURE__ */ jsxs(Fragment, { children: [
    /* @__PURE__ */ jsx(ListFeedback, { view, errorMessage, retryLabel, refreshingLabel, onRetry }),
    /* @__PURE__ */ jsx("ul", { "aria-label": label, "aria-busy": view.busy || void 0, className: styles.list(), children: tasks.map((item) => /* @__PURE__ */ jsx(
      "li",
      {
        "data-task-id": item.id,
        "data-state": item.state,
        className: styles.item(),
        children: /* @__PURE__ */ jsx(TaskCard, { item, surface: false, actions })
      },
      item.id
    )) })
  ] }) });
}
export {
  TaskList
};

import { tv, typeRoleMerge } from "@reddb-io/design-system/base/recipes";
const categoryFilter = tv({
  slots: {
    root: "min-w-0",
    list: "grid w-full gap-[var(--reddb-spatial-gap-sm)]",
    option: "min-w-0",
    row: "flex min-w-0 items-center gap-[var(--reddb-spatial-gap-sm)]",
    count: "numeric shrink-0 text-caption text-ink-muted",
    trigger: "group/facet flex w-full items-center gap-[var(--reddb-spatial-gap-sm)] rounded-sm px-[var(--reddb-spatial-gap-sm)] min-h-[max(var(--reddb-spatial-control-height-md),var(--reddb-spatial-target-min))] text-start text-caption font-bold",
    indicator: "ms-auto inline-flex shrink-0 text-ink-muted group-aria-expanded/facet:rotate-180"
  },
  variants: {
    collapsible: {
      true: {
        root: "gap-0 border-t border-muted py-[var(--reddb-spatial-gap-sm)]",
        list: "gap-0 px-[var(--reddb-spatial-gap-sm)]",
        row: "min-h-[max(var(--reddb-spatial-control-height-sm),var(--reddb-spatial-target-min))]"
      }
    }
  }
}, typeRoleMerge);
export {
  categoryFilter
};

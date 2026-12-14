import { tv } from "./tv.js";
import { typeRoleMerge } from "./type-roles.js";
const statistic = tv({
  slots: {
    root: "min-w-0",
    detail: "grid gap-[var(--reddb-spatial-gap-sm)]",
    value: "font-code text-title font-medium numeric text-foreground",
    description: "text-body text-ink-muted"
  }
}, typeRoleMerge);
export {
  statistic
};

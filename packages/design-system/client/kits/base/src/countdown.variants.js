import { tv } from "./tv.js";
import { typeRoleMerge } from "./type-roles.js";
const countdown = tv({
  slots: {
    root: "inline-flex items-baseline gap-[var(--reddb-spatial-gap-sm)] text-foreground",
    label: "text-body text-ink-muted",
    value: "font-code text-title font-medium numeric"
  }
}, typeRoleMerge);
export {
  countdown
};

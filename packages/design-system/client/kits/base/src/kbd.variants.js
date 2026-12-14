import { tv } from "./tv.js";
import { typeRoleMerge } from "./type-roles.js";
const SIZE = {
  sm: "h-4 min-w-4 px-1 text-caption leading-tight",
  md: "h-5 min-w-5 px-1.5 text-caption leading-tight"
};
const kbd = tv({
  base: "inline-flex items-center justify-center rounded-sm border border-muted bg-transparent font-code text-foreground whitespace-nowrap",
  variants: { size: SIZE },
  defaultVariants: { size: "md" }
}, typeRoleMerge);
const kbdChord = tv({
  slots: {
    root: "inline-flex items-center gap-[var(--reddb-spatial-gap-sm)] whitespace-nowrap",
    separator: "text-ink-muted text-caption leading-tight"
  }
}, typeRoleMerge);
const KBD_SIZES = Object.keys(SIZE);
export {
  KBD_SIZES,
  kbd,
  kbdChord
};

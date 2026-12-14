import { tv } from "./tv.js";
import { typeRoleMerge } from "./type-roles.js";
const SIZE = {
  sm: {
    root: "size-[var(--reddb-spatial-control-height-sm)] text-caption"
  },
  md: {
    root: "size-[var(--reddb-spatial-control-height-md)] text-label"
  },
  lg: {
    root: "size-[var(--reddb-spatial-control-height-lg)] text-body"
  }
};
const avatar = tv({
  slots: {
    root: "relative inline-flex shrink-0 overflow-hidden rounded-full bg-muted text-foreground",
    image: "absolute inset-0 size-full object-cover",
    fallback: "flex size-full items-center justify-center font-medium"
  },
  variants: { size: SIZE },
  defaultVariants: { size: "md" }
}, typeRoleMerge);
const AVATAR_SIZES = Object.keys(SIZE);
export {
  AVATAR_SIZES,
  avatar
};

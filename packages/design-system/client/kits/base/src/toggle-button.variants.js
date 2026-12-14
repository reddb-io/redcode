import { tv } from "./tv.js";
const toggleButton = tv({
  base: [
    "transition-[transform,scale] duration-[var(--reddb-motion-press-duration)] ease-[var(--reddb-easing-spring)] active:scale-[var(--reddb-motion-press-scale)]",
    "aria-pressed:bg-state-selected aria-pressed:text-foreground",
    "aria-pressed:border-b-2 aria-pressed:border-b-foreground"
  ].join(" "),
  variants: {
    pressed: {
      true: "font-medium",
      false: ""
    }
  },
  defaultVariants: { pressed: false }
});
export {
  toggleButton
};

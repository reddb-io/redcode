import { tv } from "tailwind-variants";
const CHROME = {
  default: "",
  bare: "[--reddb-composition-inset:0px]"
};
const SURFACE = {
  base: "bg-elevation-base-surface text-foreground",
  raised: "bg-elevation-raised-surface text-foreground",
  sunken: "bg-elevation-sunken-surface text-elevation-sunken-foreground",
  overlay: "bg-elevation-overlay-surface text-elevation-overlay-foreground"
};
const ACCENT_TONE = {
  neutral: "",
  info: "[--reddb-composition-accent:var(--reddb-color-feedback-info-foreground)]",
  success: "[--reddb-composition-accent:var(--reddb-color-feedback-success-foreground)]",
  warning: "[--reddb-composition-accent:var(--reddb-color-feedback-warning-foreground)]",
  danger: "[--reddb-composition-accent:var(--reddb-color-feedback-danger-foreground)]"
};
const compositionRegion = tv({
  variants: {
    chrome: CHROME,
    surface: SURFACE,
    accentTone: ACCENT_TONE
  },
  defaultVariants: {
    chrome: "default",
    accentTone: "neutral"
  }
});
import {
  COMPOSITION_CHROMES,
  COMPOSITION_CSS_VARS,
  COMPOSITION_SURFACES
} from "./core/composition.js";
export {
  COMPOSITION_CHROMES,
  COMPOSITION_CSS_VARS,
  COMPOSITION_SURFACES,
  compositionRegion
};

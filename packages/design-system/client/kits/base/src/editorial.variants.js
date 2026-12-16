import { typeRoleMerge } from "./type-roles.js";
import { tv } from "./tv.js";
const ink = {
  neutral: "text-foreground",
  info: "text-feedback-info-foreground",
  success: "text-feedback-success-foreground",
  warning: "text-feedback-warning-foreground",
  danger: "text-feedback-danger-foreground"
};
const fill = {
  neutral: "bg-muted",
  info: "bg-feedback-info-surface",
  success: "bg-feedback-success-surface",
  warning: "bg-feedback-warning-surface",
  danger: "bg-feedback-danger-surface"
};
const edge = {
  neutral: "border-ink-muted",
  info: "border-feedback-info-foreground",
  success: "border-feedback-success-foreground",
  warning: "border-feedback-warning-foreground",
  danger: "border-feedback-danger-foreground"
};
const line = {
  neutral: "decoration-ink-muted",
  info: "decoration-feedback-info-foreground",
  success: "decoration-feedback-success-foreground",
  warning: "decoration-feedback-warning-foreground",
  danger: "decoration-feedback-danger-foreground"
};
const highlight = tv({
  base: "box-decoration-clone",
  variants: {
    variant: {
      underline: "font-bold underline decoration-2 underline-offset-2",
      mark: "rounded-sm px-[0.15em] text-foreground",
      strong: "font-bold"
    },
    tone: { neutral: "", info: "", success: "", warning: "", danger: "" }
  },
  compoundVariants: Object.keys(ink).flatMap((tone) => [
    { variant: "strong", tone, class: ink[tone] },
    { variant: "underline", tone, class: line[tone] },
    { variant: "mark", tone, class: fill[tone] }
  ]),
  defaultVariants: { variant: "underline", tone: "info" }
});
const blockquote = tv({
  slots: {
    root: "min-w-0 text-body text-foreground",
    quote: "m-0 border-s-2 ps-[var(--reddb-spatial-inset-md)] text-foreground wrap-break-word",
    credit: "mt-[var(--reddb-spatial-gap-md)] ps-[var(--reddb-spatial-inset-md)] text-caption text-ink-muted"
  },
  variants: { tone: {
    neutral: { quote: edge.neutral },
    info: { quote: edge.info },
    success: { quote: edge.success },
    warning: { quote: edge.warning },
    danger: { quote: edge.danger }
  } },
  defaultVariants: { tone: "neutral" }
}, typeRoleMerge);
const calloutHeading = tv({
  base: "flex min-w-0 items-center gap-[var(--reddb-spatial-gap-md)] font-bold wrap-break-word",
  variants: { tone: ink }
});
const callout = tv({
  slots: {
    root: "min-w-0 rounded-md px-[var(--reddb-spatial-inset-md)] py-[var(--reddb-spatial-inset-sm)] text-body text-foreground wrap-break-word",
    content: "mt-[var(--reddb-spatial-gap-sm)] grid min-w-0 gap-[var(--reddb-spatial-gap-md)]",
    disclosure: "rounded-none border-0",
    trigger: "border-0 bg-transparent px-0 text-start text-body font-bold",
    panel: "border-0 p-0"
  },
  variants: {
    tone: {
      neutral: { root: edge.neutral, trigger: ink.neutral },
      info: { root: edge.info, trigger: ink.info },
      success: { root: edge.success, trigger: ink.success },
      warning: { root: edge.warning, trigger: ink.warning },
      danger: { root: edge.danger, trigger: ink.danger }
    },
    rule: { true: { root: "border-s-2 rounded-s-none" } },
    filled: { true: {} }
  },
  compoundVariants: Object.keys(fill).map((tone) => ({
    tone,
    filled: true,
    class: { root: fill[tone] }
  })),
  defaultVariants: { tone: "neutral", rule: true, filled: true }
}, typeRoleMerge);
export {
  blockquote,
  callout,
  calloutHeading,
  highlight
};

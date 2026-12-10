import { tv } from "tailwind-variants";
const celebration = tv({
  slots: {
    root: "relative inline-flex items-center justify-center",
    overlay: "pointer-events-none absolute inset-0 overflow-visible",
    ring: "pointer-events-none absolute inset-0 rounded-lg border-2 motion-safe:animate-[reddb-pulse-ring_var(--reddb-duration-slow)_var(--reddb-easing-emphasized)_1_forwards] motion-reduce:hidden",
    spark: "pointer-events-none absolute left-1/2 top-1/2 rounded-full motion-safe:animate-[reddb-spark-fly_var(--reddb-spark-duration,480ms)_var(--reddb-easing-emphasized)_var(--reddb-spark-delay,0ms)_1_forwards] motion-reduce:hidden"
  },
  variants: {
    tone: {
      neutral: { ring: "border-primary" },
      info: { ring: "border-feedback-info-border" },
      success: { ring: "border-feedback-success-border" },
      warning: { ring: "border-feedback-warning-border" },
      danger: { ring: "border-feedback-danger-border" }
    },
    sparkColor: {
      primary: { spark: "bg-primary" },
      success: { spark: "bg-feedback-success-fill" },
      info: { spark: "bg-feedback-info-fill" },
      warning: { spark: "bg-feedback-warning-fill" }
    }
  },
  defaultVariants: {
    tone: "success",
    sparkColor: "primary"
  }
});
export {
  celebration
};

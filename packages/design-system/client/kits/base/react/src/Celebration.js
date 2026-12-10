"use client";
import { jsx, jsxs } from "react/jsx-runtime";
import { useState } from "react";
import { computeSparks } from "../../src/core/celebration.js";
import { celebration } from "../../src/celebration.variants.js";
import { useReducedMotion } from "./reduced-motion.js";
function Celebration({
  intensity = "spark",
  tone = "success",
  active = false,
  triggerKey = 0,
  motion,
  triggerOnClick = false,
  children,
  className
}) {
  const reduced = useReducedMotion();
  const [clickBurst, setClickBurst] = useState(0);
  const firing = active || clickBurst > 0;
  const burstKey = `${String(triggerKey)}:${clickBurst}`;
  const particles = firing ? computeSparks({
    intensity,
    motion: motion ?? "expressive",
    reducedMotion: reduced.current,
    seed: typeof triggerKey === "number" ? triggerKey + clickBurst + 1 : clickBurst + 1
  }) : [];
  const styles = celebration({ tone });
  return /* @__PURE__ */ jsxs(
    "span",
    {
      "data-celebration": true,
      "data-celebration-intensity": intensity,
      "data-motion": motion,
      className: styles.root({ class: className }),
      onClick: triggerOnClick ? () => setClickBurst((c) => c + 1) : void 0,
      children: [
        children,
        firing ? /* @__PURE__ */ jsxs("span", { "aria-hidden": "true", "data-celebration-overlay": true, className: styles.overlay(), children: [
          /* @__PURE__ */ jsx("span", { "data-celebration-ring": true, className: styles.ring() }),
          particles.map((particle) => /* @__PURE__ */ jsx(
            "span",
            {
              "data-celebration-spark": true,
              className: celebration({ sparkColor: particle.color }).spark(),
              style: {
                width: `${particle.size}px`,
                height: `${particle.size}px`,
                "--reddb-spark-tx": `${particle.dx}px`,
                "--reddb-spark-ty": `${particle.dy}px`,
                "--reddb-spark-delay": `${particle.delayMs}ms`,
                "--reddb-spark-duration": `${particle.durationMs}ms`
              }
            },
            particle.id
          ))
        ] }, burstKey) : null
      ]
    }
  );
}
export {
  Celebration
};

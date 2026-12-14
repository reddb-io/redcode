"use client";
import { jsx, jsxs } from "react/jsx-runtime";
import { useEffect, useRef, useState } from "react";
import { celebrationMotion, computeSparks, MOTION_LEVELS } from "../../src/core/celebration.js";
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
  const rootRef = useRef(null);
  const [clickBurst, setClickBurst] = useState(0);
  const [sampledMotion, setSampledMotion] = useState(void 0);
  const readNearestMotion = () => {
    const raw = rootRef.current?.closest("[data-motion]")?.getAttribute("data-motion");
    return raw && MOTION_LEVELS.includes(raw) ? raw : void 0;
  };
  useEffect(() => {
    if (active) setSampledMotion(readNearestMotion());
  }, [active, triggerKey]);
  const explicitMotion = motion ?? sampledMotion;
  const effectiveMotion = celebrationMotion(explicitMotion, reduced.current);
  const firing = (active || clickBurst > 0) && effectiveMotion !== "calm";
  const burstKey = `${String(triggerKey)}:${clickBurst}`;
  const particles = firing ? computeSparks({
    intensity,
    motion: effectiveMotion,
    seed: typeof triggerKey === "number" ? triggerKey + clickBurst + 1 : clickBurst + 1
  }) : [];
  const styles = celebration({ tone });
  return /* @__PURE__ */ jsxs(
    "span",
    {
      ref: rootRef,
      "data-celebration": true,
      "data-celebration-intensity": intensity,
      "data-motion": motion,
      className: styles.root({ class: className }),
      onClick: triggerOnClick ? () => {
        setSampledMotion(readNearestMotion());
        setClickBurst((c) => c + 1);
      } : void 0,
      children: [
        children,
        firing ? /* @__PURE__ */ jsxs("span", { "aria-hidden": "true", "data-celebration-overlay": true, className: styles.overlay(), children: [
          /* @__PURE__ */ jsx(
            "span",
            {
              "data-celebration-ring": true,
              className: styles.ring(),
              style: { animation: "reddb-pulse-ring 520ms var(--reddb-easing-emphasized,cubic-bezier(0.2,0,0,1)) 1 forwards" }
            }
          ),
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
                animation: `reddb-spark-fly ${particle.durationMs}ms var(--reddb-easing-emphasized,cubic-bezier(0.2,0,0,1)) ${particle.delayMs}ms 1 forwards`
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

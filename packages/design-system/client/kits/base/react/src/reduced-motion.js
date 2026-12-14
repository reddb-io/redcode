"use client";
import { useEffect, useState } from "react";
import { REDUCED_MOTION_QUERY, watchMediaPreference } from "../../src/core/motion-preference.js";
function useReducedMotion() {
  const [current, setCurrent] = useState(false);
  useEffect(() => {
    const media = window.matchMedia?.(REDUCED_MOTION_QUERY);
    if (!media) return;
    const update = () => setCurrent(media.matches);
    update();
    return watchMediaPreference(media, update);
  }, []);
  return { current };
}
export {
  REDUCED_MOTION_QUERY,
  useReducedMotion
};

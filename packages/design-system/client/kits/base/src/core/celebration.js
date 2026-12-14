const MOTION_LEVELS = ["calm", "tactile", "expressive", "playful"];
const CELEBRATION_INTENSITIES = ["subtle", "spark", "celebrate"];
const SPARK_COLOR_SLOTS = ["primary", "success", "info", "warning"];
const INTENSITY_BASE_COUNT = {
  subtle: 0,
  spark: 10,
  celebrate: 24
};
const MOTION_SCALE = {
  calm: 0,
  tactile: 0,
  expressive: 1,
  playful: 1.45
};
const GOLDEN_ANGLE = Math.PI * (3 - Math.sqrt(5));
function celebrationMotion(requested, reduced) {
  return reduced ? "calm" : requested ?? "tactile";
}
function computeSparks(options = {}) {
  const intensity = options.intensity ?? "spark";
  const motion = celebrationMotion(options.motion, options.reducedMotion ?? false);
  if (motion === "calm" || intensity === "subtle") {
    return [];
  }
  const baseCount = INTENSITY_BASE_COUNT[intensity];
  const count = Math.max(0, Math.round(baseCount * MOTION_SCALE[motion]));
  const radiusBase = intensity === "celebrate" ? 76 : 46;
  const durationBase = intensity === "celebrate" ? 680 : 500;
  const seed = options.seed ?? 1;
  const particles = [];
  for (let i = 0; i < count; i++) {
    const angle = i * GOLDEN_ANGLE + seed % 7 * 0.45;
    const radialFactor = 0.65 + (i * 37 + seed * 13) % 100 / 100 * 0.55;
    const radius = radiusBase * radialFactor;
    const dx = Math.round(Math.cos(angle) * radius * 10) / 10;
    const dy = Math.round((Math.sin(angle) * radius - (intensity === "celebrate" ? 12 : 6)) * 10) / 10;
    const size = 5 + (i + seed) % 4;
    const delayMs = i % 5 * 22;
    const durationMs = durationBase + i * 29 % 150;
    const color = SPARK_COLOR_SLOTS[(i + seed) % SPARK_COLOR_SLOTS.length];
    particles.push({ id: i, dx, dy, size, delayMs, durationMs, color });
  }
  return particles;
}
export {
  CELEBRATION_INTENSITIES,
  MOTION_LEVELS,
  SPARK_COLOR_SLOTS,
  celebrationMotion,
  computeSparks
};

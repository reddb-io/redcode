const COMPOSITION_CHROMES = ["default", "bare"];
const COMPOSITION_SURFACES = ["base", "raised", "sunken", "overlay"];
const COMPOSITION_CSS_VARS = {
  /** Overrides child outer inset when embedded inside a parent container (e.g. `0px` in `bare` chrome). */
  inset: "--reddb-composition-inset",
  /** Overrides child semantic accent (e.g. a tonal KpiCard painting an embedded Sparkline). */
  accent: "--reddb-composition-accent"
};
export {
  COMPOSITION_CHROMES,
  COMPOSITION_CSS_VARS,
  COMPOSITION_SURFACES
};

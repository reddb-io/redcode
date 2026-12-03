const NAVBAR_ALIGNMENTS = ["start", "center"];
const NAVBAR_COLLAPSE = ["responsive", "expanded", "collapsed"];
function arrangements(collapse) {
  return { rail: collapse !== "collapsed", compact: collapse !== "expanded" };
}
const NAVBAR_LOGO_SYMBOL_PX = 20;
function navbarLogo(logo) {
  return logo === true ? {} : logo || void 0;
}
export {
  NAVBAR_ALIGNMENTS,
  NAVBAR_COLLAPSE,
  NAVBAR_LOGO_SYMBOL_PX,
  arrangements,
  navbarLogo
};

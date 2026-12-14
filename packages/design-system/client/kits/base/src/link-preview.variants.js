import { tv } from "./tv.js";
import { popover } from "./popover.variants.js";
const linkPreview = tv({
  extend: popover,
  base: "select-text"
});
export {
  linkPreview
};

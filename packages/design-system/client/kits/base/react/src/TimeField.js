import { jsx } from "react/jsx-runtime";
import { SegmentField } from "./SegmentField.js";
function TimeField(props) {
  const { value = "", hourCycle = 24, required = false, disabled = false } = props;
  return /* @__PURE__ */ jsx(SegmentField, { ...props, hourCycle, required, disabled, initialValue: value, kind: "time" });
}
export {
  TimeField
};

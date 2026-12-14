"use client";
import { createContext, useContext } from "react";
const ControlSizeReactContext = createContext(void 0);
function useControlSizeContext() {
  return useContext(ControlSizeReactContext);
}
export {
  ControlSizeReactContext,
  useControlSizeContext
};

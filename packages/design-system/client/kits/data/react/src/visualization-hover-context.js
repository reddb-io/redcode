"use client";
import { createContext, useContext } from "react";
const VisualizationHoverContext = createContext(null);
function useVisualizationHover() {
  return useContext(VisualizationHoverContext);
}
export {
  VisualizationHoverContext,
  useVisualizationHover
};

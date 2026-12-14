"use client";
import { createContext, useContext } from "react";
const FormEditReactContext = createContext(void 0);
function useFormEditContext() {
  return useContext(FormEditReactContext);
}
export {
  FormEditReactContext,
  useFormEditContext
};

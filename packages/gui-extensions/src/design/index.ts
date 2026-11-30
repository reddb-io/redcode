import { Browser } from "../browser/contract"
import { Extension } from "../sdk"
import en from "./i18n/en"

export default Extension.define({
  id: "design",
  // The desktop Design workspace reuses a session-owned browser view.
  uses: { browser: Browser },
  i18n: {
    en,
    br: () => import("./i18n/br"),
  },
})

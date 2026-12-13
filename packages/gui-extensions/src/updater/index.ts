import { Schema } from "effect"
import { Extension, Store } from "../sdk"
import { Updater } from "./contract"
import en from "./i18n/en"

const ReleaseNotes = Schema.Struct({ enabled: Schema.Boolean })

const Seen = Schema.Struct({ version: Schema.optional(Schema.String) })

export default Extension.define({
  id: "updater",
  provides: { updater: Updater },
  stores: {
    releaseCache: Store.main(Schema.Struct({ until: Schema.Number, data: Schema.optional(Schema.String) }), {
      until: 0,
    }),
    // Whether What's New shows after an update; stored before in the app settings.
    releaseNotes: Store.global(
      ReleaseNotes,
      { enabled: true },
      {
        key: "settings.v3",
        pick: (value: { general?: { releaseNotes?: unknown } } | null) => {
          const enabled = value?.general?.releaseNotes

          return enabled === undefined ? undefined : { enabled }
        },
      },
    ),
    // The version whose What's New was last shown or skipped; stored before under the app's own key.
    seen: Store.global(Seen, {}, "highlights.v1"),
  },
  i18n: { en },
})

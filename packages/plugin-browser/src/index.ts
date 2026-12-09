import { Plugin } from "@opencode/plugin/effect"
import { Effect } from "effect"
import { BrowserConnection } from "./connection.js"
import { BrowserTools } from "./tools.js"
import { browserSkill } from "./skill.js"

export default Plugin.define({
  id: "opencode.browser",
  effect: (ctx) =>
    Effect.gen(function* () {
      const connection = yield* BrowserConnection.make(ctx)
      yield* ctx.skill.transform((editor) => editor.add(browserSkill))
      yield* BrowserTools.register(ctx, connection)
    }),
})

import { Schema } from "effect"
import { Rpc } from "./rpc.js"
import { SessionID } from "./session-id.js"

export const mime = "text/html;profile=mcp-app"
export const View = Schema.Struct({ server: Schema.String, tool: Schema.String, uri: Schema.String })
export type View = typeof View.Type

export function descriptor(meta?: Record<string, unknown>) {
  const ui = meta?.ui
  const uri = ui && typeof ui === "object" && "resourceUri" in ui ? ui.resourceUri : meta?.["ui/resourceUri"]
  const visibility = ui && typeof ui === "object" && "visibility" in ui ? ui.visibility : undefined
  return {
    uri: typeof uri === "string" && uri.startsWith("ui://") ? uri : undefined,
    model: visibility === undefined || (Array.isArray(visibility) && visibility.includes("model")),
  }
}

export const definition = Rpc.define({
  id: "redcode.mcp-app",
  methods: {
    document: {
      input: Schema.Struct({ ...View.fields, sessionID: SessionID }),
      output: Schema.String,
      errors: { unavailable: Schema.Struct({}) },
    },
  },
  events: {},
})

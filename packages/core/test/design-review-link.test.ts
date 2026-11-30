import { afterAll, describe, expect } from "bun:test"
import { mkdtempSync, rmSync, writeFileSync } from "node:fs"
import { tmpdir } from "node:os"
import path from "node:path"
import { Effect, Layer } from "effect"
import { Design } from "@opencode/schema/design"
import { SessionMessage } from "@opencode/schema/session-message"
import { AppNodeBuilder } from "@opencode/core/effect/app-node-builder"
import { DesignAppConnection } from "@opencode/core/design/app-connection"
import { DesignApp } from "@opencode/core/design/app"
import { DesignStore } from "@opencode/core/design/store"
import { DesignRenderer } from "@opencode/core/design/renderer"
import { DesignRounds } from "@opencode/core/design/rounds"
import { FileAccess } from "@opencode/core/file-access"
import { Location } from "@opencode/core/location"
import { Permission } from "@opencode/core/permission"
import { Session } from "@opencode/core/session"
import { Tool } from "@opencode/core/tool"
import { DesignLinkTool } from "@opencode/core/tool/plugin/design-link"
import { DesignPreviewTool } from "@opencode/core/tool/plugin/design-preview"
import { makeLocationNode } from "@opencode/util/effect/app-node"
import { LayerNode } from "@opencode/util/effect/layer-node"
import { testEffect } from "./lib/effect"
import { permissionLayer } from "./lib/permission"
import { executeTool, registerToolPlugin, toolIdentity } from "./lib/tool"
import { tempLocationLayer } from "./fixture/location"

const sessionID = Session.ID.make("ses_design_link")
const authorization = `Basic ${btoa("opencode:secret")}`
const ticketed = (origin: string) => `${origin}/design/session/${sessionID}/review?ticket=1.signed`

// Stands in for the owning Redcode server: it answers the link route only with its credential, and records calls.
const requests: string[] = []
const publishes: Array<{ id: string; name: string; answer?: boolean }> = []
const redcode = Bun.serve({
  port: 0,
  fetch: (request) => {
    const url = new URL(request.url)
    requests.push(url.pathname)
    if (request.headers.get("authorization") !== authorization) return new Response(null, { status: 401 })
    if (url.pathname !== `/design/session/${sessionID}/link`) return new Response(null, { status: 404 })
    return Response.json({ url: ticketed(url.origin), network: ticketed("http://192.168.1.20:4096") })
  },
})
afterAll(() => redcode.stop(true))

const served: { host?: DesignApp.Host } = {}
const assertions: Permission.AssertInput[] = []

// A published design whose prototype is one plain HTML file, so a publish reads no project tooling.
const root = mkdtempSync(path.join(tmpdir(), "design-review-link-"))
writeFileSync(path.join(root, "index.html"), "<main>Profile</main>")
afterAll(() => rmSync(root, { recursive: true, force: true }))
const designID = Design.ID.make("design_profile")
const document: Design.Info = {
  id: designID,
  sessionID,
  name: "Profile",
  journey: "new",
  engine: "html",
  kind: "screen",
  target: "web",
  root,
  application: root,
  entry: "index.html",
  brief: { objective: "Profile", audience: "Account owners", content: "", constraints: "", references: [] },
  designSystem: {},
  decisions: [],
  questions: [],
  scenarios: [],
  sources: [],
  tweaks: {},
  revision: null,
  approvedRevision: null,
  ended: false,
  updated: 1,
}
const revision: Design.Revision = {
  id: "rev_profile",
  designID,
  parent: null,
  name: "Profile",
  created: 1,
  files: { "index.html": "hash" },
  document,
}
let activeDocument = document
const verifications: Design.Render[] = []

const linkNode = makeLocationNode({
  name: "test/design-review-link-plugins",
  layer: Layer.effectDiscard(
    Effect.gen(function* () {
      yield* registerToolPlugin(DesignLinkTool.Plugin)
      yield* registerToolPlugin(DesignPreviewTool.Plugin)
    }),
  ),
  deps: [
    Tool.node,
    Permission.node,
    DesignAppConnection.node,
    DesignStore.node,
    DesignRenderer.node,
    FileAccess.node,
    Location.node,
  ],
})

const tools = testEffect(
  AppNodeBuilder.build(LayerNode.group([Tool.node, linkNode]), [
    Location.node.replace(tempLocationLayer),
    Permission.node.replace(
      permissionLayer({
        assert: (input) => Effect.sync(() => assertions.push(input)),
        evaluate: () => Effect.succeed("allow"),
      }),
    ),
    DesignStore.node.replace(
      Layer.mock(DesignStore.Service, {
        storage: path.join(root, "store"),
        blobs: path.join(root, "blobs"),
        configured: () => Effect.succeed(undefined),
        get: () => Effect.sync(() => activeDocument),
        list: () => Effect.succeed([document]),
        publish: (_session, id, name, _read, _tooling, answer) =>
          Effect.sync(() => {
            publishes.push({ id, name, answer })
            if (answer)
              activeDocument = {
                ...activeDocument,
                ...DesignRounds.published(activeDocument, revision.id),
                revision: revision.id,
              }
            return revision
          }),
        revisions: () => Effect.succeed([revision]),
      }),
    ),
    FileAccess.node.replace(Layer.mock(FileAccess.Service, {})),
    DesignRenderer.node.replace(
      Layer.mock(DesignRenderer.Service, {
        start: (_session, designID, input) =>
          Effect.sync(() => {
            verifications.push(input)
            return {
              id: "render_verify",
              designID,
              input,
              created: 1,
              status: "queued",
              progress: 0,
              result: null,
              error: null,
            }
          }),
      }),
    ),
    DesignAppConnection.node.replace(
      Layer.mock(DesignAppConnection.Service, {
        host: () => served.host,
        connect: () => Promise.reject(new Error("unused design app")),
      }),
    ),
  ]),
)

const call = (input: unknown, name: string = DesignLinkTool.name) => ({
  sessionID,
  ...toolIdentity,
  call: { type: "tool-call" as const, id: `call_${name}`, name, input },
})

const reset = (host?: DesignApp.Host) =>
  Effect.sync(() => {
    served.host = host
    requests.length = 0
    assertions.length = 0
    publishes.length = 0
    verifications.length = 0
    activeDocument = document
  })

describe("design_link", () => {
  tools.effect("returns the stable local review link without a ticket, a publish or a server request", () =>
    Effect.gen(function* () {
      yield* reset({ url: redcode.url.origin, authorization })
      const result = yield* executeTool(yield* Tool.Service, call({}))

      if (result.status !== "completed") console.log("DEBUG", JSON.stringify(result))
      expect(result.status).toBe("completed")
      expect(result.output).toContain(`Review: ${redcode.url.origin}/design/session/${sessionID}/review\n`)
      expect(result.output).not.toContain("ticket=")
      expect(result.output).toContain(`redcode design ${sessionID}`)
      expect(requests).toEqual([])
      expect(assertions.map((item) => [item.action, item.sessionID])).toEqual([["design_link", sessionID]])
    }),
  )

  tools.effect("adds fresh ticketed share links from the owning server only when sharing is asked for", () =>
    Effect.gen(function* () {
      yield* reset({ url: redcode.url.origin, authorization })
      const result = yield* executeTool(yield* Tool.Service, call({ share: true }))

      if (result.status !== "completed") console.log("DEBUG", JSON.stringify(result))
      expect(result.status).toBe("completed")
      expect(result.output).toContain(`Review: ${redcode.url.origin}/design/session/${sessionID}/review\n`)
      expect(result.output).toContain(`Share on the local network: ${ticketed("http://192.168.1.20:4096")}`)
      expect(result.output).toContain(`unpaired browser on this machine: ${ticketed(redcode.url.origin)}`)
      expect(result.output).toContain("within 10 minutes")
      expect(requests).toEqual([`/design/session/${sessionID}/link`])
    }),
  )

  tools.effect("says where the review is when no server serves this Session, without inventing a link", () =>
    Effect.gen(function* () {
      yield* reset()
      const result = yield* executeTool(yield* Tool.Service, call({}))

      expect(result.status).toBe("error")
      expect(JSON.stringify(result)).toContain("Design panel")
      expect(requests).toEqual([])
    }),
  )
})

describe("design_preview", () => {
  tools.effect("publishes the review link and queues feedback verification once for the answered round", () =>
    Effect.gen(function* () {
      yield* reset({ url: redcode.url.origin, authorization })
      activeDocument = {
        ...document,
        ...DesignRounds.admit(
          document,
          Design.Feedback.make({
            id: SessionMessage.ID.make("msg_feedback"),
            revision: "rev_previous",
            text: "",
            items: [{ target: "#profile", text: "Make Profile stand out" }],
            assets: [],
            snapshot: "",
            delivery: "steer",
            end: false,
          }),
        ),
      }
      const tool = yield* Tool.Service
      const input = call({ id: designID }, DesignPreviewTool.name)
      const first = yield* executeTool(tool, input)
      expect(first).toMatchObject({ status: "completed", metadata: { jobID: "render_verify" } })
      expect(JSON.stringify(first.content)).toContain("in the background")
      expect(JSON.stringify(first.content)).toContain("/review")
      expect((yield* executeTool(tool, input)).status).toBe("completed")
      expect(verifications).toEqual([{ revision: revision.id, format: "verify", round: 1 }])
    }),
  )

  for (const input of [{ id: designID }, { path: root }, { path: path.join(root, ".") }])
    tools.effect(`reuses the existing document and feedback gate for ${JSON.stringify(input)}`, () =>
      Effect.gen(function* () {
        yield* reset({ url: redcode.url.origin, authorization })
        const result = yield* executeTool(yield* Tool.Service, call(input, DesignPreviewTool.name))
        expect(result.status).toBe("completed")
        expect(publishes).toEqual([{ id: designID, name: "Profile", answer: true }])
      }),
    )

  tools.effect(
    "names the stable review link, never a ticket, so the transcript keeps a link that does not expire",
    () =>
      Effect.gen(function* () {
        yield* reset({ url: redcode.url.origin, authorization })
        const result = yield* executeTool(
          yield* Tool.Service,
          call({ id: designID, name: "Profile" }, DesignPreviewTool.name),
        )
        const text = JSON.stringify(result.content)

        expect(result.status).toBe("completed")
        expect(text).toContain(`Review: ${redcode.url.origin}/design/session/${sessionID}/review`)
        expect(text).not.toContain("ticket=")
        expect(requests).toEqual([])
      }),
  )
})

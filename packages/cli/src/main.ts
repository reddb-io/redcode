// Must stay first: later modules read OPENCODE_* variables while loading.
import "@opencode/util/env-alias"
import { NodeRuntime, NodeServices } from "@effect/platform-node"
import { Cause, Effect } from "effect"
import { getErrorReported } from "effect/Runtime"
import { Commands } from "./commands/commands"
import { Runtime } from "./framework/runtime"
import { Observability } from "@opencode/util/observability"
import { Updater } from "./services/updater"
import { OPENCODE_ARTIFACT, OPENCODE_CHANNEL, OPENCODE_LOCAL, OPENCODE_VERSION } from "./version"
import { LayerNode } from "@opencode/util/effect/layer-node"
import { Global } from "@opencode/util/global"
import { EffectFlock } from "@opencode/util/effect-flock"
import { AppProcess } from "@opencode/util/process"
import { Config } from "./config"
import { Npm } from "@opencode/util/npm"
import { Heap } from "./heap"
import { CpuProfile } from "./cpu-profile"
import { BootTrace } from "./boot-trace"
import { ShutdownDeadline } from "./shutdown-deadline"

if (process.env.OPENCODE_SSH_ASKPASS_PORT) {
  const { askpass } = await import("./ssh-askpass")
  process.exit(await Effect.runPromise(askpass.pipe(Effect.provide(NodeServices.layer))))
}

const Handlers = Runtime.handlers(Commands, {
  $: () => import("./commands/handlers/default"),
  migrate: {
    inspect: () => import("./commands/handlers/migrate/inspect"),
    convert: () => import("./commands/handlers/migrate/convert"),
  },
  restart: () => import("./commands/handlers/service/restart"),
  upgrade: () => import("./commands/handlers/upgrade"),
  uninstall: () => import("./commands/handlers/uninstall"),
  acp: () => import("./commands/handlers/acp"),
  review: () => import("./commands/handlers/review"),
  api: () => import("./commands/handlers/api"),
  auth: {
    export: () => import("./commands/handlers/auth/export"),
    import: () => import("./commands/handlers/auth/import"),
    list: () => import("./commands/handlers/auth/list"),
    login: () => import("./commands/handlers/auth/login"),
    check: () => import("./commands/handlers/auth/check"),
    logout: () => import("./commands/handlers/auth/logout"),
    switch: () => import("./commands/handlers/auth/switch"),
    remove: () => import("./commands/handlers/auth/remove"),
  },
  workers: {
    join: () => import("./commands/handlers/workers/join"),
    connect: () => import("./commands/handlers/workers/connect"),
    add: () => import("./commands/handlers/workers/add"),
    list: () => import("./commands/handlers/workers/list"),
    remove: () => import("./commands/handlers/workers/remove"),
    run: () => import("./commands/handlers/workers/run"),
    recover: () => import("./commands/handlers/workers/recover"),
    cancel: () => import("./commands/handlers/workers/cancel"),
    collect: () => import("./commands/handlers/workers/collect"),
  },
  environments: {
    list: () => import("./commands/handlers/environments/list"),
    save: () => import("./commands/handlers/environments/save"),
    run: () => import("./commands/handlers/environments/run"),
  },
  console: {
    serve: () => import("./commands/handlers/console/serve"),
    orgs: () => import("./commands/handlers/console/orgs"),
    switch: () => import("./commands/handlers/console/switch"),
    open: () => import("./commands/handlers/console/open"),
  },
  setup: () => import("./commands/handlers/setup"),
  debug: {
    agents: () => import("./commands/handlers/debug/agents"),
    config: () => import("./commands/handlers/debug/config"),
    lsp: {
      status: () => import("./commands/handlers/debug/lsp"),
      diagnostics: () => import("./commands/handlers/debug/lsp-diagnostics"),
      symbols: () => import("./commands/handlers/debug/lsp-symbols"),
      "document-symbols": () => import("./commands/handlers/debug/lsp-document-symbols"),
    },
    formatter: () => import("./commands/handlers/debug/formatter"),
    file: {
      read: () => import("./commands/handlers/debug/file-read"),
      list: () => import("./commands/handlers/debug/file-list"),
      search: () => import("./commands/handlers/debug/file-search"),
    },
    skill: () => import("./commands/handlers/debug/skill"),
    limits: () => import("./commands/handlers/debug/limits"),
    guards: () => import("./commands/handlers/debug/guards"),
    todos: () => import("./commands/handlers/debug/todos"),
    startup: () => import("./commands/handlers/debug/startup"),
    memory: () => import("./commands/handlers/debug/memory"),
    rg: {
      files: () => import("./commands/handlers/debug/rg-files"),
      search: () => import("./commands/handlers/debug/rg-search"),
    },
    logs: () => import("./commands/handlers/debug/logs"),
    paths: () => import("./commands/handlers/debug/paths"),
  },
  mcp: {
    serve: {
      "computer-use": () => import("./commands/handlers/mcp/serve-computer-use"),
    },
    list: () => import("./commands/handlers/mcp/list"),
    connect: () => import("./commands/handlers/mcp/control").then((module) => ({ default: module.connect })),
    disconnect: () => import("./commands/handlers/mcp/control").then((module) => ({ default: module.disconnect })),
    reconnect: () => import("./commands/handlers/mcp/control").then((module) => ({ default: module.reconnect })),
    restart: () => import("./commands/handlers/mcp/control").then((module) => ({ default: module.restart })),
    reload: () => import("./commands/handlers/mcp/control").then((module) => ({ default: module.reload })),
    add: () => import("./commands/handlers/mcp/add"),
    remove: () => import("./commands/handlers/mcp/remove"),
    auth: () => import("./commands/handlers/mcp/auth"),
    logout: () => import("./commands/handlers/mcp/logout"),
  },
  tools: () => import("./commands/handlers/tools"),
  vault: {
    enable: () => import("./commands/handlers/vault/enable"),
    disable: () => import("./commands/handlers/vault/disable"),
    set: () => import("./commands/handlers/vault/set"),
    import: () => import("./commands/handlers/vault/import"),
  },
  plugin: {
    list: () => import("./commands/handlers/plugin/list"),
    add: () => import("./commands/handlers/plugin/add"),
    check: () => import("./commands/handlers/plugin/check"),
    update: () => import("./commands/handlers/plugin/update"),
    remove: () => import("./commands/handlers/plugin/remove"),
  },
  worktrees: {
    list: () => import("./commands/handlers/worktrees/list"),
    clean: () => import("./commands/handlers/worktrees/clean"),
    create: () => import("./commands/handlers/worktrees/create"),
    remove: () => import("./commands/handlers/worktrees/remove"),
    refresh: () => import("./commands/handlers/worktrees/refresh"),
  },
  pr: () => import("./commands/handlers/pr"),
  generate: () => import("./commands/handlers/generate"),
  agent: {
    list: () => import("./commands/handlers/agent/list"),
    create: () => import("./commands/handlers/agent/create"),
  },
  models: () => import("./commands/handlers/models"),
  usage: {
    path: () => import("./commands/handlers/usage/path"),
    backfill: () => import("./commands/handlers/usage/backfill"),
  },
  db: {
    path: () => import("./commands/handlers/db/path"),
    status: () => import("./commands/handlers/db/status"),
    query: () => import("./commands/handlers/db/query"),
    migrate: () => import("./commands/handlers/db/migrate"),
    "export-redcode": () => import("./commands/handlers/db/export-redcode"),
  },
  stats: () => import("./commands/handlers/stats"),
  mini: () => import("./commands/handlers/mini"),
  run: () => import("./commands/handlers/run"),
  github: {
    install: () => import("./commands/handlers/github/install"),
    run: () => import("./commands/handlers/github/run"),
  },
  pair: () => import("./commands/handlers/pair"),
  design: () => import("./commands/handlers/design"),
  desktop: () => import("./commands/handlers/desktop"),
  voice: () => import("./commands/handlers/voice"),
  reload: () => import("./commands/handlers/reload"),
  session: {
    archive: () => import("./commands/handlers/session/archive"),
    "rebind-share": () => import("./commands/handlers/session/rebind-share"),
    list: () => import("./commands/handlers/session/list"),
    delete: () => import("./commands/handlers/session/delete"),
    export: () => import("./commands/handlers/session/export"),
    import: () => import("./commands/handlers/session/import"),
  },
  project: {
    remove: () => import("./commands/handlers/project/remove"),
  },
  service: {
    start: () => import("./commands/handlers/service/start"),
    restart: () => import("./commands/handlers/service/restart"),
    status: () => import("./commands/handlers/service/status"),
    stop: () => import("./commands/handlers/service/stop"),
    get: () => import("./commands/handlers/service/get"),
    set: () => import("./commands/handlers/service/set"),
    unset: () => import("./commands/handlers/service/unset"),
  },
  serve: () => import("./commands/handlers/serve"),
  web: () => import("./commands/handlers/web"),
})

BootTrace.mark("modules.loaded", { version: OPENCODE_VERSION, channel: OPENCODE_CHANNEL })

Effect.gen(function* () {
  yield* Heap.listen
  yield* CpuProfile.listen
  yield* ShutdownDeadline.install()
  const runFork = Effect.runForkWith(yield* Effect.context<never>())
  const uncaughtException = (cause: Error, origin: "uncaughtException" | "unhandledRejection") => {
    runFork(Effect.logError("uncaught exception", { cause, origin }))
  }
  const unhandledRejection = (cause: unknown) => {
    runFork(Effect.logError("unhandled rejection", { cause }))
  }
  process.on("uncaughtException", uncaughtException)
  process.on("unhandledRejection", unhandledRejection)
  yield* Effect.addFinalizer(() =>
    Effect.sync(() => {
      process.off("uncaughtException", uncaughtException)
      process.off("unhandledRejection", unhandledRejection)
    }),
  )
  yield* Effect.logInfo("cli starting", {
    version: OPENCODE_VERSION,
    channel: OPENCODE_CHANNEL,
    local: OPENCODE_LOCAL,
    args: process.argv.slice(2),
  })
  return yield* Runtime.run(Commands, Handlers, { version: OPENCODE_VERSION })
}).pipe(
  Effect.catchCause((cause) =>
    Effect.logError("cli process failed", {
      cause,
      args: process.argv.slice(2),
    }).pipe(Effect.andThen(Effect.failCause(cause))),
  ),
  Effect.annotateLogs({ role: "cli" }),
  Effect.provide(Config.layer),
  Effect.provide(Updater.layer),
  Effect.provide(
    LayerNode.compile(LayerNode.group([Global.node, AppProcess.node, Npm.node, EffectFlock.node]), {
      replacements: [
        Global.node.replace(
          Global.layerWith(process.env.OPENCODE_CONFIG_DIR ? { config: process.env.OPENCODE_CONFIG_DIR } : {}),
        ),
      ],
    }),
  ),
  Effect.provide(
    Observability.layer({
      endpoint: process.env.OTEL_EXPORTER_OTLP_ENDPOINT,
      headers: process.env.OTEL_EXPORTER_OTLP_HEADERS,
      client: process.env.OPENCODE_CLIENT ?? OPENCODE_ARTIFACT,
      version: OPENCODE_VERSION,
      channel: OPENCODE_CHANNEL,
    }),
  ),
  Effect.provide(NodeServices.layer),
  Effect.scoped,
  Effect.tap(() => Effect.sync(() => process.exit(process.exitCode ?? 0))),
  // runMain's default reporter logs the fatal cause to stdout. Write it to stderr instead: the
  // desktop and `Service.ensure` only capture stderr from `serve --service`, so this is the only
  // channel through which a startup failure's reason reaches the user.
  Effect.tapCause((cause) =>
    Effect.sync(() => {
      if (Cause.hasInterruptsOnly(cause)) return
      if (!getErrorReported(Cause.squash(cause))) return
      process.stderr.write(Cause.pretty(cause) + "\n")
    }),
  ),
  NodeRuntime.runMain({ disableErrorReporting: true }),
)

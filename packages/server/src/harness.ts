export * as Harnesses from "./harness"

import { mkdir, realpath } from "node:fs/promises"
import path from "node:path"
import { hostname, tmpdir } from "node:os"
import spawn from "cross-spawn"
import { Harness } from "@opencode/schema/harness"
import { UsageReporter } from "@opencode/schema/usage-reporter"
import { createHash } from "node:crypto"
import { AbsolutePath } from "@opencode/schema/schema"
import { Global } from "@opencode/util/global"
import { makeGlobalNode } from "@opencode/util/effect/app-node"
import { Context, Effect, Exit, Layer, Option, Schema, Scope, Stream } from "effect"
import { HttpClient } from "effect/unstable/http"
import { HOST_SESSION_VARIABLES, harnessEnvironment, object, string, wire, type Frame, type Wire } from "./harness-wire"
import { createHarnessTasks } from "./harness-tasks"
import { createRunOverview } from "./harness-overview"
import { bindComputerUse } from "./agent-runtime/acp-computer-use"
import { createHarnessDelegation } from "./harness-delegation"
import {
  computerUseMcpMessage,
  createHarnessTools,
  type ComputerUseBridge,
} from "./harness-tools"
import { App } from "@opencode/core/app"
import { Credential } from "@opencode/core/credential"
import { Session } from "@opencode/core/session"
import { SessionMessage } from "@opencode/core/session/message"
import { SessionStore } from "@opencode/core/session/store"
import { SubagentCompletion } from "@opencode/core/session/subagent-completion"
import { ExternalDelegation } from "@opencode/core/external-delegation"
import { delegationSnapshot } from "@opencode/util/delegation-activity"
import { Location } from "@opencode/schema/location"
import { harnessCapabilities } from "./agent-runtime/adapter"
import { AcpRuntimeProtocol } from "./agent-runtime/adapters/acp"
import { AntigravityRuntimeProtocol } from "./agent-runtime/adapters/antigravity"
import {
  installAntigravityCli,
  resolveAntigravityExecutable,
} from "./agent-runtime/antigravity-installer"
import {
  ANTIGRAVITY_OPEN_MODEL_ACCESS_VERSION,
  ANTIGRAVITY_USAGE_MIN_VERSION,
  antigravityVersionAtLeast,
  parseAntigravityUsageLimits,
} from "./agent-runtime/antigravity-usage"
import { CodexRuntimeProtocol } from "./agent-runtime/adapters/codex"
import { ClaudeRuntimeProtocol } from "./agent-runtime/adapters/claude"
import { claudeSdkModels, claudeSdkWire } from "./agent-runtime/adapters/claude-sdk"
import { agentRuntime } from "./agent-runtime/registry"
import { createAgentRuntimeSupervisor } from "./agent-runtime/supervisor"
import { codexChatGPT, codexChatGPTMethod, isManagedCodex, type CodexChatGPT, type CodexChatGPTAccount } from "./agent-runtime/codex-chatgpt"
import { AgentTools } from "@opencode/core/agent-tools"
import { McpClient } from "@opencode/core/mcp/client"
import { Mcp } from "@opencode/core/mcp/index"
import { LocationServiceMap } from "@opencode/core/location-service-map"
import { acpServers, withoutProfileServers, type SelectedServer } from "./agent-runtime/acp-servers"
import { ConfigMCP } from "@opencode/schema/config/mcp"
import { Environment } from "@opencode/core/environment/index"
import { CrossSpawnSpawner } from "@opencode/util/cross-spawn-spawner"
import { LayerNodePlatform } from "@opencode/util/effect/app-node-platform"
import { ChildProcessSpawner } from "effect/unstable/process/ChildProcessSpawner"

const StoredImages = Schema.fromJsonString(Schema.Array(Harness.Image))
const StoredTool = Schema.fromJsonString(Harness.Tool)
const StoredTodos = Schema.fromJsonString(Schema.Array(Harness.Todo))
const StoredEnvironment = Schema.fromJsonString(Schema.Record(Schema.String, Schema.String))
const StoredArguments = Schema.fromJsonString(Schema.Array(Schema.String))
// User-configured process variables cannot store credentials.
const CREDENTIAL_NAME = /KEY|TOKEN|SECRET|PASSWORD|CREDENTIAL|AUTH/i

function instanceSettings(instance: { environment: string | null; arguments: string | null }) {
  return {
    environment: instance.environment ? Schema.decodeUnknownSync(StoredEnvironment)(instance.environment) : {},
    arguments: instance.arguments ? Schema.decodeUnknownSync(StoredArguments)(instance.arguments) : [],
  }
}

// The provider view carries only settings the user chose, so an instance without them omits the fields.
function shownSettings(instance: { environment: string | null; arguments: string | null }) {
  const settings = instanceSettings(instance)
  return {
    ...(Object.keys(settings.environment).length ? { environment: settings.environment } : {}),
    ...(settings.arguments.length ? { arguments: settings.arguments } : {}),
  }
}

function checkInstanceSettings(input: Harness.Config) {
  for (const name of Object.keys(input.environment ?? {})) {
    if (!/^[A-Za-z_][A-Za-z0-9_]*$/.test(name)) throw new Error(`${name} is not a valid variable name`)
    if (CREDENTIAL_NAME.test(name))
      throw new Error(
        `Redcode does not store credentials such as ${name}; sign in with the provider or set it in this host's environment`,
      )
    if (HOST_SESSION_VARIABLES.includes(name) || name === "CLAUDE_CONFIG_DIR" || name === "CODEX_HOME")
      throw new Error(`${name} is managed by Redcode; use the account home for a separate account`)
  }
  const reserved = agentRuntime(input.driver).reservedArguments
  for (const argument of input.arguments ?? []) {
    const flag = argument.split("=")[0] ?? argument
    if (reserved.includes(flag)) throw new Error(`${flag} is set by Redcode and cannot be added to this instance`)
  }
}

// A path inside the run's checkout reads relative to it; Windows paths match without regard to case.
function relative(directory: string, text: string) {
  return [directory, directory.replaceAll("\\", "/")]
    .flatMap((root) => [`${root}\\`, `${root}/`])
    .reduce(
      (value, prefix) =>
        value.replace(
          new RegExp(prefix.replace(/[.*+?^${}()|[\]\\]/g, "\\$&"), process.platform === "win32" ? "gi" : "g"),
          "",
        ),
      text,
    )
}
type Pending = { request: Harness.Request; frame: Frame }
type Live = {
  id: string
  release: () => Promise<void>
  wire: Wire
  turn: string
  threadEffort?: string
  pending: Map<string, Pending>
  sending: boolean
  wait?: Harness.Run["wait"]
  mcpStarting?: Map<string, number>
  compactions?: Set<string>
  replies?: Map<string, string | null>
  openingMcp?: Frame[]
  input?: string
  started?: number
  tools?: ReturnType<typeof createHarnessTools>
  computerUse?: ComputerUseBridge
  authorize?: () => Promise<unknown>
}

// Tokens distinguish independent server scopes hosted by the same OS process.
const harnessOwners = new Set<string>()
type HarnessOwner = { host: string; owner_pid: number; owner_token: string; child_pid: number | null; eligible: number }
type ProviderInstance = {
  id: string
  driver: Harness.Driver
  label: string
  executable: string
  home: string | null
  credential_revision: number
  configured: number
  idle_timeout_ms: number
  environment: string | null
  arguments: string | null
}
const processAlive = (pid: number) => {
  try {
    process.kill(pid, 0)
    return true
  } catch (error) {
    return (error as NodeJS.ErrnoException).code !== "ESRCH"
  }
}
const ownerAlive = (owner: HarnessOwner, host: string) =>
  owner.host !== host ||
  (owner.owner_pid === process.pid ? harnessOwners.has(owner.owner_token) : processAlive(owner.owner_pid))

/** Persistence belongs to the execution host; resumed parents never replay ambiguous input. */
export async function createHarnesses(
  directory: string,
  app = App.make({ name: "redcode" }),
  native?: {
    selectedServers?: (directory: string, names: readonly string[]) => Promise<SelectedServer[]>
    deliver: (sessionID: string, requestID: string, result: string) => Promise<void>
    start?: (parent: string, child: string, directory: string, task: string) => Promise<void>
    run?: (
      child: string,
      signal: AbortSignal,
    ) => Promise<{ status: "completed" | "failed" | "interrupted"; text: string }>
    recover?: (
      child: string,
      signal: AbortSignal,
    ) => Promise<{ status: "completed" | "failed" | "interrupted"; text: string } | undefined>
    interrupt?: (child: string) => Promise<boolean>
    computerUse?: {
      open: (binding: Harness.ComputerUseBinding, directory: string) => Promise<ComputerUseBridge>
    }
    codexChatGPT?: CodexChatGPT
  },
) {
  const { Database } = await import("bun:sqlite")
  await mkdir(directory, { recursive: true })
  const db = new Database(path.join(directory, "harness.sqlite"), { create: true })
  db.exec(`PRAGMA journal_mode=WAL; PRAGMA busy_timeout=5000;
    CREATE TABLE IF NOT EXISTS config (driver TEXT PRIMARY KEY, executable TEXT NOT NULL);
    CREATE TABLE IF NOT EXISTS provider_instance (
      id TEXT PRIMARY KEY, driver TEXT NOT NULL, label TEXT NOT NULL, executable TEXT NOT NULL,
      home TEXT, credential_revision INTEGER NOT NULL DEFAULT 1, configured INTEGER NOT NULL DEFAULT 0,
      idle_timeout_ms INTEGER NOT NULL DEFAULT 60000
    );
    CREATE TABLE IF NOT EXISTS run (id TEXT PRIMARY KEY, data TEXT NOT NULL);
    CREATE TABLE IF NOT EXISTS event (cursor INTEGER PRIMARY KEY AUTOINCREMENT, run TEXT NOT NULL, kind TEXT NOT NULL, text TEXT NOT NULL);
    CREATE INDEX IF NOT EXISTS event_run ON event(run,cursor);
    CREATE TABLE IF NOT EXISTS prompt (id TEXT PRIMARY KEY, run TEXT NOT NULL, text TEXT NOT NULL, status TEXT NOT NULL);`)
  const providerColumns = db.query<{ name: string }, []>("PRAGMA table_info(provider_instance)").all()
  // Images wait with a queued instruction and are dropped once it is delivered or cancelled.
  const promptColumns = db.query<{ name: string }, []>("PRAGMA table_info(prompt)").all()
  if (!promptColumns.some((column) => column.name === "images")) db.exec("ALTER TABLE prompt ADD COLUMN images TEXT")
  // A tool call's event keeps its native identity, so the call's result updates it in place.
  const eventColumns = db.query<{ name: string }, []>("PRAGMA table_info(event)").all()
  if (!eventColumns.some((column) => column.name === "tool"))
    db.exec("ALTER TABLE event ADD COLUMN call TEXT; ALTER TABLE event ADD COLUMN tool TEXT")
  db.exec(`CREATE INDEX IF NOT EXISTS event_call ON event(run,call) WHERE call IS NOT NULL;
    CREATE INDEX IF NOT EXISTS event_tool_cursor ON event(cursor) WHERE call IS NOT NULL;
    CREATE TABLE IF NOT EXISTS todo (run TEXT PRIMARY KEY, data TEXT NOT NULL)`)
  if (!providerColumns.some((column) => column.name === "configured"))
    db.exec("ALTER TABLE provider_instance ADD COLUMN configured INTEGER NOT NULL DEFAULT 0")
  if (!providerColumns.some((column) => column.name === "idle_timeout_ms"))
    db.exec("ALTER TABLE provider_instance ADD COLUMN idle_timeout_ms INTEGER NOT NULL DEFAULT 60000")
  if (!providerColumns.some((column) => column.name === "environment"))
    db.exec(
      "ALTER TABLE provider_instance ADD COLUMN environment TEXT; ALTER TABLE provider_instance ADD COLUMN arguments TEXT",
    )
  db.exec(`INSERT OR IGNORE INTO provider_instance(id,driver,label,executable,credential_revision,configured)
    SELECT driver || '-default',driver,'Default',executable,1,1 FROM config;
    UPDATE provider_instance SET configured=1
      WHERE id IN (SELECT driver || '-default' FROM config);
    INSERT OR IGNORE INTO provider_instance(id,driver,label,executable,credential_revision)
    VALUES ('codex-default','codex','Default','codex',1), ('claude-default','claude','Default','claude',1), ('antigravity-default','antigravity','Default','agy',1);`)
  db.exec(`CREATE TABLE IF NOT EXISTS harness_process (
    run TEXT PRIMARY KEY, host TEXT NOT NULL, owner_pid INTEGER NOT NULL, owner_token TEXT NOT NULL,
    child_pid INTEGER, eligible INTEGER NOT NULL DEFAULT 0
  )`)
  const ownerToken = crypto.randomUUID()
  const localHost = hostname()
  harnessOwners.add(ownerToken)
  const processOwner = (id: string) =>
    db
      .query<
        HarnessOwner,
        [string]
      >("SELECT host,owner_pid,owner_token,child_pid,eligible FROM harness_process WHERE run=?")
      .get(id)
  db.exec(
    "CREATE TABLE IF NOT EXISTS metric (id TEXT PRIMARY KEY, data TEXT NOT NULL, reported INTEGER NOT NULL DEFAULT 0)",
  )
  const tasks = createHarnessTasks(db)
  const overview = createRunOverview(db)
  const live = new Map<string, Live>()
  const supervisor = createAgentRuntimeSupervisor()
  db.exec("CREATE TABLE IF NOT EXISTS harness_parked (run TEXT PRIMARY KEY)")
  const transitioning = new Map<string, Promise<void>>()
  const parked = (id: string) => !!db.query("SELECT run FROM harness_parked WHERE run=?").get(id)
  const lifetime = { closed: false }
  const recovering = new Set<Promise<void>>()
  let recoveryTimer: ReturnType<typeof setInterval> | undefined
  const providers = new Map<string, Harness.Provider>()
  const logins = new Map<string, Harness.Login>()
  const computerUseTickets = new Map<
    string,
    { runID: string; hostID: string; expiresAt: number; binding: WeakRef<ComputerUseBridge> }
  >()
  const loginWires = new Map<string, { id: string; close: () => Promise<void> }>()
  // Only notify a host client watching this particular parent. Coalesce synchronous adapter changes.
  const watchers = new Map<string, Set<() => void>>()
  const toolWatchers = new Set<(runID?: string) => void>()
  const toolChanged = (id: string) => {
    if (toolWatchers.size) toolWatchers.forEach((wake) => wake(id))
  }
  // Project at the database boundary. The UI never needs the tool payload, title or diff.
  const toolSnapshot = (id?: string): Harness.ToolActivity => {
    const rows = db.query<{
      cursor: number
      runID: string
      driver: Harness.Driver
      call: string
      name: string
      status: Harness.Tool["status"]
    }, string[]>(`SELECT e.cursor, e.run AS runID, json_extract(r.data,'$.driver') AS driver,
      e.call, json_extract(e.tool,'$.name') AS name, json_extract(e.tool,'$.status') AS status
      FROM event e JOIN run r ON r.id=e.run WHERE e.call IS NOT NULL ${id ? "AND e.run=?" : ""}
      ORDER BY e.cursor DESC LIMIT 80`).all(...(id ? [id] : []))
    const events = rows.reverse().map(({ cursor, runID, driver, call, name, status }) => ({
      cursor, runID, driver, tool: { id: call, name, status },
    }))
    return { cursor: createHash("sha256").update(JSON.stringify(events)).digest("hex"), events }
  }
  const dirtyChildren = new Set<string>()
  const activityChanged = (child: string) => {
    if (!watchers.size || dirtyChildren.has(child) || lifetime.closed) return
    dirtyChildren.add(child)
    queueMicrotask(() => {
      dirtyChildren.delete(child)
      if (!watchers.size || lifetime.closed) return
      const row = db.query<{ parent: string }, [string]>("SELECT parent FROM harness_delegation WHERE child=?").get(child)
      if (row) watchers.get(row.parent)?.forEach((listener) => listener())
    })
  }
  const write = (run: Harness.Run) => {
    db.query("INSERT OR REPLACE INTO run VALUES (?,?)").run(run.id, JSON.stringify(run))
    activityChanged(run.id)
  }
  const read = (id: string) => {
    const row = db.query<{ data: string }, [string]>("SELECT data FROM run WHERE id=?").get(id)
    if (!row) throw new Error("Harness run not found")
    return Schema.decodeUnknownSync(Schema.fromJsonString(Harness.Run))(row.data)
  }
  const runs = () =>
    db
      .query<{ data: string }, []>("SELECT data FROM run ORDER BY rowid DESC")
      .all()
      .map((row) => Schema.decodeUnknownSync(Schema.fromJsonString(Harness.Run))(row.data))
  const queued = (id: string) =>
    db
      .query<{ count: number }, [string]>("SELECT count(*) AS count FROM prompt WHERE run=? AND status='queued'")
      .get(id)?.count ?? 0
  const update = (id: string, input: Partial<Harness.Run>) => {
    const next = { ...read(id), ...input }
    write(next)
    return next
  }
  const presentRun = (run: Harness.Run) => ({ ...run, wait: live.get(run.id)?.wait, queued: queued(run.id) })
  const wait = (connection: Live, kind: NonNullable<Harness.Run["wait"]>["kind"], operation?: string, since = Date.now()) => {
    if (connection.wait?.kind === kind && connection.wait.operation === operation) return
    connection.wait = { kind, since, operation }
    activityChanged(connection.id)
  }
  const clearWait = (connection: Live) => {
    if (!connection.wait) return
    delete connection.wait
    activityChanged(connection.id)
  }
  const event = (id: string, kind: Harness.Event["kind"], text: string) => {
    if (text) db.query("INSERT INTO event(run,kind,text) VALUES (?,?,?)").run(id, kind, text.slice(0, 64_000))
  }
  const toolResult = (id: string, call: string, status: Harness.Tool["status"], output: string, diff?: string) => {
    const row = db
      .query<{ tool: string }, [string, string]>("SELECT tool FROM event WHERE run=? AND call=?")
      .get(id, call)
    if (!row) return
    const tool = {
      ...Schema.decodeUnknownSync(StoredTool)(row.tool),
      status,
      ...(output ? { output } : {}),
      ...(diff ? { diff } : {}),
    }
    db.query("UPDATE event SET tool=? WHERE run=? AND call=?").run(JSON.stringify(tool), id, call)
    toolChanged(id)
  }
  // A call still running when its process ends never reports a result, like the run's native tasks.
  const abandonTools = (id: string, status: "failed" | "stopped" = "failed") => {
    const result = db
      .query(
        "UPDATE event SET tool=json_set(tool,'$.status',?) WHERE run=? AND call IS NOT NULL AND json_extract(tool,'$.status')='running'",
      )
      .run(status, id)
    if (result.changes) toolChanged(id)
  }
  const todos = (id: string) => {
    const row = db.query<{ data: string }, [string]>("SELECT data FROM todo WHERE run=?").get(id)
    return row ? Schema.decodeUnknownSync(StoredTodos)(row.data) : []
  }
  const writeTodos = (id: string, value: readonly Harness.Todo[]) =>
    db.query("INSERT OR REPLACE INTO todo(run,data) VALUES (?,?)").run(id, JSON.stringify(value))
  const metric = (
    id: string,
    identity: string,
    tokens: UsageReporter.Record["tokens"],
    cost: number | null,
    scope: "interaction" | "session",
    status: UsageReporter.Record["status"],
    model?: string | null,
    pricing: "reported" | "estimated" = "reported",
  ) => {
    const run = read(id)
    const connection = live.get(id)
    const key = `harness:${createHash("sha256").update(`${id}:${run.nativeID}:${identity}`).digest("hex")}`
    const counts =
      db
        .query<
          { total: number },
          [string]
        >("SELECT count(*) AS total FROM prompt WHERE run=? AND status IN ('sent','admitted')")
        .get(id)?.total ?? 0
    const at = Date.now()
    const value: UsageReporter.Record = {
      id: key,
      version: 1,
      instanceID: "execution-host",
      type: scope === "session" ? "session.summary.updated" : "model.usage.recorded",
      sessionID: id,
      nativeSessionID: run.nativeID ?? null,
      parentSessionID: null,
      projectID: null,
      workspaceID: null,
      source: run.driver,
      stage: "external",
      scope,
      coverage: run.driver === "claude" ? (scope === "session" ? "session_tree" : "main_loop") : "native_session",
      operation: scope === "session" ? "summary" : "generation",
      provider: null,
      model: model === undefined ? run.model || null : model || null,
      messageID: connection?.input ?? null,
      messageSequence: counts,
      revision: scope === "session" ? at : null,
      usageRecords: scope === "session" ? 0 : 1,
      unknownUsageRecords: tokens ? 0 : 1,
      unpricedRecords: cost === null ? 1 : 0,
      retryCount: null,
      messages: { total: null, user: counts, assistant: null },
      status,
      tokens,
      usageBasis: tokens ? "reported" : "unknown",
      cost,
      currency: "USD",
      pricingBasis: cost === null ? "unknown" : pricing,
      startedAt: connection?.started ?? at,
      completedAt: at,
      durationMs: connection?.started === undefined ? null : Math.max(0, at - connection.started),
      firstOutputMs: null,
      streamDurationMs: null,
      tools: null,
    }
    const decoded = Schema.decodeUnknownOption(UsageReporter.Record)(value)
    if (Option.isSome(decoded))
      db.query("INSERT OR IGNORE INTO metric(id,data) VALUES (?,?)").run(key, JSON.stringify(decoded.value))
  }
  const defaultInstanceID = (driver: Harness.Driver) => `${driver}-default`
  const providerInstances = () =>
    db
      .query<ProviderInstance, []>(
        "SELECT id,driver,label,executable,home,credential_revision,configured,idle_timeout_ms,environment,arguments FROM provider_instance ORDER BY driver,id",
      )
      .all()
  const providerInstance = (driver: Harness.Driver, id?: string) => {
    const instance = db
      .query<ProviderInstance, [string]>(
        "SELECT id,driver,label,executable,home,credential_revision,configured,idle_timeout_ms,environment,arguments FROM provider_instance WHERE id=?",
      )
      .get(id ?? defaultInstanceID(driver))
    if (!instance) throw new Error("Provider instance is not configured")
    if (instance.driver !== driver) throw new Error("Provider instance belongs to another driver")
    return instance
  }
  const providerInstanceForKey = (key: string) => {
    if (key === "codex" || key === "claude" || key === "acp" || key === "antigravity") return providerInstance(key)
    const instance = db
      .query<ProviderInstance, [string]>(
        "SELECT id,driver,label,executable,home,credential_revision,configured,idle_timeout_ms,environment,arguments FROM provider_instance WHERE id=?",
      )
      .get(key)
    if (!instance) throw new Error("Provider instance is not configured")
    return instance
  }
  const managedAccount = async (id: string) => {
    const account = (await native?.codexChatGPT?.accounts())?.find((entry) => entry.id === id)
    if (!account) throw new Error("Reconnect the original ChatGPT account to resume this Codex thread.")
    return account
  }
  const managedInstance = (account: CodexChatGPTAccount): ProviderInstance => ({
    ...providerInstance("codex"),
    id: account.id,
    label: `ChatGPT · ${account.label}`,
    home: null,
    environment: null,
    arguments: null,
  })
  // Redcode's defaults yield to the host's environment, and the instance's own variables win over both.
  const runtimeEnvironment = (instance: ProviderInstance): Record<string, string> => ({
    ...Object.fromEntries(
      Object.entries(agentRuntime(instance.driver).environment).filter(([name]) => process.env[name] === undefined),
    ),
    ...instanceSettings(instance).environment,
    ...(instance.home
      ? {
          [instance.driver === "codex"
            ? "CODEX_HOME"
            : instance.driver === "claude"
              ? "CLAUDE_CONFIG_DIR"
              : instance.driver === "antigravity"
                ? "GEMINI_HOME"
                : "XDG_CONFIG_HOME"]: instance.home,
        }
      : {}),
  })
  const advanceCredentialRevision = (id: string) => {
    const instance = providerInstanceForKey(id)
    void supervisor.evict(JSON.stringify([instance.id, instance.credential_revision]))
    db.query("UPDATE provider_instance SET credential_revision=credential_revision+1 WHERE id=?").run(id)
    providers.delete(id)
  }

  const canParkManaged = (run: Harness.Run) =>
    !!native?.codexChatGPT &&
    run.driver === "codex" &&
    isManagedCodex(run.providerInstanceID) &&
    !!run.nativeID &&
    !!run.model &&
    run.state === "ready" &&
    !db.query("SELECT 1 FROM prompt WHERE run=? AND status IN ('queued','admitted') LIMIT 1").get(run.id) &&
    !db.query("SELECT 1 FROM event WHERE run=? AND call IS NOT NULL AND json_extract(tool,'$.status')='running' LIMIT 1").get(run.id) &&
    !tasks.list(run.id).some((task) => task.status === "running" || task.status === "unknown" || task.wait?.state === "waiting") &&
    (!run.delegation || !db.query(
      "SELECT 1 FROM harness_delegation WHERE parent=? AND (phase IN ('starting','admitted','unknown') OR notified=0) LIMIT 1",
    ).get(run.id))

  const recoverIdleManaged = db.transaction((id: string) => {
    const owner = processOwner(id)
    if (!owner?.child_pid || owner.host !== localHost || ownerAlive(owner, localHost) || !canParkManaged(read(id))) return
    // Preserve the durable idle state while an orphan is exiting. A later prompt can retry the ownership check.
    if (processAlive(owner.child_pid)) return "stopping"
    db.query("DELETE FROM harness_process WHERE run=? AND owner_token=?").run(id, owner.owner_token)
    db.query("INSERT OR IGNORE INTO harness_parked (run) VALUES (?)").run(id)
    return "parked"
  })

  const call = (
    command: string,
    args: string[],
    timeout = 15_000,
    codes = [0],
    environment?: Record<string, string>,
    cwd?: string,
  ) =>
    new Promise<string>((resolve, reject) => {
      const child = spawn(command, args, { cwd, env: harnessEnvironment(environment), windowsHide: true })
      const output = { value: "", error: "" }
      const timer = setTimeout(() => {
        child.kill()
        reject(new Error("Harness operation timed out"))
      }, timeout)
      child.stdout?.on("data", (chunk: Buffer) => {
        output.value = (output.value + chunk.toString()).slice(-16_000)
      })
      child.stderr?.on("data", (chunk: Buffer) => {
        output.error = (output.error + chunk.toString()).slice(-1000)
      })
      child.on("error", (error) => {
        clearTimeout(timer)
        reject(error)
      })
      child.on("close", (code) => {
        clearTimeout(timer)
        code !== null && codes.includes(code)
          ? resolve(output.value.trim())
          : reject(new Error(output.error || "Harness diagnostic failed"))
      })
    })
  const claudeAccount = async (instance: ProviderInstance, cwd: string) => {
    try {
      const status = await call(
        instance.executable, ["auth", "status", "--json"], 15_000, [0, 1], runtimeEnvironment(instance), cwd,
      )
      const parsed = object(JSON.parse(status))
      const method = string(parsed.authMethod)
      if (parsed.loggedIn === true && method) return { method }
    } catch {
      // Unknown account state is never permission to start an SDK session.
    }
  }
  const provider = (instance: ProviderInstance): Harness.Provider =>
    providers.get(instance.id) ?? {
      id: instance.id,
      driver: instance.driver,
      label: instance.label,
      executable: instance.executable,
      ...(instance.home ? { home: AbsolutePath.make(instance.home) } : {}),
      credentialRevision: instance.credential_revision,
      configured: instance.configured === 1,
      idleTimeoutMs: instance.idle_timeout_ms,
      ...shownSettings(instance),
      installed: false,
    }
  const managedProvider = (account: CodexChatGPTAccount): Harness.Provider => {
    const instance = managedInstance(account)
    return {
      ...provider(instance),
      label: instance.label,
      installed: providers.get(instance.id)?.installed ?? providers.get("codex-default")?.installed ?? false,
      authenticated: providers.get(instance.id)?.authenticated ?? true,
      account: { method: codexChatGPTMethod },
    }
  }
  const probeManaged = async (account: CodexChatGPTAccount) => {
    const current = managedProvider(account)
    const version = await call(current.executable, ["--version"]).catch(() => undefined)
    const result = { ...current, version, installed: !!version, detail: undefined as string | undefined }
    try {
      result.models = await native?.codexChatGPT?.models(account.profile)
      result.authenticated = true
    } catch (error) {
      result.authenticated = false
      result.detail = error instanceof Error ? error.message : "Could not check the selected ChatGPT connection"
    }
    providers.set(account.id, result)
    return result
  }
  const probe = async (driver: Harness.Driver, providerInstanceID?: string) => {
    const instance = providerInstance(driver, providerInstanceID)
    const environment = runtimeEnvironment(instance)
    if (driver === "acp") {
      const connection = wire({
        executable: instance.executable,
        args: [...instanceSettings(instance).arguments],
        directory: process.cwd(),
        environment,
        frame: () => {},
        exit: () => {},
      })
      try {
        const info = await AcpRuntimeProtocol.initialize(connection, app.version)
        const result: Harness.Provider = {
          id: instance.id,
          driver,
          label: instance.label,
          executable: instance.executable,
          ...(instance.home ? { home: AbsolutePath.make(instance.home) } : {}),
          credentialRevision: instance.credential_revision,
          configured: instance.configured === 1,
          idleTimeoutMs: instance.idle_timeout_ms,
          ...shownSettings(instance),
          installed: true,
          version: info.agentVersion ?? `acp-v${info.protocolVersion}`,
          authenticated: info.authMethods === 0 ? true : undefined,
          detail: info.agentName,
        }
        providers.set(instance.id, result)
        return result
      } catch (error) {
        const result: Harness.Provider = {
          ...provider(instance),
          installed: false,
          detail: error instanceof Error ? error.message : String(error),
        }
        providers.set(instance.id, result)
        return result
      } finally {
        await connection.close().catch(() => undefined)
      }
    }
    const resolvedExecutable =
      driver === "antigravity" ? await resolveAntigravityExecutable(instance.executable, directory) : instance.executable
    const version = await call(resolvedExecutable, ["--version"], 15_000, [0], environment).catch(() => undefined)
    if (!version) {
      const result = { ...provider(instance), executable: resolvedExecutable, installed: false }
      providers.set(instance.id, result)
      return result
    }
    const result = {
      id: instance.id,
      driver,
      label: instance.label,
      executable: resolvedExecutable,
      ...(instance.home ? { home: AbsolutePath.make(instance.home) } : {}),
      credentialRevision: instance.credential_revision,
      configured: instance.configured === 1,
      idleTimeoutMs: instance.idle_timeout_ms,
      ...shownSettings(instance),
      installed: true,
      version,
      authenticated: undefined as boolean | undefined,
      account: undefined as Harness.Provider["account"],
      limits: undefined as Harness.Provider["limits"],
      models: undefined as Harness.Provider["models"],
      detail: undefined as string | undefined,
    }
    if (driver === "antigravity") {
      // Current agy can create an ACP session before it has a signed-in account.
      // The CLI documents the status via its exit code. Discard all identity text.
      if (antigravityVersionAtLeast(version, "1.5.32")) {
        const signedIn = await call(resolvedExecutable, ["login", "--status"], 15_000, [0], environment, tmpdir())
          .then(() => true, () => false)
        if (!signedIn) {
          result.authenticated = false
          result.detail = "Check agy login --status on this host, then sign in through Antigravity."
          providers.set(instance.id, result)
          return result
        }
      }
      let authPromptUrl: string | undefined
      const connection = wire({
        executable: resolvedExecutable,
        args: ["acp", ...instanceSettings(instance).arguments],
        directory: tmpdir(),
        environment,
        frame: () => {},
        rawLine: (line) => {
          const url = AntigravityRuntimeProtocol.extractAuthorizationUrl(line)
          if (url) authPromptUrl = url
        },
        exit: () => {},
      })
      try {
        const info = await AntigravityRuntimeProtocol.initialize(connection, app.version)
        if (info.agentVersion) result.version = info.agentVersion
        try {
          const catalog = await AntigravityRuntimeProtocol.probeCatalog(connection, tmpdir())
          result.models = catalog.models
          result.authenticated = !authPromptUrl
          if (result.authenticated) {
            result.account = { method: "google" }
            if (instance.home)
              result.detail = "Antigravity can share sign-in across apps. Verify the host account with agy login --status."
          }
        } catch (error) {
          const message = error instanceof Error ? error.message : String(error)
          const needsAuth =
            !!authPromptUrl || /auth|sign[\s-]?in|login|unauthenticated|credential/i.test(message)
          result.authenticated = needsAuth ? false : undefined
          result.detail = needsAuth
            ? "Sign in to Antigravity to load models and start sessions."
            : `Could not load Antigravity models: ${message}`
        }
        if (!info.openModelAccess) {
          result.detail = [
            result.detail,
            `Antigravity ${ANTIGRAVITY_OPEN_MODEL_ACCESS_VERSION} or newer is required for full ACP model access.`,
          ]
            .filter(Boolean)
            .join(" ")
        }
      } catch (error) {
        result.detail = error instanceof Error ? error.message : String(error)
      } finally {
        await connection.close().catch(() => undefined)
      }
      if (result.authenticated && antigravityVersionAtLeast(result.version, ANTIGRAVITY_USAGE_MIN_VERSION)) {
        const usageRaw = await call(resolvedExecutable, ["usage", "--json"], 30_000, [0], environment, tmpdir()).catch(
          () => undefined,
        )
        if (usageRaw) result.limits = parseAntigravityUsageLimits(usageRaw)
      }
    }
    if (driver === "claude") {
      result.account = await claudeAccount(instance, tmpdir())
      result.detail = ClaudeRuntimeProtocol.unavailable(version, result.account?.method)
      result.authenticated = !result.detail
      if (!result.detail)
        result.models = await claudeSdkModels({
          executable: instance.executable,
          directory: tmpdir(),
          environment,
        }).catch(() => {
          result.detail = "The Claude Agent SDK could not load its model catalog."
          return undefined
        })
    }
    if (driver === "codex") {
      const connection = wire({
        executable: instance.executable,
        args: ["app-server"],
        directory: process.cwd(),
        environment,
        frame: () => {},
        exit: () => {},
      })
      try {
        await CodexRuntimeProtocol.initialize(connection, app.version, false)
        const status = await connection.request("account/read", { refreshToken: false }, driver)
        result.authenticated = status.account !== null && status.account !== undefined
        const account = object(status.account)
        if (typeof account.type === "string")
          result.account = { method: account.type === "apiKey" ? "api_key" : account.type, plan: string(account.planType) || undefined }
        result.models = await CodexRuntimeProtocol.models(connection).catch((error: unknown) => {
          result.detail = `Could not load Codex models: ${error instanceof Error ? error.message : String(error)}`
          return undefined
        })
        // Only a ChatGPT sign-in has usage windows; an API key reports none.
        if (account.type === "chatgpt")
          result.limits = await CodexRuntimeProtocol.limits(connection).catch(() => undefined)
      } finally {
        await connection.close()
      }
    }
    providers.set(instance.id, result)
    return result
  }
  const requests = (id: string) => [...(live.get(id)?.pending.values() ?? [])].map((item) => item.request)
  const board = () =>
    overview(
      runs().map((run) => ({ ...run, wait: live.get(run.id)?.wait })),
      requests,
    )
  const frame = (id: string, value: Frame) => {
    if (lifetime.closed) return
    const run = read(id)
    const connection = live.get(id)
    if (!connection) return
    // Native background items may finish after their launching turn; correlate their identities before turn filtering.
    if (run.driver !== "antigravity") tasks.observe(run, value)
    // Closing may still flush native frames; they cannot reopen an execution already closed by the operator.
    if (run.state === "closed") return
    const adapter = agentRuntime(run.driver)
    const input = { frame: value, inputID: connection.input, run, turn: connection.turn, replies: connection.replies }
    if (connection.openingMcp && value.method === "mcpServer/startupStatus/updated" && !run.nativeID) {
      if (connection.openingMcp.length < 64) connection.openingMcp.push(value)
      return
    }
    if (!adapter.accepts(input)) return
    // Antigravity suppresses replay frames while it loads a saved session.
    if (run.driver === "antigravity") tasks.observe(run, value)
    if (connection.tools?.handle(value)) return
    adapter
      .events(input)
      .forEach((runtimeEvent) => {
        if (runtimeEvent.type === "wait") {
          if (connection.input && (run.state === "running" || run.state === "waiting") && !connection.pending.size)
            wait(connection, runtimeEvent.kind, runtimeEvent.operation)
          return
        }
        if (runtimeEvent.type === "mcp.startup") {
          if (!connection.input && run.state !== "starting" && connection.wait?.kind !== "mcp") return
          const pending = connection.mcpStarting ??= new Map()
          if (runtimeEvent.pending && pending.size < 64 && !pending.has(runtimeEvent.name))
            pending.set(runtimeEvent.name, Date.now())
          if (!runtimeEvent.pending) pending.delete(runtimeEvent.name)
          if (connection.pending.size || (connection.input && !connection.wait)) return
          const next = pending.entries().next().value
          if (next) wait(connection, "mcp", next[0], next[1])
          else if (connection.wait?.kind === "mcp") {
            clearWait(connection)
            if (run.state === "running") wait(connection, "model")
          }
          return
        }
        if (runtimeEvent.type === "model.rerouted") {
          if (!connection.input || (run.state !== "running" && run.state !== "waiting")) return
          if (run.modelReroute?.turn === runtimeEvent.value.turn && run.modelReroute.to === runtimeEvent.value.to) return
          update(id, { modelReroute: runtimeEvent.value })
          event(id, "activity", `Codex routed this turn from ${runtimeEvent.value.from} to ${runtimeEvent.value.to}`)
          return
        }
        if (
          runtimeEvent.type === "text" ||
          runtimeEvent.type === "reasoning" ||
          runtimeEvent.type === "activity" ||
          runtimeEvent.type === "error"
        ) {
          if ((runtimeEvent.type === "text" || runtimeEvent.type === "reasoning") && !connection.pending.size)
            clearWait(connection)
          event(id, runtimeEvent.type, runtimeEvent.text)
          return
        }
        if (runtimeEvent.type === "tool") {
          if (!connection.pending.size) clearWait(connection)
          if (runtimeEvent.name === "compact") {
            if (db.query("SELECT 1 FROM event WHERE run=? AND call=?").get(id, runtimeEvent.id)) return
            const compactions = (connection.compactions ??= new Set())
            compactions.add(runtimeEvent.id)
          }
          db.query("INSERT INTO event(run,kind,text,call,tool) VALUES (?,?,?,?,?)").run(
            id,
            "tool",
            relative(run.directory, runtimeEvent.title),
            runtimeEvent.id,
            JSON.stringify({
              id: runtimeEvent.id,
              name: runtimeEvent.name,
              status: "running",
              ...(runtimeEvent.parent ? { parent: runtimeEvent.parent } : {}),
            }),
          )
          toolChanged(id)
          return
        }
        if (runtimeEvent.type === "tool.result") {
          connection.compactions?.delete(runtimeEvent.id)
          toolResult(id, runtimeEvent.id, runtimeEvent.status, runtimeEvent.output, runtimeEvent.diff)
          return
        }
        if (runtimeEvent.type === "todos") {
          writeTodos(id, runtimeEvent.todos)
          return
        }
        if (runtimeEvent.type === "todo") {
          const current = todos(id)
          const existing = current.find((item) => item.id === runtimeEvent.id)
          // An update to a task the list never saw, such as a failed call's, has nothing to show.
          if (!existing && runtimeEvent.content === undefined) return
          if (runtimeEvent.status === "deleted") {
            writeTodos(id, current.filter((item) => item.id !== runtimeEvent.id))
            return
          }
          const next = {
            id: runtimeEvent.id,
            content: runtimeEvent.content ?? existing?.content ?? "",
            status: runtimeEvent.status ?? existing?.status ?? "pending",
          }
          writeTodos(id, existing ? current.map((item) => (item.id === next.id ? next : item)) : [...current, next])
          return
        }
        if (runtimeEvent.type === "usage") {
          const value = runtimeEvent.metric
          metric(id, value.identity, value.tokens, value.cost, value.scope, value.status, value.model, value.pricing)
          return
        }
        if (runtimeEvent.type === "request") {
          connection.pending.set(runtimeEvent.key, {
            frame: runtimeEvent.frame,
            request: {
              id: runtimeEvent.key,
              kind: runtimeEvent.questions.length
                ? "question"
                : runtimeEvent.plan
                  ? "plan"
                  : runtimeEvent.supported
                    ? "permission"
                    : "unsupported",
              title: runtimeEvent.title,
              detail: relative(run.directory, runtimeEvent.detail),
              questions: runtimeEvent.questions,
              ...(runtimeEvent.session ? { session: true } : {}),
            },
          })
          update(id, { state: "waiting" })
          wait(connection, "approval", runtimeEvent.title)
          return
        }
        if (runtimeEvent.type === "request.resolved") {
          connection.tools?.cancel(runtimeEvent.id)
          connection.pending.delete(runtimeEvent.id)
          if (connection.wait?.kind === "approval" && !connection.pending.size) {
            if (run.state === "waiting") update(id, { state: "running" })
            wait(connection, "model")
          }
          return
        }
        if (runtimeEvent.type === "session") {
          if (runtimeEvent.nativeID !== run.nativeID || run.fork)
            update(id, { nativeID: runtimeEvent.nativeID, fork: false })
          return
        }
        if (runtimeEvent.type === "permissionMode") {
          if (runtimeEvent.mode !== (run.permissionMode ?? "default")) update(id, { permissionMode: runtimeEvent.mode })
          return
        }
        if (runtimeEvent.type === "started") {
          connection.turn = runtimeEvent.turn
          update(id, { state: "running" })
          return
        }
        delegation.settle(id, runtimeEvent.outcome, runtimeEvent.detail)
        for (const call of connection.compactions ?? []) {
          toolResult(
            id,
            call,
            runtimeEvent.outcome === "interrupted" ? "stopped" : "failed",
            "The turn ended before Codex reported the compaction result.",
          )
        }
        connection.compactions?.clear()
        connection.tools?.cancel()
        runtimeEvent.metrics.forEach((value) =>
          metric(id, value.identity, value.tokens, value.cost, value.scope, value.status, value.model, value.pricing),
        )
        connection.turn = ""
        connection.input = undefined
        connection.replies = undefined
        clearWait(connection)
        connection.pending.clear()
        update(id, {
          ...(runtimeEvent.nativeID ? { nativeID: runtimeEvent.nativeID } : {}),
          state:
            runtimeEvent.outcome === "failed"
              ? "failed"
              : runtimeEvent.outcome === "interrupted"
                ? "interrupted"
                : "ready",
          detail: runtimeEvent.detail,
        })
        void drain(id).then(() => {
          if (runtimeEvent.outcome === "completed") parkClaudeChild(id)
        }).catch(() => {})
        if (runtimeEvent.outcome === "completed") void delegation.flush(id).catch(() => {})
      })
  }
  const disconnected = (run: Harness.Run, child: number | null | undefined, detail: string) => {
    if ((run.driver === "acp" || run.driver === "antigravity") && !run.delegation &&
        run.nativeID && run.capabilities.resume && child && !processAlive(child))
      return { state: "interrupted" as const, detail: "Agent exited. Resume explicitly. Unfinished input will not be replayed." }
    return { state: "unknown" as const, detail }
  }
  const launch = async (run: Harness.Run, fromParked = false) => {
    if (live.has(run.id)) throw new Error("Harness is already attached")
    const canonical = await realpath(run.directory)
    if (lifetime.closed) throw new Error("Host is shutting down")
    if (canonical !== run.directory) throw new Error("Checkout moved; select its current canonical path")
    const managed = run.driver === "codex" && isManagedCodex(run.providerInstanceID)
    const account = managed ? await managedAccount(run.providerInstanceID!) : undefined
    const instance = account ? managedInstance(account) : providerInstance(run.driver, run.providerInstanceID)
    // A previous probe may describe a different account or a different checkout.
    const claude = run.driver === "claude" ? await claudeAccount(instance, canonical) : undefined
    if (run.driver === "claude") {
      const version = await call(
        instance.executable, ["--version"], 15_000, [0], runtimeEnvironment(instance), canonical,
      ).catch(() => "")
      const detail = ClaudeRuntimeProtocol.unavailable(version, claude?.method)
      if (detail) {
        if (!fromParked) update(run.id, { state: "failed", detail })
        throw new Error(detail)
      }
    }
    const chatGPT = native?.codexChatGPT
    const authorize = account && chatGPT ? () => chatGPT.access(account.profile) : undefined
    const runtime = account && chatGPT
      ? await chatGPT.access(account.profile).then(() => chatGPT.runtime(directory, account.profile)).catch((error) => {
          if (!fromParked) update(run.id, { state: "failed", detail: error instanceof Error ? error.message : String(error) })
          throw error
        })
      : undefined
    if (lifetime.closed) throw new Error("Host is shutting down")
    db.transaction(() => {
      const owner = processOwner(run.id)
      if (fromParked && (owner || !parked(run.id) || read(run.id).state !== "ready"))
        throw new Error("Another server already claimed the parked harness")
      if (live.has(run.id) || (owner?.owner_token === ownerToken && read(run.id).state === "starting")) throw new Error("Harness is already attached")
      if (owner && owner.owner_token !== ownerToken && ownerAlive(owner, localHost))
        throw new Error(managed ? "This Codex thread is still owned by another server" : "This harness is still owned by another server")
      db.query("DELETE FROM harness_parked WHERE run=?").run(run.id)
      // The NULL child PID is a write-ahead marker: a crash during spawn is ambiguous.
      db.query(
        "INSERT OR REPLACE INTO harness_process(run,host,owner_pid,owner_token,child_pid,eligible) VALUES (?,?,?,?,NULL,?)",
      ).run(run.id, localHost, process.pid, ownerToken, run.delegation ? 1 : 0)
      update(run.id, { state: "starting", detail: undefined })
    }).immediate()
    const adapter = agentRuntime(run.driver)
    const binding = run.computerUse
      ? await native?.computerUse?.open(run.computerUse, canonical).catch((error) => {
          throw new Error(`Computer Use binding failed: ${error instanceof Error ? error.message : String(error)}`)
        })
      : undefined
    if (run.computerUse && !binding) throw new Error("Computer Use is unavailable on this server")
    const computerUse = binding && bindComputerUse(binding)
    const launchExecutable =
      run.driver === "antigravity"
        ? await resolveAntigravityExecutable(instance.executable, directory)
        : instance.executable
    const recordPID = (pid: number) =>
      db.query("UPDATE harness_process SET child_pid=? WHERE run=? AND owner_token=?").run(pid, run.id, ownerToken)
    const launchAccount = account ? { method: codexChatGPTMethod } : claude ?? provider(instance).account
    update(run.id, { host: localHost, account: { ...run.account, label: instance.label, ...launchAccount } })
    const environment: Record<string, string> = runtime?.environment ?? runtimeEnvironment(instance)
    const reusable = adapter.capabilities.multipleThreadsPerRuntime
    const handle = supervisor.acquire({
      key: reusable ? JSON.stringify([instance.id, instance.credential_revision]) : `run:${run.id}`,
      label: `${run.driver} · ${instance.label}`,
      owner: run.id,
      reusable,
      idleTimeoutMs: reusable ? instance.idle_timeout_ms : 0,
      executable: launchExecutable,
      args: [...adapter.launchArgs(run), ...(runtime?.args ?? instanceSettings(instance).arguments)],
      directory: reusable ? process.cwd() : canonical,
      environment,
      ...(run.driver === "claude" ? {
        createWire: (input: Parameters<typeof wire>[0]) => claudeSdkWire({
          ...input, run, arguments: instanceSettings(instance).arguments, owned: recordPID,
          tools: () => live.get(run.id)?.tools,
        }),
      } : {}),
      subscriber: {
        frame: (value) => frame(run.id, value),
        exit: (detail) => {
          if (live.get(run.id)?.wire !== handle.wire) return
          live.delete(run.id)
          void computerUse?.close().catch(() => {})
          adapter.cleanup?.(run.id)
          if (lifetime.closed) return
          tasks.unavailable(run.id)
          abandonTools(run.id)
          const current = read(run.id)
          if (current.state !== "closed") update(run.id, disconnected(current, handle.wire.pid, detail))
        },
      },
    })
    const connection = handle.wire
    if (connection.pid) recordPID(connection.pid)
    live.set(run.id, {
      id: run.id,
      release: async () => {
        try {
          await computerUse?.close()
        } finally {
          await handle.release()
        }
      },
      wire: connection,
      turn: "",
      pending: new Map(),
      sending: false,
      authorize,
      wait: { kind: run.nativeID ? "resume" : "startup", since: Date.now() },
      ...(run.driver === "codex" && !run.nativeID ? { openingMcp: [] } : {}),
      ...(computerUse ? { computerUse } : {}),
      ...(run.backgroundWait || run.delegation || computerUse
        ? {
            tools: createHarnessTools({
              driver: run.driver,
              waitEnabled: !!run.backgroundWait,
              wait: (taskID, timeoutMs, signal) => tasks.wait(run.id, taskID, timeoutMs, signal),
              ...(run.delegation
                ? {
                    delegation: {
                      delegate: (args: unknown) => delegation.delegate(run.id, args),
                      status: (taskID: string) => delegation.status(run.id, taskID),
                      cancel: (taskID: string) => delegation.cancel(run.id, taskID),
                    },
                  }
                : {}),
              ...(computerUse ? { computerUse } : {}),
              send: (frame) => {
                if (
                  !lifetime.closed &&
                  live.get(run.id)?.wire === connection &&
                  read(run.id).state !== "closed" &&
                  connection.available()
                )
                  connection.send(frame)
              },
            }),
          }
        : {}),
    })
    try {
      await handle.initialize(() =>
        adapter.initialize({ appVersion: app.version, directory: canonical, run, wire: connection, computerUse }),
      )
      const names = run.mcpServers ?? []
      const starting = live.get(run.id)
      if (!starting || starting.wire !== connection || lifetime.closed) throw new Error("Agent disconnected during startup")
      let selected: SelectedServer[] = []
      if (names.length) {
        if (!native?.selectedServers) throw new Error("Workspace MCP servers are unavailable on this host")
        wait(starting, "mcp", names.join(", "))
        selected = await native.selectedServers(canonical, names)
      }
      const servers = acpServers(canonical, selected)
      const desktop = computerUse && (run.driver === "acp" || run.driver === "antigravity")
        ? computerUse.expose()
        : undefined
      if (desktop) {
        if (servers.some((server) => server.name === desktop.name))
          throw new Error("The selected workspace MCP server conflicts with Computer Use")
        servers.push(desktop)
      }
      const mcpServers = run.driver === "antigravity"
        ? await withoutProfileServers(servers, environment.GEMINI_HOME || process.env.GEMINI_HOME)
        : servers
      if (desktop && !mcpServers.includes(desktop))
        throw new Error("The Antigravity profile already defines the Computer Use server name")
      if (live.get(run.id)?.wire !== connection || lifetime.closed) throw new Error("Agent disconnected during startup")
      const { threadEffort, ...opened } = await adapter.open({
        appVersion: app.version, directory: canonical, run, wire: connection, computerUse, mcpServers,
      })
      if (adapter.sessionCapabilities) {
        update(run.id, { ...opened, capabilities: harnessCapabilities(adapter, run.id) })
      } else if (opened.nativeID || opened.effectiveModel) update(run.id, opened)
      const attached = live.get(run.id)
      if (attached) attached.threadEffort = threadEffort
      if (attached?.openingMcp) {
        const frames = attached.openingMcp
        attached.openingMcp = undefined
        for (const value of frames) frame(run.id, value)
      }
      if (attached?.wait?.kind === "startup" || attached?.wait?.kind === "resume" || (names.length && attached?.wait?.kind === "mcp")) clearWait(attached)
      return update(run.id, { state: "ready" })
    } catch (error) {
      update(run.id, { state: "failed", detail: error instanceof Error ? error.message : String(error) })
      live.delete(run.id)
      adapter.cleanup?.(run.id)
      await handle.release()
      await computerUse?.close()
      throw error
    }
  }
  const deliver = async (
    id: string,
    prompt: { id: string; text: string; images?: readonly Harness.Image[] },
    steer = false,
  ) => {
    const run = read(id)
    const connection = live.get(id)
    if (!connection) throw new Error("Resume the harness before sending input")
    // A steer joins the active turn, so a pending approval stays answerable.
    if (!steer) {
      update(id, { state: "running", modelReroute: undefined })
      connection.input = prompt.id
      if (run.driver === "codex") connection.replies = new Map()
      connection.started = Date.now()
      const mcp = connection.mcpStarting?.entries().next().value
      if (mcp) wait(connection, "mcp", mcp[0], mcp[1])
      else wait(connection, "model")
    }
    // An admitted instruction is never replayed, so its images are not needed past this point.
    db.query("UPDATE prompt SET status='admitted', images=NULL WHERE id=?").run(prompt.id)
    event(id, "input", [prompt.text.trim(), ...(prompt.images ?? []).map(() => "[image]")].filter(Boolean).join("\n"))
    const result = await agentRuntime(run.driver).prompt({
      prompt,
      run,
      threadEffort: connection.threadEffort,
      steer,
      turn: connection.turn,
      wire: connection.wire,
    })
    if (result.turn && connection.input === prompt.id) connection.turn = result.turn
    db.query("UPDATE prompt SET status='sent', images=NULL WHERE id=?").run(prompt.id)
  }
  const drain = async (id: string) => {
    const connection = live.get(id)
    if (!connection || connection.sending || read(id).state !== "ready") return
    const next = db
      .query<
        { id: string; text: string; images: string | null },
        [string]
      >("SELECT id,text,images FROM prompt WHERE run=? AND status='queued' ORDER BY rowid LIMIT 1")
      .get(id)
    if (!next) return
    connection.sending = true
    try {
      try {
        await connection.authorize?.()
      } catch (error) {
        if (live.get(id) === connection && read(id).state === "ready")
          update(id, { state: "failed", detail: error instanceof Error ? error.message : String(error) })
        return
      }
      if (live.get(id) !== connection || read(id).state !== "ready") return
      await deliver(id, {
        id: next.id,
        text: next.text,
        ...(next.images ? { images: Schema.decodeUnknownSync(StoredImages)(next.images) } : {}),
      })
    } catch (error) {
      clearWait(connection)
      update(id, { state: "unknown", detail: String(error) })
    } finally {
      connection.sending = false
      if (live.get(id) === connection && read(id).state === "ready") void drain(id)
      void delegation.flush(id).catch(() => {})
    }
  }
  const parkClaudeChild = (id: string) => {
    const connection = live.get(id)
    if (!connection || lifetime.closed || transitioning.has(id) || connection.sending || connection.pending.size) return
    const run = read(id)
    if (run.driver !== "claude" || !run.nativeID || run.state !== "ready" || queued(id)) return
    if (!db.query("SELECT 1 FROM harness_delegation WHERE child=? AND phase='completed'").get(id)) return
    if (tasks.list(id).some((task) => task.status === "running" || task.wait?.state === "waiting")) return
    if (
      db
        .query(
          "SELECT 1 FROM harness_delegation WHERE parent=? AND (phase IN ('starting','admitted','unknown') OR notified=0)",
        )
        .get(id)
    )
      return
    live.delete(id)
    agentRuntime(run.driver).cleanup?.(id)
    const stopping = connection
      .release()
      .then(() => {
        if (lifetime.closed || read(id).state !== "ready") return
        db.transaction(() => {
          db.query("DELETE FROM harness_process WHERE run=? AND owner_token=?").run(id, ownerToken)
          db.query("INSERT OR IGNORE INTO harness_parked (run) VALUES (?)").run(id)
        })()
      })
      .catch((error) => {
        if (!lifetime.closed && read(id).state === "ready") update(id, { state: "unknown", detail: String(error) })
      })
      .finally(() => transitioning.delete(id))
    transitioning.set(id, stopping)
  }
  const awaitTransition = async (id: string) => {
    for (;;) {
      const current = transitioning.get(id)
      if (!current) return
      await current
    }
  }
  const wakeParked = async (id: string) => {
    await awaitTransition(id)
    // A caller that joined a retirement can arrive here just after another caller started reopening.
    const current = transitioning.get(id)
    if (current) return current
    if (lifetime.closed || live.has(id)) return
    if (!parked(id)) {
      const recovered = recoverIdleManaged.immediate(id)
      if (recovered === "stopping") throw new Error("The previous Codex process is still exiting. Retry in a moment.")
      if (recovered !== "parked") return
    }
    const run = read(id)
    if (run.state !== "ready") return
    const opening = launch(run, true).then(() => {}).finally(() => transitioning.delete(id))
    transitioning.set(id, opening)
    return opening
  }
  const activitySnapshot = (parent: string): Harness.DelegationActivity => {
    const rows = db.query<{ id: string; child: string; driver: Harness.Driver }, [string]>(
      "SELECT id,child,driver FROM harness_delegation WHERE parent=? AND driver IN ('codex','claude','acp','antigravity') AND phase IN ('starting','admitted') ORDER BY id",
    ).all(parent)
    const children = rows.flatMap((row) => {
      const run = db.query<{ data: string }, [string]>("SELECT data FROM run WHERE id=?").get(row.child)
      if (!run) return []
      const { state } = Schema.decodeUnknownSync(Schema.fromJsonString(Harness.Run))(run.data)
      return [{ taskID: row.id, runID: row.child, driver: row.driver, state, wait: live.get(row.child)?.wait,
        requests: requests(row.child).map(({ id, kind, title }) => ({ id, kind, title })) }]
    })
    return { children, cursor: createHash("sha256").update(JSON.stringify(children)).digest("hex") }
  }
  const service = {
    async toolActivity(id: string | undefined, cursor: string | undefined, signal: AbortSignal) {
      signal.throwIfAborted()
      if (id !== undefined) read(id)
      const snapshot = toolSnapshot(id)
      if (snapshot.cursor !== cursor || lifetime.closed) return snapshot
      return new Promise<Harness.ToolActivity>((resolve, reject) => {
        const cleanup = () => {
          clearTimeout(timer)
          toolWatchers.delete(wake)
          signal.removeEventListener("abort", abort)
        }
        const abort = () => {
          cleanup()
          reject(signal.reason)
        }
        const wake = (changed?: string) => {
          if (changed && id && changed !== id) return
          cleanup()
          resolve(lifetime.closed ? snapshot : toolSnapshot(id))
        }
        const timer = setTimeout(wake, 6000)
        signal.addEventListener("abort", abort, { once: true })
        toolWatchers.add(wake)
      })
    },
    async delegationActivity(sessionID: string, cursor: string | undefined, signal: AbortSignal) {
      signal.throwIfAborted()
      const parent = "session:" + sessionID
      const snapshot = activitySnapshot(parent)
      if (cursor !== snapshot.cursor || lifetime.closed) return snapshot
      return new Promise<Harness.DelegationActivity>((resolve, reject) => {
        const listeners = watchers.get(parent) ?? new Set<() => void>()
        const cleanup = () => {
          clearTimeout(timer)
          signal.removeEventListener("abort", abort)
          listeners.delete(change)
          if (!listeners.size) watchers.delete(parent)
        }
        const abort = () => { cleanup(); reject(signal.reason) }
        const change = () => {
          const next = activitySnapshot(parent)
          if (next.cursor === cursor && !lifetime.closed) return
          cleanup()
          resolve(next)
        }
        const timer = setTimeout(() => { cleanup(); resolve(snapshot) }, 20_000)
        signal.addEventListener("abort", abort, { once: true })
        listeners.add(change)
        watchers.set(parent, listeners)
      })
    },
    memoryOwners() {
      const seen = new Set<number>()
      const active = [...live.entries()].flatMap(([id, connection]) => {
        const run = read(id)
        const pid = connection.wire.pid
        const shared = pid !== undefined && seen.has(pid)
        if (pid !== undefined) seen.add(pid)
        return [
          {
            id,
            title: `${run.driver} · ${id}`,
            pid: shared ? null : (pid ?? null),
            rootPID: pid ?? null,
            shared,
            tasksLimited: tasks.memoryLimited(id),
            tasks: tasks.memory(id).map((task) => ({
              id: task.id,
              title: task.title,
              processID: task.processID ?? undefined,
            })),
          },
        ]
      })
      const idle = supervisor
        .snapshot()
        .filter((runtime) => runtime.owners.length === 0 && runtime.pid !== undefined)
        .map((runtime) => ({
          id: `runtime:${runtime.generation}`,
          title: `${runtime.label} · idle`,
          pid: runtime.pid ?? null,
          rootPID: runtime.pid ?? null,
          shared: false,
          tasksLimited: false,
          tasks: [],
        }))
      return [...active, ...idle]
    },
    metrics() {
      return db
        .query<{ id: string; data: string }, []>("SELECT id,data FROM metric WHERE reported=0 ORDER BY rowid LIMIT 200")
        .all()
        .map((row) => Schema.decodeUnknownSync(Schema.fromJsonString(UsageReporter.Record))(row.data))
    },
    acknowledgeMetric(id: string) {
      db.query("UPDATE metric SET reported=1 WHERE id=?").run(id)
    },
    list: () => ({
      providers: providerInstances().map(provider),
      ...board(),
    }),
    async listWithManaged() {
      const accounts = (await native?.codexChatGPT?.accounts()) ?? []
      return { providers: [...providerInstances().map(provider), ...accounts.map(managedProvider)], ...board() }
    },
    async configure(input: Harness.Config) {
      const id = input.id ?? defaultInstanceID(input.driver)
      if (isManagedCodex(id)) throw new Error("Manage this Codex account under Providers → OpenAI → Sign in with ChatGPT")
      const current = db
        .query<ProviderInstance, [string]>(
          "SELECT id,driver,label,executable,home,credential_revision,configured,idle_timeout_ms,environment,arguments FROM provider_instance WHERE id=?",
        )
        .get(id)
      if (current && current.driver !== input.driver) throw new Error("Provider instance ID belongs to another driver")
      if (
        runs().some(
          (run) =>
            run.driver === input.driver &&
            (run.providerInstanceID ?? defaultInstanceID(run.driver)) === id &&
            live.has(run.id),
        )
      )
        throw new Error("Close this provider instance's harnesses before changing its configuration")
      checkInstanceSettings(input)
      const home = input.home ?? null
      // An omitted setting keeps the instance's current one; an empty one clears it.
      const environment =
        input.environment === undefined
          ? (current?.environment ?? null)
          : Object.keys(input.environment).length
            ? JSON.stringify(input.environment)
            : null
      const args =
        input.arguments === undefined
          ? (current?.arguments ?? null)
          : input.arguments.length
            ? JSON.stringify(input.arguments)
            : null
      // A changed process setting needs a new process, so a shared runtime is not reused.
      const revision =
        current &&
        current.executable === input.executable &&
        current.home === home &&
        current.environment === environment &&
        current.arguments === args
          ? current.credential_revision
          : (current?.credential_revision ?? 0) + 1
      if (current) await supervisor.evict(JSON.stringify([current.id, current.credential_revision]))
      db.query(
        `INSERT OR REPLACE INTO provider_instance(
          id,driver,label,executable,home,credential_revision,configured,idle_timeout_ms,environment,arguments
        ) VALUES (?,?,?,?,?,?,1,?,?,?)`,
      ).run(
        id,
        input.driver,
        input.label ?? current?.label ?? "Default",
        input.executable,
        home,
        revision,
        input.idleTimeoutMs ?? current?.idle_timeout_ms ?? 60_000,
        environment,
        args,
      )
      providers.delete(id)
      return probe(input.driver, id)
    },
    probe,
    probeInstance: (providerInstanceID: string) => {
      if (isManagedCodex(providerInstanceID)) return managedAccount(providerInstanceID).then((account) => probeManaged(account))
      const instance = providerInstanceForKey(providerInstanceID)
      return probe(instance.driver, instance.id)
    },
    async install(driver: Harness.Driver) {
      if (runs().some((run) => run.driver === driver && live.has(run.id)))
        throw new Error("Close active harnesses before installing this provider")
      if (driver === "antigravity") {
        await installAntigravityCli(directory)
        return probe(driver)
      }
      const pkg = agentRuntime(driver).installPackage
      if (!pkg) throw new Error(`Configure an ${driver.toUpperCase()} executable directly instead of installing a single global package`)
      await call(
        "npm",
        ["install", "--global", pkg],
        300_000,
      )
      return probe(driver)
    },
    async login(providerInstanceID: string): Promise<Harness.Login> {
      if (isManagedCodex(providerInstanceID))
        throw new Error("Reconnect this account under Providers → OpenAI → Sign in with ChatGPT")
      const instance = providerInstanceForKey(providerInstanceID)
      const driver = instance.driver
      if (driver === "acp")
        throw new Error("ACP agents manage authentication through their own CLI or environment variables")
      // Account sign-in stays with Claude Code. SDK sessions require a supported billing method.
      if (driver === "claude")
        throw new Error(
          "Configure an API key or supported cloud provider for the Claude Agent SDK, then check the installation.",
        )
      const loginID = instance.id
      if (logins.get(loginID)?.state === "pending") return logins.get(loginID)!
      if (
        runs().some(
          (run) => (run.providerInstanceID ?? defaultInstanceID(run.driver)) === loginID && live.has(run.id),
        )
      )
        throw new Error("Close this provider instance's harnesses before signing in")
      const attempt = crypto.randomUUID()
      const owns = () => loginWires.get(loginID)?.id === attempt
      logins.set(loginID, { providerInstanceID: loginID, driver, state: "pending" })
      if (driver === "codex") {
        const connection = wire({
          executable: instance.executable,
          args: ["app-server"],
          directory: process.cwd(),
          environment: runtimeEnvironment(instance),
          frame: (value) => {
            if (!owns() || value.method !== "account/login/completed") return
            const params = object(value.params)
            logins.set(loginID, {
              providerInstanceID: loginID,
              driver,
              state: params.success ? "complete" : "failed",
              detail: string(params.error) || undefined,
            })
            if (params.success) advanceCredentialRevision(loginID)
            loginWires.get(loginID)?.close()
            loginWires.delete(loginID)
          },
          exit: () => {
            if (owns() && logins.get(loginID)?.state === "pending")
              logins.set(loginID, {
                providerInstanceID: loginID,
                driver,
                state: "failed",
                detail: "Sign-in process ended",
              })
          },
        })
        const timer = setTimeout(() => {
          if (!owns()) return
          logins.set(loginID, {
            providerInstanceID: loginID,
            driver,
            state: "failed",
            detail: "Sign-in timed out",
          })
          connection.close()
          loginWires.delete(loginID)
        }, 300_000)
        loginWires.set(loginID, {
          id: attempt,
          close: () => {
            clearTimeout(timer)
            return connection.close()
          },
        })
        try {
          await CodexRuntimeProtocol.initialize(connection, app.version, false)
          const result = await connection.request("account/login/start", { type: "chatgptDeviceCode" }, driver)
          if (owns() && logins.get(loginID)?.state === "pending")
            logins.set(loginID, {
              providerInstanceID: loginID,
              driver,
              state: "pending",
              url: string(result.verificationUrl) || undefined,
              code: string(result.userCode) || undefined,
            })
        } catch (error) {
          if (!owns()) return logins.get(loginID)!
          loginWires.get(loginID)?.close()
          loginWires.delete(loginID)
          logins.set(loginID, { providerInstanceID: loginID, driver, state: "failed", detail: String(error) })
        }
      }
      if (driver === "antigravity") {
        const executable = await resolveAntigravityExecutable(instance.executable, directory)
        let resolveUrl: (() => void) | undefined
        const urlReady = new Promise<void>((resolve) => {
          resolveUrl = resolve
        })
        const connection = wire({
          executable,
          args: ["acp", ...instanceSettings(instance).arguments],
          directory: tmpdir(),
          environment: runtimeEnvironment(instance),
          frame: () => {},
          rawLine: (line) => {
            const url = AntigravityRuntimeProtocol.extractAuthorizationUrl(line)
            if (!url || !owns() || logins.get(loginID)?.state !== "pending") return
            logins.set(loginID, {
              providerInstanceID: loginID,
              driver,
              state: "pending",
              url,
            })
            resolveUrl?.()
          },
          exit: () => {
            if (owns() && logins.get(loginID)?.state === "pending") {
              logins.set(loginID, {
                providerInstanceID: loginID,
                driver,
                state: "failed",
                detail: "Antigravity sign-in process ended",
              })
            }
            resolveUrl?.()
          },
        })
        const timer = setTimeout(() => {
          if (!owns()) return
          logins.set(loginID, {
            providerInstanceID: loginID,
            driver,
            state: "failed",
            detail: "Sign-in timed out",
          })
          void connection.close()
          loginWires.delete(loginID)
          resolveUrl?.()
        }, 300_000)
        loginWires.set(loginID, {
          id: attempt,
          close: () => {
            clearTimeout(timer)
            return connection.close()
          },
        })
        try {
          const info = await AntigravityRuntimeProtocol.initialize(connection, app.version)
          // Use only a method actually advertised by this runtime. Never guess an OAuth flow.
          if (!info.authMethodIds.includes("oauth-personal"))
            throw new Error("Sign in directly with agy acp --login, then check the installation.")
          const methodId = "oauth-personal"
          const authPromise = connection
            .request("authenticate", { methodId }, "antigravity", 300_000)
            .then(() => {
              if (!owns()) return
              logins.set(loginID, {
                providerInstanceID: loginID,
                driver,
                state: "complete",
              })
              advanceCredentialRevision(loginID)
              void loginWires.get(loginID)?.close()
              loginWires.delete(loginID)
              resolveUrl?.()
            })
            .catch((error: unknown) => {
              if (!owns()) return
              logins.set(loginID, {
                providerInstanceID: loginID,
                driver,
                state: "failed",
                detail: error instanceof Error ? error.message : String(error),
              })
              void loginWires.get(loginID)?.close()
              loginWires.delete(loginID)
              resolveUrl?.()
            })
          await Promise.race([
            urlReady,
            authPromise,
            new Promise<void>((resolve) => setTimeout(resolve, 2_500)),
          ])
        } catch (error) {
          if (!owns()) return logins.get(loginID)!
          void loginWires.get(loginID)?.close()
          loginWires.delete(loginID)
          logins.set(loginID, {
            providerInstanceID: loginID,
            driver,
            state: "failed",
            detail: error instanceof Error ? error.message : String(error),
          })
        }
      }
      return logins.get(loginID)!
    },
    loginStatus(providerInstanceID: string): Harness.Login {
      const instance = providerInstanceForKey(providerInstanceID)
      return (
        logins.get(instance.id) ?? {
          providerInstanceID: instance.id,
          driver: instance.driver,
          state: "failed",
          detail: "No sign-in in progress",
        }
      )
    },
    async cancelLogin(providerInstanceID: string) {
      const instance = providerInstanceForKey(providerInstanceID)
      logins.set(instance.id, {
        providerInstanceID: instance.id,
        driver: instance.driver,
        state: "failed",
        detail: "Sign-in cancelled",
      })
      const connection = loginWires.get(instance.id)
      loginWires.delete(instance.id)
      await connection?.close()
    },
    async open(input: Harness.Open) {
      if (input.mcpServers?.length && input.driver !== "acp" && input.driver !== "antigravity")
        throw new Error("Workspace MCP selection requires an ACP agent.")
      if (input.permissionMode && !agentRuntime(input.driver).permissionModes.includes(input.permissionMode))
        throw new Error(`${input.driver} has no ${input.permissionMode} permission mode`)
      const account = input.driver === "codex" && isManagedCodex(input.providerInstanceID)
        ? await managedAccount(input.providerInstanceID!)
        : undefined
      const instance = account ? managedInstance(account) : providerInstance(input.driver, input.providerInstanceID)
      const model = input.model ?? (account ? (await native?.codexChatGPT?.models(account.profile))?.[0]?.id : undefined)
      if (account && !model) throw new Error("This ChatGPT account has no available Codex models. Select a model explicitly.")
      const run: Harness.Run = {
        ...input,
        ...(input.mcpServers?.length ? { mcpServers: [...new Set(input.mcpServers)] } : {}),
        model,
        providerInstanceID: instance.id,
        account: { label: instance.label, ...(account ? managedProvider(account) : provider(instance)).account },
        host: localHost,
        directory: AbsolutePath.make(await realpath(input.directory)),
        id: crypto.randomUUID(),
        state: "starting",
        createdAt: new Date().toISOString(),
        queued: 0,
        capabilities: harnessCapabilities(agentRuntime(input.driver)),
      }
      write(run)
      return launch(run)
    },
    read(id: string): Harness.Detail {
      const events = db
        .query<
          { cursor: number; kind: Harness.Event["kind"]; text: string; tool: string | null },
          [string]
        >("SELECT cursor,kind,text,tool FROM (SELECT cursor,kind,text,tool FROM event WHERE run=? ORDER BY cursor DESC LIMIT 200) ORDER BY cursor")
        .all(id)
        .map((row) => ({
          cursor: row.cursor,
          kind: row.kind,
          text: row.text,
          ...(row.tool ? { tool: Schema.decodeUnknownSync(StoredTool)(row.tool) } : {}),
        }))
      return {
        run: presentRun(read(id)),
        events,
        requests: requests(id),
        tasks: tasks.list(id),
        todos: todos(id),
      }
    },
    async prompt(id: string, input: Harness.Prompt) {
      if (!input.text.trim() && !input.images?.length) throw new Error("An instruction needs text or an image")
      const existing = db.query<{ run: string }, [string]>("SELECT run FROM prompt WHERE id=?").get(input.id)
      if (existing) {
        if (existing.run !== id) throw new Error("Input identity belongs to another run")
        return
      }
      if (transitioning.has(id) || !live.has(id)) await wakeParked(id)
      const run = read(id)
      const connection = live.get(id)
      if (!connection || ["closed", "failed", "unknown", "starting"].includes(run.state))
        throw new Error("Harness is not ready; resume it explicitly")
      const busy = run.state === "running" || run.state === "waiting"
      if (busy && input.delivery === "steer" && !run.capabilities.steer)
        throw new Error("This harness does not support active steering; queue the instruction")
      if (busy && input.delivery === "steer" && connection.authorize) {
        await connection.authorize()
        if (live.get(id) !== connection || !["running", "waiting"].includes(read(id).state))
          throw new Error("The Codex turn finished before the instruction was sent")
      }
      const inserted = db
        .query("INSERT OR IGNORE INTO prompt(id,run,text,status,images) VALUES (?,?,?,?,?)")
        .run(input.id, id, input.text, "queued", input.images?.length ? JSON.stringify(input.images) : null)
      if (!inserted.changes) {
        const owner = db.query<{ run: string }, [string]>("SELECT run FROM prompt WHERE id=?").get(input.id)
        if (owner?.run !== id) throw new Error("Input identity belongs to another run")
        return
      }
      if (!busy && connection.authorize) {
        // A fresh instruction can restart a live, interrupted thread. drain still checks
        // credentials before delivery, and interrupt has already cancelled the old queue.
        if (run.state === "interrupted") update(id, { state: "ready", detail: undefined })
        await drain(id)
      } else {
        // agy rejects a concurrent session/prompt while any reverse request is open.
        // Leave the durable entry for drain() after the turn, including delegated prompts.
        if (busy && input.delivery !== "steer") return
        if (busy && (run.driver === "antigravity" ? connection.pending.size > 0 : requests(id).some((item) => item.kind === "question"))) return
        await deliver(id, input, busy)
      }
    },
    async interrupt(id: string) {
      const run = read(id)
      const connection = live.get(id)
      if (!connection) throw new Error("Harness process is unavailable")
      db.query("UPDATE harness_process SET eligible=0 WHERE run=?").run(id)
      connection.tools?.cancel()
      db.query("UPDATE prompt SET status='cancelled', images=NULL WHERE run=? AND status='queued'").run(id)
      await agentRuntime(run.driver).interrupt({ run, turn: connection.turn, wire: connection.wire })
      connection.pending.clear()
      update(id, { state: "interrupted" })
    },
    answer(id: string, input: Harness.Answer) {
      const run = read(id)
      const connection = live.get(id)
      const item = connection?.pending.get(input.request)
      if (!connection || !item || run.state !== "waiting")
        throw new Error("Request is no longer pending on this harness")
      if (item.request.kind === "unsupported" && input.allow) throw new Error("Unsupported requests cannot be approved")
      const message = input.message?.trim() ?? ""
      if (input.allow && message) throw new Error("Only a decline can carry a message")
      if (
        item.request.kind === "question" &&
        input.allow &&
        item.request.questions.some((question) => !input.answers[question.id]?.trim())
      )
        throw new Error("Answer every question before submitting")
      if (input.session && !item.request.session) throw new Error("This request cannot be allowed for the session")
      const adapter = agentRuntime(run.driver)
      adapter.answer({ answer: input, item, wire: connection.wire })
      connection.pending.delete(input.request)
      if (!connection.pending.size) wait(connection, "model")
      update(id, { state: connection.pending.size ? "waiting" : "running" })
      if (!message) return
      if (adapter.capabilities.declineMessage) {
        event(id, "input", message)
        return
      }
      // The reason follows the decline into the continuing turn; a turn that ended first takes it as the next
      // instruction, so the reason shows once it is actually sent.
      const reason = { id: crypto.randomUUID(), text: message }
      return adapter
        .prompt({ prompt: reason, run, steer: true, turn: connection.turn, wire: connection.wire })
        .then(() => event(id, "input", message))
        .catch(() => {
          db.query("INSERT INTO prompt(id,run,text,status) VALUES (?,?,?,'queued')").run(reason.id, id, message)
          void drain(id)
        })
    },
    async resume(id: string) {
      if (transitioning.has(id) || !live.has(id)) {
        await wakeParked(id)
        if (live.has(id)) return read(id)
      }
      const run = read(id)
      if (run.state === "unknown") throw new Error("Confirm that the original process stopped before resuming")
      if (!run.nativeID) throw new Error("No native resume identity was recorded; start a new harness")
      const connection = live.get(id)
      if (connection && (["ready", "interrupted"].includes(run.state) || (run.state === "failed" && connection.authorize))) {
        await connection.authorize?.()
        db.query("UPDATE harness_process SET eligible=? WHERE run=? AND owner_token=?").run(
          run.delegation ? 1 : 0,
          id,
          ownerToken,
        )
        const next = update(id, { state: "ready", detail: undefined })
        void drain(id)
        void delegation.flush(id).catch(() => {})
        return next
      }
      const next = await launch(run)
      void drain(id)
      void delegation.flush(id).catch(() => {})
      return next
    },
    async fork(id: string) {
      const source = read(id)
      if (!agentRuntime(source.driver).capabilities.fork) throw new Error("This coding agent cannot fork its sessions")
      if (!source.nativeID) throw new Error("No native session was recorded to fork")
      if (["starting", "running", "waiting"].includes(source.state))
        throw new Error("Wait for the run to finish its turn before forking it")
      const run: Harness.Run = {
        id: crypto.randomUUID(),
        driver: source.driver,
        providerInstanceID: source.providerInstanceID,
        directory: source.directory,
        model: source.model,
        effort: source.effort,
        permissionMode: source.permissionMode,
        backgroundWait: source.backgroundWait,
        delegation: source.delegation,
        nativeID: source.nativeID,
        fork: true,
        state: "starting",
        createdAt: new Date().toISOString(),
        queued: 0,
        capabilities: harnessCapabilities(agentRuntime(source.driver)),
      }
      write(run)
      // The forked session keeps the task list its history refers to.
      writeTodos(run.id, todos(source.id))
      return launch(run)
    },
    async close(id: string) {
      await awaitTransition(id)
      if (read(id).state === "unknown" && !live.has(id))
        throw new Error(
          "No owned process can be stopped. Reconcile the original process before releasing this checkout",
        )
      update(id, { state: "closed" })
      db.query("DELETE FROM harness_parked WHERE run=?").run(id)
      // The user ends the calls still running; the process exit that follows finds none left.
      abandonTools(id, "stopped")
      if (read(id).driver === "antigravity") tasks.unavailable(id)
      db.query("UPDATE harness_process SET eligible=0 WHERE run=?").run(id)
      live.get(id)?.tools?.cancel()
      await live.get(id)?.computerUse?.close()
      for (const [ticket, value] of computerUseTickets) if (value.runID === id) computerUseTickets.delete(ticket)
      db.query("UPDATE prompt SET status='cancelled', images=NULL WHERE run=? AND status='queued'").run(id)
      await live.get(id)?.release()
      live.delete(id)
      agentRuntime(read(id).driver).cleanup?.(id)
    },
    computerUseTicket(id: string, hostID: string): Harness.ComputerUseTicket {
      const run = read(id)
      if (!run.computerUse || run.computerUse.hostID !== hostID)
        throw new Error("This harness is not bound to the requested Computer Use host")
      const binding = live.get(id)?.computerUse
      if (!binding) throw new Error("Computer Use is not active; resume the harness first")
      const now = Date.now()
      for (const [key, value] of computerUseTickets)
        if (value.expiresAt < now || value.runID === id) computerUseTickets.delete(key)
      const ticket = crypto.randomUUID()
      const expiresAt = now + 60_000
      computerUseTickets.set(ticket, { runID: id, hostID, expiresAt, binding: new WeakRef(binding) })
      return { ticket, hostID, expiresAt }
    },
    async computerUseMessage(id: string, input: Harness.ComputerUseMessage) {
      const ticket = computerUseTickets.get(input.ticket)
      const connection = live.get(id)?.computerUse
      if (
        !ticket || ticket.runID !== id || ticket.hostID !== input.hostID || ticket.expiresAt < Date.now() ||
        !connection || ticket.binding.deref() !== connection
      ) {
        computerUseTickets.delete(input.ticket)
        throw new Error("Computer Use ticket is invalid or expired")
      }
      computerUseTickets.delete(input.ticket)
      return Schema.decodeUnknownSync(Schema.Json)(await computerUseMcpMessage(connection, input.message))
    },
    async revokeComputerUse(id: string) {
      const connection = live.get(id)
      connection?.tools?.cancelComputerUse()
      await connection?.computerUse?.close()
      if (connection) delete connection.computerUse
      for (const [ticket, value] of computerUseTickets) if (value.runID === id) computerUseTickets.delete(ticket)
      return update(id, { computerUse: undefined })
    },
    reconcile(id: string) {
      if (read(id).state !== "unknown" || live.has(id))
        throw new Error("Only an unowned, unknown execution can be reconciled")
      return update(id, {
        state: "interrupted",
        detail: "Operator confirmed the original process is stopped. Ambiguous input is not replayed.",
      })
    },
    assertCheckoutIdle(directory: string) {
      if (runs().some((run) => run.directory === directory && (live.has(run.id) || run.state === "unknown")))
        throw new Error("Close or reconcile this checkout's harness before changing its Git state")
    },
    async dispose() {
      if (lifetime.closed) return
      const idleManaged = [...live].flatMap(([id, connection]) => {
        const run = read(id)
        return connection.authorize && !connection.sending && !connection.pending.size && canParkManaged(run)
          ? [id]
          : []
      })
      live.forEach((_connection, id) => {
        tasks.unavailable(id)
        abandonTools(id)
        agentRuntime(read(id).driver).cleanup?.(id)
      })
      lifetime.closed = true
      toolWatchers.forEach((wake) => wake())
      watchers.forEach((listeners) => listeners.forEach((listener) => listener()))
      if (recoveryTimer) clearTimeout(recoveryTimer)
      const stopping = delegation.stop()
      const logins = [...loginWires.values()]
      loginWires.clear()
      await Promise.all(logins.map((connection) => connection.close()))
      await Promise.all([...live.values()].map((connection) => connection.computerUse?.close()))
      await Promise.all([...live.values()].map((connection) => connection.release()))
      live.clear()
      await supervisor.dispose()
      await native?.codexChatGPT?.close()
      if (idleManaged.length)
        db.transaction(() => {
          for (const id of idleManaged) {
            db.query("DELETE FROM harness_process WHERE run=? AND owner_token=?").run(id, ownerToken)
            db.query("INSERT OR IGNORE INTO harness_parked (run) VALUES (?)").run(id)
          }
        })()
      await Promise.allSettled([...recovering])
      await Promise.allSettled([...transitioning.values()])
      await stopping
      harnessOwners.delete(ownerToken)
      db.close()
    },
  }
  const delegation = createHarnessDelegation(db, {
    parent: (id) => {
      const run = read(id)
      if (!live.has(id) || !["running", "waiting"].includes(run.state))
        throw new Error("Delegation requires an active owned harness run")
      return run
    },
    configured: (driver) =>
      !!db.query("SELECT driver FROM provider_instance WHERE driver=? AND configured=1").get(driver),
    open: async (id, parent, driver) => {
      const run: Harness.Run = {
        id,
        driver,
        providerInstanceID: defaultInstanceID(driver),
        directory: parent.directory,
        state: "starting",
        createdAt: new Date().toISOString(),
        queued: 0,
        capabilities: harnessCapabilities(agentRuntime(driver)),
      }
      write(run)
      await launch(run)
    },
    prompt: (id, text) => service.prompt(id, { id: `delegation:${id}`, text, delivery: "queue" }),
    read: service.read,
    interrupt: service.interrupt,
    ...(native?.start && native.run && native.interrupt
      ? {
          native: {
            start: native.start,
            run: native.run,
            recover: native.recover ?? (async () => undefined),
            interrupt: native.interrupt,
          },
        }
      : {}),
    deliver: async (parent, id, result) => {
      if (lifetime.closed) return false
      if (parent.startsWith("session:")) {
        if (!native) return false
        await native.deliver(parent.slice("session:".length), id, result)
        return true
      }
      const connection = live.get(parent)
      if (!connection || connection.sending || read(parent).state !== "ready" || queued(parent) !== 0) return false
      const receipt = createHash("sha256").update(id).digest("hex")
      await service.prompt(parent, {
        id: `delegation-result:${receipt}`,
        text: `<delegated_task_result>\n${result}\n</delegated_task_result>`,
        delivery: "queue",
      })
      return (
        db
          .query<{ status: string }, [string]>("SELECT status FROM prompt WHERE id=?")
          .get(`delegation-result:${receipt}`)?.status === "sent"
      )
    },
  })
  const recoverAtStartup = db.transaction((id: string) => {
    const owner = processOwner(id)
    if ((owner && ownerAlive(owner, localHost)) || recoverIdleManaged(id)) return
    tasks.unavailable(id)
    abandonTools(id)
    if (!parked(id) && !["closed", "failed", "interrupted"].includes(read(id).state))
      update(id, disconnected(read(id), owner?.host === localHost ? owner.child_pid : undefined,
        "Host restarted. Resume explicitly. Unfinished input is not replayed."))
  })
  for (const run of runs()) recoverAtStartup.immediate(run.id)
  // Preserve startup roots before a durable outbox can be acknowledged by flushNative.
  const recoveryAtStartup = delegation.recoverySessions()
  delegation.flushNative()
  const recoverParents = () => {
    if (lifetime.closed) return false
    let pending = false
    for (const id of delegation.recoverableParents()) {
      const run = read(id)
      if (run.state !== "unknown" || !run.nativeID || !run.delegation || live.has(id)) continue
      const owner = processOwner(id)
      if (!owner || !owner.eligible || owner.host !== localHost || ownerAlive(owner, localHost)) continue
      // No PID means a crash between spawn and recording ownership. Never guess.
      if (!owner.child_pid) continue
      if (processAlive(owner.child_pid)) {
        pending = true
        continue
      }
      const claimed = db
        .query(
          "UPDATE harness_process SET owner_pid=?,owner_token=? WHERE run=? AND owner_token=? AND child_pid=? AND eligible=1",
        )
        .run(process.pid, ownerToken, id, owner.owner_token, owner.child_pid)
      if (!claimed.changes) continue
      pending = true
      const work = (async () => {
        try {
          await launch(run)
          if (lifetime.closed) return
          void drain(id)
          await delegation.flush(id)
        } catch (error) {
          if (!lifetime.closed) {
            update(id, {
              state: "unknown",
              detail: `Automatic resume failed: ${error instanceof Error ? error.message : String(error)}`,
            })
            db.query("UPDATE harness_process SET owner_token=? WHERE run=? AND owner_token=?").run(
              `${ownerToken}:released`,
              id,
              ownerToken,
            )
          }
        }
      })()
      recovering.add(work)
      void work.finally(() => recovering.delete(work))
    }
    return pending
  }
  const scheduleRecovery = () => {
    if (recoveryTimer || lifetime.closed) return
    recoveryTimer = setTimeout(() => {
      recoveryTimer = undefined
      if (recoverParents() || recovering.size > 0) scheduleRecovery()
    }, 3000)
    recoveryTimer.unref?.()
  }
  const recoverDelegations = () => {
    delegation.recoverNative()
    if (recoverParents() || recovering.size > 0) scheduleRecovery()
  }
  return Object.assign(service, {
    delegate: delegation.delegate,
    delegationStatus: delegation.status,
    cancelDelegation: delegation.cancel,
    recoverDelegations,
    recoverySessions: () => [...new Set([...recoveryAtStartup, ...delegation.recoverySessions()])],
    delegateFromSession: (sessionID: string, directory: string, request: ExternalDelegation.Request) =>
      delegation.delegate(`session:${sessionID}`, request, { directory: AbsolutePath.make(directory) }),
    sessionDelegationStatus: (sessionID: string, taskID: string) => delegation.status(`session:${sessionID}`, taskID),
    sessionDelegationResponse: (sessionID: string, requestID: string, cursor?: string) =>
      delegation.response(`session:${sessionID}`, requestID, cursor),
    cancelSessionDelegation: (sessionID: string, taskID: string) => delegation.cancel(`session:${sessionID}`, taskID),
  })
}

export class Service extends Context.Service<Service, Awaited<ReturnType<typeof createHarnesses>>>()(
  "@opencode/Harnesses",
) {}
const layer = (options: { sessionDelegation: boolean }) =>
  Layer.effect(
    Service,
    Effect.gen(function* () {
      const global = yield* Global.Service
      const locations = yield* LocationServiceMap.Service
      const app = yield* App.Metadata
      const sessions = yield* Session.Service
      const store = yield* SessionStore.Service
      const gateway = yield* ExternalDelegation.Service
      const credentials = yield* Credential.Service
      const http = yield* HttpClient.HttpClient
      const agentTools = yield* AgentTools.Service
      const computerUseSignature = (snapshot: AgentTools.Snapshot) => {
        const item = snapshot.tools.find((tool) => tool.id === "computer-use")
        return JSON.stringify(
          item
            ? {
                supported: item.supported,
                installed: item.installed,
                settings: item.settings,
                command: item.command,
              }
            : null,
        )
      }
      let currentComputerUseSignature = computerUseSignature(yield* agentTools.list())
      const spawner = yield* ChildProcessSpawner
      const localEnvironment = Environment.Service.of({
        files: Environment.makeFiles(Environment.makeLocalDriver(spawner)),
        spawner,
      })
      const runEffect = Effect.runPromiseWith(yield* Effect.context())
      const service = yield* Effect.acquireRelease(
        Effect.promise(() =>
          createHarnesses(path.join(global.state, "harnesses"), app, {
            selectedServers: (directory, names) =>
              runEffect(Mcp.Service.use((mcp) => mcp.selectedServers(names)).pipe(
                Effect.provide(locations.get(Location.Ref.make({ directory: AbsolutePath.make(directory) }))),
              )),
            codexChatGPT: codexChatGPT(credentials, app, http, runEffect),
            deliver: async (sessionID, requestID, result) => {
              if (!options.sessionDelegation) throw new Error("Native harness delegation is unavailable on this server")
              const id = Session.ID.make(sessionID)
              const session = await Effect.runPromise(sessions.get(id))
              const active = await Effect.runPromise(sessions.active)
              const delegation = delegationSnapshot(JSON.parse(result))
              await Effect.runPromise(
                sessions.synthetic({
                  sessionID: id,
                  id: SessionMessage.ID.make(`msg_external_${createHash("sha256").update(requestID).digest("hex")}`),
                  description: "Delegated task result",
                  text: `<delegated_task_result>\n${result}\n</delegated_task_result>`,
                  metadata: { source: "external-delegation", taskID: requestID, ...(delegation && { delegation }) },
                  ...(session.outcome === "interrupted" && !active.has(id) ? { resume: false } : {}),
                }),
              )
            },
            start: async (parent, child, directory, task) => {
              const sessionID = Session.ID.make(child)
              await Effect.runPromise(
                sessions.create({
                  id: sessionID,
                  location: Location.Ref.make({ directory: AbsolutePath.make(directory) }),
                  title: "Delegated task",
                  metadata: { externalDelegationParent: parent },
                  permissions: [{ action: "*", resource: "*", effect: "ask" }],
                }),
              )
              await Effect.runPromise(
                sessions.prompt({
                  sessionID,
                  id: SessionMessage.ID.make(`msg_external_prompt_${createHash("sha256").update(child).digest("hex")}`),
                  text: task,
                  resume: false,
                }),
              )
            },
            run: async (child, signal) => {
              const sessionID = Session.ID.make(child)
              let failure: unknown
              try {
                await Effect.runPromise(sessions.resume(sessionID), { signal })
              } catch (error) {
                if (signal.aborted) throw error
                failure = error
                await Effect.runPromise(sessions.wait(sessionID), { signal })
              }
              const session = await Effect.runPromise(sessions.get(sessionID))
              if (failure && session.outcome !== "interrupted") throw failure
              const messages = await Effect.runPromise(sessions.messages({ sessionID, order: "desc", limit: 20 }))
              const response = messages.find(
                (message) => message.type === "assistant" && message.time.completed !== undefined,
              )
              return {
                status:
                  session.outcome === "succeeded"
                    ? "completed"
                    : session.outcome === "interrupted"
                      ? "interrupted"
                      : "failed",
                text: SubagentCompletion.text(response),
              }
            },
            recover: async (child, signal) => {
              const sessionID = Session.ID.make(child)
              const messageID = SessionMessage.ID.make(
                `msg_external_prompt_${createHash("sha256").update(child).digest("hex")}`,
              )
              for (;;) {
                const observed = await Effect.runPromise(store.observation(sessionID, messageID), { signal })
                if (!observed || observed.admission === "missing") return undefined
                // The core restart sweep owns suspended turns and preserves its retry budget.
                if (observed.execution !== "idle") {
                  await Effect.runPromise(Effect.sleep("100 millis"), { signal })
                  continue
                }
                if (!observed.outcome) {
                  if (observed.admission !== "pending") return undefined
                  // Admission was durable but execution never acquired its first claim.
                  await Effect.runPromise(sessions.resume(sessionID), { signal })
                  continue
                }
                const messages = await Effect.runPromise(sessions.messages({ sessionID, order: "desc", limit: 20 }), {
                  signal,
                })
                const response = messages.find(
                  (message) => message.type === "assistant" && message.time.completed !== undefined,
                )
                return {
                  status:
                    observed.outcome === "succeeded"
                      ? "completed"
                      : observed.outcome === "interrupted"
                        ? "interrupted"
                        : "failed",
                  text: SubagentCompletion.text(response),
                }
              }
            },
            interrupt: async (child) => {
              const sessionID = Session.ID.make(child)
              const interrupted = await Effect.runPromise(sessions.interrupt(sessionID))
              if (interrupted) await Effect.runPromise(sessions.wait(sessionID))
              return interrupted
            },
            computerUse: {
              open: async (binding, directory) => {
                const status = async () => {
                  const snapshot = await runEffect(agentTools.list())
                  if (snapshot.host.name !== binding.hostID)
                    throw new Error(`Requested host ${binding.hostID} is not connected; this server is ${snapshot.host.name}`)
                  if (binding.capabilityID !== "agent-tool:computer-use")
                    throw new Error(`Unsupported Computer Use capability: ${binding.capabilityID}`)
                  const item = snapshot.tools.find((tool) => tool.id === "computer-use")
                  if (!item?.supported || !item.installed || !item.settings.enabled || !item.command)
                    throw new Error("Enable and diagnose Computer Use on the selected host before binding it")
                  return { ...item, command: item.command }
                }
                const item = await status()
                const scope = await Effect.runPromise(Scope.make())
                const connection = await runEffect(
                  McpClient.connect(
                    `harness-computer-use:${binding.hostID}`,
                    new ConfigMCP.Local({
                      type: "local",
                      command: [...item.command],
                      timeout: {
                        startup: 30_000,
                        catalog: 30_000,
                        execution: item.settings.timeout ?? 120_000,
                      },
                    }),
                    directory,
                  ).pipe(
                    Effect.provideService(Environment.Service, localEnvironment),
                    Scope.provide(scope),
                    Effect.onError(() => Scope.close(scope, Exit.void)),
                  ),
                )
                const tools = await runEffect(connection.tools())
                let closed = false
                return {
                  tools: tools.map((tool) => ({
                    name: tool.name,
                    ...(tool.description ? { description: tool.description } : {}),
                    inputSchema: tool.inputSchema as import("./harness-wire").Frame,
                  })),
                  call: async (name, args, signal) => {
                    if (closed) throw new Error("Computer Use binding was revoked")
                    await status()
                    return runEffect(
                      connection.callTool({
                        name,
                        args: typeof args === "object" && args !== null ? (args as Record<string, unknown>) : {},
                      }),
                      { signal },
                    )
                  },
                  close: async () => {
                    if (closed) return
                    closed = true
                    await runEffect(Scope.close(scope, Exit.void))
                  },
                }
              },
            },
          }),
        ),
        (service) =>
          Effect.promise(async () => {
            gateway.set(undefined)
            await service.dispose()
          }),
      )
      yield* agentTools.changes().pipe(
        Stream.runForEach(() =>
          Effect.gen(function* () {
            const snapshot = yield* agentTools.list()
            const nextSignature = computerUseSignature(snapshot)
            if (nextSignature === currentComputerUseSignature) return
            currentComputerUseSignature = nextSignature
            yield* Effect.promise(() =>
              Promise.all(
                service
                  .list()
                  .runs.filter((run) => !!run.computerUse)
                  .map((run) => service.revokeComputerUse(run.id)),
              ),
            )
          }).pipe(Effect.catchCause((cause) => Effect.logWarning("failed to revoke Computer Use bindings", { cause }))),
        ),
        Effect.forkScoped({ startImmediately: true }),
      )
      if (options.sessionDelegation)
        gateway.set({
          delegate: async (sessionID, directory, request) => {
            const session = await Effect.runPromise(sessions.get(Session.ID.make(sessionID)))
            const checkout = await realpath(session.location.directory)
            if (checkout !== (await realpath(directory)))
              throw new Error("The session location changed; retry from its current checkout")
            return service.delegateFromSession(sessionID, checkout, request)
          },
          status: service.sessionDelegationStatus,
          cancel: service.cancelSessionDelegation,
        })
      return service
    }),
  )
export const configured = (options: { sessionDelegation: boolean }) =>
  makeGlobalNode({
    service: Service,
    layer: layer(options),
    deps: [
      Global.node,
      LocationServiceMap.node,
      App.node,
      Credential.node,
      LayerNodePlatform.httpClient,
      Session.node,
      SessionStore.node,
      ExternalDelegation.node,
      AgentTools.node,
      CrossSpawnSpawner.node,
    ],
  })
export const node = configured({ sessionDelegation: true })

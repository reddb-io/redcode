export type JsonValue = null | boolean | number | string | Array<JsonValue> | { [key: string]: JsonValue }

export type ModelsDevCatalogStatus = {
  source: "remote" | "file" | "cache" | "bundled" | "empty"
  origin?: string
  updatedAt?: number
  refreshEnabled: boolean
}

export type RemoteAccessStatus = {
  available: boolean
  state: "disabled" | "provisioning" | "connecting" | "ready" | "failed"
  relay?: string
  url?: string
  detail?: string
}

export type MemorySnapshot = {
  sampledAt: number
  complete: boolean
  entries: Array<{
    kind: "terminal" | "agent" | "task"
    id: string
    title: string
    pid: number | null
    residentBytes: number | null
    reason: "shared" | "unavailable" | "exited" | null
  }>
}

export type HostResourcesSnapshot = {
  sampledAt: number
  platform: string
  cpu: { count: number | null; utilization: number | null }
  memory: { totalBytes: number | null; freeBytes: number | null }
  process: { pid: number; residentBytes: number }
}

export type SessionForkBoundary = { type: "before"; messageID: string } | { type: "through"; messageID: string }

export type ConnectionEnvInfo = { type: "env"; name: string }

export type MoneyUSD = number

export type TokenUsageInfo = {
  input: number
  output: number
  reasoning: number
  cache: { read: number; write: number }
}

export type LocationRef = { directory: string; workspaceID?: string }

export type SessionMetadata = { [x: string]: JsonValue }

export type PermissionEffect = "allow" | "deny" | "ask"

export type FileDiffInfo = {
  file: string
  patch: string
  additions: number
  deletions: number
  status: "added" | "deleted" | "modified"
}

export type PermissionSource = { type: "tool"; messageID: string; id: string }

export type FormMetadata = { [x: string]: JsonValue }

export type FormWhen = {
  key: string
  op: "eq" | "neq"
  value: string | number | "Infinity" | "-Infinity" | "NaN" | boolean
}

export type FormOption = { value: string; label: string; description?: string }

export type FormExternalField = { key: string; type: "external"; url: string; title?: string; description?: string }

export type AutomationOverview = {
  id: string
  title: string
  sessionID: string
  sessionTitle: string | null
  directory: string
  archived: boolean
  trigger: "once" | "interval" | "fixed_time" | "mcp_event"
  event?: { server: string; name: string }
  conditional: boolean
  enabled: boolean
  nextAt: number | null
}

export type AutomationOverviewCursor = string

export type CapabilityFeatures = { [x: string]: number }

export type ClientPresenceSnapshot = {
  total: number
  desktop: number
  web: number
  tui: number
  cli: number
  api: number
  automation: number
  worker: number
  unknown: number
}

export type ModelPerformanceProvider = {
  providerID: string
  requests: number
  errors: number
  latencyP50?: number
  latencyP95?: number
  throughputP50?: number
}

export type PairingCode = { code: string; expires_in: number }

export type PairingSession = { token: string }

export type AutomationSchedule =
  | { type: "once"; at: number }
  | { type: "interval"; everyMs: number }
  | { type: "fixed_time"; timeOfDay: string; timeZone: string; weekdays: Array<number> }
  | { type: "mcp_event"; server: string; event: string; arguments?: { [x: string]: JsonValue } }

export type MonitorProcessProbe = {
  type: "process"
  name?: string | undefined
  match?: "name" | "cmdline" | undefined
  pid?: number | undefined
  state: "running" | "exited"
}

export type AutomationRun = {
  id: string
  automationID: string
  inboxID: string
  trigger: "scheduled" | "manual" | "mcp_event"
  scheduledAt: number
  created: number
  updated: number
  status: "pending" | "admitted" | "failed" | "skipped" | "missed"
  delivery?: "none" | "confirmed" | "partial" | "uncertain" | undefined
  error: string | null
}

export type LocationPublicInfo = { directory: string; project: { id: string; directory: string; canonical: string } }

export type LocationPublicRef = { directory: string }

export type RouterUpstream = { id: string; slug?: string; name: string; category?: string; subscription?: boolean }

export type RouterHop = { slug: string; name: string }

export type ModelReasoningField = "reasoning" | "reasoning_content" | "reasoning_text" | (string & {})

export type ModelMaxTokensField = "max_completion_tokens" | "max_tokens"

export type ProviderCompaction = { type: "summary" } | { type: "native" }

export type ModelCapabilities = {
  tools: boolean
  temperature?: boolean
  reasoning?: boolean
  input: Array<string>
  output: Array<string>
}

export type ModelCatalogApi = {
  baseURL: string
  sdk?: { aisdk?: string; opencodeai?: string }
  capabilities: { [x: string]: JsonValue }
  compatibility?: { [x: string]: JsonValue }
}

export type MoneyUSDPerMillionTokens = number

export type ModelStatus = "alpha" | "beta" | "deprecated" | "active"

export type RouterKeyRole = "standard" | "admin"

export type ProviderCatalog = {
  status: "loading" | "ready" | "stale" | "error"
  updatedAt?: number
  message?: string
  httpStatus?: number
  code?: string
  requestID?: string
}

export type ProviderTransport = "http" | "websocket"

export type IntegrationCommandMethod = { id: string; type: "command"; label: string; command: Array<string> }

export type IntegrationEnvMethod = { type: "env"; names: Array<string> }

export type ConnectionCredentialInfo = {
  type: "credential"
  id: string
  label: string
  method: "key" | "oauth" | "external"
}

export type AgentColor = string

export type CreatorComponentPreview = { html: string; revision: string; version: number }

export type CreatorComponentInfo = {
  id: string
  name: string
  description?: string
  sessionID: string
  designID: string
  revision: string
  enabled: boolean
  version: number
  created: number | "Infinity" | "-Infinity" | "NaN"
  updated: number | "Infinity" | "-Infinity" | "NaN"
}

export type PluginSource =
  | { type: "builtin" }
  | { type: "package"; target: string; version?: string; outdated?: true; updating?: true }
  | { type: "local"; path: string }
  | { type: "sdk" }

export type PluginFeatures = { server?: true; tui?: true; rpc?: true }

export type PluginState = { status: "active" } | { status: "failed"; error: string; ref?: string }

export type CostAssessmentCoverage = { reported: number; estimated: number; unknown: number; legacy: number }

export type SessionStatsToolTotals = { calls: number; succeeded: number; failed: number; unfinished: number }

export type SessionStatsToolUsage = {
  name: string
  calls: number
  succeeded: number
  failed: number
  unfinished: number
  durationP50?: number
}

export type SessionStatsActivity = { date: string; steps: number }

export type UsageMirrorBackfill = { sidecar: string; mirrored: number; skipped: number }

export type SessionImportSource = "opencode" | "claude-code" | "pi" | "omp" | "codex"

export type SessionMessageAgentSelected = {
  id: string
  metadata?: { [x: string]: JsonValue }
  time: { created: number }
  type: "agent-switched"
  agent: string
  previous?: string
}

export type PromptBase64 = string

export type PromptFileSource = { type: "inline" } | { type: "uri"; uri: string }

export type PromptMention = { start: number; end: number; text: string }

export type SessionMessageSynthetic = {
  id: string
  metadata?: { [x: string]: JsonValue }
  time: { created: number }
  text: string
  description?: string
  type: "synthetic"
}

export type SessionMessageSystem = {
  id: string
  metadata?: { [x: string]: JsonValue }
  time: { created: number }
  type: "system"
  text: string
  description?: string
}

export type SessionMessageSkill = {
  id: string
  metadata?: { [x: string]: JsonValue }
  time: { created: number }
  type: "skill"
  skill: string
  name: string
  text: string
}

export type SessionMessageShell = {
  id: string
  metadata?: { [x: string]: JsonValue }
  time: { created: number; completed?: number }
  type: "shell"
  shellID: string
  command: string
  status: "running" | "exited" | "timeout" | "killed"
  exit?: number | "Infinity" | "-Infinity" | "NaN"
  output?: { output: string; cursor: number; size: number; truncated: boolean }
}

export type SessionMessageProviderState = { [x: string]: JsonValue }

export type SessionMessageToolStateStreaming = { status: "streaming"; input: string }

export type SessionMessageToolStateRunning = {
  status: "running"
  input: { [x: string]: JsonValue }
  metadata: { [x: string]: JsonValue }
}

export type ToolTextContent = { type: "text"; text: string }

export type ToolFileContent = { type: "file"; uri: string; mime: string; name?: string | null }

export type SessionStructuredError = {
  type: string
  message: string
  status?: number
  response?: { body: string }
  provider?: string
  model?: string
  url?: string
}

export type CostAssessmentInfo = {
  status: "reported" | "estimated" | "unknown"
  reason?: string
  catalogDigest?: string
}

export type SessionMessageCompactionRunning = {
  type: "compaction"
  id: string
  metadata?: { [x: string]: JsonValue }
  time: { created: number }
  status: "running"
  reason: "auto" | "manual"
  summary: string
  recent: string
}

export type SessionProviderContextProvenance = {
  connection?: string
  providerID: string
  provider: string
  modelID: string
  route: string
  protocol: string
  endpoint: string
}

export type SessionWait = { id: string; kind: "mcp" | "model"; started: number; target?: string }

export type SessionObservationInfo = {
  sessionID: string
  messageID: string
  directory: string
  admission: "missing" | "pending" | "delivered"
  execution: "idle" | "running" | "suspended"
  pending: boolean
  outcome?: "succeeded" | "failed" | "interrupted"
  waiting: boolean | null
}

export type MonitorFileProbe = {
  type: "file"
  path: string
  state: "exists" | "missing" | "changed"
  min_size?: number | undefined
}

export type MonitorProbeResult = {
  matched: boolean
  status?: number | undefined
  value?: string | undefined
  redirect?: string | undefined
  truncated?: boolean | undefined
  exists?: boolean | undefined
  size?: number | undefined
  mtime?: number | undefined
  pids?: Array<number> | undefined
  error?: string | undefined
}

export type MonitorProcess = { pid: number; started: string }

export type ExecutionGraphSessionNode = {
  id: string
  sessionID: string
  status: "pending" | "running" | "waiting" | "suspended" | "idle" | "succeeded" | "failed" | "cancelled"
  kind: "session"
  title?: string
  agent?: string
  started: number
  updated: number
  completed?: number
}

export type ExecutionGraphJobNode = {
  id: string
  sessionID: string
  status: "pending" | "running" | "waiting" | "suspended" | "idle" | "succeeded" | "failed" | "cancelled"
  kind: "job"
  jobID: string
  jobType: string
  title?: string
  started: number
  completed?: number
}

export type ExecutionGraphShellNode = {
  id: string
  sessionID: string
  status: "pending" | "running" | "waiting" | "suspended" | "idle" | "succeeded" | "failed" | "cancelled"
  kind: "shell"
  shellID: string
  started: number
  completed?: number
  exit?: number
}

export type ExecutionGraphTerminalNode = {
  id: string
  sessionID: string
  status: "pending" | "running" | "waiting" | "suspended" | "idle" | "succeeded" | "failed" | "cancelled"
  kind: "terminal"
  ptyID: string
  title: string
  pid: number
}

export type ExecutionGraphEdge = {
  from: string
  to: string
  relation: "delegates" | "starts" | "executes" | "runs" | "owns"
}

export type TodoExternalInputs = { requestIDs: Array<string>; command: string }

export type TodoSource = {
  type: "request" | "plan"
  id: string
  quote: string
  created: number
  key?: string
  paraphrase?: string
}

export type TodoEvidence = {
  callID: string
  messageID: string
  explanation: string
  tool: string
  hash: string
  observed: number
}

export type TodoIntegrationSource = {
  taskID: string
  taskRevision: number
  fingerprint: string
  sessionID: string
  promptID: string
  sessionDirectory: string
  directory: string
  head: string
}

export type TodoIntegrationApplication = {
  requestID: string
  taskRevision: number
  fingerprint: string
  target: string
  targetHead: string
  head: string
  tree: string
  started: number
  completed?: number
  state: "pending" | "applied"
}

export type TodoGraphNode = {
  id?: string
  revision?: number
  dependencies: Array<string>
  waitingFor: Array<string>
  ready: boolean
}

export type SubagentReviewDecision = "verified" | "inconclusive" | "needs_revision" | "unverified"

export type TaskContextInfo = {
  version: string
  goal: {
    id: string
    objective: string
    criteria: Array<string>
    gates: Array<string>
    stopAfter: "design" | "plan" | "build"
    executePlan: boolean
  }
}

export type TodoConvergence = {
  required: Array<string>
  accepted: Array<string>
  waitingFor: Array<string>
  ready: boolean
}

export type SubagentReviewCompletion = {
  promptID: string
  status: "completed" | "error" | "cancelled"
  at: number
  error?: string
}

export type TodoExternalReport = {
  requestID: string
  status: "pending" | "completed" | "failed" | "interrupted" | "empty"
  cancelledAt?: number
  driver?: "codex" | "claude"
  childID?: string
  messageID?: string
  excerpt?: string
}

export type WorktreeIntegrationCandidate = {
  projectID: string
  target: string
  targetHead: string
  sources: Array<{ directory: string; head: string }>
  status: "ready" | "conflicted"
  head?: string
  tree?: string
  steps: Array<{
    directory: string
    head: string
    status: "included" | "fast_forward" | "merged" | "conflicted"
    conflicts: Array<string>
  }>
  diff: string
  truncated: boolean
}

export type SessionGoalEvidence = { path: string; hash: string; bytes: number }

export type SessionBudgetLimits = { maxCostUsd?: number; maxTokens?: number }

export type SessionBudgetTotals = { cost: number; tokens: number; unpriced: number }

export type SessionGoalCommandAction = "set" | "pause" | "resume" | "drop" | "budget" | "status"

export type CostAssessmentSummary = { status: "empty" | "reported" | "estimated" | "unknown" | "legacy" }

export type DesignFeedEvent =
  | {
      seq: number
      at: number
      type: "state"
      state: "working" | "idle"
      outcome?: "failed" | "interrupted"
      message?: string
    }
  | {
      seq: number
      at: number
      type: "wait"
      wait: "compaction" | "retry" | "permission"
      active: boolean
      until?: number
      attempt?: number
      message?: string
    }
  | {
      seq: number
      at: number
      type: "user"
      id: string
      text: string
      notes: number
      pending?: boolean
      cancelled?: boolean
    }
  | { seq: number; at: number; type: "reply"; id: string; text: string }
  | {
      seq: number
      at: number
      type: "tool"
      id: string
      tool: string
      status: "running" | "done" | "failed"
      summary: string
    }
  | { seq: number; at: number; type: "published"; design: string; revision: string; name: string; ordinal?: number }
  | { seq: number; at: number; type: "agent"; agent: string }
  | {
      seq: number
      at: number
      type: "verified"
      design: string
      revision: string
      round: number
      job: string
      notes: Array<{
        feedback: string
        index: number
        label: string
        verdict: "pass" | "warn" | "fail"
        reason: string
      }>
    }

export type DesignParamField =
  | { id: string; name: string; type: "text"; default: string }
  | { id: string; name: string; type: "boolean"; default: boolean }
  | { id: string; name: string; type: "number"; default: number; min?: number; max?: number }
  | { id: string; name: string; type: "select"; default: string; options: Array<string> }

export type DesignParamValues = { [x: string]: { [x: string]: string | number | boolean } }

export type DesignArtboard = { width: number; height: number }

export type DesignBrief = {
  objective: string
  audience: string
  content: string
  constraints: string
  references: Array<string>
}

export type DesignDecision = { id: string; text: string; revision?: string; feedback?: string }

export type DesignDeviceState = {
  battery?: { level: number | "Infinity" | "-Infinity" | "NaN"; charging: boolean }
  network?: "online" | "slow" | "offline"
  location?: {
    latitude: number | "Infinity" | "-Infinity" | "NaN"
    longitude: number | "Infinity" | "-Infinity" | "NaN"
    accuracy?: number | "Infinity" | "-Infinity" | "NaN"
  }
  orientation?: {
    alpha: number | "Infinity" | "-Infinity" | "NaN"
    beta: number | "Infinity" | "-Infinity" | "NaN"
    gamma: number | "Infinity" | "-Infinity" | "NaN"
  }
  clock?: string
}

export type DesignTarget = { path: string; role: string }

export type DesignSystemDescription = string | { [x: string]: JsonValue }

export type DesignSystem = {
  paths: Array<string>
  css: Array<string>
  tailwind: boolean
  framework?: "react" | "solid"
  aliases?: { [x: string]: string }
}

export type DesignComponent = { root: string; file: string; name: string; props?: string }

export type DesignLive = {
  microphone?: boolean
  camera?: boolean
  location?: boolean
  systemOne?: boolean
  transcription?: boolean
  origins?: Array<string>
}

export type DesignRound = {
  number: number
  opened: number | "Infinity" | "-Infinity" | "NaN"
  revision: string
  feedback: Array<string>
  published?: string
}

export type DesignNoteAddressed = { summary: string; at: number | "Infinity" | "-Infinity" | "NaN" }

export type DesignNoteEvidence = { job: string; revision?: string; capture?: string; findings?: Array<string> }

export type DesignRender = {
  revision: string
  format: "html" | "gif" | "audit" | "compare" | "verify" | "pdf" | "png" | "analysis"
  variant?: string
  round?: number
  implementation?: string
  candidate?: string
  asset?: string
  duration?: number | "Infinity" | "-Infinity" | "NaN"
  fps?: number
  size?: number
  repeat?: number
  background?: string
  transparent?: boolean
  visual?: boolean
}

export type DesignAuditCheck = {
  rule: string
  severity: "error" | "review" | "info"
  selector: string
  evidence: string
  fix: string
  width: number | "Infinity" | "-Infinity" | "NaN"
  variant?: string
  scenario?: string
  screen?: string
  key?: string
  judged?: "confirmed" | "rejected" | "unconfirmed"
}

export type DesignAuditCapture = {
  file: string
  width: number | "Infinity" | "-Infinity" | "NaN"
  variant?: string
  scenario?: string
  screen?: string
  fullPage: boolean
}

export type DesignAuditSignature = {
  variant?: string
  width: number | "Infinity" | "-Infinity" | "NaN"
  signature: string
}

export type DesignAuditReuse = {
  imported: Array<string>
  redeclared: Array<string>
  files: Array<string>
  ratio?: number | "Infinity" | "-Infinity" | "NaN"
}

export type DesignAssessment = {
  revision: string
  variant?: string
  basis: "rendered-dom" | "rendered-images"
  status: "completed" | "unavailable"
  evaluation?: string
  model?: string
  duration?: number
  usage?: { input_tokens: number; output_tokens: number; cost?: number; unpriced?: number }
  judgments: Array<{ id: string; label: string; value: string; followUp: string }>
  evidence: Array<{ width: number; height: number; screen?: string; content: string; capture?: string }>
  limitations: Array<string>
}

export type DesignVerifyDelta = {
  changed: boolean
  pixels?: number | "Infinity" | "-Infinity" | "NaN"
  text: boolean
  markup: boolean
  moved: boolean
  resized: boolean
  added?: boolean
  known?: boolean
  textBefore?: string
  textAfter?: string
}

export type DesignVariantOperation = {
  kind: "delete" | "rename" | "reorder" | "merge" | "split"
  variants: Array<string>
  labels?: Array<string>
  name?: string
  order?: Array<string>
  text?: string
}

export type DesignVariant = { id: string; name: string }

export type DesignAsset = {
  id: string
  designID: string
  name: string
  mime: string
  bytes: number
  hash: string
  source: string
  parent: string | null
  created: number
}

export type SessionInboxDelivery = "steer" | "queue"

export type SessionInboxSyntheticPayload = { text: string; description?: string; metadata?: { [x: string]: JsonValue } }

export type SessionInboxCompactionPayload = { focus?: string }

export type InstructionEntryKey = string

export type SessionGenerateResponse = { data: { text: string } }

export type SessionInboxSyntheticPayload1 = { text: string; description?: string; metadata?: { [x: string]: any } }

export type ShellInfo = {
  id: string
  status: "running" | "exited" | "timeout" | "killed"
  command: string
  cwd: string
  shell: string
  file: string
  pid?: number
  exit?: number
  signal?: string
  metadata: { [x: string]: any }
  time: { started: number; completed?: number }
}

export type SessionMessageProviderState1 = { [x: string]: any }

export type ToolFileContent1 = { type: "file"; uri: string; mime: string; name?: string | undefined }

export type SessionMessageToolStateRunning1 = {
  status: "running"
  input: { [x: string]: any }
  metadata: { [x: string]: JsonValue }
}

export type EventLogSynced = { type: "log.synced"; aggregateID: string; seq?: number }

export type SessionInterruptResponse = { interrupted: boolean }

export type FormValue = string | number | "Infinity" | "-Infinity" | "NaN" | boolean | Array<string>

export type ConnectionCheckRequest = {
  url: string
  method: string
  status?: number | undefined
  durationMs: number
  bytes: number
  models?: number | undefined
  failure?: "timeout" | "network" | "body" | undefined
}

export type ProviderRemovalResult = {
  providerID: string
  dryRun: boolean
  removed: { credentials: number; config: boolean; references: Array<string>; learnedLimits: number; hidden: boolean }
  configPath: string
  referencingFiles: Array<string>
  envVariables: Array<string>
}

export type IntegrationAttempt = {
  attemptID: string
  url: string
  instructions: string
  mode: "auto" | "code"
  time: { created: number; expires: number }
}

export type IntegrationAttemptStatus =
  | { status: "pending"; time: { created: number; expires: number } }
  | { status: "complete"; time: { created: number; expires: number } }
  | { status: "failed"; message: string; time: { created: number; expires: number } }
  | { status: "expired"; time: { created: number; expires: number } }

export type IntegrationCommandAttempt = { attemptID: string; time: { created: number; expires: number } }

export type IntegrationCommandAttemptStatus =
  | {
      status: "pending"
      message?: string
      time: { created: number | "Infinity" | "-Infinity" | "NaN"; expires: number | "Infinity" | "-Infinity" | "NaN" }
    }
  | {
      status: "complete"
      time: { created: number | "Infinity" | "-Infinity" | "NaN"; expires: number | "Infinity" | "-Infinity" | "NaN" }
    }
  | {
      status: "failed"
      message: string
      time: { created: number | "Infinity" | "-Infinity" | "NaN"; expires: number | "Infinity" | "-Infinity" | "NaN" }
    }
  | {
      status: "expired"
      time: { created: number | "Infinity" | "-Infinity" | "NaN"; expires: number | "Infinity" | "-Infinity" | "NaN" }
    }

export type McpStatusConnected = { status: "connected" }

export type McpStatusPending = { status: "pending" }

export type McpStatusDisabled = { status: "disabled" }

export type McpStatusFailed = { status: "failed"; error: string }

export type McpStatusNeedsAuth = { status: "needs_auth"; error: string }

export type McpTool = { server: string; name: string; description?: string }

export type McpResource = { server: string; name: string; uri: string; description?: string; mimeType?: string }

export type McpResourceTemplate = {
  server: string
  name: string
  uriTemplate: string
  description?: string
  mimeType?: string
}

export type CredentialOAuth = {
  type: "oauth"
  methodID: string
  refresh: string
  access: string
  expires: number
  metadata?: { [x: string]: JsonValue }
}

export type CredentialExternal = { type: "external"; methodID: string; metadata?: { [x: string]: JsonValue } }

export type ProjectVcs = string

export type ProjectIcon = { url?: string; override?: string; color?: string }

export type ProjectCommands = { start?: string }

export type ProjectTime = { created: number; updated: number; active: number; archived?: number }

export type PermissionSavedInfo = {
  id: string
  projectID: string
  action: string
  resource: string
  time: { created: number; updated: number }
}

export type FileSystemEntry = { path: string; type: "file" | "directory" }

export type FileSystemEditorResults = {
  status: "ready" | "unavailable" | "no-server"
  items: Array<{ path: string; line: number; label: string }>
  truncated: boolean
}

export type FileSystemEditorNavigation = {
  status: "ready" | "no-server" | "unavailable" | "unsupported"
  items: Array<{ path: string; line: number; character: number; label: string }>
  hover: string
  edits: Array<{ path: string; original: string; text: string; count: number }>
  truncated: boolean
}

export type FileSystemEditorDiagnostics = {
  status: "ready" | "unavailable" | "no-server"
  items: Array<{ line: number; severity: "error" | "warning" | "info"; message: string }>
  truncated: boolean
}

export type FileSystemReviewResult = { status: "saved" | "conflict" | "unavailable" }

export type FileSystemWrite = { path: string }

export type CommandInfo = { name: string; description?: string }

export type SkillInfo = {
  id: string
  name: string
  description?: string
  autoinvoke?: boolean
  path: string
  content: string
}

export type RpcOutput = { output?: any }

export type PermissionReply = "once" | "always" | "reject"

export type Pty = {
  id: string
  title: string
  command: string
  args: Array<string>
  cwd: string
  status: "running" | "exited"
  pid: number
  exitCode?: number
}

export type PersistentPtyInfo = {
  id: string
  title: string
  command: string
  args: Array<string>
  cwd: string
  status: "running" | "exited"
  pid: number
  exitCode?: number
  sessionID: string
  foregroundProcess: string | null
  size: { cols: number; rows: number }
  output: { head: number; tail: number }
}

export type FormMetadata1 = { [x: string]: any }

export type FormWhen1 = { key: string; op: "eq" | "neq"; value: string | number | boolean }

export type FormValue1 = string | number | boolean | Array<string>

export type SessionStatus =
  | { type: "idle" }
  | {
      type: "retry"
      attempt: number
      message: string
      action?: { reason: string; provider: string; title: string; message: string; label: string; link?: string }
      next: number
    }
  | { type: "busy" }

export type PtyTicketConnectToken = { ticket: string; expires_in: number }

export type PersistentPtyReadResult = {
  ptyID: string
  title: string
  cwd: string
  foregroundProcess: string | null
  screen: { text: string; cols: number; rows: number; cursor: { x: number; y: number } }
}

export type PersistentPtyHandoff = { directory: string; instanceID: string; ticket: string; expiresAt: number }

export type ShellInfo1 = {
  id: string
  status: "running" | "exited" | "timeout" | "killed"
  command: string
  cwd: string
  shell: string
  file: string
  pid?: number
  exit?: number
  signal?: string
  metadata: { [x: string]: JsonValue }
  time: { started: number; completed?: number }
}

export type ReferenceLocalSource = { type: "local"; path: string }

export type ReferenceGitSource = { type: "git"; repository: string; branch?: string }

export type WorktreeDirectory = { directory: string; strategy?: string }

export type WorktreeInfo = { directory: string }

export type VcsBranch = { current?: string; default?: string }

export type VcsBase = { name: string; ref: string; source: "reflog" | "default" }

export type VcsFileStatus = {
  file: string
  additions: number
  deletions: number
  status: "added" | "deleted" | "modified"
}

export type VcsBranchList = Array<string>

export type FileSystemSubmatch = { text: string; start: number; end: number }

export type WebSearchProvider = { id: string; name: string }

export type WebSearchResult = { url: string; title?: string; content?: string; time: { published?: number } }

export type HookMatcher = {
  matcher?: string
  hooks: Array<
    | { timeout?: number; statusMessage?: string; type: "command"; command: string; async?: boolean }
    | { timeout?: number; statusMessage?: string; type: "http"; url: string; headers?: { [x: string]: string } }
    | {
        timeout?: number
        statusMessage?: string
        type: "mcp_tool"
        server: string
        tool: string
        arguments?: { [x: string]: JsonValue }
      }
    | { timeout?: number; statusMessage?: string; type: "prompt"; prompt: string; model?: string }
    | { timeout?: number; statusMessage?: string; type: "agent"; prompt: string; agent?: string; model?: string }
  >
}

export type McpMedia = {
  [x: string]: { operations: Array<"generate" | "edit" | "reference">; formats: Array<string>; transparency: boolean }
}

export type McpProtocol = "legacy" | "auto" | "2026-07-28"

export type ConfigCompactionPercent = string

export type ConfigWorktree = {
  directory?: string | null
  auto?: boolean | null
  location?: "repo" | "tmp" | null
  tmpdir?: string | null
}

export type ConfigDatabase = { url: string }

export type ConfigSessionBudget = { max_cost_usd?: number; max_tokens?: number }

export type ConfigModels = { sources?: Array<string> }

export type ConfigShellOption = { path: string; name: string; acceptable: boolean }

export type VoiceSavedConnection = { id: string; label: string; integrationID: string }

export type VoiceRealtimeAccess = { token: string; url: string; language?: string }

export type HookTrust = { trusted: boolean; fingerprint: string }

export type HookDefinition = {
  id: string
  event:
    | "SessionStart"
    | "UserPromptSubmit"
    | "PreToolUse"
    | "PermissionRequest"
    | "PostToolUse"
    | "PostToolUseFailure"
    | "Notification"
    | "SubagentStart"
    | "SubagentStop"
    | "Stop"
    | "PreCompact"
    | "InstructionsLoaded"
    | "ConfigChange"
    | "WorktreeCreate"
    | "WorktreeRemove"
    | "MessageDisplay"
    | "Setup"
    | "PermissionDenied"
    | "TaskCreated"
    | "TaskCompleted"
    | "TeammateIdle"
    | "DirectoryAdded"
    | "SessionEnd"
    | "Elicitation"
    | "ElicitationResult"
  matcher?: string
  handler:
    | { timeout?: number; statusMessage?: string; type: "command"; command: string; async?: boolean }
    | { timeout?: number; statusMessage?: string; type: "http"; url: string; headers?: { [x: string]: string } }
    | {
        timeout?: number
        statusMessage?: string
        type: "mcp_tool"
        server: string
        tool: string
        arguments?: { [x: string]: JsonValue }
      }
    | { timeout?: number; statusMessage?: string; type: "prompt"; prompt: string; model?: string }
    | { timeout?: number; statusMessage?: string; type: "agent"; prompt: string; agent?: string; model?: string }
  source: string
  support: "active" | "unsupported" | "untrusted"
  reason?: string
}

export type HookImportResult = { imported: number; target: string; restart_required: boolean }

export type LSPStatus = { id: string; root: string; status: "connected" | "error"; error?: string | undefined }

export type LSPDiagnostic = {
  range: { start: { line: number; character: number }; end: { line: number; character: number } }
  message: string
  severity?: number | undefined
  code?: string | number | undefined
  codeDescription?: { href: string } | undefined
  source?: string | undefined
  tags?: Array<number> | undefined
  relatedInformation?:
    | Array<{
        location: {
          uri: string
          range: { start: { line: number; character: number }; end: { line: number; character: number } }
        }
        message: string
      }>
    | undefined
  data?: any | undefined
}

export type FormatterStatus = { name: string; extensions: Array<string>; enabled: boolean }

export type IntelligenceCuration = {
  id: string
  sessionID: string
  subjectID: string
  policy: string
  created: number
  type: "curation"
  omitted: Array<{ messageID: string; hash: string; evaluationID: string }>
}

export type IntelligenceLearningCandidate = {
  id: string
  sessionID: string
  subjectID: string
  policy: string
  created: number
  type: "learning"
  status: "proposed" | "approved" | "rejected"
  evaluations: Array<string>
  proposal: string
  reason?: string
}

export type IntelligenceReasoning = "single" | "dual" | "observe"

export type IntelligenceDecisionEndpoint = "systemone" | "decisions"

export type IntelligenceAnswer =
  | { type: "noul"; noul: number }
  | { type: "choice"; choice: string; probabilities: { [x: string]: number }; confidence: number }
  | {
      type: "score"
      score: number
      legend: { [x: string]: JsonValue }
      probabilities: { [x: string]: number }
      confidence: number
    }

export type RouterKind = "red-router" | "9router" | "none"

export type RouterFeature =
  | "capabilities"
  | "systemone"
  | "combos"
  | "decision"
  | "hint"
  | "token-saver"
  | "session-affinity"
  | "served-model"
  | "cost"
  | "stream-usage-cost"
  | "catalog"
  | "reasoning"
  | "reasoning-auto"
  | "reasoning-applies"
  | "hint-signals"
  | "recommendations"

export type RouterRecommendation = {
  id: string
  name: string
  provider: { slug: string; name: string }
  reason: string
}

export type ConnectionCheckRequest1 = {
  url: string
  method: string
  status?: number | null
  durationMs: number | "Infinity" | "-Infinity" | "NaN"
  bytes: number
  models?: number | null
  failure?: "timeout" | "network" | "body" | null
}

export type WorkerName = string

export type WorkerPlanCheckout = { directory: string; patch?: string }

export type WorkerState =
  | "queued"
  | "dispatching"
  | "running"
  | "waiting"
  | "unknown"
  | "succeeded"
  | "failed"
  | "interrupted"

export type WorkerLeaseInfo = {
  directory: string
  owner: string
  sessionID: string
  messageID: string
  holder: string
  generation: number
  expiresAt: number
  remainingMs: number
}

export type WorkerQueueReason =
  | "offline"
  | "checkout-busy"
  | "lease-unsupported"
  | "lease-busy"
  | "resources-unavailable"
  | "resources-stale"
  | "cpu-unavailable"
  | "cpu-capacity"
  | "cpu-load-unavailable"
  | "cpu-load"
  | "memory-unavailable"
  | "memory-capacity"

export type WorkerRecoveryReason =
  | "unreachable"
  | "admission-missing"
  | "execution-idle"
  | "execution-suspended"
  | "placement-changed"
  | "lease-lost"

export type WorkerResources = { cpu: number; memoryBytes: number; maxCpuUtilization?: number }

export type HarnessDriver = "claude" | "codex" | "acp" | "antigravity"

export type HarnessDelegationResponse = { text: string; next?: string }

export type HarnessState =
  | "starting"
  | "ready"
  | "running"
  | "waiting"
  | "interrupted"
  | "failed"
  | "unknown"
  | "closed"

export type HarnessEffort = "low" | "medium" | "high" | "xhigh" | "max"

export type HarnessPermissionMode = "default" | "acceptEdits" | "plan" | "auto" | "bypassPermissions"

export type HarnessComputerUseBinding = { hostID: string; capabilityID: string; server?: string }

export type HarnessRunActivity = {
  runID: string
  parentRunID?: string
  parentSessionID?: string
  depth: number
  requests: number
  decision?: "permission" | "plan" | "question" | "unsupported"
  descendantDecision?: "permission" | "plan" | "question" | "unsupported"
  waitingOnTask?: boolean
  activeTasks: number
  activeDescendants: number
  working: boolean
}

export type HarnessComputerUseTicket = { ticket: string; hostID: string; expiresAt: number }

export type HarnessTool = {
  id: string
  name: string
  status: "running" | "succeeded" | "failed" | "stopped"
  output?: string
  diff?: string
  parent?: string
}

export type HarnessQuestion = { id: string; text: string; options: Array<string> }

export type HarnessTaskWait = {
  id: string
  state: "waiting" | "settled" | "timed_out" | "cancelled" | "unavailable"
  startedAt: number
  deadlineAt: number
  endedAt?: number
}

export type HarnessTodo = { id: string; content: string; status: "pending" | "in_progress" | "completed" }

export type AgentToolsID = "rift" | "browser-control" | "terminal-control" | "computer-use"

export type AgentToolsSettings = { enabled: boolean; command?: Array<string>; timeout?: number; copyAll?: boolean }

export type AgentToolsBrowserExtensionID = string

export type ExecutionCapabilityKind = "browser" | "desktop" | "terminal" | "workspace" | "other"

export type ExecutionCapabilitySource = "builtin" | "managed" | "custom" | "client-mcp" | "worker"

export type ExecutionCapabilityStatus = "unavailable" | "disabled" | "available" | "connecting" | "ready" | "degraded"

export type ExecutionCapabilityRisk = "observe" | "interactive" | "privileged"

export type ExecutionCapabilityTarget = {
  type: "server" | "client" | "worker"
  id: string
  name: string
  platform?: string
  arch?: string
}

export type ExecutionCapabilityProvider = { type: "plugin"; id: string; name?: string }

export type UsageReporterConfig = {
  enabled: boolean
  transport: "webhook" | "reddb"
  url: string
  queue: string
  secretConfigured: boolean
  instanceID: string
  since: number
}

export type UsageReporterRecord = {
  id: string
  version: 1
  type: "model.usage.recorded" | "session.summary.updated"
  instanceID: string
  sessionID: string
  nativeSessionID: string | null
  parentSessionID: string | null
  projectID: string | null
  workspaceID: string | null
  source: "native" | "claude" | "codex" | "acp" | "antigravity"
  stage: "s1" | "s2" | "auxiliary" | "external" | "session"
  scope: "step" | "evaluation" | "interaction" | "session"
  coverage: "own_session" | "main_loop" | "session_tree" | "native_session"
  operation: "generation" | "evaluation" | "compaction" | "title" | "summary"
  provider: string | null
  model: string | null
  messageID: string | null
  messageSequence: number | null
  revision: number | null
  usageRecords: number
  unknownUsageRecords: number
  unpricedRecords: number
  retryCount: number | null
  messages: { total: number | null; user: number | null; assistant: number | null }
  status: "succeeded" | "failed" | "cancelled" | "busy" | "idle" | "unknown"
  tokens: {
    input: number | null
    output: number | null
    reasoning: number | null
    cache: { read: number | null; write: number | null }
  } | null
  usageBasis: "recorded" | "reported" | "unknown"
  cost: number | null
  currency: "USD"
  pricingBasis: "recorded" | "reported" | "estimated" | "unknown"
  startedAt: number
  completedAt: number | null
  durationMs: number | null
  firstOutputMs: number | null
  streamDurationMs: number | null
  tools: { calls: number; succeeded: number; failed: number; unfinished: number; durationMs: number } | null
}

export type WorkerEnvironmentResponse = { status: number; body: string; contentType: string }

export type ProjectEnvironmentID = string

export type ProjectEnvironmentAction = "prepare" | "start" | "stop" | "recreate" | "validate" | "reconcile"

export type WorktreeArchive = { reference: string; head: string; createdAt: string }

export type WorktreeReview = {
  directory: string
  target: string
  branch: string | null
  head: string
  targetHead: string
  dirty: boolean
  targetDirty: boolean
  status: string
  diff: string
  truncated: boolean
  managed: boolean
}

export type ModelsDevCatalogRefresh = {
  outcome: "updated" | "unchanged" | "unavailable" | "disabled"
  catalog: ModelsDevCatalogStatus
}

export type ConnectionRef = { type: "credential"; id: string } | ConnectionEnvInfo

export type ModelCatalogRate = {
  modality: string
  direction: "input" | "output" | "search"
  currency: "USD"
  unit: string
  per: number
  price: MoneyUSD
  details: { [x: string]: JsonValue }
}

export type SessionInboxMovePayload1 = { location: LocationRef; projectID: string; subpath?: string }

export type PermissionRule = { action: string; resource: string; effect: PermissionEffect }

export type SessionRevert = { messageID: string; partID?: string; snapshot?: string; files?: Array<FileDiffInfo> }

export type PermissionRequest = {
  id: string
  created?: number
  sessionID: string
  action: string
  resources: Array<string>
  save?: Array<string>
  metadata?: { [x: string]: JsonValue }
  source?: PermissionSource
  message?: string
}

export type FormNumberField = {
  key: string
  title?: string
  description?: string
  required?: boolean
  hidden?: boolean
  when?: Array<FormWhen>
  type: "number"
  minimum?: number | "Infinity" | "-Infinity" | "NaN"
  maximum?: number | "Infinity" | "-Infinity" | "NaN"
  default?: number | "Infinity" | "-Infinity" | "NaN"
}

export type FormIntegerField = {
  key: string
  title?: string
  description?: string
  required?: boolean
  hidden?: boolean
  when?: Array<FormWhen>
  type: "integer"
  minimum?: number | "Infinity" | "-Infinity" | "NaN"
  maximum?: number | "Infinity" | "-Infinity" | "NaN"
  default?: number | "Infinity" | "-Infinity" | "NaN"
}

export type FormBooleanField = {
  key: string
  title?: string
  description?: string
  required?: boolean
  hidden?: boolean
  when?: Array<FormWhen>
  type: "boolean"
  default?: boolean
}

export type FormStringField = {
  key: string
  title?: string
  description?: string
  required?: boolean
  hidden?: boolean
  when?: Array<FormWhen>
  type: "string"
  format?: "email" | "uri" | "date" | "date-time"
  minLength?: number
  maxLength?: number
  pattern?: string
  placeholder?: string
  default?: string
  options?: Array<FormOption>
  custom?: boolean
}

export type FormMultiselectField = {
  key: string
  title?: string
  description?: string
  required?: boolean
  hidden?: boolean
  when?: Array<FormWhen>
  type: "multiselect"
  options: Array<FormOption>
  minItems?: number
  maxItems?: number
  custom?: boolean
  default?: Array<string>
}

export type ServerCapabilitiesInfo = {
  protocol?: number
  features?: CapabilityFeatures
  sessionObservation?: boolean
  workerLease?: boolean
}

export type HarnessCapabilities = {
  protocol?: number
  features?: CapabilityFeatures
  steer: boolean
  resume: boolean
  interrupt: boolean
}

export type SystemInfo = {
  version: string
  runtime: string
  platform: string
  pid: number
  started: number
  memory: number
  processMemory?: { heapUsed: number; heapTotal: number; external: number; arrayBuffers: number }
  activity?: {
    cachedLocations: number
    activeExecutions: number
    eventFeed?: {
      subscribers: number
      queuedBytes: number
      peakQueuedBytes: number
      frames: number
      encodedBytes: number
      largestFrameBytes: number
      frameBytesP50: number
      frameBytesP95: number
      frameBytesP99: number
      overflows: number
      acknowledgements?: number
      replayedFrames?: number
      replayMisses?: number
      retainedFrames?: number
      retainedBytes?: number
      cursor?: number
      oldestCursor?: number
      acknowledgedClients?: number
      maxAcknowledgementLag?: number
    }
  }
  urls: Array<string>
  paths: { config: string; data: string; state: string; cache: string; log: string; tmp: string }
  database:
    | { kind: "local"; path: string; size?: number; wal?: number }
    | { kind: "remote"; protocol: string; host: string }
    | { kind: "memory" }
  counts?: { sessions: number; messages: number }
  clients?: ClientPresenceSnapshot
}

export type AutomationCondition = {
  probe:
    | {
        type: "http"
        url: string
        method?: "GET" | "HEAD" | undefined
        expect_status?: number | Array<number> | undefined
        json_path?: string | undefined
        equals?: string | number | boolean | undefined
        contains?: string | undefined
      }
    | MonitorProcessProbe
  when: "matches" | "not_matches"
  mode?: "on_match" | "on_change" | undefined
}

export type SessionMessageLocationSwitched = {
  id: string
  metadata?: { [x: string]: JsonValue }
  time: { created: number }
  type: "location-switched"
  projectID?: string
  subpath?: string
  location: LocationPublicRef
  previous?: { location: LocationPublicRef; projectID?: string; subpath?: string } | null
}

export type SessionInboxMovePayload = { projectID: string; subpath?: string; location: LocationPublicRef }

export type V2EventRpc = {
  id: string
  created: number
  metadata?: { [x: string]: any } | undefined
  type: `${"rpc."}${string}`
  location: LocationPublicRef
  data: { [x: string]: any }
}

export type V2EventServerConnected = {
  id: string
  metadata?: { [x: string]: any } | undefined
  location?: LocationPublicRef | undefined
  type: "server.connected"
  data: { stream?: { epoch: string; cursor: number; replayed: number; reset: boolean } | undefined }
}

export type RouterOffer = {
  id: string
  pinID?: string
  provider: RouterUpstream
  via: Array<RouterHop>
  available: boolean
  price?: { input?: number; output?: number }
  free: boolean
}

export type ModelCompatibility = {
  reasoningField?: ModelReasoningField
  requireReasoning?: boolean
  maxTokensField?: ModelMaxTokensField
  requireFinishReason?: boolean
  requireAssistantAfterTool?: boolean
  supportsPromptCacheKey?: boolean
  supportsEffortUpdates?: boolean
  forcedToolChoice?: boolean
}

export type ModelSettings = { compaction?: ProviderCompaction } & { [x: string]: any }

export type ConfigModelSettings = { compaction?: ProviderCompaction } & { [x: string]: JsonValue | null }

export type ModelCost = {
  tier?: { type: "context"; size: number }
  input: MoneyUSDPerMillionTokens
  output: MoneyUSDPerMillionTokens
  cache: { read: MoneyUSDPerMillionTokens; write: MoneyUSDPerMillionTokens }
}

export type RouterConnection = {
  kind: "red-router" | "9router"
  instanceID?: string
  version?: string
  role?: RouterKeyRole
  mcp?: string
}

export type ProviderSettings = {
  timeout?: number | false
  headerTimeout?: number | false
  chunkTimeout?: number | false
  compaction?: ProviderCompaction
  transport?: ProviderTransport
} & { [x: string]: any }

export type ConfigProviderSettings = {
  timeout?: number | false
  headerTimeout?: number | false
  chunkTimeout?: number | false
  compaction?: ProviderCompaction
  transport?: ProviderTransport
} & { [x: string]: JsonValue | null }

export type ConnectionInfo = ConnectionCredentialInfo | ConnectionEnvInfo

export type PluginInfo = { id?: string; source: PluginSource; features: PluginFeatures; state: PluginState }

export type SessionStatsTools =
  | { mode: "none" }
  | { mode: "summary"; totals: SessionStatsToolTotals }
  | { mode: "detail"; totals: SessionStatsToolTotals; usage: Array<SessionStatsToolUsage> }

export type SessionImportSourceInfo = {
  source: SessionImportSource
  name: string
  available: boolean
  path?: string
  sessions: number
  warning?: string
}

export type SessionImportSummary = {
  source: SessionImportSource
  ref: string
  title: string
  directory: string
  messages: number
  estimated?: boolean
  subagents: number
  model?: string
  time: { created: number; updated: number }
}

export type PromptFileAttachment = {
  data: PromptBase64
  mime: string
  source: PromptFileSource
  name?: string
  description?: string
  mention?: PromptMention
}

export type PromptAgentAttachment = { name: string; mention?: PromptMention }

export type PromptSkillAttachment = { id: string; name: string; text?: string; mention?: PromptMention }

export type SessionMessageAssistantText = { type: "text"; text: string; state?: SessionMessageProviderState }

export type SessionMessageAssistantReasoning = {
  type: "reasoning"
  text: string
  state?: SessionMessageProviderState
  time?: { created: number; completed?: number }
}

export type ToolContent = ToolTextContent | ToolFileContent

export type SessionMessageAssistantRetry = { attempt: number; at: number; error: SessionStructuredError }

export type SessionMessageCompactionFailed = {
  type: "compaction"
  id: string
  metadata?: { [x: string]: JsonValue }
  time: { created: number }
  status: "failed"
  reason: "auto" | "manual"
  error: SessionStructuredError
  cost?: MoneyUSD
  tokens?: TokenUsageInfo
}

export type SessionMessageIdle = {
  id: string
  metadata?: { [x: string]: JsonValue }
  time: { created: number }
  type: "idle"
  outcome: "succeeded" | "failed" | "interrupted"
  error?: SessionStructuredError
}

export type SessionProviderContext = { version: 1; provenance: SessionProviderContextProvenance; messages: JsonValue }

export type SessionActive = { type: "running"; waits?: Array<SessionWait> | null }

export type MonitorEvidence = {
  exit: number | null
  output: string
  truncated: boolean
  timedOut?: boolean | undefined
  outputPath?: string | undefined
  probe?: MonitorProbeResult | undefined
  matched?: string | undefined
  error?: string | undefined
}

export type ExecutionGraphNode =
  | ExecutionGraphSessionNode
  | ExecutionGraphJobNode
  | ExecutionGraphShellNode
  | ExecutionGraphTerminalNode

export type TodoIntegration = {
  fingerprint: string
  preparedAt: number
  target: string
  targetHead: string
  head: string
  tree: string
  sources: Array<TodoIntegrationSource>
}

export type SubagentReviewResult = {
  decision: SubagentReviewDecision
  issues: Array<string>
  repaired: boolean
  evaluationID?: string
  unavailable?: string
  at: number
}

export type TodoAssignment = {
  taskID: string
  sessionID: string
  directory: string
  revision: number
  current: boolean
  state: "running" | "settled"
  outcome?: "succeeded" | "failed" | "interrupted"
  review: SubagentReviewDecision
  context?: TaskContextInfo
}

export type SessionGoalInfo = {
  id: string
  sessionID: string
  revision: number
  objective: string
  criteria: Array<string>
  gates: Array<string>
  stopAfter: "design" | "plan" | "build"
  executePlan: boolean
  status: "active" | "waiting" | "paused" | "blocked" | "done"
  reason: string
  turns: { used: number; max: number }
  tokens: number
  reviews: number
  evidence: Array<SessionGoalEvidence>
  checks: Array<{ command: string; exitCode: number | "Infinity" | "-Infinity" | "NaN"; output: string; at: number }>
  budget?: SessionBudgetLimits
  spendStart?: SessionBudgetTotals
  created: number
  updated: number
}

export type SessionGoalCommandReading = {
  action?: SessionGoalCommandAction
  options: Array<SessionGoalCommandAction>
  confidence?: number
}

export type SessionBudgetView = {
  limits: SessionBudgetLimits
  override: SessionBudgetLimits
  spent: SessionBudgetTotals
  costAssessment?: CostAssessmentSummary
  exceeded: boolean
  unknown: boolean
  reason: string
}

export type DesignParamComponent = {
  id: string
  name: string
  selector: string
  variant?: string
  fields: Array<DesignParamField>
}

export type DesignParamPreset = { id: string; name: string; variant?: string; values: DesignParamValues }

export type DesignParamContext = {
  values: DesignParamValues
  preset?: string
  variant?: string
  component?: string
  screen?: string
}

export type DesignScenario = {
  params?: DesignParamValues
  device?: DesignDeviceState
  id: string
  name: string
  variant?: string
  screen?: string
  selector: string
  state: "loading" | "empty" | "error" | "populated" | "edge"
  actions: Array<{ selector: string; action: "click" | "fill" | "press"; value?: string }>
  notApplicable?: string
}

export type DesignAudit = {
  revision: string
  findings: Array<string>
  scenarios: Array<string>
  widths: Array<number | "Infinity" | "-Infinity" | "NaN">
  checks?: Array<DesignAuditCheck>
  captures?: Array<DesignAuditCapture>
  signatures?: Array<DesignAuditSignature>
  reuse?: DesignAuditReuse
}

export type DesignVerifyNote = {
  feedback: string
  index: number
  label: string
  found: boolean
  blocking: boolean
  before?: string
  after?: string
  findings: Array<string>
  scenarios: Array<string>
  exercised?: Array<string>
  reason: string
  width?: number | "Infinity" | "-Infinity" | "NaN"
  platform?: "ios" | "android"
  delta?: DesignVerifyDelta
}

export type SessionInboxSynthetic = {
  id: string
  sessionID: string
  time: { created: number }
  type: "synthetic"
  payload: SessionInboxSyntheticPayload
  delivery: SessionInboxDelivery
}

export type SessionInboxCompaction = {
  id: string
  sessionID: string
  time: { created: number }
  type: "compaction"
  payload: SessionInboxCompactionPayload
  delivery: SessionInboxDelivery
}

export type InstructionEntryInfo = { key: InstructionEntryKey; value: JsonValue }

export type InstructionEntrySnapshot = Array<{ key: InstructionEntryKey; value: JsonValue; removed: boolean }>

export type SessionAgentSelected = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "session.agent.selected"
  durable: { aggregateID: string; seq: number; version: 1 }
  location?: LocationRef
  data: { sessionID: string; agent: string; previous?: string }
}

export type SessionMoved = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "session.moved"
  durable: { aggregateID: string; seq: number; version: 1 }
  location?: LocationRef
  data: { sessionID: string; location: LocationRef; projectID: string; subpath?: string }
}

export type SessionRenamed = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "session.renamed"
  durable: { aggregateID: string; seq: number; version: 1 }
  location?: LocationRef
  data: { sessionID: string; title: string }
}

export type SessionArchived = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "session.archived"
  durable: { aggregateID: string; seq: number; version: 1 }
  location?: LocationRef
  data: { sessionID: string; archived: boolean }
}

export type SessionViewed = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "session.viewed"
  durable: { aggregateID: string; seq: number; version: 1 }
  location?: LocationRef
  data: { sessionID: string; idle: number }
}

export type SessionDeleted = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "session.deleted"
  durable: { aggregateID: string; seq: number; version: 2 }
  location?: LocationRef
  data: { sessionID: string }
}

export type SessionInboxDelivered = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "session.inbox.delivered"
  durable: { aggregateID: string; seq: number; version: 1 }
  location?: LocationRef
  data: { sessionID: string; inboxID: string }
}

export type SessionInboxCancelled = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "session.inbox.cancelled"
  durable: { aggregateID: string; seq: number; version: 1 }
  location?: LocationRef
  data: { sessionID: string; inboxID: string }
}

export type SessionInboxDeliveryChanged = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "session.inbox.delivery.changed"
  durable: { aggregateID: string; seq: number; version: 1 }
  location?: LocationRef
  data: { sessionID: string; inboxID: string; delivery: SessionInboxDelivery }
}

export type SessionExecutionStarted = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "session.execution.started"
  durable: { aggregateID: string; seq: number; version: 1 }
  location?: LocationRef
  data: { sessionID: string }
}

export type SessionExecutionSucceeded = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "session.execution.succeeded"
  durable: { aggregateID: string; seq: number; version: 1 }
  location?: LocationRef
  data: { sessionID: string }
}

export type SessionExecutionFailed = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "session.execution.failed"
  durable: { aggregateID: string; seq: number; version: 1 }
  location?: LocationRef
  data: { sessionID: string; error: SessionStructuredError }
}

export type SessionExecutionInterrupted = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "session.execution.interrupted"
  durable: { aggregateID: string; seq: number; version: 1 }
  location?: LocationRef
  data: { sessionID: string; reason: "user" | "shutdown" | "superseded" | "inactivity" }
}

export type SessionSubagentUpdated = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "session.subagent.updated"
  durable: { aggregateID: string; seq: number; version: 1 }
  location?: LocationRef
  data: {
    sessionID: string
    parentID: string
    epoch: string
    sequence: number
    state: "working" | "waiting" | "blocked" | "completed" | "failed" | "interrupted"
    operation?: string
    since: number
  }
}

export type SessionInstructionsUpdated = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "session.instructions.updated"
  durable: { aggregateID: string; seq: number; version: 2 }
  location?: LocationRef
  data: { sessionID: string; delta: { [x: string]: string | "removed" }; text?: string }
}

export type SessionSynthetic = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "session.synthetic"
  durable: { aggregateID: string; seq: number; version: 1 }
  location?: LocationRef
  data: { sessionID: string; text: string; description?: string; metadata?: { [x: string]: any } }
}

export type SessionSkillActivated = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "session.skill.activated"
  durable: { aggregateID: string; seq: number; version: 1 }
  location?: LocationRef
  data: { sessionID: string; id: string; name: string; text: string }
}

export type SessionStepStreamed = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "session.step.streamed"
  durable: { aggregateID: string; seq: number; version: 1 }
  location?: LocationRef
  data: { sessionID: string; assistantMessageID: string }
}

export type SessionTextStarted = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "session.text.started"
  durable: { aggregateID: string; seq: number; version: 1 }
  location?: LocationRef
  data: { sessionID: string; assistantMessageID: string; ordinal: number }
}

export type SessionToolInputStarted = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "session.tool.input.started"
  durable: { aggregateID: string; seq: number; version: 1 }
  location?: LocationRef
  data: { sessionID: string; assistantMessageID: string; id: string; name: string }
}

export type SessionToolInputEnded = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "session.tool.input.ended"
  durable: { aggregateID: string; seq: number; version: 1 }
  location?: LocationRef
  data: { sessionID: string; assistantMessageID: string; id: string; text: string }
}

export type SessionRetryScheduled = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "session.retry.scheduled"
  durable: { aggregateID: string; seq: number; version: 1 }
  location?: LocationRef
  data: { sessionID: string; assistantMessageID: string; attempt: number; at: number; error: SessionStructuredError }
}

export type SessionCompactionStarted = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "session.compaction.started"
  durable: { aggregateID: string; seq: number; version: 1 }
  location?: LocationRef
  data: { sessionID: string; reason: "auto" | "manual"; recent: string; inputID?: string }
}

export type SessionCompactionFailed = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "session.compaction.failed"
  durable: { aggregateID: string; seq: number; version: 1 }
  location?: LocationRef
  data: {
    sessionID: string
    reason: "auto" | "manual"
    error: SessionStructuredError
    inputID?: string
    cost?: MoneyUSD
    tokens?: TokenUsageInfo
  }
}

export type SessionRevertCleared = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "session.revert.cleared"
  durable: { aggregateID: string; seq: number; version: 1 }
  location?: LocationRef
  data: { sessionID: string }
}

export type SessionRevertCommitted = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "session.revert.committed"
  durable: { aggregateID: string; seq: number; version: 1 }
  location?: LocationRef
  data: { sessionID: string; to: string }
}

export type SessionUsageRecorded = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "session.usage.recorded"
  durable: { aggregateID: string; seq: number; version: 1 }
  location?: LocationRef
  data: {
    sessionID: string
    source: "title" | "compaction"
    cost: MoneyUSD
    costAssessment?: CostAssessmentInfo
    tokens: TokenUsageInfo
  }
}

export type LocationShutdown = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "location.shutdown"
  location?: LocationRef
  data: {}
}

export type ModelsDevRefreshed = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "models-dev.refreshed"
  location?: LocationRef
  data: {}
}

export type CredentialUpdated = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "credential.updated"
  location?: LocationRef
  data: { integrationID?: string; credentialID?: string }
}

export type CredentialSwitched = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "credential.switched"
  location?: LocationRef
  data: { integrationID: string; credentialID: string | null }
}

export type IntegrationUpdated = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "integration.updated"
  location?: LocationRef
  data: { integrationID?: string }
}

export type ProviderUpdated = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "provider.updated"
  location?: LocationRef
  data: {}
}

export type ProviderCatalogUpdated = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "provider.catalog.updated"
  location?: LocationRef
  data: { providerID: string; name: string; added: number; removed: number; renamed: number }
}

export type ModelUpdated = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "model.updated"
  location?: LocationRef
  data: {}
}

export type AgentUpdated = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "agent.updated"
  location?: LocationRef
  data: {}
}

export type SessionGoalUpdated = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "session.goal.updated"
  location?: LocationRef
  data: {
    sessionID: string
    goal: {
      id: string
      revision: number
      status: "active" | "waiting" | "paused" | "blocked" | "done"
      objective: string
      turns: { used: number; max: number }
    } | null
  }
}

export type SessionUsageUpdated = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "session.usage.updated"
  location?: LocationRef
  data: { sessionID: string; cost: MoneyUSD; tokens: TokenUsageInfo }
}

export type SessionSettled = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "session.settled"
  location?: LocationRef
  data: { sessionID: string }
}

export type SessionTextDelta = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "session.text.delta"
  location?: LocationRef
  data: { sessionID: string; assistantMessageID: string; ordinal: number; delta: string }
}

export type SessionReasoningDelta = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "session.reasoning.delta"
  location?: LocationRef
  data: { sessionID: string; assistantMessageID: string; ordinal: number; delta: string }
}

export type SessionToolInputDelta = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "session.tool.input.delta"
  location?: LocationRef
  data: { sessionID: string; assistantMessageID: string; id: string; delta: string }
}

export type SessionToolProgress = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "session.tool.progress"
  location?: LocationRef
  data: { sessionID: string; assistantMessageID: string; id: string; metadata: { [x: string]: JsonValue } }
}

export type SessionCompactionDelta = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "session.compaction.delta"
  location?: LocationRef
  data: { sessionID: string; text: string }
}

export type SessionGuardTripped = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "session.guard.tripped"
  location?: LocationRef
  data: {
    sessionID: string
    guard:
      | "stall"
      | "tool_timeout"
      | "loop"
      | "steps"
      | "aux"
      | "orphan"
      | "goal"
      | "compaction"
      | "budget"
      | "intelligence"
      | "stop_loss"
    action: "warn" | "correct" | "stop"
    subject?: string
    detail: string
    at: number
  }
}

export type CreatorComponentUpdated = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "creator.component.updated"
  location?: LocationRef
  data: { componentID: string }
}

export type CreatorPluginUpdated = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "creator.plugin.updated"
  location?: LocationRef
  data: { pluginID: string }
}

export type IntelligenceSettingsUpdated = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "intelligence.settings.updated"
  location?: LocationRef
  data: {}
}

export type FilesystemChanged = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "filesystem.changed"
  location?: LocationRef
  data: { file: string; event: "add" | "change" | "unlink" }
}

export type ReferenceUpdated = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "reference.updated"
  location?: LocationRef
  data: {}
}

export type PermissionAsked = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "permission.asked"
  location?: LocationRef
  data: {
    id: string
    created?: number
    sessionID: string
    action: string
    resources: Array<string>
    save?: Array<string>
    metadata?: { [x: string]: any }
    source?: PermissionSource
    message?: string
  }
}

export type SessionWaitChanged = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "session.wait.changed"
  location?: LocationRef
  data: { sessionID: string; waits: Array<SessionWait> }
}

export type PluginUpdated = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "plugin.updated"
  location?: LocationRef
  data: {}
}

export type ProjectRemoved = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "project.removed"
  location?: LocationRef
  data: { projectID: string }
}

export type WorktreeUpdated = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "worktree.updated"
  location?: LocationRef
  data: { projectID: string }
}

export type WorktreeResolved = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "worktree.resolved"
  durable: { aggregateID: string; seq: number; version: 1 }
  location?: LocationRef
  data: { projectID: string; directory: string; previous: string; adopted?: Array<string> }
}

export type CommandUpdated = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "command.updated"
  location?: LocationRef
  data: {}
}

export type ConfigUpdated = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "config.updated"
  location?: LocationRef
  data: {}
}

export type SkillUpdated = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "skill.updated"
  location?: LocationRef
  data: {}
}

export type PtyExited = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "pty.exited"
  location?: LocationRef
  data: { id: string; exitCode: number }
}

export type PtyDeleted = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "pty.deleted"
  location?: LocationRef
  data: { id: string }
}

export type PersistentPtyRemoved = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "persistent-pty.removed"
  location?: LocationRef
  data: { sessionID: string; ptyID: string }
}

export type ShellExited = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "shell.exited"
  location?: LocationRef
  data: { id: string; exit?: number; status: "running" | "exited" | "timeout" | "killed" }
}

export type ShellDeleted = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "shell.deleted"
  location?: LocationRef
  data: { id: string }
}

export type FormCancelled = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "form.cancelled"
  location?: LocationRef
  data: { id: string; sessionID: string }
}

export type WebsearchUpdated = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "websearch.updated"
  location?: LocationRef
  data: {}
}

export type MonitorStarted = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "monitor.started"
  location?: LocationRef
  data: { sessionID: string; monitorID: string; command: string }
}

export type MonitorFinished = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "monitor.finished"
  location?: LocationRef
  data: { sessionID: string; monitorID: string; command: string; status: string }
}

export type MonitorExpired = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "monitor.expired"
  location?: LocationRef
  data: { sessionID: string; monitorID: string; command: string }
}

export type SessionIdle = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "session.idle"
  location?: LocationRef
  data: { sessionID: string }
}

export type TuiPromptAppend = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "tui.prompt.append"
  location?: LocationRef
  data: { text: string }
}

export type TuiCommandExecute = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "tui.command.execute"
  location?: LocationRef
  data: {
    command:
      | "session.list"
      | "session.new"
      | "session.share"
      | "session.interrupt"
      | "session.background"
      | "session.compact"
      | "session.page.up"
      | "session.page.down"
      | "session.line.up"
      | "session.line.down"
      | "session.half.page.up"
      | "session.half.page.down"
      | "session.first"
      | "session.last"
      | "prompt.clear"
      | "prompt.submit"
      | "agent.cycle"
      | (string & {})
  }
}

export type TuiToastShow = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "tui.toast.show"
  location?: LocationRef
  data: {
    title?: string
    message: string
    variant: "info" | "success" | "warning" | "error"
    duration?: number | undefined
  }
}

export type TuiSessionSelect = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "tui.session.select"
  location?: LocationRef
  data: { sessionID: string }
}

export type InstallationUpdated = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "installation.updated"
  location?: LocationRef
  data: { version: string }
}

export type InstallationUpdateAvailable = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "installation.update-available"
  location?: LocationRef
  data: { version: string }
}

export type VcsBranchUpdated = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "vcs.branch.updated"
  location?: LocationRef
  data: { branch?: string }
}

export type McpStatusChanged = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "mcp.status.changed"
  location?: LocationRef
  data: { server: string }
}

export type McpResourcesChanged = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "mcp.resources.changed"
  location?: LocationRef
  data: { server: string }
}

export type SessionMetadataUpdated = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "session.metadata.updated"
  durable: { aggregateID: string; seq: number; version: 1 }
  location?: LocationRef
  data: { sessionID: string; metadata: SessionMetadata }
}

export type SessionShellStarted = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "session.shell.started"
  durable: { aggregateID: string; seq: number; version: 1 }
  location?: LocationRef
  data: { sessionID: string; shell: ShellInfo }
}

export type SessionShellEnded = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "session.shell.ended"
  durable: { aggregateID: string; seq: number; version: 1 }
  location?: LocationRef
  data: {
    sessionID: string
    shell: ShellInfo
    output: { output: string; cursor: number; size: number; truncated: boolean }
  }
}

export type ShellCreated = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "shell.created"
  location?: LocationRef
  data: { info: ShellInfo }
}

export type SessionStepEnded = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "session.step.ended"
  durable: { aggregateID: string; seq: number; version: 1 }
  location?: LocationRef
  data: {
    sessionID: string
    assistantMessageID: string
    finish: "stop" | "length" | "tool-calls" | "content-filter" | "error" | "unknown"
    rawFinish?: string
    providerState?: SessionMessageProviderState1
    cost: MoneyUSD
    costAssessment?: CostAssessmentInfo
    tokens: TokenUsageInfo
    snapshot?: string
    files?: Array<string>
  }
}

export type SessionStepFailed = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "session.step.failed"
  durable: { aggregateID: string; seq: number; version: 1 }
  location?: LocationRef
  data: {
    sessionID: string
    assistantMessageID: string
    error: SessionStructuredError
    finish?: "content-filter"
    rawFinish?: string
    providerState?: SessionMessageProviderState1
    cost?: MoneyUSD
    costAssessment?: CostAssessmentInfo
    tokens?: TokenUsageInfo
    snapshot?: string
    files?: Array<string>
  }
}

export type SessionTextEnded = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "session.text.ended"
  durable: { aggregateID: string; seq: number; version: 1 }
  location?: LocationRef
  data: {
    sessionID: string
    assistantMessageID: string
    ordinal: number
    text: string
    state?: SessionMessageProviderState1
  }
}

export type SessionReasoningStarted = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "session.reasoning.started"
  durable: { aggregateID: string; seq: number; version: 1 }
  location?: LocationRef
  data: { sessionID: string; assistantMessageID: string; ordinal: number; state?: SessionMessageProviderState1 }
}

export type SessionReasoningEnded = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "session.reasoning.ended"
  durable: { aggregateID: string; seq: number; version: 1 }
  location?: LocationRef
  data: {
    sessionID: string
    assistantMessageID: string
    ordinal: number
    text: string
    state?: SessionMessageProviderState1
  }
}

export type SessionToolCalled = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "session.tool.called"
  durable: { aggregateID: string; seq: number; version: 1 }
  location?: LocationRef
  data: {
    sessionID: string
    assistantMessageID: string
    id: string
    input: { [x: string]: any }
    executed: boolean
    state?: SessionMessageProviderState1
  }
}

export type SessionMessageAssistantText1 = { type: "text"; text: string; state?: SessionMessageProviderState1 }

export type SessionMessageAssistantReasoning1 = {
  type: "reasoning"
  text: string
  state?: SessionMessageProviderState1
  time?: { created: number; completed?: number }
}

export type ToolContent1 = ToolTextContent | ToolFileContent1

export type FormAnswer = { [x: string]: FormValue }

export type GenerateTextResponse = { data: { text: string; requests?: Array<ConnectionCheckRequest> | undefined } }

export type ConnectionCheckReport = { ok: boolean; message: string; requests: Array<ConnectionCheckRequest> }

export type McpServer = {
  name: string
  status: McpStatusConnected | McpStatusPending | McpStatusDisabled | McpStatusFailed | McpStatusNeedsAuth
  integrationID?: string
}

export type McpResourceCatalog = { resources: Array<McpResource>; templates: Array<McpResourceTemplate> }

export type Project = {
  id: string
  canonical: string
  vcs?: ProjectVcs
  name?: string
  icon?: ProjectIcon
  commands?: ProjectCommands
  time: ProjectTime
  sandboxes: Array<string>
}

export type ProjectUpdated = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "project.updated"
  location?: LocationRef
  data: {
    id: string
    canonical: string
    vcs?: ProjectVcs
    name?: string
    icon?: ProjectIcon
    commands?: ProjectCommands
    time: ProjectTime
    sandboxes: Array<string>
  }
}

export type PermissionReplied = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "permission.replied"
  location?: LocationRef
  data: { sessionID: string; requestID: string; reply: PermissionReply }
}

export type PtyCreated = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "pty.created"
  location?: LocationRef
  data: { info: Pty }
}

export type PtyUpdated = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "pty.updated"
  location?: LocationRef
  data: { info: Pty }
}

export type PersistentPtyAdded = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "persistent-pty.added"
  location?: LocationRef
  data: { sessionID: string; terminal: PersistentPtyInfo }
}

export type PersistentPtySnapshot = {
  info: PersistentPtyInfo
  text: string
  checkpoint: string
  cursor: { x: number; y: number }
}

export type FormStringField1 = {
  key: string
  title?: string
  description?: string
  required?: boolean
  hidden?: boolean
  when?: Array<FormWhen1>
  type: "string"
  format?: "email" | "uri" | "date" | "date-time"
  minLength?: number
  maxLength?: number
  pattern?: string
  placeholder?: string
  default?: string
  options?: Array<FormOption>
  custom?: boolean
}

export type FormNumberField1 = {
  key: string
  title?: string
  description?: string
  required?: boolean
  hidden?: boolean
  when?: Array<FormWhen1>
  type: "number"
  minimum?: number
  maximum?: number
  default?: number
}

export type FormIntegerField1 = {
  key: string
  title?: string
  description?: string
  required?: boolean
  hidden?: boolean
  when?: Array<FormWhen1>
  type: "integer"
  minimum?: number
  maximum?: number
  default?: number
}

export type FormBooleanField1 = {
  key: string
  title?: string
  description?: string
  required?: boolean
  hidden?: boolean
  when?: Array<FormWhen1>
  type: "boolean"
  default?: boolean
}

export type FormMultiselectField1 = {
  key: string
  title?: string
  description?: string
  required?: boolean
  hidden?: boolean
  when?: Array<FormWhen1>
  type: "multiselect"
  options: Array<FormOption>
  minItems?: number
  maxItems?: number
  custom?: boolean
  default?: Array<string>
}

export type FormAnswer2 = { [x: string]: FormValue1 }

export type SessionStatusUpdated = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "session.status"
  location?: LocationRef
  data: { sessionID: string; status: SessionStatus }
}

export type ReferenceSource = ReferenceLocalSource | ReferenceGitSource

export type WorktreeList = Array<WorktreeDirectory>

export type VcsInfo = {
  provider?: string
  branch: VcsBranch
  repository?: { name: string; directory: string }
  worktree?: { directory: string; main: boolean }
}

export type FileSystemMatch = {
  entry: FileSystemEntry
  line: number
  offset: number
  text: string
  submatches: Array<FileSystemSubmatch>
}

export type ConfigSession = { budget?: ConfigSessionBudget }

export type HookStatus = { trust: HookTrust; definitions: Array<HookDefinition> }

export type IntelligenceArtifact = IntelligenceCuration | IntelligenceLearningCandidate

export type IntelligenceEvaluator = {
  transport:
    | "opencode-zen"
    | "openrouter"
    | "typesafe"
    | "red-router"
    | "cloudflare-ai-gateway"
    | "vercel"
    | "vivgrid"
    | "nano-gpt"
  baseURL: string
  model: string
  credentialID?: string
  endpoint?: IntelligenceDecisionEndpoint
}

export type IntelligenceEvaluatorConnection = {
  transport:
    | "opencode-zen"
    | "openrouter"
    | "typesafe"
    | "red-router"
    | "cloudflare-ai-gateway"
    | "vercel"
    | "vivgrid"
    | "nano-gpt"
  baseURL: string
  model?: string
  credentialID?: string
  endpoint?: IntelligenceDecisionEndpoint
}

export type IntelligenceModels = {
  models: Array<{ id: string; name: string; endpoint?: IntelligenceDecisionEndpoint }>
  manual: boolean
}

export type IntelligenceEvaluation = {
  id: string
  fingerprint: string
  sessionID: string
  operation:
    | "context_curation"
    | "prompt_classification"
    | "response_quality"
    | "tool_usage"
    | "task_quality"
    | "todos"
    | "plan"
    | "feedback"
    | "design_completion"
    | "compaction"
    | "compact_now"
    | "task_completion"
    | "goal_completion"
    | "subagent_brief"
    | "session_progress"
    | "subagent_result"
    | "design_target"
    | "design_analysis"
    | "design_system_detect"
    | "goal_command"
  kind?: "classification" | "gate"
  subjectID?: string
  candidateID?: string
  attempt?: number
  mode?: IntelligenceReasoning
  policy: string
  decision: "accepted" | "needs_revision" | "inconclusive" | "unavailable"
  model: string
  answers: { [x: string]: IntelligenceAnswer }
  issues: Array<string>
  read?: JsonValue
  created: number
  duration: number
  evaluator?: {
    transport:
      | "opencode-zen"
      | "openrouter"
      | "typesafe"
      | "red-router"
      | "cloudflare-ai-gateway"
      | "vercel"
      | "vivgrid"
      | "nano-gpt"
    baseURL: string
    model: string
  }
  usage: { input_tokens: number; output_tokens: number; cost?: number; unpriced?: number }
}

export type RouterDetection = {
  kind: RouterKind
  version?: string
  instanceID?: string
  catalogVersion?: string
  features: Array<RouterFeature>
  systemOne?: { available: boolean; models: Array<string> }
  checkedAt: number
}

export type RouterRecommendations = {
  default?: RouterRecommendation
  review?: RouterRecommendation
  systemone?: RouterRecommendation
  vision?: RouterRecommendation
}

export type IntelligenceCheck = {
  ok: boolean
  message: string
  endpoint?: IntelligenceDecisionEndpoint
  requests?: Array<ConnectionCheckRequest1> | null
}

export type WorkerInvitation = { id: WorkerName; tags: Array<string>; code: string; expiresAt: number }

export type WorkerLocalRegistration = {
  id: WorkerName
  directories: Array<string>
  tags: Array<string>
  resourceID?: string
  kind: "local"
}

export type WorkerTunnelRegistration = {
  id: WorkerName
  directories: Array<string>
  tags: Array<string>
  resourceID?: string
  tokenEnv: WorkerName
  kind: "tunnel"
}

export type WorkerEnvironmentInfo = {
  id: WorkerName
  repository: string
  ref: string
  image: string
  cpu: number
  imageID?: string
  memoryMiB: number
  directory: "/workspace/project"
  state: "preparing" | "ready" | "stopped" | "archived" | "failed" | "reconcile"
  phase: "container" | "clone" | "checkout" | "setup" | "server" | "complete"
  createdAt: string
  commit?: string
  error?: string
}

export type WorkerPlanTask = {
  id: WorkerName
  specialty?: string
  instruction: string
  worker: WorkerName
  wave: number
  dependsOn: Array<WorkerName>
  state: string
  batch?: WorkerName
  sessionID?: string
  detail?: string
  result?: string
}

export type WorkerRemoteRegistration = {
  id: WorkerName
  url: string
  passwordEnv: WorkerName
  directories: Array<string>
  tags: Array<string>
  resourceID?: string
  environmentID?: WorkerName
  environmentProxy?: boolean
  kind?: "remote"
}

export type WorkerEntry = {
  id: WorkerName
  state: WorkerState
  worker?: WorkerName
  url?: string
  directory?: string
  sessionID?: string
  messageID?: string
  leaseOwner?: string
  lease?: WorkerLeaseInfo
  leaseRenewAt?: number
  leaseReleased?: boolean
  detail?: string
  queueReason?: WorkerQueueReason
  recoveryReason?: WorkerRecoveryReason
  text?: string
}

export type WorkerTask = {
  id: WorkerName
  prompt: string
  tags?: Array<string>
  worker?: WorkerName
  agent?: string
  model?: { providerID: string; id: string }
  resources?: WorkerResources
}

export type WorkerLeaseResult =
  | { state: "acquired"; lease: WorkerLeaseInfo }
  | { state: "held"; lease: WorkerLeaseInfo }
  | { state: "released"; lease: WorkerLeaseInfo }
  | { state: "busy" }

export type HarnessToolActivity = {
  cursor: string
  events: Array<{
    cursor: number
    runID: string
    driver: HarnessDriver
    tool: { id: string; name: string; status: "running" | "succeeded" | "failed" | "stopped" }
  }>
}

export type HarnessProvider = {
  id?: string
  driver: HarnessDriver
  label?: string
  executable: string
  home?: string
  credentialRevision?: number
  configured?: boolean
  idleTimeoutMs?: number
  environment?: { [x: string]: string }
  arguments?: Array<string>
  installed: boolean
  version?: string
  authenticated?: boolean
  account?: { method: string; plan?: string }
  limits?: Array<{
    window: "five_hour" | "seven_day" | "seven_day_opus" | "seven_day_sonnet" | "model"
    model?: string
    used: number
    resetsAt: string
  }>
  detail?: string
  models?: Array<{ id: string; label: string; recommended: boolean }>
}

export type HarnessLogin = {
  providerInstanceID?: string
  driver: HarnessDriver
  state: "pending" | "complete" | "failed"
  url?: string
  code?: string
  detail?: string
}

export type HarnessDelegationActivity = {
  cursor: string
  children: Array<{
    taskID: string
    runID: string
    driver: HarnessDriver
    state: HarnessState
    wait?: {
      kind: "startup" | "resume" | "model" | "mcp" | "approval" | "verification"
      since: number
      operation?: string
    }
    requests: Array<{ id: string; kind: "permission" | "plan" | "question" | "unsupported"; title: string }>
  }>
}

export type HarnessEvent = {
  cursor: number
  kind: "input" | "text" | "reasoning" | "activity" | "tool" | "error"
  text: string
  tool?: HarnessTool
}

export type HarnessRequest = {
  id: string
  kind: "permission" | "plan" | "question" | "unsupported"
  title: string
  detail: string
  questions: Array<HarnessQuestion>
  session?: boolean
}

export type HarnessTask = {
  id: string
  kind: "monitor" | "command" | "agent" | "unknown"
  status: "running" | "succeeded" | "failed" | "cancelled" | "unknown"
  nativeType?: string
  toolUseID?: string
  parentTaskID?: string
  processID?: string
  title: string
  output: string
  outputFile?: string
  truncated: boolean
  updatedAt: number
  wait?: HarnessTaskWait
}

export type AgentToolsBrowserExtension = {
  state: "chrome-missing" | "not-prepared" | "administrator-required" | "registered"
  chrome?: string
  extensionID?: AgentToolsBrowserExtensionID
  version?: string
  command?: string
  canAuthorize: boolean
  error?: string
}

export type ExecutionCapabilityInfo = {
  id: string
  name: string
  kind: ExecutionCapabilityKind
  source: ExecutionCapabilitySource
  status: ExecutionCapabilityStatus
  risk: ExecutionCapabilityRisk
  target: ExecutionCapabilityTarget
  provider?: ExecutionCapabilityProvider
  sessionID?: string
  operations: Array<string>
  detail?: string
  checkedAt?: number
}

export type UsageReporterDelivery = {
  id: string
  status: "pending" | "sending" | "delivered" | "dead"
  attempts: number
  nextAttemptAt: number
  httpStatus: number | null
  error: "network" | "http" | "configuration" | null
  record: UsageReporterRecord
}

export type ProjectEnvironmentRecipe = {
  id: ProjectEnvironmentID
  name: string
  backend: "compose" | "commands"
  composeFile: string
  prepare: string
  start: string
  stop: string
  validate: string
  timeoutSeconds: number
  secrets: { [x: string]: string }
  projectID: string
  revision: number
  updatedAt: string
  validatedRevision?: number
  validatedAt?: string
}

export type ProjectEnvironmentInfo = {
  directory: string
  recipeID: ProjectEnvironmentID
  id: string
  projectID: string
  composeProject: string
  revision: number
  state: "stopped" | "prepared" | "ready" | "working" | "failed" | "reconcile" | "reconciled"
  action: ProjectEnvironmentAction
  requestID: string
  updatedAt: string
  output: string
  detail?: string
  validatedAt?: string
}

export type ModelRef = { id: string; providerID: string; variant?: string; connection?: ConnectionRef }

export type VoiceSettings = {
  provider: "openai" | "openrouter" | "elevenlabs" | "deepgram" | "openai-compatible"
  mode?: "batch" | "realtime"
  model: string
  connection?: ConnectionRef
  baseURL?: string
  language?: string
}

export type ModelCatalog = {
  format: 2
  digest: string
  protocol?: string
  apis: { [x: string]: ModelCatalogApi }
  modalities?: { input: Array<string>; output: Array<string> }
  rates: Array<ModelCatalogRate>
  pricing?: { [x: string]: JsonValue }
}

export type PermissionRuleset = Array<PermissionRule>

export type SessionRevertStaged = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "session.revert.staged"
  durable: { aggregateID: string; seq: number; version: 1 }
  location?: LocationRef
  data: { sessionID: string; revert: SessionRevert }
}

export type FormField =
  | FormStringField
  | FormNumberField
  | FormIntegerField
  | FormBooleanField
  | FormMultiselectField
  | FormExternalField

export type ServerInfo = {
  capabilities?: ServerCapabilitiesInfo
  version: string
  pid: number
  urls: Array<string>
  paths: { tmp: string }
}

export type HarnessRun = {
  id: string
  driver: HarnessDriver
  mcpServers?: Array<string>
  providerInstanceID?: string
  directory: string
  model?: string
  host?: string
  account?: { label?: string; method?: string; plan?: string }
  effectiveModel?: string
  modelReroute?: { from: string; to: string; reason?: string; turn: string }
  wait?: {
    kind: "startup" | "resume" | "model" | "mcp" | "approval" | "verification"
    since: number
    operation?: string
  }
  effort?: HarnessEffort
  permissionMode?: HarnessPermissionMode
  nativeID?: string
  fork?: boolean
  state: HarnessState
  createdAt: string
  detail?: string
  queued: number
  backgroundWait?: boolean
  delegation?: boolean
  computerUse?: HarnessComputerUseBinding
  capabilities: HarnessCapabilities
}

export type AutomationInfo = {
  id: string
  title: string
  prompt: string
  schedule: AutomationSchedule
  condition?: AutomationCondition | undefined
  sessionID: string
  enabled: boolean
  nextAt: number | null
  created: number
  updated: number
}

export type SessionInboxMove = {
  id: string
  sessionID: string
  time: { created: number }
  type: "move"
  delivery: SessionInboxDelivery
  payload: SessionInboxMovePayload
}

export type ModelVariant = {
  id: string
  settings?: ModelSettings
  headers?: { [x: string]: string }
  body?: { [x: string]: any }
}

export type ProviderInfo = {
  id: string
  canonical?: string
  integrationID?: string
  name: string
  activation: "auto" | "enabled" | "disabled"
  package: string
  router?: RouterConnection
  catalog?: ProviderCatalog
  settings?: ProviderSettings
  headers?: { [x: string]: string }
  body?: { [x: string]: any }
}

export type ProviderRequest = {
  settings: ProviderSettings
  headers: { [x: string]: string }
  body: { [x: string]: any }
}

export type SessionMessageUser = {
  id: string
  metadata?: { [x: string]: JsonValue }
  time: { created: number }
  text: string
  files?: Array<PromptFileAttachment>
  agents?: Array<PromptAgentAttachment>
  skills?: Array<PromptSkillAttachment>
  type: "user"
}

export type SessionInboxUserPayload = {
  text: string
  files?: Array<PromptFileAttachment>
  agents?: Array<PromptAgentAttachment>
  skills?: Array<PromptSkillAttachment>
  metadata?: { [x: string]: JsonValue }
}

export type SessionInboxUserPayload1 = {
  text: string
  files?: Array<PromptFileAttachment>
  agents?: Array<PromptAgentAttachment>
  skills?: Array<PromptSkillAttachment>
  metadata?: { [x: string]: any }
}

export type SessionMessageToolStateCompleted = {
  status: "completed"
  input: { [x: string]: JsonValue }
  content: [ToolContent, ...Array<ToolContent>]
  metadata?: { [x: string]: JsonValue }
}

export type SessionMessageToolStateError = {
  status: "error"
  input: { [x: string]: JsonValue }
  error: SessionStructuredError
  content?: [ToolContent, ...Array<ToolContent>]
  metadata?: { [x: string]: JsonValue }
}

export type ActiveSessionsResponse = { data: { [x: string]: SessionActive } }

export type MonitorPublicInfo = {
  id: string
  sessionID: string
  originMessageID?: string | undefined
  command: string
  workdir: string
  options: {
    mode: "once" | "poll"
    wait_ms?: number | undefined
    deadline_ms?: number | undefined
    interval_ms?: number | undefined
    success_contains?: string | undefined
    failure_contains?: string | undefined
    success_regex?: string | undefined
    failure_regex?: string | undefined
    until?: "changed" | undefined
    jitter?: boolean | undefined
  }
  probe?:
    | {
        type: "http"
        url: string
        method?: "GET" | "HEAD" | undefined
        expect_status?: number | Array<number> | undefined
        json_path?: string | undefined
        equals?: string | number | boolean | undefined
        contains?: string | undefined
        regex?: string | undefined
        headers?: { [x: string]: string } | undefined
      }
    | MonitorFileProbe
    | MonitorProcessProbe
    | undefined
  status: "running" | "succeeded" | "failed" | "timed_out" | "cancelled" | "interrupted" | "expired"
  created: number
  updated: number
  attempts: number
  evidence?: MonitorEvidence | undefined
  error?: string | undefined
  delivery: "pending" | "observed" | "delivered" | "failed" | "suppressed"
  cleanup?: "reaped" | "exited" | "left-running" | "unknown" | undefined
  process?: MonitorProcess | undefined
  interruptedBy?: string | undefined
}

export type MonitorProgress = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "monitor.progress"
  location?: LocationRef
  data: { sessionID: string; monitorID: string; updated: number; attempts: number; evidence: MonitorEvidence }
}

export type ExecutionGraphInfo = {
  rootSessionID: string
  generatedAt: number
  nodes: Array<ExecutionGraphNode>
  edges: Array<ExecutionGraphEdge>
  truncated: { shells: boolean }
}

export type Todo = {
  externalInputs?: TodoExternalInputs
  id?: string
  revision?: number
  reason?: string
  title?: string
  phase?: "build" | "design" | "plan"
  legacyStatus?: string
  source?: TodoSource
  criterion?: string
  evidence?: TodoEvidence
  dependencies?: Array<string>
  parentID?: string
  inputs?: Array<{ id: string; hash: string }>
  integration?: TodoIntegration
  integrationApplication?: TodoIntegrationApplication
  scopeChange?: { messageID: string; quote: string; created?: number; paraphrase?: string }
  content: string
  status: string
  priority: string
  closedAt?: number
}

export type TodoContribution = {
  sessionID: string
  taskRevision: number
  promptID: string
  fingerprint: string
  current: boolean
  context?: TaskContextInfo
  execution: "running" | "succeeded" | "failed" | "interrupted" | "unknown"
  review?: SubagentReviewResult
  completion?: SubagentReviewCompletion
  response?: { messageID: string; text: string; hash: string; bytes: number; truncated: boolean }
  checks: Array<{
    callID: string
    messageID: string
    tool: string
    hash: string
    completed: number
    successful: boolean
    settled: boolean
    fresh: boolean
    invalidatedBy?: { sessionID?: string; messageID: string; callID: string }
  }>
  omittedChecks: number
  changedPaths: Array<string>
  omittedPaths: number
  unknownWriteScope: boolean
}

export type DesignFeedbackItem = {
  target: string
  text: string
  params?: DesignParamContext
  tag?: string
  elementText?: string
  selectedText?: string
  label?: string
  xpath?: string
  context?: string
  parent?: string
  revision?: string
  resent?: { feedback: string; index: number }
  width?: number
  platform?: "ios" | "android"
}

export type DesignVerify = {
  revision: string
  round: number
  width: number | "Infinity" | "-Infinity" | "NaN"
  widths?: Array<number | "Infinity" | "-Infinity" | "NaN">
  notes: Array<DesignVerifyNote>
  findings: Array<string>
}

export type SessionForked = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "session.forked"
  durable: { aggregateID: string; seq: number; version: 2 }
  location?: LocationRef
  data: {
    sessionID: string
    parentID: string
    boundary: SessionForkBoundary
    instructions?: { [x: string]: string }
    instructionEntries?: InstructionEntrySnapshot
  }
}

export type SessionToolSuccess = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "session.tool.success"
  durable: { aggregateID: string; seq: number; version: 2 }
  location?: LocationRef
  data: {
    sessionID: string
    assistantMessageID: string
    id: string
    content: [ToolContent1, ...Array<ToolContent1>]
    metadata?: { [x: string]: JsonValue }
    executed: boolean
    resultState?: SessionMessageProviderState1
  }
}

export type SessionToolFailed = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "session.tool.failed"
  durable: { aggregateID: string; seq: number; version: 2 }
  location?: LocationRef
  data: {
    sessionID: string
    assistantMessageID: string
    id: string
    error: SessionStructuredError
    content?: [ToolContent1, ...Array<ToolContent1>]
    metadata?: { [x: string]: JsonValue }
    executed: boolean
    resultState?: SessionMessageProviderState1
  }
}

export type SessionMessageToolStateCompleted1 = {
  status: "completed"
  input: { [x: string]: any }
  content: [ToolContent1, ...Array<ToolContent1>]
  metadata?: { [x: string]: JsonValue }
}

export type SessionMessageToolStateError1 = {
  status: "error"
  input: { [x: string]: any }
  error: SessionStructuredError
  content?: [ToolContent1, ...Array<ToolContent1>]
  metadata?: { [x: string]: JsonValue }
}

export type FormState =
  | { status: "pending" }
  | { status: "answered"; answer: FormAnswer }
  | { status: "cancelled"; message?: string }

export type CredentialKey = {
  type: "key"
  key: string
  metadata?: { [x: string]: JsonValue }
  configuration?: FormAnswer
}

export type FormField1 =
  | FormStringField1
  | FormNumberField1
  | FormIntegerField1
  | FormBooleanField1
  | FormMultiselectField1
  | FormExternalField

export type FormReplied = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "form.replied"
  location?: LocationRef
  data: { id: string; sessionID: string; answer: FormAnswer2 }
}

export type ReferenceInfo = {
  name: string
  path: string
  description?: string
  hidden?: boolean
  source: ReferenceSource
}

export type IntelligenceEvaluatorOption = {
  name: string
  configured: boolean
  evaluator: IntelligenceEvaluatorConnection
}

export type IntelligenceDetectedRouter = {
  providerID: string
  baseURL: string
  detection: RouterDetection
  evaluator?: IntelligenceEvaluator
  recommended?: RouterRecommendations
}

export type WorkerEnvironmentSnapshot = {
  available: boolean
  engine: string
  environments: Array<WorkerEnvironmentInfo>
}

export type WorkerPlan = {
  planner?: string
  prompt: string
  directory: string
  workers: Array<WorkerName>
  check: "git" | "bun test" | "cargo test" | "npm test"
  decisions?: Array<string>
  repair?: boolean
  id: WorkerName
  createdAt: string
  base: string
  branch: string
  revision: number
  state: "planning" | "draft" | "running" | "conflict" | "verifying" | "review" | "failed" | "applied" | "cancelled"
  tasks: Array<WorkerPlanTask>
  head?: string
  summary: string
  conflicts: Array<string>
  verification?: string
  changes?: string
}

export type WorkerRegistration = WorkerLocalRegistration | WorkerTunnelRegistration | WorkerRemoteRegistration

export type WorkerReport = { fingerprint: string; tasks: Array<WorkerEntry> }

export type WorkerArtifact = {
  task: WorkerEntry
  files: Array<FileDiffInfo>
  patch: string
  patchSha256: string
  collectedAt: string
}

export type WorkerManifest = { tasks: Array<WorkerTask> }

export type AgentToolsStatus = {
  id: AgentToolsID
  settings: AgentToolsSettings
  supported: boolean
  installed: boolean
  package: string
  command?: Array<string>
  extensionDirectory?: string
  browserExtension?: AgentToolsBrowserExtension
  diagnosis?: string
  checkedAt?: number | "Infinity" | "-Infinity" | "NaN"
}

export type UsageReporterSnapshot = {
  config: UsageReporterConfig
  counts: { pending: number; delivered: number; dead: number }
  deliveries: Array<UsageReporterDelivery>
}

export type ProjectEnvironmentSnapshot = {
  directory: string
  projectID: string
  recipes: Array<ProjectEnvironmentRecipe>
  environments: Array<ProjectEnvironmentInfo>
}

export type SessionMessageCompactionCompleted = {
  type: "compaction"
  id: string
  metadata?: { [x: string]: JsonValue }
  time: { created: number }
  status: "completed"
  reason: "auto" | "manual"
  model?: ModelRef
  providerState?: SessionMessageProviderState
  summary: string
  recent: string
  providerContext?: SessionProviderContext
  cost?: MoneyUSD
  tokens?: TokenUsageInfo
}

export type SessionCompactionEnded = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "session.compaction.ended"
  durable: { aggregateID: string; seq: number; version: 1 }
  location?: LocationRef
  data: {
    sessionID: string
    reason: "auto" | "manual"
    model?: ModelRef
    providerState?: SessionMessageProviderState1
    providerContext?: SessionProviderContext
    text: string
    recent: string
    cost?: MoneyUSD
    tokens?: TokenUsageInfo
  }
}

export type IntelligenceSettings = {
  enabled: boolean
  reasoning?: IntelligenceReasoning
  onboarding: "pending" | "deferred" | "completed"
  principal?: ModelRef
  fast?: ModelRef
  evaluator?: IntelligenceEvaluator
}

export type ModelPerformanceModel = {
  model: ModelRef
  requests: number
  errors: number
  latencyP50?: number
  latencyP95?: number
  throughputP50?: number
}

export type SessionStatsModelUsage = {
  model: ModelRef
  steps: number
  tokens: TokenUsageInfo
  cost: MoneyUSD
  costCoverage?: CostAssessmentCoverage
}

export type SessionMessageModelSelected = {
  id: string
  metadata?: { [x: string]: JsonValue }
  time: { created: number }
  type: "model-switched"
  model: ModelRef
  previous?: ModelRef
}

export type SessionModelSelected = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "session.model.selected"
  durable: { aggregateID: string; seq: number; version: 1 }
  location?: LocationRef
  data: { sessionID: string; model: ModelRef; previous?: ModelRef }
}

export type SessionStepStarted = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "session.step.started"
  durable: { aggregateID: string; seq: number; version: 1 }
  location?: LocationRef
  data: {
    sessionID: string
    assistantMessageID: string
    agent: string
    model: ModelRef
    snapshot?: string
    started: number
  }
}

export type SessionInfo = {
  id: string
  parentID?: string
  fork?: { sessionID: string; boundary: SessionForkBoundary }
  projectID: string
  agent?: string
  model?: ModelRef
  cost: MoneyUSD
  tokens: TokenUsageInfo
  outcome?: "succeeded" | "failed" | "interrupted"
  time: { created: number; updated: number; idle?: number; viewed?: number; archived?: number }
  title?: string
  share?: { url: string }
  location: LocationRef
  subpath?: string
  metadata?: SessionMetadata
  permissions?: PermissionRuleset
  revert?: SessionRevert
}

export type SessionInfo1 = {
  id: string
  parentID?: string
  fork?: { sessionID: string; boundary: SessionForkBoundary }
  projectID: string
  agent?: string
  model?: ModelRef
  cost: MoneyUSD
  tokens: TokenUsageInfo
  outcome?: "succeeded" | "failed" | "interrupted"
  time: { created: number; updated: number; idle?: number; viewed?: number; archived?: number }
  title?: string
  share?: { url: string }
  subpath?: string
  metadata?: SessionMetadata
  permissions?: PermissionRuleset
  revert?: SessionRevert
  location: LocationPublicRef
}

export type SessionCreated = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "session.created"
  durable: { aggregateID: string; seq: number; version: 1 }
  location?: LocationRef
  data: {
    sessionID: string
    projectID: string
    location: LocationRef
    subpath?: string
    parentID?: string
    slug: string
    title?: string
    agent?: string
    model?: ModelRef
    metadata?: SessionMetadata
    permissions?: PermissionRuleset
    version: string
  }
}

export type ConfigEntry =
  | {
      type: "document"
      path?: string
      info: {
        $schema?: string
        hooks?: { [x: string]: Array<HookMatcher> }
        shell?: string
        voice?: VoiceSettings
        model?: string | { providerID: string; model: string; variant?: string }
        default_agent?: string
        update?: "disable" | "notify" | "auto"
        share?: "manual" | "auto" | "disabled"
        enterprise?: { url?: string }
        username?: string
        permissions?: PermissionRuleset
        agents?: {
          [x: string]: {
            model?: string | { providerID: string; model: string; variant?: string }
            request?: { headers?: { [x: string]: string }; body?: { [x: string]: JsonValue } }
            system?: string
            description?: string
            mode?: "subagent" | "primary" | "all"
            hidden?: boolean
            color?: string
            steps?: number
            disabled?: boolean
            permissions?: PermissionRuleset
          }
        }
        vault?: boolean
        snapshots?: boolean
        watcher?: { ignore?: Array<string> }
        formatter?:
          | boolean
          | {
              [x: string]: {
                disabled?: boolean
                command?: Array<string>
                environment?: { [x: string]: string }
                extensions?: Array<string>
              }
            }
        lsp?:
          | boolean
          | {
              [x: string]:
                | { disabled: true }
                | {
                    command: Array<string>
                    extensions?: Array<string>
                    disabled?: boolean
                    env?: { [x: string]: string }
                    initialization?: { [x: string]: JsonValue }
                  }
            }
        media?: {
          image?: { auto_resize?: boolean; max_width?: number; max_height?: number; max_base64_bytes?: number }
        }
        tool_output?: { max_lines?: number; max_bytes?: number }
        mcp?: {
          timeout?: { startup?: number; catalog?: number; execution?: number }
          servers?: {
            [x: string]:
              | {
                  type: "local"
                  media?: McpMedia
                  command: Array<string>
                  cwd?: string
                  environment?: { [x: string]: string }
                  disabled?: boolean
                  skills?: boolean
                  codemode?: boolean
                  timeout?: { startup?: number; catalog?: number; execution?: number }
                  protocol?: McpProtocol
                }
              | {
                  type: "remote"
                  pool?: boolean
                  media?: McpMedia
                  url: string
                  headers?: { [x: string]: string }
                  oauth?:
                    | {
                        client_id?: string
                        client_secret?: string
                        scope?: string
                        callback_port?: number
                        redirect_uri?: string
                        auth_server_metadata_url?: string
                      }
                    | false
                  disabled?: boolean
                  skills?: boolean
                  codemode?: boolean
                  timeout?: { startup?: number; catalog?: number; execution?: number }
                  protocol?: McpProtocol
                }
          }
        }
        compaction?: {
          auto?: boolean
          prune?: boolean
          keep?: { tokens?: number; turns?: number }
          buffer?: ConfigCompactionPercent | number
          summary_max_tokens?: number
          background?: boolean
        }
        skills?: Array<string>
        commands?: {
          [x: string]: {
            template: string
            description?: string
            agent?: string
            model?: string | { providerID: string; model: string; variant?: string }
            subagent?: boolean
            subtask?: boolean
          }
        }
        instructions?: Array<string>
        references?: {
          [x: string]:
            | string
            | { repository: string; branch?: string; description?: string; hidden?: boolean }
            | { path: string; description?: string; hidden?: boolean }
        }
        websearch?: false | { provider: "random" | (string & {}) }
        plugins?: Array<string | { package: string; options?: { [x: string]: JsonValue } }>
        worktree?: ConfigWorktree
        database?: ConfigDatabase
        design?: {
          system?: {
            paths: Array<string>
            css?: Array<string> | null
            tailwind?: boolean | null
            framework?: "react" | "solid" | null
            aliases?: { [x: string]: string } | null
          } | null
          application?: string | null
          browser?: string | null
          breakpoints?: Array<number> | null
          viewports?: Array<string> | null
          gate?: boolean | null
          app?: { mode?: "process" | "inline" | null; version?: string | null } | null
        }
        warming?: boolean | { prompt?: string; interval?: string; duration?: string }
        session?: ConfigSession
        models?: ConfigModels
        providers?: {
          [x: string]: {
            canonical?: string
            name?: string
            env?: Array<string>
            package?: string
            includeModels?: Array<string>
            excludeModels?: Array<string>
            settings?: ConfigProviderSettings
            headers?: { [x: string]: string }
            body?: { [x: string]: JsonValue }
            models?: {
              [x: string]: {
                modelID?: string
                family?: string
                name?: string
                compatibility?: ModelCompatibility
                package?: string
                settings?: ConfigModelSettings
                headers?: { [x: string]: string }
                body?: { [x: string]: JsonValue }
                capabilities?: {
                  tools?: boolean
                  temperature?: boolean
                  reasoning?: boolean
                  image?: boolean
                  input?: Array<string>
                  output?: Array<string>
                }
                variants?: Array<{
                  id: string
                  disabled?: boolean
                  settings?: ConfigModelSettings
                  headers?: { [x: string]: string }
                  body?: { [x: string]: JsonValue }
                }>
                cost?:
                  | {
                      tier?: { type: "context"; size: number }
                      input: MoneyUSDPerMillionTokens
                      output: MoneyUSDPerMillionTokens
                      cache?: { read?: MoneyUSDPerMillionTokens; write?: MoneyUSDPerMillionTokens }
                    }
                  | Array<{
                      tier?: { type: "context"; size: number }
                      input: MoneyUSDPerMillionTokens
                      output: MoneyUSDPerMillionTokens
                      cache?: { read?: MoneyUSDPerMillionTokens; write?: MoneyUSDPerMillionTokens }
                    }>
                time?: { released: number }
                status?: ModelStatus
                disabled?: boolean
                limit?: { context?: number; input?: number; output?: number }
              }
            }
          }
        }
        experimental?: {
          reasoning_self_review?: boolean
          reasoning_code_repair?: boolean
          reasoning_verification?: boolean
          reasoning_tool_selection?: boolean
          reasoning_context_curation?: boolean
          reasoning_learning?: boolean
          portable_shell_scanner?: boolean
          subagent_depth?: number
          subagent_limits?: { concurrent?: number; per_request?: number }
          background_subagents_max?: number
          subtask_concurrency?: number
          loop_guard?: false | { correct_at?: number; stop_at?: number; nudge_at?: number }
          stop_loss?: false | { every?: number; cooldown?: number; idle_at?: number; tokens?: number; minutes?: number }
          aux_timeout?: false | number
          turn_steps?: false | number
          turn_stall?: false | { warn_ms?: number; abort_ms?: number }
          tool_timeout?: false | number
          model_suggestions?: boolean
          code_mode?: { max_tool_calls?: number; timeout_ms?: number; max_output_bytes?: number }
          policies?: Array<{
            action: "provider.use" | "tool.use" | "integration.use" | "permission"
            resource: string
            effect: "allow" | "deny"
            source?: "provider-removal" | null
          }>
        }
      }
    }
  | { type: "directory"; path: string }

export type SessionPermissions = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "session.permissions"
  durable: { aggregateID: string; seq: number; version: 1 }
  location?: LocationRef
  data: { sessionID: string; permissions: PermissionRuleset }
}

export type FormFields = [FormField, ...Array<FormField>]

export type HarnessSnapshot = {
  providers: Array<HarnessProvider>
  runs: Array<HarnessRun>
  activity?: Array<HarnessRunActivity>
}

export type HarnessDetail = {
  run: HarnessRun
  events: Array<HarnessEvent>
  requests: Array<HarnessRequest>
  tasks?: Array<HarnessTask>
  todos?: Array<HarnessTodo>
}

export type ModelInfo = {
  id: string
  modelID: string
  providerID: string
  canonical?: string
  canonicalModelID?: string
  type?: string
  family?: string
  name: string
  upstream?: RouterUpstream
  via?: string
  aliases?: Array<string>
  flat?: boolean
  offers?: Array<RouterOffer>
  pinOf?: string
  compatibility?: ModelCompatibility
  package?: string
  settings?: ModelSettings
  headers?: { [x: string]: string }
  body?: { [x: string]: any }
  capabilities: ModelCapabilities
  catalog?: ModelCatalog
  variants: Array<ModelVariant>
  reasoningVariantIDs?: Array<string>
  time: { released: number }
  cost: Array<ModelCost>
  status: ModelStatus
  enabled: boolean
  limit: { context: number; input?: number; output: number }
}

export type AgentInfo = {
  id: string
  name: string
  model?: ModelRef
  request: ProviderRequest
  system?: string
  description?: string
  mode: "subagent" | "primary" | "all"
  hidden: boolean
  color?: AgentColor
  steps?: number
  permissions: PermissionRuleset
}

export type SessionInboxUser = {
  id: string
  sessionID: string
  time: { created: number }
  type: "user"
  payload: SessionInboxUserPayload
  delivery: SessionInboxDelivery
}

export type SessionInboxItem =
  | { type: "user"; payload: SessionInboxUserPayload1; delivery: SessionInboxDelivery }
  | { type: "synthetic"; payload: SessionInboxSyntheticPayload1; delivery: SessionInboxDelivery }
  | { type: "compaction"; payload: SessionInboxCompactionPayload; delivery: SessionInboxDelivery }
  | { type: "move"; payload: SessionInboxMovePayload1; delivery: SessionInboxDelivery }

export type SessionMessageAssistantTool = {
  type: "tool"
  id: string
  name: string
  executed?: boolean
  providerState?: SessionMessageProviderState
  providerResultState?: SessionMessageProviderState
  state:
    | SessionMessageToolStateStreaming
    | SessionMessageToolStateRunning
    | SessionMessageToolStateCompleted
    | SessionMessageToolStateError
  time: { created: number; ran?: number; completed?: number }
}

export type TodoGraph = {
  sessionID: string
  tasks: Array<Todo>
  nodes: Array<TodoGraphNode>
  assignments: Array<TodoAssignment>
  context?: TaskContextInfo
}

export type TodoIntegrationPreparation = { task: Todo; candidate: WorktreeIntegrationCandidate }

export type TodoUpdated = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "todo.updated"
  location?: LocationRef
  data: { sessionID: string; todos: Array<Todo> }
}

export type TodoReconciliationInput = {
  task: Todo
  acceptance: "accepted" | "pending" | "blocked" | "cancelled" | "stale" | "unverified"
  contributions: Array<TodoContribution>
  issues: Array<string>
}

export type DesignNote = {
  feedback: string
  index: number
  round: number
  item: DesignFeedbackItem
  status: "open" | "resolved" | "partial" | "unresolved" | "accepted"
  addressed?: DesignNoteAddressed
  reason?: string
  evidence?: DesignNoteEvidence
  by?: "agent" | "reviewer"
  source?: "message"
  updated: number | "Infinity" | "-Infinity" | "NaN"
}

export type DesignFeedback = {
  action?: DesignVariantOperation
  review?: DesignVariant
  params?: DesignParamContext
  id: string
  revision: string
  text: string
  items: Array<DesignFeedbackItem>
  assets: Array<string>
  snapshot: string
  whiteboards?: Array<{ target: string; scene: JsonValue }>
  delivery: "steer" | "queue"
  end: boolean
}

export type DesignJob = {
  id: string
  designID: string
  input: DesignRender
  status: "queued" | "running" | "completed" | "failed" | "cancelled" | "interrupted"
  progress: number | "Infinity" | "-Infinity" | "NaN"
  phase?: "preparing"
  result: string | null
  error: string | null
  created: number | "Infinity" | "-Infinity" | "NaN"
  started?: number | "Infinity" | "-Infinity" | "NaN"
  finished?: number | "Infinity" | "-Infinity" | "NaN"
  audit?: DesignAudit
  assessment?: DesignAssessment
  verify?: DesignVerify
}

export type SessionMessageAssistantTool1 = {
  type: "tool"
  id: string
  name: string
  executed?: boolean
  providerState?: SessionMessageProviderState1
  providerResultState?: SessionMessageProviderState1
  state:
    | SessionMessageToolStateStreaming
    | SessionMessageToolStateRunning1
    | SessionMessageToolStateCompleted1
    | SessionMessageToolStateError1
  time: { created: number; ran?: number; completed?: number }
}

export type CredentialValue = CredentialOAuth | CredentialKey | CredentialExternal

export type FormFields2 = [FormField1, ...Array<FormField1>]

export type WorkerStatus = {
  worker: WorkerRegistration
  connection: "unchecked" | "online" | "offline"
  platform?: string
  latencyMs?: number
  capabilities?: ServerCapabilitiesInfo
}

export type WorkerBatch = {
  id: WorkerName
  createdAt: string
  manifest: WorkerManifest
  report?: WorkerReport
  observing: boolean
  error?: string
  accountID?: string
  workspaceID?: string
}

export type AgentToolsSnapshot = {
  host: { name: string; platform: string; arch: string }
  tools: Array<AgentToolsStatus>
  capabilities?: Array<ExecutionCapabilityInfo>
}

export type SessionMessageCompaction =
  | SessionMessageCompactionRunning
  | SessionMessageCompactionCompleted
  | SessionMessageCompactionFailed

export type IntelligenceStatus = {
  settings: IntelligenceSettings
  environment: string
  observations?: { pending: number }
  evaluators: Array<IntelligenceEvaluatorOption>
  effective: { reasoning: IntelligenceReasoning; source: "session" | "flag" | "config" | "default" }
  router?: IntelligenceDetectedRouter
}

export type ModelPerformanceSnapshot = {
  sampledAt: number
  from: number
  requests: number
  errors: number
  latencyP50?: number
  latencyP95?: number
  throughputP50?: number
  providers: Array<ModelPerformanceProvider>
  models: Array<ModelPerformanceModel>
}

export type SessionStatsDaily = {
  date: string
  sessions?: number
  steps: number
  tokens: TokenUsageInfo
  cost: MoneyUSD
  costCoverage: CostAssessmentCoverage
  models: Array<SessionStatsModelUsage>
}

export type SessionsResponse = { data: Array<SessionInfo1>; cursor: { previous?: string | null; next?: string | null } }

export type SessionImportResult = { session: SessionInfo1; sessions: Array<string>; warnings: Array<string> }

export type FormInfo = { id: string; sessionID: string; title: string; metadata?: FormMetadata; fields: FormFields }

export type FormDetail = {
  id: string
  sessionID: string
  title: string
  metadata?: FormMetadata
  fields: FormFields
  state: FormState
}

export type IntegrationOAuthMethod = { id: string; type: "oauth"; label: string; form?: FormFields }

export type IntegrationKeyMethod = { type: "key"; label?: string; form?: FormFields }

export type IntegrationExternalMethod = { id: string; type: "external"; label: string; form?: FormFields }

export type SessionInboxInfo = SessionInboxUser | SessionInboxSynthetic | SessionInboxCompaction | SessionInboxMove

export type SessionInboxEnqueued = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "session.inbox.enqueued"
  durable: { aggregateID: string; seq: number; version: 1 }
  location?: LocationRef
  data: { sessionID: string; inboxID: string; item: SessionInboxItem }
}

export type SessionMessageAssistant = {
  id: string
  metadata?: { [x: string]: JsonValue }
  time: { created: number; first?: number; streamed?: number; completed?: number }
  type: "assistant"
  agent: string
  model: ModelRef
  content: Array<SessionMessageAssistantText | SessionMessageAssistantReasoning | SessionMessageAssistantTool>
  snapshot?: { start?: string; end?: string; files?: Array<string> }
  finish?: "stop" | "length" | "tool-calls" | "content-filter" | "error" | "unknown"
  rawFinish?: string
  providerState?: SessionMessageProviderState
  cost?: MoneyUSD
  costAssessment?: CostAssessmentInfo
  tokens?: TokenUsageInfo
  error?: SessionStructuredError
  retry?: SessionMessageAssistantRetry
}

export type TodoReconciliation = {
  sessionID: string
  task: Todo
  acceptance?: "accepted" | "pending" | "blocked" | "cancelled" | "stale" | "unverified"
  acceptedCommand?: string
  fingerprint: string
  observedAt: number
  executionSettled: boolean
  acceptanceReady: boolean
  convergence?: TodoConvergence
  context?: TaskContextInfo
  inputs: Array<TodoReconciliationInput>
  ownContributions?: Array<TodoContribution>
  disagreements?: Array<{ subject: string; observations: Array<{ requestID: string; value: string }> }>
  conflictingChecks?: Array<{ outcomes: Array<{ taskID: string; sessionID: string; callID: string; passed: boolean }> }>
  integration?: { binding: TodoIntegration; contractCurrent: boolean; issues: Array<string> }
  external?: {
    reports: Array<TodoExternalReport>
    previousReports?: Array<TodoExternalReport>
    responseArchive?: boolean
    issue?: string
    check?: { callID: string; messageID: string; passed: boolean; exit?: number; excerpt?: string }
    previousFailure?: { callID: string; messageID: string; passed: boolean; exit?: number; excerpt?: string }
  }
  overlaps: Array<{ path: string; taskIDs: Array<string> }>
}

export type DesignInfo = {
  collaboration?: {
    version: number
    owner: "design" | "creator"
    contracts: {
      design?:
        | { kind: "interface"; objective: string; acceptance: Array<string>; states: Array<string> }
        | {
            kind: "artifact"
            objective: string
            acceptance: Array<string>
            artifact: "3d" | "visualization" | "simulation" | "media" | "interactive-tool"
            outputs: Array<"preview" | "component" | "files">
          }
        | {
            kind: "extension"
            objective: string
            acceptance: Array<string>
            target: "server-plugin" | "tui-plugin" | "rpc-plugin" | "skill" | "mcp-server"
            entry: string
            capabilities: Array<string>
            outputs: Array<"source" | "package" | "instructions">
          }
        | null
      creator?:
        | { kind: "interface"; objective: string; acceptance: Array<string>; states: Array<string> }
        | {
            kind: "artifact"
            objective: string
            acceptance: Array<string>
            artifact: "3d" | "visualization" | "simulation" | "media" | "interactive-tool"
            outputs: Array<"preview" | "component" | "files">
          }
        | {
            kind: "extension"
            objective: string
            acceptance: Array<string>
            target: "server-plugin" | "tui-plugin" | "rpc-plugin" | "skill" | "mcp-server"
            entry: string
            capabilities: Array<string>
            outputs: Array<"source" | "package" | "instructions">
          }
        | null
    }
    handoff?: {
      from: "design" | "creator"
      to: "design" | "creator"
      revision: string
      summary: string
      previousVersion: number
    } | null
  } | null
  controls?: Array<DesignParamComponent>
  presets?: Array<DesignParamPreset>
  id: string
  sessionID: string
  name: string
  journey: "new" | "existing"
  engine: "html" | "react" | "solid"
  kind: "screen" | "flow" | "comparison" | "deck"
  target?: "web" | "app" | "presentation" | "creative"
  artboard?: DesignArtboard
  platform?: "ios" | "android"
  root: string
  application: string
  entry: string
  brief: DesignBrief
  decisions: Array<DesignDecision>
  questions: Array<string>
  scenarios: Array<DesignScenario>
  targets?: Array<DesignTarget>
  designSystem: DesignSystemDescription
  system?: DesignSystem
  sources: Array<{
    file: string
    hash: string
    observed: number | "Infinity" | "-Infinity" | "NaN"
    authoritative: boolean
    excerpt: string
  }>
  inventory?: Array<DesignComponent>
  manifest?: string
  tweaks: { [x: string]: string }
  live?: DesignLive
  revision: string | null
  approvedRevision: string | null
  ended: boolean
  endRequested?: boolean
  updated: number | "Infinity" | "-Infinity" | "NaN"
  rounds?: Array<DesignRound>
  notes?: Array<DesignNote>
}

export type SessionMessageAssistantContentEncoded =
  | SessionMessageAssistantText1
  | SessionMessageAssistantReasoning1
  | SessionMessageAssistantTool1

export type CredentialEntry = {
  id: string
  integrationID: string
  label: string
  active: boolean
  value: CredentialValue
}

export type FormInfo1 = { id: string; sessionID: string; title: string; metadata?: FormMetadata1; fields: FormFields2 }

export type WorkerSnapshot = {
  available: boolean
  localExecution?: { available: boolean; reason?: string }
  reason?: string
  workers: Array<WorkerStatus>
  batches: Array<WorkerBatch>
}

export type SessionStatsInfo = {
  range: { from: number; to: number; worktree?: string; scopeDirectory?: string }
  sessions: number
  subagents: number
  prompts: number
  steps: number
  tokens: TokenUsageInfo
  cost: MoneyUSD
  costCoverage?: CostAssessmentCoverage
  tools: SessionStatsTools
  activeDays: number
  streak: number
  activity: Array<SessionStatsActivity>
  series?: Array<SessionStatsDaily>
  models: Array<SessionStatsModelUsage>
}

export type AttentionEntry = {
  session: SessionInfo
  checkout?: string | null
  permissions: Array<PermissionRequest>
  forms: Array<FormInfo>
}

export type IntegrationMethod =
  | IntegrationOAuthMethod
  | IntegrationCommandMethod
  | IntegrationKeyMethod
  | IntegrationExternalMethod
  | IntegrationEnvMethod

export type SessionMessageInfo =
  | SessionMessageAgentSelected
  | SessionMessageModelSelected
  | SessionMessageLocationSwitched
  | SessionMessageUser
  | SessionMessageSynthetic
  | SessionMessageSystem
  | SessionMessageSkill
  | SessionMessageShell
  | SessionMessageAssistant
  | SessionMessageCompaction
  | SessionMessageIdle

export type DesignRevision = {
  id: string
  designID: string
  parent: string | null
  name: string
  created: number | "Infinity" | "-Infinity" | "NaN"
  files: { [x: string]: string }
  document: DesignInfo
}

export type SessionMessageContentUpdated = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "session.message.content.updated"
  durable: { aggregateID: string; seq: number; version: 1 }
  location?: LocationRef
  data: { sessionID: string; messageID: string; content: Array<SessionMessageAssistantContentEncoded> }
}

export type FormCreated = {
  id: string
  created: number
  metadata?: { [x: string]: any }
  type: "form.created"
  location?: LocationRef
  data: { form: FormInfo1 }
}

export type AttentionSnapshot = { data: Array<AttentionEntry>; unavailable: Array<LocationRef> }

export type WorkerPending = { task: WorkerEntry; attention: AttentionEntry }

export type IntegrationInfo = {
  id: string
  name: string
  metadata?: { [x: string]: any }
  methods: Array<IntegrationMethod>
  connections: Array<ConnectionInfo>
}

export type SessionTransferData = { info: SessionInfo1; messages: Array<SessionMessageInfo> }

export type SessionMessagesResponse = {
  data: Array<SessionMessageInfo>
  cursor: { previous?: string | null; next?: string | null }
}

export type SessionEventDurable =
  | SessionCreated
  | SessionAgentSelected
  | SessionModelSelected
  | SessionMoved
  | SessionRenamed
  | SessionArchived
  | SessionMetadataUpdated
  | SessionPermissions
  | SessionViewed
  | SessionDeleted
  | SessionForked
  | SessionInboxDelivered
  | SessionInboxEnqueued
  | SessionInboxCancelled
  | SessionInboxDeliveryChanged
  | SessionExecutionStarted
  | SessionExecutionSucceeded
  | SessionExecutionFailed
  | SessionExecutionInterrupted
  | SessionSubagentUpdated
  | SessionInstructionsUpdated
  | SessionSynthetic
  | SessionSkillActivated
  | SessionShellStarted
  | SessionShellEnded
  | SessionStepStarted
  | SessionStepStreamed
  | SessionStepEnded
  | SessionStepFailed
  | SessionTextStarted
  | SessionTextEnded
  | SessionReasoningStarted
  | SessionReasoningEnded
  | SessionToolInputStarted
  | SessionToolInputEnded
  | SessionToolCalled
  | SessionToolSuccess
  | SessionToolFailed
  | SessionRetryScheduled
  | SessionCompactionStarted
  | SessionCompactionEnded
  | SessionCompactionFailed
  | SessionRevertStaged
  | SessionRevertCleared
  | SessionRevertCommitted
  | SessionUsageRecorded
  | SessionMessageContentUpdated

export type V2Event =
  | LocationShutdown
  | ModelsDevRefreshed
  | CredentialUpdated
  | CredentialSwitched
  | IntegrationUpdated
  | ProviderUpdated
  | ProviderCatalogUpdated
  | ModelUpdated
  | AgentUpdated
  | SessionCreated
  | SessionAgentSelected
  | SessionModelSelected
  | SessionMoved
  | SessionRenamed
  | SessionArchived
  | SessionMetadataUpdated
  | SessionGoalUpdated
  | SessionPermissions
  | SessionViewed
  | SessionUsageUpdated
  | SessionDeleted
  | SessionForked
  | SessionInboxDelivered
  | SessionInboxEnqueued
  | SessionInboxCancelled
  | SessionInboxDeliveryChanged
  | SessionExecutionStarted
  | SessionExecutionSucceeded
  | SessionSettled
  | SessionExecutionFailed
  | SessionExecutionInterrupted
  | SessionSubagentUpdated
  | SessionInstructionsUpdated
  | SessionSynthetic
  | SessionSkillActivated
  | SessionShellStarted
  | SessionShellEnded
  | SessionStepStarted
  | SessionStepStreamed
  | SessionStepEnded
  | SessionStepFailed
  | SessionTextStarted
  | SessionTextDelta
  | SessionTextEnded
  | SessionReasoningStarted
  | SessionReasoningDelta
  | SessionReasoningEnded
  | SessionToolInputStarted
  | SessionToolInputDelta
  | SessionToolInputEnded
  | SessionToolCalled
  | SessionToolProgress
  | SessionToolSuccess
  | SessionToolFailed
  | SessionRetryScheduled
  | SessionCompactionStarted
  | SessionCompactionDelta
  | SessionCompactionEnded
  | SessionCompactionFailed
  | SessionGuardTripped
  | SessionRevertStaged
  | SessionRevertCleared
  | SessionRevertCommitted
  | CreatorComponentUpdated
  | CreatorPluginUpdated
  | IntelligenceSettingsUpdated
  | FilesystemChanged
  | ReferenceUpdated
  | PermissionAsked
  | PermissionReplied
  | SessionWaitChanged
  | PluginUpdated
  | ProjectUpdated
  | ProjectRemoved
  | WorktreeUpdated
  | WorktreeResolved
  | CommandUpdated
  | ConfigUpdated
  | SkillUpdated
  | PtyCreated
  | PtyUpdated
  | PtyExited
  | PtyDeleted
  | PersistentPtyAdded
  | PersistentPtyRemoved
  | ShellCreated
  | ShellExited
  | ShellDeleted
  | FormCreated
  | FormReplied
  | FormCancelled
  | TodoUpdated
  | WebsearchUpdated
  | MonitorStarted
  | MonitorProgress
  | MonitorFinished
  | MonitorExpired
  | SessionStatusUpdated
  | SessionIdle
  | TuiPromptAppend
  | TuiCommandExecute
  | TuiToastShow
  | TuiSessionSelect
  | InstallationUpdated
  | InstallationUpdateAvailable
  | VcsBranchUpdated
  | McpStatusChanged
  | McpResourcesChanged
  | V2EventRpc
  | V2EventServerConnected

export type WorkerInbox = { data: Array<WorkerPending>; unavailable: Array<WorkerName> }

export type SessionLogItem = SessionEventDurable | EventLogSynced

export type InvalidRequestError = {
  readonly _tag: "InvalidRequestError"
  readonly message: string
  readonly kind?: string | undefined
  readonly field?: string | undefined
}
export const isInvalidRequestError = (value: unknown): value is InvalidRequestError =>
  typeof value === "object" && value !== null && "_tag" in value && value["_tag"] === "InvalidRequestError"

export type UnauthorizedError = { readonly _tag: "UnauthorizedError"; readonly message: string }
export const isUnauthorizedError = (value: unknown): value is UnauthorizedError =>
  typeof value === "object" && value !== null && "_tag" in value && value["_tag"] === "UnauthorizedError"

export type ConsoleForbiddenError = { readonly _tag: "ConsoleForbiddenError"; readonly message: string }
export const isConsoleForbiddenError = (value: unknown): value is ConsoleForbiddenError =>
  typeof value === "object" && value !== null && "_tag" in value && value["_tag"] === "ConsoleForbiddenError"

export type ConflictError = {
  readonly _tag: "ConflictError"
  readonly message: string
  readonly resource?: string | undefined
}
export const isConflictError = (value: unknown): value is ConflictError =>
  typeof value === "object" && value !== null && "_tag" in value && value["_tag"] === "ConflictError"

export type AutomationNotFoundError = { readonly _tag: "AutomationNotFoundError"; readonly message: string }
export const isAutomationNotFoundError = (value: unknown): value is AutomationNotFoundError =>
  typeof value === "object" && value !== null && "_tag" in value && value["_tag"] === "AutomationNotFoundError"

export type SessionNotFoundError = {
  readonly _tag: "SessionNotFoundError"
  readonly sessionID: string
  readonly message: string
}
export const isSessionNotFoundError = (value: unknown): value is SessionNotFoundError =>
  typeof value === "object" && value !== null && "_tag" in value && value["_tag"] === "SessionNotFoundError"

export type LocationNotFoundError = {
  readonly _tag: "LocationNotFoundError"
  readonly location: { readonly directory: string }
  readonly message: string
}
export const isLocationNotFoundError = (value: unknown): value is LocationNotFoundError =>
  typeof value === "object" && value !== null && "_tag" in value && value["_tag"] === "LocationNotFoundError"

export type ServiceUnavailableError = {
  readonly _tag: "ServiceUnavailableError"
  readonly message: string
  readonly service?: string | undefined
  readonly requests?:
    | ReadonlyArray<{
        readonly url: string
        readonly method: string
        status?: number | undefined
        durationMs: number
        bytes: number
        models?: number | undefined
        failure?: "timeout" | "network" | "body" | undefined
      }>
    | undefined
}
export const isServiceUnavailableError = (value: unknown): value is ServiceUnavailableError =>
  typeof value === "object" && value !== null && "_tag" in value && value["_tag"] === "ServiceUnavailableError"

export type AgentNotFoundError = {
  readonly _tag: "AgentNotFoundError"
  readonly agentID: string
  readonly message: string
}
export const isAgentNotFoundError = (value: unknown): value is AgentNotFoundError =>
  typeof value === "object" && value !== null && "_tag" in value && value["_tag"] === "AgentNotFoundError"

export type CreatorComponentNotFoundError = { readonly _tag: "CreatorComponentNotFoundError"; readonly message: string }
export const isCreatorComponentNotFoundError = (value: unknown): value is CreatorComponentNotFoundError =>
  typeof value === "object" && value !== null && "_tag" in value && value["_tag"] === "CreatorComponentNotFoundError"

export type CreatorPluginNotFoundError = { readonly _tag: "CreatorPluginNotFoundError"; readonly message: string }
export const isCreatorPluginNotFoundError = (value: unknown): value is CreatorPluginNotFoundError =>
  typeof value === "object" && value !== null && "_tag" in value && value["_tag"] === "CreatorPluginNotFoundError"

export type SessionBusyError = {
  readonly _tag: "SessionBusyError"
  readonly sessionID: string
  readonly message: string
}
export const isSessionBusyError = (value: unknown): value is SessionBusyError =>
  typeof value === "object" && value !== null && "_tag" in value && value["_tag"] === "SessionBusyError"

export type InvalidCursorError = { readonly _tag: "InvalidCursorError"; readonly message: string }
export const isInvalidCursorError = (value: unknown): value is InvalidCursorError =>
  typeof value === "object" && value !== null && "_tag" in value && value["_tag"] === "InvalidCursorError"

export type UnknownError = {
  readonly _tag: "UnknownError"
  readonly message: string
  readonly ref?: string | undefined
}
export const isUnknownError = (value: unknown): value is UnknownError =>
  typeof value === "object" && value !== null && "_tag" in value && value["_tag"] === "UnknownError"

export type MonitorNotFoundError = {
  readonly _tag: "MonitorNotFoundError"
  readonly monitorID: string
  readonly message: string
}
export const isMonitorNotFoundError = (value: unknown): value is MonitorNotFoundError =>
  typeof value === "object" && value !== null && "_tag" in value && value["_tag"] === "MonitorNotFoundError"

export type DesignNotFoundError = {
  readonly _tag: "DesignNotFoundError"
  readonly designID: string
  readonly message: string
}
export const isDesignNotFoundError = (value: unknown): value is DesignNotFoundError =>
  typeof value === "object" && value !== null && "_tag" in value && value["_tag"] === "DesignNotFoundError"

export type MessageNotFoundError = {
  readonly _tag: "MessageNotFoundError"
  readonly sessionID: string
  readonly messageID: string
  readonly message: string
}
export const isMessageNotFoundError = (value: unknown): value is MessageNotFoundError =>
  typeof value === "object" && value !== null && "_tag" in value && value["_tag"] === "MessageNotFoundError"

export type CommandNotFoundError = {
  readonly _tag: "CommandNotFoundError"
  readonly command: string
  readonly message: string
}
export const isCommandNotFoundError = (value: unknown): value is CommandNotFoundError =>
  typeof value === "object" && value !== null && "_tag" in value && value["_tag"] === "CommandNotFoundError"

export type CommandExecutionError = {
  readonly _tag: "CommandExecutionError"
  readonly command: string
  readonly message: string
}
export const isCommandExecutionError = (value: unknown): value is CommandExecutionError =>
  typeof value === "object" && value !== null && "_tag" in value && value["_tag"] === "CommandExecutionError"

export type SkillNotFoundError = {
  readonly _tag: "SkillNotFoundError"
  readonly skill: string
  readonly message: string
}
export const isSkillNotFoundError = (value: unknown): value is SkillNotFoundError =>
  typeof value === "object" && value !== null && "_tag" in value && value["_tag"] === "SkillNotFoundError"

export type InstructionEntryValueTooLargeError = {
  readonly _tag: "InstructionEntryValueTooLargeError"
  readonly actualBytes: number
  readonly maxBytes: number
  readonly message: string
}
export const isInstructionEntryValueTooLargeError = (value: unknown): value is InstructionEntryValueTooLargeError =>
  typeof value === "object" &&
  value !== null &&
  "_tag" in value &&
  value["_tag"] === "InstructionEntryValueTooLargeError"

export type FormNotFoundError = { readonly _tag: "FormNotFoundError"; readonly id: string; readonly message: string }
export const isFormNotFoundError = (value: unknown): value is FormNotFoundError =>
  typeof value === "object" && value !== null && "_tag" in value && value["_tag"] === "FormNotFoundError"

export type FormInvalidAnswerError = {
  readonly _tag: "FormInvalidAnswerError"
  readonly id: string
  readonly message: string
}
export const isFormInvalidAnswerError = (value: unknown): value is FormInvalidAnswerError =>
  typeof value === "object" && value !== null && "_tag" in value && value["_tag"] === "FormInvalidAnswerError"

export type FormAlreadySettledError = {
  readonly _tag: "FormAlreadySettledError"
  readonly id: string
  readonly message: string
}
export const isFormAlreadySettledError = (value: unknown): value is FormAlreadySettledError =>
  typeof value === "object" && value !== null && "_tag" in value && value["_tag"] === "FormAlreadySettledError"

export type ProviderNotFoundError = {
  readonly _tag: "ProviderNotFoundError"
  readonly providerID: string
  readonly message: string
}
export const isProviderNotFoundError = (value: unknown): value is ProviderNotFoundError =>
  typeof value === "object" && value !== null && "_tag" in value && value["_tag"] === "ProviderNotFoundError"

export type IntegrationNotFoundError = {
  readonly _tag: "IntegrationNotFoundError"
  readonly integrationID: string
  readonly message: string
}
export const isIntegrationNotFoundError = (value: unknown): value is IntegrationNotFoundError =>
  typeof value === "object" && value !== null && "_tag" in value && value["_tag"] === "IntegrationNotFoundError"

export type IntegrationAttemptNotFoundError = {
  readonly _tag: "IntegrationAttemptNotFoundError"
  readonly integrationID: string
  readonly attemptID: string
  readonly message: string
}
export const isIntegrationAttemptNotFoundError = (value: unknown): value is IntegrationAttemptNotFoundError =>
  typeof value === "object" && value !== null && "_tag" in value && value["_tag"] === "IntegrationAttemptNotFoundError"

export type IntegrationMethodNotFoundError = {
  readonly _tag: "IntegrationMethodNotFoundError"
  readonly integrationID: string
  readonly methodID: string
  readonly message: string
}
export const isIntegrationMethodNotFoundError = (value: unknown): value is IntegrationMethodNotFoundError =>
  typeof value === "object" && value !== null && "_tag" in value && value["_tag"] === "IntegrationMethodNotFoundError"

export type McpServerNotFoundError = {
  readonly _tag: "McpServerNotFoundError"
  readonly server: string
  readonly message: string
}
export const isMcpServerNotFoundError = (value: unknown): value is McpServerNotFoundError =>
  typeof value === "object" && value !== null && "_tag" in value && value["_tag"] === "McpServerNotFoundError"

export type ProjectNotFoundError = {
  readonly _tag: "ProjectNotFoundError"
  readonly projectID: string
  readonly message: string
}
export const isProjectNotFoundError = (value: unknown): value is ProjectNotFoundError =>
  typeof value === "object" && value !== null && "_tag" in value && value["_tag"] === "ProjectNotFoundError"

export type PermissionNotFoundError = {
  readonly _tag: "PermissionNotFoundError"
  readonly requestID: string
  readonly message: string
}
export const isPermissionNotFoundError = (value: unknown): value is PermissionNotFoundError =>
  typeof value === "object" && value !== null && "_tag" in value && value["_tag"] === "PermissionNotFoundError"

export type FileNotFoundError = { readonly _tag: "FileNotFoundError"; readonly path: string; readonly message: string }
export const isFileNotFoundError = (value: unknown): value is FileNotFoundError =>
  typeof value === "object" && value !== null && "_tag" in value && value["_tag"] === "FileNotFoundError"

export type RpcError = {
  readonly _tag: "RpcError"
  readonly type: string
  readonly message: string
  readonly data?: unknown | undefined
}
export const isRpcError = (value: unknown): value is RpcError =>
  typeof value === "object" && value !== null && "_tag" in value && value["_tag"] === "RpcError"

export type RpcInternalError = {
  readonly _tag: "RpcInternalError"
  readonly type: "rpc.internal" | "rpc.invalid_output"
  readonly message: string
  readonly data?: unknown | undefined
}
export const isRpcInternalError = (value: unknown): value is RpcInternalError =>
  typeof value === "object" && value !== null && "_tag" in value && value["_tag"] === "RpcInternalError"

export type PtyNotFoundError = { readonly _tag: "PtyNotFoundError"; readonly ptyID: string; readonly message: string }
export const isPtyNotFoundError = (value: unknown): value is PtyNotFoundError =>
  typeof value === "object" && value !== null && "_tag" in value && value["_tag"] === "PtyNotFoundError"

export type ForbiddenError = { readonly _tag: "ForbiddenError"; readonly message: string }
export const isForbiddenError = (value: unknown): value is ForbiddenError =>
  typeof value === "object" && value !== null && "_tag" in value && value["_tag"] === "ForbiddenError"

export type ShellNotFoundError = { readonly _tag: "ShellNotFoundError"; readonly id: string; readonly message: string }
export const isShellNotFoundError = (value: unknown): value is ShellNotFoundError =>
  typeof value === "object" && value !== null && "_tag" in value && value["_tag"] === "ShellNotFoundError"

export type WorktreeError = {
  readonly name: "WorktreeError"
  readonly data: { readonly message: string; readonly forceRequired?: boolean | undefined }
}
export const isWorktreeError = (value: unknown): value is WorktreeError =>
  typeof value === "object" && value !== null && "name" in value && value["name"] === "WorktreeError"

export type VcsInitNotSupportedError = {
  readonly _tag: "VcsInitNotSupportedError"
  readonly providerID: string
  readonly message: string
}
export const isVcsInitNotSupportedError = (value: unknown): value is VcsInitNotSupportedError =>
  typeof value === "object" && value !== null && "_tag" in value && value["_tag"] === "VcsInitNotSupportedError"

export type ServerModelCatalogOutput = ModelsDevCatalogStatus

export type ServerRefreshModelCatalogOutput = ModelsDevCatalogRefresh

export type ServerRemoteAccessOutput = RemoteAccessStatus

export type ServerConfigureRemoteAccessInput = {
  readonly relay: { readonly relay: string; readonly acceptExposure: true }["relay"]
  readonly acceptExposure: { readonly relay: string; readonly acceptExposure: true }["acceptExposure"]
}

export type ServerConfigureRemoteAccessOutput = RemoteAccessStatus

export type ServerDisableRemoteAccessOutput = RemoteAccessStatus

export type ServerMemoryOutput = MemorySnapshot

export type ServerMemoryCapturesOutput = Array<{
  id: string
  kind: "heap" | "cpu" | "samples"
  target: { kind: "server" } | { kind: "process"; pid: number; label?: string }
  state: "pending" | "running" | "completed" | "failed" | "cancelled"
  createdAt: number
  startedAt?: number
  completedAt?: number
  expiresAt: number
  size?: number
  error?: string
  filename?: string
}>

export type ServerStartMemoryCaptureInput = {
  readonly kind: {
    readonly kind: "heap" | "cpu" | "samples"
    readonly target:
      | { readonly kind: "server" }
      | { readonly kind: "process"; readonly pid: number; readonly label?: string }
    readonly durationMs?: number
    readonly retentionMs?: number
  }["kind"]
  readonly target: {
    readonly kind: "heap" | "cpu" | "samples"
    readonly target:
      | { readonly kind: "server" }
      | { readonly kind: "process"; readonly pid: number; readonly label?: string }
    readonly durationMs?: number
    readonly retentionMs?: number
  }["target"]
  readonly durationMs?: {
    readonly kind: "heap" | "cpu" | "samples"
    readonly target:
      | { readonly kind: "server" }
      | { readonly kind: "process"; readonly pid: number; readonly label?: string }
    readonly durationMs?: number
    readonly retentionMs?: number
  }["durationMs"]
  readonly retentionMs?: {
    readonly kind: "heap" | "cpu" | "samples"
    readonly target:
      | { readonly kind: "server" }
      | { readonly kind: "process"; readonly pid: number; readonly label?: string }
    readonly durationMs?: number
    readonly retentionMs?: number
  }["retentionMs"]
}

export type ServerStartMemoryCaptureOutput = {
  id: string
  kind: "heap" | "cpu" | "samples"
  target: { kind: "server" } | { kind: "process"; pid: number; label?: string }
  state: "pending" | "running" | "completed" | "failed" | "cancelled"
  createdAt: number
  startedAt?: number
  completedAt?: number
  expiresAt: number
  size?: number
  error?: string
  filename?: string
}

export type ServerCancelMemoryCaptureInput = { readonly id: { readonly id: string }["id"] }

export type ServerCancelMemoryCaptureOutput = {
  id: string
  kind: "heap" | "cpu" | "samples"
  target: { kind: "server" } | { kind: "process"; pid: number; label?: string }
  state: "pending" | "running" | "completed" | "failed" | "cancelled"
  createdAt: number
  startedAt?: number
  completedAt?: number
  expiresAt: number
  size?: number
  error?: string
  filename?: string
}

export type ServerDeleteMemoryCaptureInput = { readonly id: { readonly id: string }["id"] }

export type ServerDeleteMemoryCaptureOutput = void

export type ServerDownloadMemoryCaptureInput = { readonly id: { readonly id: string }["id"] }

export type ServerDownloadMemoryCaptureOutput = globalThis.Uint8Array

export type ServerResourcesOutput = HostResourcesSnapshot

export type ServerAttentionOutput = AttentionSnapshot

export type ServerAutomationsInput = {
  readonly limit?: { readonly limit?: number; readonly cursor?: string }["limit"]
  readonly cursor?: { readonly limit?: number; readonly cursor?: string }["cursor"]
}

export type ServerAutomationsOutput = { data: Array<AutomationOverview>; next?: AutomationOverviewCursor }

export type ServerInfoOutput = ServerInfo

export type ServerSystemOutput = SystemInfo

export type ServerPerformanceOutput = ModelPerformanceSnapshot

export type ServerPairOutput = PairingCode

export type ServerCancelPairInput = { readonly code: { readonly code: string }["code"] }

export type ServerCancelPairOutput = void

export type ServerConnectInput = { readonly code: { readonly code: string }["code"] }

export type ServerConnectOutput = PairingSession

export type AutomationMcpEventsInput = {
  readonly sessionID: { readonly sessionID: string }["sessionID"]
  readonly server?: { readonly server?: string }["server"]
}

export type AutomationMcpEventsOutput = {
  data: { servers: Array<string>; events: Array<{ name: string; description?: string | undefined }> }
}["data"]

export type AutomationListInput = {
  readonly sessionID: { readonly sessionID: string }["sessionID"]
  readonly includeEvents?: { readonly includeEvents?: "true" | "false" }["includeEvents"]
}

export type AutomationListOutput = { data: Array<AutomationInfo> }["data"]

export type AutomationCreateInput = {
  readonly sessionID: { readonly sessionID: string }["sessionID"]
  readonly id: {
    readonly id: string
    readonly title: string
    readonly prompt: string
    readonly schedule:
      | { readonly type: "once"; readonly at: number }
      | { readonly type: "interval"; readonly everyMs: number }
      | {
          readonly type: "fixed_time"
          readonly timeOfDay: string
          readonly timeZone: string
          readonly weekdays: ReadonlyArray<number>
        }
      | {
          readonly type: "mcp_event"
          readonly server: string
          readonly event: string
          readonly arguments?: { readonly [x: string]: JsonValue }
        }
    readonly condition?:
      | {
          readonly probe:
            | {
                readonly type: "http"
                readonly url: string
                readonly method?: "GET" | "HEAD" | undefined
                readonly expect_status?: number | ReadonlyArray<number> | undefined
                readonly json_path?: string | undefined
                readonly equals?: string | number | boolean | undefined
                readonly contains?: string | undefined
              }
            | {
                readonly type: "process"
                readonly name?: string | undefined
                readonly match?: "name" | "cmdline" | undefined
                readonly pid?: number | undefined
                readonly state: "running" | "exited"
              }
          readonly when: "matches" | "not_matches"
          readonly mode?: "on_match" | "on_change" | undefined
        }
      | undefined
  }["id"]
  readonly title: {
    readonly id: string
    readonly title: string
    readonly prompt: string
    readonly schedule:
      | { readonly type: "once"; readonly at: number }
      | { readonly type: "interval"; readonly everyMs: number }
      | {
          readonly type: "fixed_time"
          readonly timeOfDay: string
          readonly timeZone: string
          readonly weekdays: ReadonlyArray<number>
        }
      | {
          readonly type: "mcp_event"
          readonly server: string
          readonly event: string
          readonly arguments?: { readonly [x: string]: JsonValue }
        }
    readonly condition?:
      | {
          readonly probe:
            | {
                readonly type: "http"
                readonly url: string
                readonly method?: "GET" | "HEAD" | undefined
                readonly expect_status?: number | ReadonlyArray<number> | undefined
                readonly json_path?: string | undefined
                readonly equals?: string | number | boolean | undefined
                readonly contains?: string | undefined
              }
            | {
                readonly type: "process"
                readonly name?: string | undefined
                readonly match?: "name" | "cmdline" | undefined
                readonly pid?: number | undefined
                readonly state: "running" | "exited"
              }
          readonly when: "matches" | "not_matches"
          readonly mode?: "on_match" | "on_change" | undefined
        }
      | undefined
  }["title"]
  readonly prompt: {
    readonly id: string
    readonly title: string
    readonly prompt: string
    readonly schedule:
      | { readonly type: "once"; readonly at: number }
      | { readonly type: "interval"; readonly everyMs: number }
      | {
          readonly type: "fixed_time"
          readonly timeOfDay: string
          readonly timeZone: string
          readonly weekdays: ReadonlyArray<number>
        }
      | {
          readonly type: "mcp_event"
          readonly server: string
          readonly event: string
          readonly arguments?: { readonly [x: string]: JsonValue }
        }
    readonly condition?:
      | {
          readonly probe:
            | {
                readonly type: "http"
                readonly url: string
                readonly method?: "GET" | "HEAD" | undefined
                readonly expect_status?: number | ReadonlyArray<number> | undefined
                readonly json_path?: string | undefined
                readonly equals?: string | number | boolean | undefined
                readonly contains?: string | undefined
              }
            | {
                readonly type: "process"
                readonly name?: string | undefined
                readonly match?: "name" | "cmdline" | undefined
                readonly pid?: number | undefined
                readonly state: "running" | "exited"
              }
          readonly when: "matches" | "not_matches"
          readonly mode?: "on_match" | "on_change" | undefined
        }
      | undefined
  }["prompt"]
  readonly schedule: {
    readonly id: string
    readonly title: string
    readonly prompt: string
    readonly schedule:
      | { readonly type: "once"; readonly at: number }
      | { readonly type: "interval"; readonly everyMs: number }
      | {
          readonly type: "fixed_time"
          readonly timeOfDay: string
          readonly timeZone: string
          readonly weekdays: ReadonlyArray<number>
        }
      | {
          readonly type: "mcp_event"
          readonly server: string
          readonly event: string
          readonly arguments?: { readonly [x: string]: JsonValue }
        }
    readonly condition?:
      | {
          readonly probe:
            | {
                readonly type: "http"
                readonly url: string
                readonly method?: "GET" | "HEAD" | undefined
                readonly expect_status?: number | ReadonlyArray<number> | undefined
                readonly json_path?: string | undefined
                readonly equals?: string | number | boolean | undefined
                readonly contains?: string | undefined
              }
            | {
                readonly type: "process"
                readonly name?: string | undefined
                readonly match?: "name" | "cmdline" | undefined
                readonly pid?: number | undefined
                readonly state: "running" | "exited"
              }
          readonly when: "matches" | "not_matches"
          readonly mode?: "on_match" | "on_change" | undefined
        }
      | undefined
  }["schedule"]
  readonly condition?: {
    readonly id: string
    readonly title: string
    readonly prompt: string
    readonly schedule:
      | { readonly type: "once"; readonly at: number }
      | { readonly type: "interval"; readonly everyMs: number }
      | {
          readonly type: "fixed_time"
          readonly timeOfDay: string
          readonly timeZone: string
          readonly weekdays: ReadonlyArray<number>
        }
      | {
          readonly type: "mcp_event"
          readonly server: string
          readonly event: string
          readonly arguments?: { readonly [x: string]: JsonValue }
        }
    readonly condition?:
      | {
          readonly probe:
            | {
                readonly type: "http"
                readonly url: string
                readonly method?: "GET" | "HEAD" | undefined
                readonly expect_status?: number | ReadonlyArray<number> | undefined
                readonly json_path?: string | undefined
                readonly equals?: string | number | boolean | undefined
                readonly contains?: string | undefined
              }
            | {
                readonly type: "process"
                readonly name?: string | undefined
                readonly match?: "name" | "cmdline" | undefined
                readonly pid?: number | undefined
                readonly state: "running" | "exited"
              }
          readonly when: "matches" | "not_matches"
          readonly mode?: "on_match" | "on_change" | undefined
        }
      | undefined
  }["condition"]
}

export type AutomationCreateOutput = { data: AutomationInfo }["data"]

export type AutomationCreateConditionalInput = {
  readonly sessionID: { readonly sessionID: string }["sessionID"]
  readonly id: {
    readonly id: string
    readonly title: string
    readonly prompt: string
    readonly schedule:
      | { readonly type: "once"; readonly at: number }
      | { readonly type: "interval"; readonly everyMs: number }
      | {
          readonly type: "fixed_time"
          readonly timeOfDay: string
          readonly timeZone: string
          readonly weekdays: ReadonlyArray<number>
        }
      | {
          readonly type: "mcp_event"
          readonly server: string
          readonly event: string
          readonly arguments?: { readonly [x: string]: JsonValue }
        }
    readonly condition: {
      readonly probe:
        | {
            readonly type: "http"
            readonly url: string
            readonly method?: "GET" | "HEAD" | undefined
            readonly expect_status?: number | ReadonlyArray<number> | undefined
            readonly json_path?: string | undefined
            readonly equals?: string | number | boolean | undefined
            readonly contains?: string | undefined
          }
        | {
            readonly type: "process"
            readonly name?: string | undefined
            readonly match?: "name" | "cmdline" | undefined
            readonly pid?: number | undefined
            readonly state: "running" | "exited"
          }
      readonly when: "matches" | "not_matches"
      readonly mode?: "on_match" | "on_change" | undefined
    }
  }["id"]
  readonly title: {
    readonly id: string
    readonly title: string
    readonly prompt: string
    readonly schedule:
      | { readonly type: "once"; readonly at: number }
      | { readonly type: "interval"; readonly everyMs: number }
      | {
          readonly type: "fixed_time"
          readonly timeOfDay: string
          readonly timeZone: string
          readonly weekdays: ReadonlyArray<number>
        }
      | {
          readonly type: "mcp_event"
          readonly server: string
          readonly event: string
          readonly arguments?: { readonly [x: string]: JsonValue }
        }
    readonly condition: {
      readonly probe:
        | {
            readonly type: "http"
            readonly url: string
            readonly method?: "GET" | "HEAD" | undefined
            readonly expect_status?: number | ReadonlyArray<number> | undefined
            readonly json_path?: string | undefined
            readonly equals?: string | number | boolean | undefined
            readonly contains?: string | undefined
          }
        | {
            readonly type: "process"
            readonly name?: string | undefined
            readonly match?: "name" | "cmdline" | undefined
            readonly pid?: number | undefined
            readonly state: "running" | "exited"
          }
      readonly when: "matches" | "not_matches"
      readonly mode?: "on_match" | "on_change" | undefined
    }
  }["title"]
  readonly prompt: {
    readonly id: string
    readonly title: string
    readonly prompt: string
    readonly schedule:
      | { readonly type: "once"; readonly at: number }
      | { readonly type: "interval"; readonly everyMs: number }
      | {
          readonly type: "fixed_time"
          readonly timeOfDay: string
          readonly timeZone: string
          readonly weekdays: ReadonlyArray<number>
        }
      | {
          readonly type: "mcp_event"
          readonly server: string
          readonly event: string
          readonly arguments?: { readonly [x: string]: JsonValue }
        }
    readonly condition: {
      readonly probe:
        | {
            readonly type: "http"
            readonly url: string
            readonly method?: "GET" | "HEAD" | undefined
            readonly expect_status?: number | ReadonlyArray<number> | undefined
            readonly json_path?: string | undefined
            readonly equals?: string | number | boolean | undefined
            readonly contains?: string | undefined
          }
        | {
            readonly type: "process"
            readonly name?: string | undefined
            readonly match?: "name" | "cmdline" | undefined
            readonly pid?: number | undefined
            readonly state: "running" | "exited"
          }
      readonly when: "matches" | "not_matches"
      readonly mode?: "on_match" | "on_change" | undefined
    }
  }["prompt"]
  readonly schedule: {
    readonly id: string
    readonly title: string
    readonly prompt: string
    readonly schedule:
      | { readonly type: "once"; readonly at: number }
      | { readonly type: "interval"; readonly everyMs: number }
      | {
          readonly type: "fixed_time"
          readonly timeOfDay: string
          readonly timeZone: string
          readonly weekdays: ReadonlyArray<number>
        }
      | {
          readonly type: "mcp_event"
          readonly server: string
          readonly event: string
          readonly arguments?: { readonly [x: string]: JsonValue }
        }
    readonly condition: {
      readonly probe:
        | {
            readonly type: "http"
            readonly url: string
            readonly method?: "GET" | "HEAD" | undefined
            readonly expect_status?: number | ReadonlyArray<number> | undefined
            readonly json_path?: string | undefined
            readonly equals?: string | number | boolean | undefined
            readonly contains?: string | undefined
          }
        | {
            readonly type: "process"
            readonly name?: string | undefined
            readonly match?: "name" | "cmdline" | undefined
            readonly pid?: number | undefined
            readonly state: "running" | "exited"
          }
      readonly when: "matches" | "not_matches"
      readonly mode?: "on_match" | "on_change" | undefined
    }
  }["schedule"]
  readonly condition: {
    readonly id: string
    readonly title: string
    readonly prompt: string
    readonly schedule:
      | { readonly type: "once"; readonly at: number }
      | { readonly type: "interval"; readonly everyMs: number }
      | {
          readonly type: "fixed_time"
          readonly timeOfDay: string
          readonly timeZone: string
          readonly weekdays: ReadonlyArray<number>
        }
      | {
          readonly type: "mcp_event"
          readonly server: string
          readonly event: string
          readonly arguments?: { readonly [x: string]: JsonValue }
        }
    readonly condition: {
      readonly probe:
        | {
            readonly type: "http"
            readonly url: string
            readonly method?: "GET" | "HEAD" | undefined
            readonly expect_status?: number | ReadonlyArray<number> | undefined
            readonly json_path?: string | undefined
            readonly equals?: string | number | boolean | undefined
            readonly contains?: string | undefined
          }
        | {
            readonly type: "process"
            readonly name?: string | undefined
            readonly match?: "name" | "cmdline" | undefined
            readonly pid?: number | undefined
            readonly state: "running" | "exited"
          }
      readonly when: "matches" | "not_matches"
      readonly mode?: "on_match" | "on_change" | undefined
    }
  }["condition"]
}

export type AutomationCreateConditionalOutput = { data: AutomationInfo }["data"]

export type AutomationControlInput = {
  readonly sessionID: { readonly sessionID: string; readonly automationID: string }["sessionID"]
  readonly automationID: { readonly sessionID: string; readonly automationID: string }["automationID"]
  readonly enabled: { readonly enabled: boolean }["enabled"]
}

export type AutomationControlOutput = { data: AutomationInfo }["data"]

export type AutomationRunInput = {
  readonly sessionID: { readonly sessionID: string; readonly automationID: string }["sessionID"]
  readonly automationID: { readonly sessionID: string; readonly automationID: string }["automationID"]
  readonly id: { readonly id: string }["id"]
}

export type AutomationRunOutput = { data: AutomationRun }["data"]

export type AutomationHistoryInput = {
  readonly sessionID: { readonly sessionID: string; readonly automationID: string }["sessionID"]
  readonly automationID: { readonly sessionID: string; readonly automationID: string }["automationID"]
}

export type AutomationHistoryOutput = { data: Array<AutomationRun> }["data"]

export type AutomationRemoveInput = {
  readonly sessionID: { readonly sessionID: string; readonly automationID: string }["sessionID"]
  readonly automationID: { readonly sessionID: string; readonly automationID: string }["automationID"]
}

export type AutomationRemoveOutput = void

export type LocationGetInput = {
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
}

export type LocationGetOutput = LocationPublicInfo

export type LocationBootstrapInput = {
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
}

export type LocationBootstrapOutput = {
  location: LocationPublicRef
  data: { models: Array<ModelInfo>; providers: Array<ProviderInfo>; integrations: Array<IntegrationInfo> }
}

export type LocationReloadOutput = void

export type AgentListInput = {
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
}

export type AgentListOutput = { location: LocationPublicRef; data: Array<AgentInfo> }

export type AgentGetInput = {
  readonly agentID: { readonly agentID: string }["agentID"]
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
}

export type AgentGetOutput = { location: LocationPublicRef; data: AgentInfo }

export type ServerCreatorComponentCreatorComponentTestInput = {
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
  readonly sessionID: {
    readonly sessionID: string
    readonly designID: string
    readonly revision: string
    readonly name: string
    readonly description?: string
  }["sessionID"]
  readonly designID: {
    readonly sessionID: string
    readonly designID: string
    readonly revision: string
    readonly name: string
    readonly description?: string
  }["designID"]
  readonly revision: {
    readonly sessionID: string
    readonly designID: string
    readonly revision: string
    readonly name: string
    readonly description?: string
  }["revision"]
  readonly name: {
    readonly sessionID: string
    readonly designID: string
    readonly revision: string
    readonly name: string
    readonly description?: string
  }["name"]
  readonly description?: {
    readonly sessionID: string
    readonly designID: string
    readonly revision: string
    readonly name: string
    readonly description?: string
  }["description"]
}

export type ServerCreatorComponentCreatorComponentTestOutput = {
  location: LocationPublicRef
  data: CreatorComponentPreview
}

export type ServerCreatorComponentCreatorComponentListInput = {
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
}

export type ServerCreatorComponentCreatorComponentListOutput = {
  location: LocationPublicRef
  data: Array<CreatorComponentInfo>
}

export type ServerCreatorComponentCreatorComponentInstallInput = {
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
  readonly sessionID: {
    readonly sessionID: string
    readonly designID: string
    readonly revision: string
    readonly name: string
    readonly description?: string
  }["sessionID"]
  readonly designID: {
    readonly sessionID: string
    readonly designID: string
    readonly revision: string
    readonly name: string
    readonly description?: string
  }["designID"]
  readonly revision: {
    readonly sessionID: string
    readonly designID: string
    readonly revision: string
    readonly name: string
    readonly description?: string
  }["revision"]
  readonly name: {
    readonly sessionID: string
    readonly designID: string
    readonly revision: string
    readonly name: string
    readonly description?: string
  }["name"]
  readonly description?: {
    readonly sessionID: string
    readonly designID: string
    readonly revision: string
    readonly name: string
    readonly description?: string
  }["description"]
}

export type ServerCreatorComponentCreatorComponentInstallOutput = {
  location: LocationPublicRef
  data: CreatorComponentInfo
}

export type ServerCreatorComponentCreatorComponentUpdateInput = {
  readonly componentID: { readonly componentID: string }["componentID"]
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
  readonly expectedVersion: {
    readonly expectedVersion: number
    readonly revision: string
    readonly name?: string
    readonly description?: string
  }["expectedVersion"]
  readonly revision: {
    readonly expectedVersion: number
    readonly revision: string
    readonly name?: string
    readonly description?: string
  }["revision"]
  readonly name?: {
    readonly expectedVersion: number
    readonly revision: string
    readonly name?: string
    readonly description?: string
  }["name"]
  readonly description?: {
    readonly expectedVersion: number
    readonly revision: string
    readonly name?: string
    readonly description?: string
  }["description"]
}

export type ServerCreatorComponentCreatorComponentUpdateOutput = {
  location: LocationPublicRef
  data: CreatorComponentInfo
}

export type ServerCreatorComponentCreatorComponentControlInput = {
  readonly componentID: { readonly componentID: string }["componentID"]
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
  readonly expectedVersion: { readonly expectedVersion: number; readonly enabled: boolean }["expectedVersion"]
  readonly enabled: { readonly expectedVersion: number; readonly enabled: boolean }["enabled"]
}

export type ServerCreatorComponentCreatorComponentControlOutput = {
  location: LocationPublicRef
  data: CreatorComponentInfo
}

export type ServerCreatorComponentCreatorComponentRemoveInput = {
  readonly componentID: { readonly componentID: string }["componentID"]
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
  readonly expectedVersion: { readonly expectedVersion: number }["expectedVersion"]
}

export type ServerCreatorComponentCreatorComponentRemoveOutput = void

export type ServerCreatorComponentCreatorComponentPreviewInput = {
  readonly componentID: { readonly componentID: string }["componentID"]
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
}

export type ServerCreatorComponentCreatorComponentPreviewOutput = {
  location: LocationPublicRef
  data: CreatorComponentPreview
}

export type ServerCreatorPluginCreatorPluginListInput = {
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
}

export type ServerCreatorPluginCreatorPluginListOutput = {
  location: LocationPublicRef
  data: Array<{
    sessionID: string
    designID: string
    revision: string
    name: string
    entry: string
    capabilities: Array<string>
    id: string
    packageName: string
    packageVersion: string
    enabled: boolean
    version: number
    created: number | "Infinity" | "-Infinity" | "NaN"
    report?: {
      passed: boolean
      time: number | "Infinity" | "-Infinity" | "NaN"
      message: string
      pluginID?: string
      tools: Array<string>
    }
    scope?: "project" | "server"
    panel?: {
      presentation?: {
        shortcut?: "text" | "icon" | "both" | "hidden"
        icon?: "grid-plus" | "search" | "folder" | "terminal" | "globe"
        color?: "neutral" | "accent" | "red" | "green" | "amber"
        placement?: "right" | "center" | "workspace"
      }
      title: string
      actions: Array<{
        label: string
        input: { [x: string]: JsonValue }
        row?: { from: number; list: string; key: string; parameter: string }
      }>
    }
    runtime: "disabled" | "pending" | "active" | "failed"
    error?: string
  }>
}

export type ServerCreatorPluginCreatorPluginCandidatesInput = {
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
}

export type ServerCreatorPluginCreatorPluginCandidatesOutput = {
  location: LocationPublicRef
  data: Array<{
    sessionID: string
    designID: string
    revision: string
    name: string
    entry: string
    capabilities: Array<string>
  }>
}

export type ServerCreatorPluginCreatorPluginReviewInput = {
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
  readonly sessionID: { readonly sessionID: string; readonly designID: string; readonly revision: string }["sessionID"]
  readonly designID: { readonly sessionID: string; readonly designID: string; readonly revision: string }["designID"]
  readonly revision: { readonly sessionID: string; readonly designID: string; readonly revision: string }["revision"]
}

export type ServerCreatorPluginCreatorPluginReviewOutput = {
  location: LocationPublicRef
  data: {
    sessionID: string
    designID: string
    revision: string
    name: string
    entry: string
    capabilities: Array<string>
    packageName: string
    packageVersion: string
    files: Array<string>
    bytes: number | "Infinity" | "-Infinity" | "NaN"
    panel?: {
      presentation?: {
        shortcut?: "text" | "icon" | "both" | "hidden"
        icon?: "grid-plus" | "search" | "folder" | "terminal" | "globe"
        color?: "neutral" | "accent" | "red" | "green" | "amber"
        placement?: "right" | "center" | "workspace"
      }
      title: string
      actions: Array<{
        label: string
        input: { [x: string]: JsonValue }
        row?: { from: number; list: string; key: string; parameter: string }
      }>
    }
    supportsServerScope?: boolean
    dependencies: Array<string>
  }
}

export type ServerCreatorPluginCreatorPluginInstallInput = {
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
  readonly sessionID: {
    readonly sessionID: string
    readonly designID: string
    readonly revision: string
    readonly scope?: "project" | "server"
  }["sessionID"]
  readonly designID: {
    readonly sessionID: string
    readonly designID: string
    readonly revision: string
    readonly scope?: "project" | "server"
  }["designID"]
  readonly revision: {
    readonly sessionID: string
    readonly designID: string
    readonly revision: string
    readonly scope?: "project" | "server"
  }["revision"]
  readonly scope?: {
    readonly sessionID: string
    readonly designID: string
    readonly revision: string
    readonly scope?: "project" | "server"
  }["scope"]
}

export type ServerCreatorPluginCreatorPluginInstallOutput = {
  location: LocationPublicRef
  data: {
    sessionID: string
    designID: string
    revision: string
    name: string
    entry: string
    capabilities: Array<string>
    id: string
    packageName: string
    packageVersion: string
    enabled: boolean
    version: number
    created: number | "Infinity" | "-Infinity" | "NaN"
    report?: {
      passed: boolean
      time: number | "Infinity" | "-Infinity" | "NaN"
      message: string
      pluginID?: string
      tools: Array<string>
    }
    scope?: "project" | "server"
    panel?: {
      presentation?: {
        shortcut?: "text" | "icon" | "both" | "hidden"
        icon?: "grid-plus" | "search" | "folder" | "terminal" | "globe"
        color?: "neutral" | "accent" | "red" | "green" | "amber"
        placement?: "right" | "center" | "workspace"
      }
      title: string
      actions: Array<{
        label: string
        input: { [x: string]: JsonValue }
        row?: { from: number; list: string; key: string; parameter: string }
      }>
    }
  }
}

export type ServerCreatorPluginCreatorPluginPanelInput = {
  readonly pluginID: { readonly pluginID: string }["pluginID"]
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
  readonly expectedVersion: {
    readonly expectedVersion: number
    readonly action: number
    readonly selection?: string | undefined
  }["expectedVersion"]
  readonly action: {
    readonly expectedVersion: number
    readonly action: number
    readonly selection?: string | undefined
  }["action"]
  readonly selection?: {
    readonly expectedVersion: number
    readonly action: number
    readonly selection?: string | undefined
  }["selection"]
}

export type ServerCreatorPluginCreatorPluginPanelOutput = { location: LocationPublicRef; data: JsonValue }

export type ServerCreatorPluginCreatorPluginTestInput = {
  readonly pluginID: { readonly pluginID: string }["pluginID"]
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
  readonly expectedVersion: { readonly expectedVersion: number }["expectedVersion"]
}

export type ServerCreatorPluginCreatorPluginTestOutput = {
  location: LocationPublicRef
  data: {
    sessionID: string
    designID: string
    revision: string
    name: string
    entry: string
    capabilities: Array<string>
    id: string
    packageName: string
    packageVersion: string
    enabled: boolean
    version: number
    created: number | "Infinity" | "-Infinity" | "NaN"
    report?: {
      passed: boolean
      time: number | "Infinity" | "-Infinity" | "NaN"
      message: string
      pluginID?: string
      tools: Array<string>
    }
    scope?: "project" | "server"
    panel?: {
      presentation?: {
        shortcut?: "text" | "icon" | "both" | "hidden"
        icon?: "grid-plus" | "search" | "folder" | "terminal" | "globe"
        color?: "neutral" | "accent" | "red" | "green" | "amber"
        placement?: "right" | "center" | "workspace"
      }
      title: string
      actions: Array<{
        label: string
        input: { [x: string]: JsonValue }
        row?: { from: number; list: string; key: string; parameter: string }
      }>
    }
  }
}

export type ServerCreatorPluginCreatorPluginControlInput = {
  readonly pluginID: { readonly pluginID: string }["pluginID"]
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
  readonly expectedVersion: { readonly expectedVersion: number; readonly enabled: boolean }["expectedVersion"]
  readonly enabled: { readonly expectedVersion: number; readonly enabled: boolean }["enabled"]
}

export type ServerCreatorPluginCreatorPluginControlOutput = {
  location: LocationPublicRef
  data: {
    sessionID: string
    designID: string
    revision: string
    name: string
    entry: string
    capabilities: Array<string>
    id: string
    packageName: string
    packageVersion: string
    enabled: boolean
    version: number
    created: number | "Infinity" | "-Infinity" | "NaN"
    report?: {
      passed: boolean
      time: number | "Infinity" | "-Infinity" | "NaN"
      message: string
      pluginID?: string
      tools: Array<string>
    }
    scope?: "project" | "server"
    panel?: {
      presentation?: {
        shortcut?: "text" | "icon" | "both" | "hidden"
        icon?: "grid-plus" | "search" | "folder" | "terminal" | "globe"
        color?: "neutral" | "accent" | "red" | "green" | "amber"
        placement?: "right" | "center" | "workspace"
      }
      title: string
      actions: Array<{
        label: string
        input: { [x: string]: JsonValue }
        row?: { from: number; list: string; key: string; parameter: string }
      }>
    }
  }
}

export type ServerCreatorPluginCreatorPluginRemoveInput = {
  readonly pluginID: { readonly pluginID: string }["pluginID"]
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
  readonly expectedVersion: { readonly expectedVersion: number }["expectedVersion"]
}

export type ServerCreatorPluginCreatorPluginRemoveOutput = void

export type PluginListInput = {
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
}

export type PluginListOutput = { location: LocationPublicRef; data: Array<PluginInfo> }

export type PluginCheckInput = {
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
  readonly target?: { readonly target?: string | undefined }["target"]
}

export type PluginCheckOutput = { location: LocationPublicRef; data: Array<PluginInfo> }

export type PluginUpdateInput = {
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
  readonly targets: { readonly targets: ReadonlyArray<string> }["targets"]
}

export type PluginUpdateOutput = void

export type SessionArchiveInput = {
  readonly sessionID: { readonly sessionID: string }["sessionID"]
  readonly archived: { readonly archived: boolean; readonly force?: boolean | undefined }["archived"]
  readonly force?: { readonly archived: boolean; readonly force?: boolean | undefined }["force"]
}

export type SessionArchiveOutput = void

export type SessionDesignConversationsInput = { readonly directory: { readonly directory: string }["directory"] }

export type SessionDesignConversationsOutput = Array<{
  sessionID: string
  title: string
  updated: number
  designs: Array<{ id: string; name: string; revision: string | null; approvedRevision: string | null; ended: boolean }>
}>

export type SessionListInput = {
  readonly limit?: {
    readonly limit?: number | undefined
    readonly order?: "asc" | "desc" | undefined
    readonly search?: string | undefined
    readonly archived?: "exclude" | "include" | "only" | undefined
    readonly parentID?: string | null | undefined
    readonly directory?: string | undefined
    readonly project?: string | undefined
    readonly worktree?: string | undefined
    readonly subpath?: string | undefined
    readonly cursor?: string | undefined
  }["limit"]
  readonly order?: {
    readonly limit?: number | undefined
    readonly order?: "asc" | "desc" | undefined
    readonly search?: string | undefined
    readonly archived?: "exclude" | "include" | "only" | undefined
    readonly parentID?: string | null | undefined
    readonly directory?: string | undefined
    readonly project?: string | undefined
    readonly worktree?: string | undefined
    readonly subpath?: string | undefined
    readonly cursor?: string | undefined
  }["order"]
  readonly search?: {
    readonly limit?: number | undefined
    readonly order?: "asc" | "desc" | undefined
    readonly search?: string | undefined
    readonly archived?: "exclude" | "include" | "only" | undefined
    readonly parentID?: string | null | undefined
    readonly directory?: string | undefined
    readonly project?: string | undefined
    readonly worktree?: string | undefined
    readonly subpath?: string | undefined
    readonly cursor?: string | undefined
  }["search"]
  readonly archived?: {
    readonly limit?: number | undefined
    readonly order?: "asc" | "desc" | undefined
    readonly search?: string | undefined
    readonly archived?: "exclude" | "include" | "only" | undefined
    readonly parentID?: string | null | undefined
    readonly directory?: string | undefined
    readonly project?: string | undefined
    readonly worktree?: string | undefined
    readonly subpath?: string | undefined
    readonly cursor?: string | undefined
  }["archived"]
  readonly parentID?: {
    readonly limit?: number | undefined
    readonly order?: "asc" | "desc" | undefined
    readonly search?: string | undefined
    readonly archived?: "exclude" | "include" | "only" | undefined
    readonly parentID?: string | null | undefined
    readonly directory?: string | undefined
    readonly project?: string | undefined
    readonly worktree?: string | undefined
    readonly subpath?: string | undefined
    readonly cursor?: string | undefined
  }["parentID"]
  readonly directory?: {
    readonly limit?: number | undefined
    readonly order?: "asc" | "desc" | undefined
    readonly search?: string | undefined
    readonly archived?: "exclude" | "include" | "only" | undefined
    readonly parentID?: string | null | undefined
    readonly directory?: string | undefined
    readonly project?: string | undefined
    readonly worktree?: string | undefined
    readonly subpath?: string | undefined
    readonly cursor?: string | undefined
  }["directory"]
  readonly project?: {
    readonly limit?: number | undefined
    readonly order?: "asc" | "desc" | undefined
    readonly search?: string | undefined
    readonly archived?: "exclude" | "include" | "only" | undefined
    readonly parentID?: string | null | undefined
    readonly directory?: string | undefined
    readonly project?: string | undefined
    readonly worktree?: string | undefined
    readonly subpath?: string | undefined
    readonly cursor?: string | undefined
  }["project"]
  readonly worktree?: {
    readonly limit?: number | undefined
    readonly order?: "asc" | "desc" | undefined
    readonly search?: string | undefined
    readonly archived?: "exclude" | "include" | "only" | undefined
    readonly parentID?: string | null | undefined
    readonly directory?: string | undefined
    readonly project?: string | undefined
    readonly worktree?: string | undefined
    readonly subpath?: string | undefined
    readonly cursor?: string | undefined
  }["worktree"]
  readonly subpath?: {
    readonly limit?: number | undefined
    readonly order?: "asc" | "desc" | undefined
    readonly search?: string | undefined
    readonly archived?: "exclude" | "include" | "only" | undefined
    readonly parentID?: string | null | undefined
    readonly directory?: string | undefined
    readonly project?: string | undefined
    readonly worktree?: string | undefined
    readonly subpath?: string | undefined
    readonly cursor?: string | undefined
  }["subpath"]
  readonly cursor?: {
    readonly limit?: number | undefined
    readonly order?: "asc" | "desc" | undefined
    readonly search?: string | undefined
    readonly archived?: "exclude" | "include" | "only" | undefined
    readonly parentID?: string | null | undefined
    readonly directory?: string | undefined
    readonly project?: string | undefined
    readonly worktree?: string | undefined
    readonly subpath?: string | undefined
    readonly cursor?: string | undefined
  }["cursor"]
}

export type SessionListOutput = SessionsResponse

export type SessionStatsInput = {
  readonly from?: {
    readonly from?: number | undefined
    readonly to?: number | undefined
    readonly project?: string | undefined
    readonly worktree?: string | undefined
    readonly scopeDirectory?: string | undefined
    readonly timezone?: string | undefined
    readonly tools?: "none" | "summary" | "detail" | undefined
    readonly series?: "daily" | undefined
  }["from"]
  readonly to?: {
    readonly from?: number | undefined
    readonly to?: number | undefined
    readonly project?: string | undefined
    readonly worktree?: string | undefined
    readonly scopeDirectory?: string | undefined
    readonly timezone?: string | undefined
    readonly tools?: "none" | "summary" | "detail" | undefined
    readonly series?: "daily" | undefined
  }["to"]
  readonly project?: {
    readonly from?: number | undefined
    readonly to?: number | undefined
    readonly project?: string | undefined
    readonly worktree?: string | undefined
    readonly scopeDirectory?: string | undefined
    readonly timezone?: string | undefined
    readonly tools?: "none" | "summary" | "detail" | undefined
    readonly series?: "daily" | undefined
  }["project"]
  readonly worktree?: {
    readonly from?: number | undefined
    readonly to?: number | undefined
    readonly project?: string | undefined
    readonly worktree?: string | undefined
    readonly scopeDirectory?: string | undefined
    readonly timezone?: string | undefined
    readonly tools?: "none" | "summary" | "detail" | undefined
    readonly series?: "daily" | undefined
  }["worktree"]
  readonly scopeDirectory?: {
    readonly from?: number | undefined
    readonly to?: number | undefined
    readonly project?: string | undefined
    readonly worktree?: string | undefined
    readonly scopeDirectory?: string | undefined
    readonly timezone?: string | undefined
    readonly tools?: "none" | "summary" | "detail" | undefined
    readonly series?: "daily" | undefined
  }["scopeDirectory"]
  readonly timezone?: {
    readonly from?: number | undefined
    readonly to?: number | undefined
    readonly project?: string | undefined
    readonly worktree?: string | undefined
    readonly scopeDirectory?: string | undefined
    readonly timezone?: string | undefined
    readonly tools?: "none" | "summary" | "detail" | undefined
    readonly series?: "daily" | undefined
  }["timezone"]
  readonly tools?: {
    readonly from?: number | undefined
    readonly to?: number | undefined
    readonly project?: string | undefined
    readonly worktree?: string | undefined
    readonly scopeDirectory?: string | undefined
    readonly timezone?: string | undefined
    readonly tools?: "none" | "summary" | "detail" | undefined
    readonly series?: "daily" | undefined
  }["tools"]
  readonly series?: {
    readonly from?: number | undefined
    readonly to?: number | undefined
    readonly project?: string | undefined
    readonly worktree?: string | undefined
    readonly scopeDirectory?: string | undefined
    readonly timezone?: string | undefined
    readonly tools?: "none" | "summary" | "detail" | undefined
    readonly series?: "daily" | undefined
  }["series"]
}

export type SessionStatsOutput = { data: SessionStatsInfo }["data"]

export type SessionModelSessionsInput = {
  readonly from: {
    readonly from: number
    readonly to: number
    readonly project?: string | undefined
    readonly worktree?: string | undefined
    readonly scopeDirectory?: string | undefined
    readonly providerID: string
    readonly modelID: string
    readonly variant?: string | undefined
    readonly before?: string | undefined
  }["from"]
  readonly to: {
    readonly from: number
    readonly to: number
    readonly project?: string | undefined
    readonly worktree?: string | undefined
    readonly scopeDirectory?: string | undefined
    readonly providerID: string
    readonly modelID: string
    readonly variant?: string | undefined
    readonly before?: string | undefined
  }["to"]
  readonly project?: {
    readonly from: number
    readonly to: number
    readonly project?: string | undefined
    readonly worktree?: string | undefined
    readonly scopeDirectory?: string | undefined
    readonly providerID: string
    readonly modelID: string
    readonly variant?: string | undefined
    readonly before?: string | undefined
  }["project"]
  readonly worktree?: {
    readonly from: number
    readonly to: number
    readonly project?: string | undefined
    readonly worktree?: string | undefined
    readonly scopeDirectory?: string | undefined
    readonly providerID: string
    readonly modelID: string
    readonly variant?: string | undefined
    readonly before?: string | undefined
  }["worktree"]
  readonly scopeDirectory?: {
    readonly from: number
    readonly to: number
    readonly project?: string | undefined
    readonly worktree?: string | undefined
    readonly scopeDirectory?: string | undefined
    readonly providerID: string
    readonly modelID: string
    readonly variant?: string | undefined
    readonly before?: string | undefined
  }["scopeDirectory"]
  readonly providerID: {
    readonly from: number
    readonly to: number
    readonly project?: string | undefined
    readonly worktree?: string | undefined
    readonly scopeDirectory?: string | undefined
    readonly providerID: string
    readonly modelID: string
    readonly variant?: string | undefined
    readonly before?: string | undefined
  }["providerID"]
  readonly modelID: {
    readonly from: number
    readonly to: number
    readonly project?: string | undefined
    readonly worktree?: string | undefined
    readonly scopeDirectory?: string | undefined
    readonly providerID: string
    readonly modelID: string
    readonly variant?: string | undefined
    readonly before?: string | undefined
  }["modelID"]
  readonly variant?: {
    readonly from: number
    readonly to: number
    readonly project?: string | undefined
    readonly worktree?: string | undefined
    readonly scopeDirectory?: string | undefined
    readonly providerID: string
    readonly modelID: string
    readonly variant?: string | undefined
    readonly before?: string | undefined
  }["variant"]
  readonly before?: {
    readonly from: number
    readonly to: number
    readonly project?: string | undefined
    readonly worktree?: string | undefined
    readonly scopeDirectory?: string | undefined
    readonly providerID: string
    readonly modelID: string
    readonly variant?: string | undefined
    readonly before?: string | undefined
  }["before"]
}

export type SessionModelSessionsOutput = { data: Array<SessionInfo1>; next?: string | null }

export type SessionUsageBackfillOutput = { data: UsageMirrorBackfill }["data"]

export type SessionCreateInput = {
  readonly id?: {
    readonly id?: string | null
    readonly parentID?: string | null
    readonly title?: string | null
    readonly agent?: string | null
    readonly model?: {
      readonly id: string
      readonly providerID: string
      readonly variant?: string
      readonly connection?:
        | { readonly type: "credential"; readonly id: string }
        | { readonly type: "env"; readonly name: string }
    } | null
    readonly location?: { readonly directory: string } | null
    readonly metadata?: { readonly [x: string]: JsonValue } | null
    readonly permissions?: ReadonlyArray<{
      readonly action: string
      readonly resource: string
      readonly effect: "allow" | "deny" | "ask"
    }> | null
  }["id"]
  readonly parentID?: {
    readonly id?: string | null
    readonly parentID?: string | null
    readonly title?: string | null
    readonly agent?: string | null
    readonly model?: {
      readonly id: string
      readonly providerID: string
      readonly variant?: string
      readonly connection?:
        | { readonly type: "credential"; readonly id: string }
        | { readonly type: "env"; readonly name: string }
    } | null
    readonly location?: { readonly directory: string } | null
    readonly metadata?: { readonly [x: string]: JsonValue } | null
    readonly permissions?: ReadonlyArray<{
      readonly action: string
      readonly resource: string
      readonly effect: "allow" | "deny" | "ask"
    }> | null
  }["parentID"]
  readonly title?: {
    readonly id?: string | null
    readonly parentID?: string | null
    readonly title?: string | null
    readonly agent?: string | null
    readonly model?: {
      readonly id: string
      readonly providerID: string
      readonly variant?: string
      readonly connection?:
        | { readonly type: "credential"; readonly id: string }
        | { readonly type: "env"; readonly name: string }
    } | null
    readonly location?: { readonly directory: string } | null
    readonly metadata?: { readonly [x: string]: JsonValue } | null
    readonly permissions?: ReadonlyArray<{
      readonly action: string
      readonly resource: string
      readonly effect: "allow" | "deny" | "ask"
    }> | null
  }["title"]
  readonly agent?: {
    readonly id?: string | null
    readonly parentID?: string | null
    readonly title?: string | null
    readonly agent?: string | null
    readonly model?: {
      readonly id: string
      readonly providerID: string
      readonly variant?: string
      readonly connection?:
        | { readonly type: "credential"; readonly id: string }
        | { readonly type: "env"; readonly name: string }
    } | null
    readonly location?: { readonly directory: string } | null
    readonly metadata?: { readonly [x: string]: JsonValue } | null
    readonly permissions?: ReadonlyArray<{
      readonly action: string
      readonly resource: string
      readonly effect: "allow" | "deny" | "ask"
    }> | null
  }["agent"]
  readonly model?: {
    readonly id?: string | null
    readonly parentID?: string | null
    readonly title?: string | null
    readonly agent?: string | null
    readonly model?: {
      readonly id: string
      readonly providerID: string
      readonly variant?: string
      readonly connection?:
        | { readonly type: "credential"; readonly id: string }
        | { readonly type: "env"; readonly name: string }
    } | null
    readonly location?: { readonly directory: string } | null
    readonly metadata?: { readonly [x: string]: JsonValue } | null
    readonly permissions?: ReadonlyArray<{
      readonly action: string
      readonly resource: string
      readonly effect: "allow" | "deny" | "ask"
    }> | null
  }["model"]
  readonly location?: {
    readonly id?: string | null
    readonly parentID?: string | null
    readonly title?: string | null
    readonly agent?: string | null
    readonly model?: {
      readonly id: string
      readonly providerID: string
      readonly variant?: string
      readonly connection?:
        | { readonly type: "credential"; readonly id: string }
        | { readonly type: "env"; readonly name: string }
    } | null
    readonly location?: { readonly directory: string } | null
    readonly metadata?: { readonly [x: string]: JsonValue } | null
    readonly permissions?: ReadonlyArray<{
      readonly action: string
      readonly resource: string
      readonly effect: "allow" | "deny" | "ask"
    }> | null
  }["location"]
  readonly metadata?: {
    readonly id?: string | null
    readonly parentID?: string | null
    readonly title?: string | null
    readonly agent?: string | null
    readonly model?: {
      readonly id: string
      readonly providerID: string
      readonly variant?: string
      readonly connection?:
        | { readonly type: "credential"; readonly id: string }
        | { readonly type: "env"; readonly name: string }
    } | null
    readonly location?: { readonly directory: string } | null
    readonly metadata?: { readonly [x: string]: JsonValue } | null
    readonly permissions?: ReadonlyArray<{
      readonly action: string
      readonly resource: string
      readonly effect: "allow" | "deny" | "ask"
    }> | null
  }["metadata"]
  readonly permissions?: {
    readonly id?: string | null
    readonly parentID?: string | null
    readonly title?: string | null
    readonly agent?: string | null
    readonly model?: {
      readonly id: string
      readonly providerID: string
      readonly variant?: string
      readonly connection?:
        | { readonly type: "credential"; readonly id: string }
        | { readonly type: "env"; readonly name: string }
    } | null
    readonly location?: { readonly directory: string } | null
    readonly metadata?: { readonly [x: string]: JsonValue } | null
    readonly permissions?: ReadonlyArray<{
      readonly action: string
      readonly resource: string
      readonly effect: "allow" | "deny" | "ask"
    }> | null
  }["permissions"]
}

export type SessionCreateOutput = { data: SessionInfo1 }["data"]

export type SessionImportInput = {
  readonly info: {
    readonly info: {
      readonly id: string
      readonly parentID?: string
      readonly fork?: {
        readonly sessionID: string
        readonly boundary:
          | { readonly type: "before"; readonly messageID: string }
          | { readonly type: "through"; readonly messageID: string }
      }
      readonly projectID: string
      readonly agent?: string
      readonly model?: {
        readonly id: string
        readonly providerID: string
        readonly variant?: string
        readonly connection?:
          | { readonly type: "credential"; readonly id: string }
          | { readonly type: "env"; readonly name: string }
      }
      readonly cost: number
      readonly tokens: {
        readonly input: number
        readonly output: number
        readonly reasoning: number
        readonly cache: { readonly read: number; readonly write: number }
      }
      readonly outcome?: "succeeded" | "failed" | "interrupted"
      readonly time: {
        readonly created: number
        readonly updated: number
        readonly idle?: number
        readonly viewed?: number
        readonly archived?: number
      }
      readonly title?: string
      readonly share?: { readonly url: string }
      readonly subpath?: string
      readonly metadata?: { readonly [x: string]: JsonValue }
      readonly permissions?: ReadonlyArray<{
        readonly action: string
        readonly resource: string
        readonly effect: "allow" | "deny" | "ask"
      }>
      readonly revert?: {
        readonly messageID: string
        readonly partID?: string
        readonly snapshot?: string
        readonly files?: ReadonlyArray<{
          readonly file: string
          readonly patch: string
          readonly additions: number
          readonly deletions: number
          readonly status: "added" | "deleted" | "modified"
        }>
      }
      readonly location: { readonly directory: string }
    }
    readonly messages: ReadonlyArray<
      | {
          readonly id: string
          readonly metadata?: { readonly [x: string]: JsonValue }
          readonly time: { readonly created: number }
          readonly type: "agent-switched"
          readonly agent: string
          readonly previous?: string
        }
      | {
          readonly id: string
          readonly metadata?: { readonly [x: string]: JsonValue }
          readonly time: { readonly created: number }
          readonly type: "model-switched"
          readonly model: {
            readonly id: string
            readonly providerID: string
            readonly variant?: string
            readonly connection?:
              | { readonly type: "credential"; readonly id: string }
              | { readonly type: "env"; readonly name: string }
          }
          readonly previous?: {
            readonly id: string
            readonly providerID: string
            readonly variant?: string
            readonly connection?:
              | { readonly type: "credential"; readonly id: string }
              | { readonly type: "env"; readonly name: string }
          }
        }
      | {
          readonly id: string
          readonly metadata?: { readonly [x: string]: JsonValue }
          readonly time: { readonly created: number }
          readonly type: "location-switched"
          readonly projectID?: string
          readonly subpath?: string
          readonly location: { readonly directory: string }
          readonly previous?: {
            readonly location: { readonly directory: string }
            readonly projectID?: string
            readonly subpath?: string
          } | null
        }
      | {
          readonly id: string
          readonly metadata?: { readonly [x: string]: JsonValue }
          readonly time: { readonly created: number }
          readonly text: string
          readonly files?: ReadonlyArray<{
            readonly data: string
            readonly mime: string
            readonly source: { readonly type: "inline" } | { readonly type: "uri"; readonly uri: string }
            readonly name?: string
            readonly description?: string
            readonly mention?: { readonly start: number; readonly end: number; readonly text: string }
          }>
          readonly agents?: ReadonlyArray<{
            readonly name: string
            readonly mention?: { readonly start: number; readonly end: number; readonly text: string }
          }>
          readonly skills?: ReadonlyArray<{
            readonly id: string
            readonly name: string
            readonly text?: string
            readonly mention?: { readonly start: number; readonly end: number; readonly text: string }
          }>
          readonly type: "user"
        }
      | {
          readonly id: string
          readonly metadata?: { readonly [x: string]: JsonValue }
          readonly time: { readonly created: number }
          readonly text: string
          readonly description?: string
          readonly type: "synthetic"
        }
      | {
          readonly id: string
          readonly metadata?: { readonly [x: string]: JsonValue }
          readonly time: { readonly created: number }
          readonly type: "system"
          readonly text: string
          readonly description?: string
        }
      | {
          readonly id: string
          readonly metadata?: { readonly [x: string]: JsonValue }
          readonly time: { readonly created: number }
          readonly type: "skill"
          readonly skill: string
          readonly name: string
          readonly text: string
        }
      | {
          readonly id: string
          readonly metadata?: { readonly [x: string]: JsonValue }
          readonly time: { readonly created: number; readonly completed?: number }
          readonly type: "shell"
          readonly shellID: string
          readonly command: string
          readonly status: "running" | "exited" | "timeout" | "killed"
          readonly exit?: number | "Infinity" | "-Infinity" | "NaN"
          readonly output?: {
            readonly output: string
            readonly cursor: number
            readonly size: number
            readonly truncated: boolean
          }
        }
      | {
          readonly id: string
          readonly metadata?: { readonly [x: string]: JsonValue }
          readonly time: {
            readonly created: number
            readonly first?: number
            readonly streamed?: number
            readonly completed?: number
          }
          readonly type: "assistant"
          readonly agent: string
          readonly model: {
            readonly id: string
            readonly providerID: string
            readonly variant?: string
            readonly connection?:
              | { readonly type: "credential"; readonly id: string }
              | { readonly type: "env"; readonly name: string }
          }
          readonly content: ReadonlyArray<
            | { readonly type: "text"; readonly text: string; readonly state?: { readonly [x: string]: JsonValue } }
            | {
                readonly type: "reasoning"
                readonly text: string
                readonly state?: { readonly [x: string]: JsonValue }
                readonly time?: { readonly created: number; readonly completed?: number }
              }
            | {
                readonly type: "tool"
                readonly id: string
                readonly name: string
                readonly executed?: boolean
                readonly providerState?: { readonly [x: string]: JsonValue }
                readonly providerResultState?: { readonly [x: string]: JsonValue }
                readonly state:
                  | { readonly status: "streaming"; readonly input: string }
                  | {
                      readonly status: "running"
                      readonly input: { readonly [x: string]: JsonValue }
                      readonly metadata: { readonly [x: string]: JsonValue }
                    }
                  | {
                      readonly status: "completed"
                      readonly input: { readonly [x: string]: JsonValue }
                      readonly content: readonly [
                        (
                          | { readonly type: "text"; readonly text: string }
                          | {
                              readonly type: "file"
                              readonly uri: string
                              readonly mime: string
                              readonly name?: string | null
                            }
                        ),
                        ...Array<
                          | { readonly type: "text"; readonly text: string }
                          | {
                              readonly type: "file"
                              readonly uri: string
                              readonly mime: string
                              readonly name?: string | null
                            }
                        >,
                      ]
                      readonly metadata?: { readonly [x: string]: JsonValue }
                    }
                  | {
                      readonly status: "error"
                      readonly input: { readonly [x: string]: JsonValue }
                      readonly error: {
                        readonly type: string
                        readonly message: string
                        readonly status?: number
                        readonly response?: { readonly body: string }
                        readonly provider?: string
                        readonly model?: string
                        readonly url?: string
                      }
                      readonly content?: readonly [
                        (
                          | { readonly type: "text"; readonly text: string }
                          | {
                              readonly type: "file"
                              readonly uri: string
                              readonly mime: string
                              readonly name?: string | null
                            }
                        ),
                        ...Array<
                          | { readonly type: "text"; readonly text: string }
                          | {
                              readonly type: "file"
                              readonly uri: string
                              readonly mime: string
                              readonly name?: string | null
                            }
                        >,
                      ]
                      readonly metadata?: { readonly [x: string]: JsonValue }
                    }
                readonly time: { readonly created: number; readonly ran?: number; readonly completed?: number }
              }
          >
          readonly snapshot?: { readonly start?: string; readonly end?: string; readonly files?: ReadonlyArray<string> }
          readonly finish?: "stop" | "length" | "tool-calls" | "content-filter" | "error" | "unknown"
          readonly rawFinish?: string
          readonly providerState?: { readonly [x: string]: JsonValue }
          readonly cost?: number
          readonly costAssessment?: {
            readonly status: "reported" | "estimated" | "unknown"
            readonly reason?: string
            readonly catalogDigest?: string
          }
          readonly tokens?: {
            readonly input: number
            readonly output: number
            readonly reasoning: number
            readonly cache: { readonly read: number; readonly write: number }
          }
          readonly error?: {
            readonly type: string
            readonly message: string
            readonly status?: number
            readonly response?: { readonly body: string }
            readonly provider?: string
            readonly model?: string
            readonly url?: string
          }
          readonly retry?: {
            readonly attempt: number
            readonly at: number
            readonly error: {
              readonly type: string
              readonly message: string
              readonly status?: number
              readonly response?: { readonly body: string }
              readonly provider?: string
              readonly model?: string
              readonly url?: string
            }
          }
        }
      | (
          | {
              readonly type: "compaction"
              readonly id: string
              readonly metadata?: { readonly [x: string]: JsonValue }
              readonly time: { readonly created: number }
              readonly status: "running"
              readonly reason: "auto" | "manual"
              readonly summary: string
              readonly recent: string
            }
          | {
              readonly type: "compaction"
              readonly id: string
              readonly metadata?: { readonly [x: string]: JsonValue }
              readonly time: { readonly created: number }
              readonly status: "completed"
              readonly reason: "auto" | "manual"
              readonly model?: {
                readonly id: string
                readonly providerID: string
                readonly variant?: string
                readonly connection?:
                  | { readonly type: "credential"; readonly id: string }
                  | { readonly type: "env"; readonly name: string }
              }
              readonly providerState?: { readonly [x: string]: JsonValue }
              readonly summary: string
              readonly recent: string
              readonly providerContext?: {
                readonly version: 1
                readonly provenance: {
                  readonly connection?: string
                  readonly providerID: string
                  readonly provider: string
                  readonly modelID: string
                  readonly route: string
                  readonly protocol: string
                  readonly endpoint: string
                }
                readonly messages: JsonValue
              }
              readonly cost?: number
              readonly tokens?: {
                readonly input: number
                readonly output: number
                readonly reasoning: number
                readonly cache: { readonly read: number; readonly write: number }
              }
            }
          | {
              readonly type: "compaction"
              readonly id: string
              readonly metadata?: { readonly [x: string]: JsonValue }
              readonly time: { readonly created: number }
              readonly status: "failed"
              readonly reason: "auto" | "manual"
              readonly error: {
                readonly type: string
                readonly message: string
                readonly status?: number
                readonly response?: { readonly body: string }
                readonly provider?: string
                readonly model?: string
                readonly url?: string
              }
              readonly cost?: number
              readonly tokens?: {
                readonly input: number
                readonly output: number
                readonly reasoning: number
                readonly cache: { readonly read: number; readonly write: number }
              }
            }
        )
      | {
          readonly id: string
          readonly metadata?: { readonly [x: string]: JsonValue }
          readonly time: { readonly created: number }
          readonly type: "idle"
          readonly outcome: "succeeded" | "failed" | "interrupted"
          readonly error?: {
            readonly type: string
            readonly message: string
            readonly status?: number
            readonly response?: { readonly body: string }
            readonly provider?: string
            readonly model?: string
            readonly url?: string
          }
        }
    >
    readonly location?: { readonly directory: string } | null
  }["info"]
  readonly messages: {
    readonly info: {
      readonly id: string
      readonly parentID?: string
      readonly fork?: {
        readonly sessionID: string
        readonly boundary:
          | { readonly type: "before"; readonly messageID: string }
          | { readonly type: "through"; readonly messageID: string }
      }
      readonly projectID: string
      readonly agent?: string
      readonly model?: {
        readonly id: string
        readonly providerID: string
        readonly variant?: string
        readonly connection?:
          | { readonly type: "credential"; readonly id: string }
          | { readonly type: "env"; readonly name: string }
      }
      readonly cost: number
      readonly tokens: {
        readonly input: number
        readonly output: number
        readonly reasoning: number
        readonly cache: { readonly read: number; readonly write: number }
      }
      readonly outcome?: "succeeded" | "failed" | "interrupted"
      readonly time: {
        readonly created: number
        readonly updated: number
        readonly idle?: number
        readonly viewed?: number
        readonly archived?: number
      }
      readonly title?: string
      readonly share?: { readonly url: string }
      readonly subpath?: string
      readonly metadata?: { readonly [x: string]: JsonValue }
      readonly permissions?: ReadonlyArray<{
        readonly action: string
        readonly resource: string
        readonly effect: "allow" | "deny" | "ask"
      }>
      readonly revert?: {
        readonly messageID: string
        readonly partID?: string
        readonly snapshot?: string
        readonly files?: ReadonlyArray<{
          readonly file: string
          readonly patch: string
          readonly additions: number
          readonly deletions: number
          readonly status: "added" | "deleted" | "modified"
        }>
      }
      readonly location: { readonly directory: string }
    }
    readonly messages: ReadonlyArray<
      | {
          readonly id: string
          readonly metadata?: { readonly [x: string]: JsonValue }
          readonly time: { readonly created: number }
          readonly type: "agent-switched"
          readonly agent: string
          readonly previous?: string
        }
      | {
          readonly id: string
          readonly metadata?: { readonly [x: string]: JsonValue }
          readonly time: { readonly created: number }
          readonly type: "model-switched"
          readonly model: {
            readonly id: string
            readonly providerID: string
            readonly variant?: string
            readonly connection?:
              | { readonly type: "credential"; readonly id: string }
              | { readonly type: "env"; readonly name: string }
          }
          readonly previous?: {
            readonly id: string
            readonly providerID: string
            readonly variant?: string
            readonly connection?:
              | { readonly type: "credential"; readonly id: string }
              | { readonly type: "env"; readonly name: string }
          }
        }
      | {
          readonly id: string
          readonly metadata?: { readonly [x: string]: JsonValue }
          readonly time: { readonly created: number }
          readonly type: "location-switched"
          readonly projectID?: string
          readonly subpath?: string
          readonly location: { readonly directory: string }
          readonly previous?: {
            readonly location: { readonly directory: string }
            readonly projectID?: string
            readonly subpath?: string
          } | null
        }
      | {
          readonly id: string
          readonly metadata?: { readonly [x: string]: JsonValue }
          readonly time: { readonly created: number }
          readonly text: string
          readonly files?: ReadonlyArray<{
            readonly data: string
            readonly mime: string
            readonly source: { readonly type: "inline" } | { readonly type: "uri"; readonly uri: string }
            readonly name?: string
            readonly description?: string
            readonly mention?: { readonly start: number; readonly end: number; readonly text: string }
          }>
          readonly agents?: ReadonlyArray<{
            readonly name: string
            readonly mention?: { readonly start: number; readonly end: number; readonly text: string }
          }>
          readonly skills?: ReadonlyArray<{
            readonly id: string
            readonly name: string
            readonly text?: string
            readonly mention?: { readonly start: number; readonly end: number; readonly text: string }
          }>
          readonly type: "user"
        }
      | {
          readonly id: string
          readonly metadata?: { readonly [x: string]: JsonValue }
          readonly time: { readonly created: number }
          readonly text: string
          readonly description?: string
          readonly type: "synthetic"
        }
      | {
          readonly id: string
          readonly metadata?: { readonly [x: string]: JsonValue }
          readonly time: { readonly created: number }
          readonly type: "system"
          readonly text: string
          readonly description?: string
        }
      | {
          readonly id: string
          readonly metadata?: { readonly [x: string]: JsonValue }
          readonly time: { readonly created: number }
          readonly type: "skill"
          readonly skill: string
          readonly name: string
          readonly text: string
        }
      | {
          readonly id: string
          readonly metadata?: { readonly [x: string]: JsonValue }
          readonly time: { readonly created: number; readonly completed?: number }
          readonly type: "shell"
          readonly shellID: string
          readonly command: string
          readonly status: "running" | "exited" | "timeout" | "killed"
          readonly exit?: number | "Infinity" | "-Infinity" | "NaN"
          readonly output?: {
            readonly output: string
            readonly cursor: number
            readonly size: number
            readonly truncated: boolean
          }
        }
      | {
          readonly id: string
          readonly metadata?: { readonly [x: string]: JsonValue }
          readonly time: {
            readonly created: number
            readonly first?: number
            readonly streamed?: number
            readonly completed?: number
          }
          readonly type: "assistant"
          readonly agent: string
          readonly model: {
            readonly id: string
            readonly providerID: string
            readonly variant?: string
            readonly connection?:
              | { readonly type: "credential"; readonly id: string }
              | { readonly type: "env"; readonly name: string }
          }
          readonly content: ReadonlyArray<
            | { readonly type: "text"; readonly text: string; readonly state?: { readonly [x: string]: JsonValue } }
            | {
                readonly type: "reasoning"
                readonly text: string
                readonly state?: { readonly [x: string]: JsonValue }
                readonly time?: { readonly created: number; readonly completed?: number }
              }
            | {
                readonly type: "tool"
                readonly id: string
                readonly name: string
                readonly executed?: boolean
                readonly providerState?: { readonly [x: string]: JsonValue }
                readonly providerResultState?: { readonly [x: string]: JsonValue }
                readonly state:
                  | { readonly status: "streaming"; readonly input: string }
                  | {
                      readonly status: "running"
                      readonly input: { readonly [x: string]: JsonValue }
                      readonly metadata: { readonly [x: string]: JsonValue }
                    }
                  | {
                      readonly status: "completed"
                      readonly input: { readonly [x: string]: JsonValue }
                      readonly content: readonly [
                        (
                          | { readonly type: "text"; readonly text: string }
                          | {
                              readonly type: "file"
                              readonly uri: string
                              readonly mime: string
                              readonly name?: string | null
                            }
                        ),
                        ...Array<
                          | { readonly type: "text"; readonly text: string }
                          | {
                              readonly type: "file"
                              readonly uri: string
                              readonly mime: string
                              readonly name?: string | null
                            }
                        >,
                      ]
                      readonly metadata?: { readonly [x: string]: JsonValue }
                    }
                  | {
                      readonly status: "error"
                      readonly input: { readonly [x: string]: JsonValue }
                      readonly error: {
                        readonly type: string
                        readonly message: string
                        readonly status?: number
                        readonly response?: { readonly body: string }
                        readonly provider?: string
                        readonly model?: string
                        readonly url?: string
                      }
                      readonly content?: readonly [
                        (
                          | { readonly type: "text"; readonly text: string }
                          | {
                              readonly type: "file"
                              readonly uri: string
                              readonly mime: string
                              readonly name?: string | null
                            }
                        ),
                        ...Array<
                          | { readonly type: "text"; readonly text: string }
                          | {
                              readonly type: "file"
                              readonly uri: string
                              readonly mime: string
                              readonly name?: string | null
                            }
                        >,
                      ]
                      readonly metadata?: { readonly [x: string]: JsonValue }
                    }
                readonly time: { readonly created: number; readonly ran?: number; readonly completed?: number }
              }
          >
          readonly snapshot?: { readonly start?: string; readonly end?: string; readonly files?: ReadonlyArray<string> }
          readonly finish?: "stop" | "length" | "tool-calls" | "content-filter" | "error" | "unknown"
          readonly rawFinish?: string
          readonly providerState?: { readonly [x: string]: JsonValue }
          readonly cost?: number
          readonly costAssessment?: {
            readonly status: "reported" | "estimated" | "unknown"
            readonly reason?: string
            readonly catalogDigest?: string
          }
          readonly tokens?: {
            readonly input: number
            readonly output: number
            readonly reasoning: number
            readonly cache: { readonly read: number; readonly write: number }
          }
          readonly error?: {
            readonly type: string
            readonly message: string
            readonly status?: number
            readonly response?: { readonly body: string }
            readonly provider?: string
            readonly model?: string
            readonly url?: string
          }
          readonly retry?: {
            readonly attempt: number
            readonly at: number
            readonly error: {
              readonly type: string
              readonly message: string
              readonly status?: number
              readonly response?: { readonly body: string }
              readonly provider?: string
              readonly model?: string
              readonly url?: string
            }
          }
        }
      | (
          | {
              readonly type: "compaction"
              readonly id: string
              readonly metadata?: { readonly [x: string]: JsonValue }
              readonly time: { readonly created: number }
              readonly status: "running"
              readonly reason: "auto" | "manual"
              readonly summary: string
              readonly recent: string
            }
          | {
              readonly type: "compaction"
              readonly id: string
              readonly metadata?: { readonly [x: string]: JsonValue }
              readonly time: { readonly created: number }
              readonly status: "completed"
              readonly reason: "auto" | "manual"
              readonly model?: {
                readonly id: string
                readonly providerID: string
                readonly variant?: string
                readonly connection?:
                  | { readonly type: "credential"; readonly id: string }
                  | { readonly type: "env"; readonly name: string }
              }
              readonly providerState?: { readonly [x: string]: JsonValue }
              readonly summary: string
              readonly recent: string
              readonly providerContext?: {
                readonly version: 1
                readonly provenance: {
                  readonly connection?: string
                  readonly providerID: string
                  readonly provider: string
                  readonly modelID: string
                  readonly route: string
                  readonly protocol: string
                  readonly endpoint: string
                }
                readonly messages: JsonValue
              }
              readonly cost?: number
              readonly tokens?: {
                readonly input: number
                readonly output: number
                readonly reasoning: number
                readonly cache: { readonly read: number; readonly write: number }
              }
            }
          | {
              readonly type: "compaction"
              readonly id: string
              readonly metadata?: { readonly [x: string]: JsonValue }
              readonly time: { readonly created: number }
              readonly status: "failed"
              readonly reason: "auto" | "manual"
              readonly error: {
                readonly type: string
                readonly message: string
                readonly status?: number
                readonly response?: { readonly body: string }
                readonly provider?: string
                readonly model?: string
                readonly url?: string
              }
              readonly cost?: number
              readonly tokens?: {
                readonly input: number
                readonly output: number
                readonly reasoning: number
                readonly cache: { readonly read: number; readonly write: number }
              }
            }
        )
      | {
          readonly id: string
          readonly metadata?: { readonly [x: string]: JsonValue }
          readonly time: { readonly created: number }
          readonly type: "idle"
          readonly outcome: "succeeded" | "failed" | "interrupted"
          readonly error?: {
            readonly type: string
            readonly message: string
            readonly status?: number
            readonly response?: { readonly body: string }
            readonly provider?: string
            readonly model?: string
            readonly url?: string
          }
        }
    >
    readonly location?: { readonly directory: string } | null
  }["messages"]
  readonly location?: {
    readonly info: {
      readonly id: string
      readonly parentID?: string
      readonly fork?: {
        readonly sessionID: string
        readonly boundary:
          | { readonly type: "before"; readonly messageID: string }
          | { readonly type: "through"; readonly messageID: string }
      }
      readonly projectID: string
      readonly agent?: string
      readonly model?: {
        readonly id: string
        readonly providerID: string
        readonly variant?: string
        readonly connection?:
          | { readonly type: "credential"; readonly id: string }
          | { readonly type: "env"; readonly name: string }
      }
      readonly cost: number
      readonly tokens: {
        readonly input: number
        readonly output: number
        readonly reasoning: number
        readonly cache: { readonly read: number; readonly write: number }
      }
      readonly outcome?: "succeeded" | "failed" | "interrupted"
      readonly time: {
        readonly created: number
        readonly updated: number
        readonly idle?: number
        readonly viewed?: number
        readonly archived?: number
      }
      readonly title?: string
      readonly share?: { readonly url: string }
      readonly subpath?: string
      readonly metadata?: { readonly [x: string]: JsonValue }
      readonly permissions?: ReadonlyArray<{
        readonly action: string
        readonly resource: string
        readonly effect: "allow" | "deny" | "ask"
      }>
      readonly revert?: {
        readonly messageID: string
        readonly partID?: string
        readonly snapshot?: string
        readonly files?: ReadonlyArray<{
          readonly file: string
          readonly patch: string
          readonly additions: number
          readonly deletions: number
          readonly status: "added" | "deleted" | "modified"
        }>
      }
      readonly location: { readonly directory: string }
    }
    readonly messages: ReadonlyArray<
      | {
          readonly id: string
          readonly metadata?: { readonly [x: string]: JsonValue }
          readonly time: { readonly created: number }
          readonly type: "agent-switched"
          readonly agent: string
          readonly previous?: string
        }
      | {
          readonly id: string
          readonly metadata?: { readonly [x: string]: JsonValue }
          readonly time: { readonly created: number }
          readonly type: "model-switched"
          readonly model: {
            readonly id: string
            readonly providerID: string
            readonly variant?: string
            readonly connection?:
              | { readonly type: "credential"; readonly id: string }
              | { readonly type: "env"; readonly name: string }
          }
          readonly previous?: {
            readonly id: string
            readonly providerID: string
            readonly variant?: string
            readonly connection?:
              | { readonly type: "credential"; readonly id: string }
              | { readonly type: "env"; readonly name: string }
          }
        }
      | {
          readonly id: string
          readonly metadata?: { readonly [x: string]: JsonValue }
          readonly time: { readonly created: number }
          readonly type: "location-switched"
          readonly projectID?: string
          readonly subpath?: string
          readonly location: { readonly directory: string }
          readonly previous?: {
            readonly location: { readonly directory: string }
            readonly projectID?: string
            readonly subpath?: string
          } | null
        }
      | {
          readonly id: string
          readonly metadata?: { readonly [x: string]: JsonValue }
          readonly time: { readonly created: number }
          readonly text: string
          readonly files?: ReadonlyArray<{
            readonly data: string
            readonly mime: string
            readonly source: { readonly type: "inline" } | { readonly type: "uri"; readonly uri: string }
            readonly name?: string
            readonly description?: string
            readonly mention?: { readonly start: number; readonly end: number; readonly text: string }
          }>
          readonly agents?: ReadonlyArray<{
            readonly name: string
            readonly mention?: { readonly start: number; readonly end: number; readonly text: string }
          }>
          readonly skills?: ReadonlyArray<{
            readonly id: string
            readonly name: string
            readonly text?: string
            readonly mention?: { readonly start: number; readonly end: number; readonly text: string }
          }>
          readonly type: "user"
        }
      | {
          readonly id: string
          readonly metadata?: { readonly [x: string]: JsonValue }
          readonly time: { readonly created: number }
          readonly text: string
          readonly description?: string
          readonly type: "synthetic"
        }
      | {
          readonly id: string
          readonly metadata?: { readonly [x: string]: JsonValue }
          readonly time: { readonly created: number }
          readonly type: "system"
          readonly text: string
          readonly description?: string
        }
      | {
          readonly id: string
          readonly metadata?: { readonly [x: string]: JsonValue }
          readonly time: { readonly created: number }
          readonly type: "skill"
          readonly skill: string
          readonly name: string
          readonly text: string
        }
      | {
          readonly id: string
          readonly metadata?: { readonly [x: string]: JsonValue }
          readonly time: { readonly created: number; readonly completed?: number }
          readonly type: "shell"
          readonly shellID: string
          readonly command: string
          readonly status: "running" | "exited" | "timeout" | "killed"
          readonly exit?: number | "Infinity" | "-Infinity" | "NaN"
          readonly output?: {
            readonly output: string
            readonly cursor: number
            readonly size: number
            readonly truncated: boolean
          }
        }
      | {
          readonly id: string
          readonly metadata?: { readonly [x: string]: JsonValue }
          readonly time: {
            readonly created: number
            readonly first?: number
            readonly streamed?: number
            readonly completed?: number
          }
          readonly type: "assistant"
          readonly agent: string
          readonly model: {
            readonly id: string
            readonly providerID: string
            readonly variant?: string
            readonly connection?:
              | { readonly type: "credential"; readonly id: string }
              | { readonly type: "env"; readonly name: string }
          }
          readonly content: ReadonlyArray<
            | { readonly type: "text"; readonly text: string; readonly state?: { readonly [x: string]: JsonValue } }
            | {
                readonly type: "reasoning"
                readonly text: string
                readonly state?: { readonly [x: string]: JsonValue }
                readonly time?: { readonly created: number; readonly completed?: number }
              }
            | {
                readonly type: "tool"
                readonly id: string
                readonly name: string
                readonly executed?: boolean
                readonly providerState?: { readonly [x: string]: JsonValue }
                readonly providerResultState?: { readonly [x: string]: JsonValue }
                readonly state:
                  | { readonly status: "streaming"; readonly input: string }
                  | {
                      readonly status: "running"
                      readonly input: { readonly [x: string]: JsonValue }
                      readonly metadata: { readonly [x: string]: JsonValue }
                    }
                  | {
                      readonly status: "completed"
                      readonly input: { readonly [x: string]: JsonValue }
                      readonly content: readonly [
                        (
                          | { readonly type: "text"; readonly text: string }
                          | {
                              readonly type: "file"
                              readonly uri: string
                              readonly mime: string
                              readonly name?: string | null
                            }
                        ),
                        ...Array<
                          | { readonly type: "text"; readonly text: string }
                          | {
                              readonly type: "file"
                              readonly uri: string
                              readonly mime: string
                              readonly name?: string | null
                            }
                        >,
                      ]
                      readonly metadata?: { readonly [x: string]: JsonValue }
                    }
                  | {
                      readonly status: "error"
                      readonly input: { readonly [x: string]: JsonValue }
                      readonly error: {
                        readonly type: string
                        readonly message: string
                        readonly status?: number
                        readonly response?: { readonly body: string }
                        readonly provider?: string
                        readonly model?: string
                        readonly url?: string
                      }
                      readonly content?: readonly [
                        (
                          | { readonly type: "text"; readonly text: string }
                          | {
                              readonly type: "file"
                              readonly uri: string
                              readonly mime: string
                              readonly name?: string | null
                            }
                        ),
                        ...Array<
                          | { readonly type: "text"; readonly text: string }
                          | {
                              readonly type: "file"
                              readonly uri: string
                              readonly mime: string
                              readonly name?: string | null
                            }
                        >,
                      ]
                      readonly metadata?: { readonly [x: string]: JsonValue }
                    }
                readonly time: { readonly created: number; readonly ran?: number; readonly completed?: number }
              }
          >
          readonly snapshot?: { readonly start?: string; readonly end?: string; readonly files?: ReadonlyArray<string> }
          readonly finish?: "stop" | "length" | "tool-calls" | "content-filter" | "error" | "unknown"
          readonly rawFinish?: string
          readonly providerState?: { readonly [x: string]: JsonValue }
          readonly cost?: number
          readonly costAssessment?: {
            readonly status: "reported" | "estimated" | "unknown"
            readonly reason?: string
            readonly catalogDigest?: string
          }
          readonly tokens?: {
            readonly input: number
            readonly output: number
            readonly reasoning: number
            readonly cache: { readonly read: number; readonly write: number }
          }
          readonly error?: {
            readonly type: string
            readonly message: string
            readonly status?: number
            readonly response?: { readonly body: string }
            readonly provider?: string
            readonly model?: string
            readonly url?: string
          }
          readonly retry?: {
            readonly attempt: number
            readonly at: number
            readonly error: {
              readonly type: string
              readonly message: string
              readonly status?: number
              readonly response?: { readonly body: string }
              readonly provider?: string
              readonly model?: string
              readonly url?: string
            }
          }
        }
      | (
          | {
              readonly type: "compaction"
              readonly id: string
              readonly metadata?: { readonly [x: string]: JsonValue }
              readonly time: { readonly created: number }
              readonly status: "running"
              readonly reason: "auto" | "manual"
              readonly summary: string
              readonly recent: string
            }
          | {
              readonly type: "compaction"
              readonly id: string
              readonly metadata?: { readonly [x: string]: JsonValue }
              readonly time: { readonly created: number }
              readonly status: "completed"
              readonly reason: "auto" | "manual"
              readonly model?: {
                readonly id: string
                readonly providerID: string
                readonly variant?: string
                readonly connection?:
                  | { readonly type: "credential"; readonly id: string }
                  | { readonly type: "env"; readonly name: string }
              }
              readonly providerState?: { readonly [x: string]: JsonValue }
              readonly summary: string
              readonly recent: string
              readonly providerContext?: {
                readonly version: 1
                readonly provenance: {
                  readonly connection?: string
                  readonly providerID: string
                  readonly provider: string
                  readonly modelID: string
                  readonly route: string
                  readonly protocol: string
                  readonly endpoint: string
                }
                readonly messages: JsonValue
              }
              readonly cost?: number
              readonly tokens?: {
                readonly input: number
                readonly output: number
                readonly reasoning: number
                readonly cache: { readonly read: number; readonly write: number }
              }
            }
          | {
              readonly type: "compaction"
              readonly id: string
              readonly metadata?: { readonly [x: string]: JsonValue }
              readonly time: { readonly created: number }
              readonly status: "failed"
              readonly reason: "auto" | "manual"
              readonly error: {
                readonly type: string
                readonly message: string
                readonly status?: number
                readonly response?: { readonly body: string }
                readonly provider?: string
                readonly model?: string
                readonly url?: string
              }
              readonly cost?: number
              readonly tokens?: {
                readonly input: number
                readonly output: number
                readonly reasoning: number
                readonly cache: { readonly read: number; readonly write: number }
              }
            }
        )
      | {
          readonly id: string
          readonly metadata?: { readonly [x: string]: JsonValue }
          readonly time: { readonly created: number }
          readonly type: "idle"
          readonly outcome: "succeeded" | "failed" | "interrupted"
          readonly error?: {
            readonly type: string
            readonly message: string
            readonly status?: number
            readonly response?: { readonly body: string }
            readonly provider?: string
            readonly model?: string
            readonly url?: string
          }
        }
    >
    readonly location?: { readonly directory: string } | null
  }["location"]
}

export type SessionImportOutput = { data: SessionInfo1 }["data"]

export type SessionForeignSourcesOutput = { data: Array<SessionImportSourceInfo> }["data"]

export type SessionForeignListInput = {
  readonly source: {
    readonly source: "opencode" | "claude-code" | "pi" | "omp" | "codex"
    readonly directory?: string | undefined
    readonly limit?: number | undefined
  }["source"]
  readonly directory?: {
    readonly source: "opencode" | "claude-code" | "pi" | "omp" | "codex"
    readonly directory?: string | undefined
    readonly limit?: number | undefined
  }["directory"]
  readonly limit?: {
    readonly source: "opencode" | "claude-code" | "pi" | "omp" | "codex"
    readonly directory?: string | undefined
    readonly limit?: number | undefined
  }["limit"]
}

export type SessionForeignListOutput = { data: Array<SessionImportSummary> }["data"]

export type SessionForeignImportInput = {
  readonly source: {
    readonly source: "opencode" | "claude-code" | "pi" | "omp" | "codex"
    readonly ref: string
    readonly location?: { readonly directory: string } | undefined
  }["source"]
  readonly ref: {
    readonly source: "opencode" | "claude-code" | "pi" | "omp" | "codex"
    readonly ref: string
    readonly location?: { readonly directory: string } | undefined
  }["ref"]
  readonly location?: {
    readonly source: "opencode" | "claude-code" | "pi" | "omp" | "codex"
    readonly ref: string
    readonly location?: { readonly directory: string } | undefined
  }["location"]
}

export type SessionForeignImportOutput = { data: SessionImportResult }["data"]

export type SessionExportInput = {
  readonly sessionID: { readonly sessionID: string }["sessionID"]
  readonly sanitize?: { readonly sanitize?: boolean | undefined }["sanitize"]
}

export type SessionExportOutput = { data: SessionTransferData }["data"]

export type SessionActiveOutput = ActiveSessionsResponse["data"]

export type SessionGetInput = { readonly sessionID: { readonly sessionID: string }["sessionID"] }

export type SessionGetOutput = { data: SessionInfo1 }["data"]

export type SessionObservationInput = {
  readonly sessionID: { readonly sessionID: string }["sessionID"]
  readonly messageID: { readonly messageID: string }["messageID"]
}

export type SessionObservationOutput = { data: SessionObservationInfo }["data"]

export type SessionShareInput = { readonly sessionID: { readonly sessionID: string }["sessionID"] }

export type SessionShareOutput = { data: SessionInfo1 }["data"]

export type SessionUnshareInput = { readonly sessionID: { readonly sessionID: string }["sessionID"] }

export type SessionUnshareOutput = { data: SessionInfo1 }["data"]

export type SessionRebindShareInput = {
  readonly sessionID: { readonly sessionID: string }["sessionID"]
  readonly credentialID: { readonly credentialID: string; readonly orgID: string }["credentialID"]
  readonly orgID: { readonly credentialID: string; readonly orgID: string }["orgID"]
}

export type SessionRebindShareOutput = { data: SessionInfo1 }["data"]

export type SessionArtifactListInput = { readonly sessionID: { readonly sessionID: string }["sessionID"] }

export type SessionArtifactListOutput = {
  data: Array<{
    id: string
    sessionID: string
    title: string
    created: number
    updated: number
    revisions: Array<{ id: string; created: number; entry: string; files: { [x: string]: string } }>
  }>
}["data"]

export type SessionArtifactPublishInput = {
  readonly sessionID: { readonly sessionID: string }["sessionID"]
  readonly source: {
    readonly source: string
    readonly title?: string | undefined
    readonly entry: string
    readonly id?: string | undefined
    readonly expectedRevision?: string | undefined
  }["source"]
  readonly title?: {
    readonly source: string
    readonly title?: string | undefined
    readonly entry: string
    readonly id?: string | undefined
    readonly expectedRevision?: string | undefined
  }["title"]
  readonly entry: {
    readonly source: string
    readonly title?: string | undefined
    readonly entry: string
    readonly id?: string | undefined
    readonly expectedRevision?: string | undefined
  }["entry"]
  readonly id?: {
    readonly source: string
    readonly title?: string | undefined
    readonly entry: string
    readonly id?: string | undefined
    readonly expectedRevision?: string | undefined
  }["id"]
  readonly expectedRevision?: {
    readonly source: string
    readonly title?: string | undefined
    readonly entry: string
    readonly id?: string | undefined
    readonly expectedRevision?: string | undefined
  }["expectedRevision"]
}

export type SessionArtifactPublishOutput = {
  data: {
    id: string
    sessionID: string
    title: string
    created: number
    updated: number
    revisions: Array<{ id: string; created: number; entry: string; files: { [x: string]: string } }>
  }
}["data"]

export type SessionArtifactContentInput = {
  readonly sessionID: {
    readonly sessionID: string
    readonly artifactID: string
    readonly revisionID: string
  }["sessionID"]
  readonly artifactID: {
    readonly sessionID: string
    readonly artifactID: string
    readonly revisionID: string
  }["artifactID"]
  readonly revisionID: {
    readonly sessionID: string
    readonly artifactID: string
    readonly revisionID: string
  }["revisionID"]
  readonly file: { readonly file: string }["file"]
}

export type SessionArtifactContentOutput = { data: string }["data"]

export type SessionMonitorListInput = { readonly sessionID: { readonly sessionID: string }["sessionID"] }

export type SessionMonitorListOutput = { data: Array<MonitorPublicInfo> }["data"]

export type SessionMonitorGetInput = {
  readonly sessionID: { readonly sessionID: string; readonly monitorID: string }["sessionID"]
  readonly monitorID: { readonly sessionID: string; readonly monitorID: string }["monitorID"]
}

export type SessionMonitorGetOutput = { data: MonitorPublicInfo }["data"]

export type SessionMonitorCancelInput = {
  readonly sessionID: { readonly sessionID: string; readonly monitorID: string }["sessionID"]
  readonly monitorID: { readonly sessionID: string; readonly monitorID: string }["monitorID"]
}

export type SessionMonitorCancelOutput = { data: MonitorPublicInfo }["data"]

export type SessionExecutionGraphInput = {
  readonly sessionID: { readonly sessionID: string }["sessionID"]
  readonly shellLimit?: { readonly shellLimit?: number | undefined }["shellLimit"]
}

export type SessionExecutionGraphOutput = { data: ExecutionGraphInfo }["data"]

export type SessionTodoListInput = { readonly sessionID: { readonly sessionID: string }["sessionID"] }

export type SessionTodoListOutput = { data: Array<Todo> }["data"]

export type SessionTodoGraphInput = { readonly sessionID: { readonly sessionID: string }["sessionID"] }

export type SessionTodoGraphOutput = { data: TodoGraph }["data"]

export type SessionTodoReconcileInput = {
  readonly sessionID: { readonly sessionID: string; readonly taskID: string }["sessionID"]
  readonly taskID: { readonly sessionID: string; readonly taskID: string }["taskID"]
  readonly revision?: { readonly revision?: number | undefined }["revision"]
}

export type SessionTodoReconcileOutput = { data: TodoReconciliation }["data"]

export type SessionTodoPrepareIntegrationInput = {
  readonly sessionID: { readonly sessionID: string; readonly taskID: string }["sessionID"]
  readonly taskID: { readonly sessionID: string; readonly taskID: string }["taskID"]
  readonly revision: { readonly revision: number; readonly target: string; readonly targetHead: string }["revision"]
  readonly target: { readonly revision: number; readonly target: string; readonly targetHead: string }["target"]
  readonly targetHead: { readonly revision: number; readonly target: string; readonly targetHead: string }["targetHead"]
}

export type SessionTodoPrepareIntegrationOutput = { data: TodoIntegrationPreparation }["data"]

export type SessionTodoApplyIntegrationInput = {
  readonly sessionID: { readonly sessionID: string; readonly taskID: string }["sessionID"]
  readonly taskID: { readonly sessionID: string; readonly taskID: string }["taskID"]
  readonly requestID: {
    readonly requestID: string
    readonly revision: number
    readonly candidateHead: string
  }["requestID"]
  readonly revision: {
    readonly requestID: string
    readonly revision: number
    readonly candidateHead: string
  }["revision"]
  readonly candidateHead: {
    readonly requestID: string
    readonly revision: number
    readonly candidateHead: string
  }["candidateHead"]
}

export type SessionTodoApplyIntegrationOutput = { data: TodoIntegrationApplication }["data"]

export type SessionGoalGetInput = { readonly sessionID: { readonly sessionID: string }["sessionID"] }

export type SessionGoalGetOutput = { data: SessionGoalInfo | null }["data"]

export type SessionGoalStartInput = {
  readonly sessionID: { readonly sessionID: string }["sessionID"]
  readonly objective: {
    readonly objective: string
    readonly criteria?: ReadonlyArray<string>
    readonly gates?: ReadonlyArray<string>
    readonly maxTurns?: number
    readonly agent?: string
    readonly model?: {
      readonly id: string
      readonly providerID: string
      readonly variant?: string
      readonly connection?:
        | { readonly type: "credential"; readonly id: string }
        | { readonly type: "env"; readonly name: string }
    }
    readonly stopAfter?: "design" | "plan" | "build"
    readonly executePlan?: boolean
  }["objective"]
  readonly criteria?: {
    readonly objective: string
    readonly criteria?: ReadonlyArray<string>
    readonly gates?: ReadonlyArray<string>
    readonly maxTurns?: number
    readonly agent?: string
    readonly model?: {
      readonly id: string
      readonly providerID: string
      readonly variant?: string
      readonly connection?:
        | { readonly type: "credential"; readonly id: string }
        | { readonly type: "env"; readonly name: string }
    }
    readonly stopAfter?: "design" | "plan" | "build"
    readonly executePlan?: boolean
  }["criteria"]
  readonly gates?: {
    readonly objective: string
    readonly criteria?: ReadonlyArray<string>
    readonly gates?: ReadonlyArray<string>
    readonly maxTurns?: number
    readonly agent?: string
    readonly model?: {
      readonly id: string
      readonly providerID: string
      readonly variant?: string
      readonly connection?:
        | { readonly type: "credential"; readonly id: string }
        | { readonly type: "env"; readonly name: string }
    }
    readonly stopAfter?: "design" | "plan" | "build"
    readonly executePlan?: boolean
  }["gates"]
  readonly maxTurns?: {
    readonly objective: string
    readonly criteria?: ReadonlyArray<string>
    readonly gates?: ReadonlyArray<string>
    readonly maxTurns?: number
    readonly agent?: string
    readonly model?: {
      readonly id: string
      readonly providerID: string
      readonly variant?: string
      readonly connection?:
        | { readonly type: "credential"; readonly id: string }
        | { readonly type: "env"; readonly name: string }
    }
    readonly stopAfter?: "design" | "plan" | "build"
    readonly executePlan?: boolean
  }["maxTurns"]
  readonly agent?: {
    readonly objective: string
    readonly criteria?: ReadonlyArray<string>
    readonly gates?: ReadonlyArray<string>
    readonly maxTurns?: number
    readonly agent?: string
    readonly model?: {
      readonly id: string
      readonly providerID: string
      readonly variant?: string
      readonly connection?:
        | { readonly type: "credential"; readonly id: string }
        | { readonly type: "env"; readonly name: string }
    }
    readonly stopAfter?: "design" | "plan" | "build"
    readonly executePlan?: boolean
  }["agent"]
  readonly model?: {
    readonly objective: string
    readonly criteria?: ReadonlyArray<string>
    readonly gates?: ReadonlyArray<string>
    readonly maxTurns?: number
    readonly agent?: string
    readonly model?: {
      readonly id: string
      readonly providerID: string
      readonly variant?: string
      readonly connection?:
        | { readonly type: "credential"; readonly id: string }
        | { readonly type: "env"; readonly name: string }
    }
    readonly stopAfter?: "design" | "plan" | "build"
    readonly executePlan?: boolean
  }["model"]
  readonly stopAfter?: {
    readonly objective: string
    readonly criteria?: ReadonlyArray<string>
    readonly gates?: ReadonlyArray<string>
    readonly maxTurns?: number
    readonly agent?: string
    readonly model?: {
      readonly id: string
      readonly providerID: string
      readonly variant?: string
      readonly connection?:
        | { readonly type: "credential"; readonly id: string }
        | { readonly type: "env"; readonly name: string }
    }
    readonly stopAfter?: "design" | "plan" | "build"
    readonly executePlan?: boolean
  }["stopAfter"]
  readonly executePlan?: {
    readonly objective: string
    readonly criteria?: ReadonlyArray<string>
    readonly gates?: ReadonlyArray<string>
    readonly maxTurns?: number
    readonly agent?: string
    readonly model?: {
      readonly id: string
      readonly providerID: string
      readonly variant?: string
      readonly connection?:
        | { readonly type: "credential"; readonly id: string }
        | { readonly type: "env"; readonly name: string }
    }
    readonly stopAfter?: "design" | "plan" | "build"
    readonly executePlan?: boolean
  }["executePlan"]
}

export type SessionGoalStartOutput = { data: SessionGoalInfo }["data"]

export type SessionGoalControlInput = {
  readonly sessionID: { readonly sessionID: string }["sessionID"]
  readonly action: {
    readonly action: "pause" | "resume" | "drop" | "budget"
    readonly maxTurns?: number
    readonly maxCostUsd?: number | null
    readonly maxTokens?: number | null
  }["action"]
  readonly maxTurns?: {
    readonly action: "pause" | "resume" | "drop" | "budget"
    readonly maxTurns?: number
    readonly maxCostUsd?: number | null
    readonly maxTokens?: number | null
  }["maxTurns"]
  readonly maxCostUsd?: {
    readonly action: "pause" | "resume" | "drop" | "budget"
    readonly maxTurns?: number
    readonly maxCostUsd?: number | null
    readonly maxTokens?: number | null
  }["maxCostUsd"]
  readonly maxTokens?: {
    readonly action: "pause" | "resume" | "drop" | "budget"
    readonly maxTurns?: number
    readonly maxCostUsd?: number | null
    readonly maxTokens?: number | null
  }["maxTokens"]
}

export type SessionGoalControlOutput = { data: SessionGoalInfo | null }["data"]

export type SessionGoalCommandInput = {
  readonly sessionID: { readonly sessionID: string }["sessionID"]
  readonly text: { readonly text: string }["text"]
}

export type SessionGoalCommandOutput = { data: SessionGoalCommandReading }["data"]

export type SessionBudgetGetInput = { readonly sessionID: { readonly sessionID: string }["sessionID"] }

export type SessionBudgetGetOutput = { data: SessionBudgetView }["data"]

export type SessionBudgetUpdateInput = {
  readonly sessionID: { readonly sessionID: string }["sessionID"]
  readonly maxCostUsd?: { readonly maxCostUsd?: number | null; readonly maxTokens?: number | null }["maxCostUsd"]
  readonly maxTokens?: { readonly maxCostUsd?: number | null; readonly maxTokens?: number | null }["maxTokens"]
}

export type SessionBudgetUpdateOutput = { data: SessionBudgetView }["data"]

export type SessionDesignFeedInput = {
  readonly sessionID: { readonly sessionID: string }["sessionID"]
  readonly after?: { readonly after?: number | undefined }["after"]
}

export type SessionDesignFeedOutput = DesignFeedEvent

export type SessionDesignListInput = { readonly sessionID: { readonly sessionID: string }["sessionID"] }

export type SessionDesignListOutput = { data: Array<DesignInfo> }["data"]

export type SessionDesignCreateInput = {
  readonly sessionID: { readonly sessionID: string }["sessionID"]
  readonly name: {
    readonly name: string
    readonly journey: "new" | "existing"
    readonly engine: "html" | "react" | "solid"
    readonly kind: "screen" | "flow" | "comparison" | "deck"
    readonly designSystem?: string | { readonly [x: string]: JsonValue }
    readonly application?: string
    readonly target?: "web" | "app" | "presentation" | "creative"
    readonly artboard?: { readonly width: number; readonly height: number }
    readonly platform?: "ios" | "android"
  }["name"]
  readonly journey: {
    readonly name: string
    readonly journey: "new" | "existing"
    readonly engine: "html" | "react" | "solid"
    readonly kind: "screen" | "flow" | "comparison" | "deck"
    readonly designSystem?: string | { readonly [x: string]: JsonValue }
    readonly application?: string
    readonly target?: "web" | "app" | "presentation" | "creative"
    readonly artboard?: { readonly width: number; readonly height: number }
    readonly platform?: "ios" | "android"
  }["journey"]
  readonly engine: {
    readonly name: string
    readonly journey: "new" | "existing"
    readonly engine: "html" | "react" | "solid"
    readonly kind: "screen" | "flow" | "comparison" | "deck"
    readonly designSystem?: string | { readonly [x: string]: JsonValue }
    readonly application?: string
    readonly target?: "web" | "app" | "presentation" | "creative"
    readonly artboard?: { readonly width: number; readonly height: number }
    readonly platform?: "ios" | "android"
  }["engine"]
  readonly kind: {
    readonly name: string
    readonly journey: "new" | "existing"
    readonly engine: "html" | "react" | "solid"
    readonly kind: "screen" | "flow" | "comparison" | "deck"
    readonly designSystem?: string | { readonly [x: string]: JsonValue }
    readonly application?: string
    readonly target?: "web" | "app" | "presentation" | "creative"
    readonly artboard?: { readonly width: number; readonly height: number }
    readonly platform?: "ios" | "android"
  }["kind"]
  readonly designSystem?: {
    readonly name: string
    readonly journey: "new" | "existing"
    readonly engine: "html" | "react" | "solid"
    readonly kind: "screen" | "flow" | "comparison" | "deck"
    readonly designSystem?: string | { readonly [x: string]: JsonValue }
    readonly application?: string
    readonly target?: "web" | "app" | "presentation" | "creative"
    readonly artboard?: { readonly width: number; readonly height: number }
    readonly platform?: "ios" | "android"
  }["designSystem"]
  readonly application?: {
    readonly name: string
    readonly journey: "new" | "existing"
    readonly engine: "html" | "react" | "solid"
    readonly kind: "screen" | "flow" | "comparison" | "deck"
    readonly designSystem?: string | { readonly [x: string]: JsonValue }
    readonly application?: string
    readonly target?: "web" | "app" | "presentation" | "creative"
    readonly artboard?: { readonly width: number; readonly height: number }
    readonly platform?: "ios" | "android"
  }["application"]
  readonly target?: {
    readonly name: string
    readonly journey: "new" | "existing"
    readonly engine: "html" | "react" | "solid"
    readonly kind: "screen" | "flow" | "comparison" | "deck"
    readonly designSystem?: string | { readonly [x: string]: JsonValue }
    readonly application?: string
    readonly target?: "web" | "app" | "presentation" | "creative"
    readonly artboard?: { readonly width: number; readonly height: number }
    readonly platform?: "ios" | "android"
  }["target"]
  readonly artboard?: {
    readonly name: string
    readonly journey: "new" | "existing"
    readonly engine: "html" | "react" | "solid"
    readonly kind: "screen" | "flow" | "comparison" | "deck"
    readonly designSystem?: string | { readonly [x: string]: JsonValue }
    readonly application?: string
    readonly target?: "web" | "app" | "presentation" | "creative"
    readonly artboard?: { readonly width: number; readonly height: number }
    readonly platform?: "ios" | "android"
  }["artboard"]
  readonly platform?: {
    readonly name: string
    readonly journey: "new" | "existing"
    readonly engine: "html" | "react" | "solid"
    readonly kind: "screen" | "flow" | "comparison" | "deck"
    readonly designSystem?: string | { readonly [x: string]: JsonValue }
    readonly application?: string
    readonly target?: "web" | "app" | "presentation" | "creative"
    readonly artboard?: { readonly width: number; readonly height: number }
    readonly platform?: "ios" | "android"
  }["platform"]
}

export type SessionDesignCreateOutput = { data: DesignInfo }["data"]

export type SessionDesignGetInput = {
  readonly sessionID: { readonly sessionID: string; readonly designID: string }["sessionID"]
  readonly designID: { readonly sessionID: string; readonly designID: string }["designID"]
}

export type SessionDesignGetOutput = { data: DesignInfo }["data"]

export type SessionDesignJobsInput = {
  readonly sessionID: { readonly sessionID: string; readonly designID: string }["sessionID"]
  readonly designID: { readonly sessionID: string; readonly designID: string }["designID"]
}

export type SessionDesignJobsOutput = { data: Array<DesignJob> }["data"]

export type SessionDesignUpdateInput = {
  readonly sessionID: { readonly sessionID: string; readonly designID: string }["sessionID"]
  readonly designID: { readonly sessionID: string; readonly designID: string }["designID"]
  readonly notes?: {
    readonly notes?: ReadonlyArray<{
      readonly feedback: string
      readonly index: number
      readonly status: "resolved" | "partial" | "unresolved" | "accepted"
      readonly reason?: string
      readonly evidence?: { readonly job: string }
    }>
    readonly addressed?: ReadonlyArray<{ readonly feedback: string; readonly index: number; readonly summary: string }>
    readonly by?: "reviewer"
    readonly controls?: ReadonlyArray<{
      readonly id: string
      readonly name: string
      readonly selector: string
      readonly variant?: string
      readonly fields: ReadonlyArray<
        | { readonly id: string; readonly name: string; readonly type: "text"; readonly default: string }
        | { readonly id: string; readonly name: string; readonly type: "boolean"; readonly default: boolean }
        | {
            readonly id: string
            readonly name: string
            readonly type: "number"
            readonly default: number
            readonly min?: number
            readonly max?: number
          }
        | {
            readonly id: string
            readonly name: string
            readonly type: "select"
            readonly default: string
            readonly options: ReadonlyArray<string>
          }
      >
    }>
    readonly presets?: ReadonlyArray<{
      readonly id: string
      readonly name: string
      readonly variant?: string
      readonly values: { readonly [x: string]: { readonly [x: string]: string | number | boolean } }
    }>
    readonly name?: string
    readonly target?: "web" | "app" | "presentation" | "creative"
    readonly artboard?: { readonly width: number; readonly height: number }
    readonly platform?: "ios" | "android"
    readonly brief?: {
      readonly objective: string
      readonly audience: string
      readonly content: string
      readonly constraints: string
      readonly references: ReadonlyArray<string>
    }
    readonly decisions?: ReadonlyArray<{
      readonly id: string
      readonly text: string
      readonly revision?: string
      readonly feedback?: string
    }>
    readonly questions?: ReadonlyArray<string>
    readonly scenarios?: ReadonlyArray<{
      readonly params?: { readonly [x: string]: { readonly [x: string]: string | number | boolean } }
      readonly device?: {
        readonly battery?: { readonly level: number | "Infinity" | "-Infinity" | "NaN"; readonly charging: boolean }
        readonly network?: "online" | "slow" | "offline"
        readonly location?: {
          readonly latitude: number | "Infinity" | "-Infinity" | "NaN"
          readonly longitude: number | "Infinity" | "-Infinity" | "NaN"
          readonly accuracy?: number | "Infinity" | "-Infinity" | "NaN"
        }
        readonly orientation?: {
          readonly alpha: number | "Infinity" | "-Infinity" | "NaN"
          readonly beta: number | "Infinity" | "-Infinity" | "NaN"
          readonly gamma: number | "Infinity" | "-Infinity" | "NaN"
        }
        readonly clock?: string
      }
      readonly id: string
      readonly name: string
      readonly variant?: string
      readonly screen?: string
      readonly selector: string
      readonly state: "loading" | "empty" | "error" | "populated" | "edge"
      readonly actions: ReadonlyArray<{
        readonly selector: string
        readonly action: "click" | "fill" | "press"
        readonly value?: string
      }>
      readonly notApplicable?: string
    }>
    readonly targets?: ReadonlyArray<{ readonly path: string; readonly role: string }>
    readonly designSystem?: string | { readonly [x: string]: JsonValue }
    readonly entry?: string
    readonly tweaks?: { readonly [x: string]: string }
  }["notes"]
  readonly addressed?: {
    readonly notes?: ReadonlyArray<{
      readonly feedback: string
      readonly index: number
      readonly status: "resolved" | "partial" | "unresolved" | "accepted"
      readonly reason?: string
      readonly evidence?: { readonly job: string }
    }>
    readonly addressed?: ReadonlyArray<{ readonly feedback: string; readonly index: number; readonly summary: string }>
    readonly by?: "reviewer"
    readonly controls?: ReadonlyArray<{
      readonly id: string
      readonly name: string
      readonly selector: string
      readonly variant?: string
      readonly fields: ReadonlyArray<
        | { readonly id: string; readonly name: string; readonly type: "text"; readonly default: string }
        | { readonly id: string; readonly name: string; readonly type: "boolean"; readonly default: boolean }
        | {
            readonly id: string
            readonly name: string
            readonly type: "number"
            readonly default: number
            readonly min?: number
            readonly max?: number
          }
        | {
            readonly id: string
            readonly name: string
            readonly type: "select"
            readonly default: string
            readonly options: ReadonlyArray<string>
          }
      >
    }>
    readonly presets?: ReadonlyArray<{
      readonly id: string
      readonly name: string
      readonly variant?: string
      readonly values: { readonly [x: string]: { readonly [x: string]: string | number | boolean } }
    }>
    readonly name?: string
    readonly target?: "web" | "app" | "presentation" | "creative"
    readonly artboard?: { readonly width: number; readonly height: number }
    readonly platform?: "ios" | "android"
    readonly brief?: {
      readonly objective: string
      readonly audience: string
      readonly content: string
      readonly constraints: string
      readonly references: ReadonlyArray<string>
    }
    readonly decisions?: ReadonlyArray<{
      readonly id: string
      readonly text: string
      readonly revision?: string
      readonly feedback?: string
    }>
    readonly questions?: ReadonlyArray<string>
    readonly scenarios?: ReadonlyArray<{
      readonly params?: { readonly [x: string]: { readonly [x: string]: string | number | boolean } }
      readonly device?: {
        readonly battery?: { readonly level: number | "Infinity" | "-Infinity" | "NaN"; readonly charging: boolean }
        readonly network?: "online" | "slow" | "offline"
        readonly location?: {
          readonly latitude: number | "Infinity" | "-Infinity" | "NaN"
          readonly longitude: number | "Infinity" | "-Infinity" | "NaN"
          readonly accuracy?: number | "Infinity" | "-Infinity" | "NaN"
        }
        readonly orientation?: {
          readonly alpha: number | "Infinity" | "-Infinity" | "NaN"
          readonly beta: number | "Infinity" | "-Infinity" | "NaN"
          readonly gamma: number | "Infinity" | "-Infinity" | "NaN"
        }
        readonly clock?: string
      }
      readonly id: string
      readonly name: string
      readonly variant?: string
      readonly screen?: string
      readonly selector: string
      readonly state: "loading" | "empty" | "error" | "populated" | "edge"
      readonly actions: ReadonlyArray<{
        readonly selector: string
        readonly action: "click" | "fill" | "press"
        readonly value?: string
      }>
      readonly notApplicable?: string
    }>
    readonly targets?: ReadonlyArray<{ readonly path: string; readonly role: string }>
    readonly designSystem?: string | { readonly [x: string]: JsonValue }
    readonly entry?: string
    readonly tweaks?: { readonly [x: string]: string }
  }["addressed"]
  readonly by?: {
    readonly notes?: ReadonlyArray<{
      readonly feedback: string
      readonly index: number
      readonly status: "resolved" | "partial" | "unresolved" | "accepted"
      readonly reason?: string
      readonly evidence?: { readonly job: string }
    }>
    readonly addressed?: ReadonlyArray<{ readonly feedback: string; readonly index: number; readonly summary: string }>
    readonly by?: "reviewer"
    readonly controls?: ReadonlyArray<{
      readonly id: string
      readonly name: string
      readonly selector: string
      readonly variant?: string
      readonly fields: ReadonlyArray<
        | { readonly id: string; readonly name: string; readonly type: "text"; readonly default: string }
        | { readonly id: string; readonly name: string; readonly type: "boolean"; readonly default: boolean }
        | {
            readonly id: string
            readonly name: string
            readonly type: "number"
            readonly default: number
            readonly min?: number
            readonly max?: number
          }
        | {
            readonly id: string
            readonly name: string
            readonly type: "select"
            readonly default: string
            readonly options: ReadonlyArray<string>
          }
      >
    }>
    readonly presets?: ReadonlyArray<{
      readonly id: string
      readonly name: string
      readonly variant?: string
      readonly values: { readonly [x: string]: { readonly [x: string]: string | number | boolean } }
    }>
    readonly name?: string
    readonly target?: "web" | "app" | "presentation" | "creative"
    readonly artboard?: { readonly width: number; readonly height: number }
    readonly platform?: "ios" | "android"
    readonly brief?: {
      readonly objective: string
      readonly audience: string
      readonly content: string
      readonly constraints: string
      readonly references: ReadonlyArray<string>
    }
    readonly decisions?: ReadonlyArray<{
      readonly id: string
      readonly text: string
      readonly revision?: string
      readonly feedback?: string
    }>
    readonly questions?: ReadonlyArray<string>
    readonly scenarios?: ReadonlyArray<{
      readonly params?: { readonly [x: string]: { readonly [x: string]: string | number | boolean } }
      readonly device?: {
        readonly battery?: { readonly level: number | "Infinity" | "-Infinity" | "NaN"; readonly charging: boolean }
        readonly network?: "online" | "slow" | "offline"
        readonly location?: {
          readonly latitude: number | "Infinity" | "-Infinity" | "NaN"
          readonly longitude: number | "Infinity" | "-Infinity" | "NaN"
          readonly accuracy?: number | "Infinity" | "-Infinity" | "NaN"
        }
        readonly orientation?: {
          readonly alpha: number | "Infinity" | "-Infinity" | "NaN"
          readonly beta: number | "Infinity" | "-Infinity" | "NaN"
          readonly gamma: number | "Infinity" | "-Infinity" | "NaN"
        }
        readonly clock?: string
      }
      readonly id: string
      readonly name: string
      readonly variant?: string
      readonly screen?: string
      readonly selector: string
      readonly state: "loading" | "empty" | "error" | "populated" | "edge"
      readonly actions: ReadonlyArray<{
        readonly selector: string
        readonly action: "click" | "fill" | "press"
        readonly value?: string
      }>
      readonly notApplicable?: string
    }>
    readonly targets?: ReadonlyArray<{ readonly path: string; readonly role: string }>
    readonly designSystem?: string | { readonly [x: string]: JsonValue }
    readonly entry?: string
    readonly tweaks?: { readonly [x: string]: string }
  }["by"]
  readonly controls?: {
    readonly notes?: ReadonlyArray<{
      readonly feedback: string
      readonly index: number
      readonly status: "resolved" | "partial" | "unresolved" | "accepted"
      readonly reason?: string
      readonly evidence?: { readonly job: string }
    }>
    readonly addressed?: ReadonlyArray<{ readonly feedback: string; readonly index: number; readonly summary: string }>
    readonly by?: "reviewer"
    readonly controls?: ReadonlyArray<{
      readonly id: string
      readonly name: string
      readonly selector: string
      readonly variant?: string
      readonly fields: ReadonlyArray<
        | { readonly id: string; readonly name: string; readonly type: "text"; readonly default: string }
        | { readonly id: string; readonly name: string; readonly type: "boolean"; readonly default: boolean }
        | {
            readonly id: string
            readonly name: string
            readonly type: "number"
            readonly default: number
            readonly min?: number
            readonly max?: number
          }
        | {
            readonly id: string
            readonly name: string
            readonly type: "select"
            readonly default: string
            readonly options: ReadonlyArray<string>
          }
      >
    }>
    readonly presets?: ReadonlyArray<{
      readonly id: string
      readonly name: string
      readonly variant?: string
      readonly values: { readonly [x: string]: { readonly [x: string]: string | number | boolean } }
    }>
    readonly name?: string
    readonly target?: "web" | "app" | "presentation" | "creative"
    readonly artboard?: { readonly width: number; readonly height: number }
    readonly platform?: "ios" | "android"
    readonly brief?: {
      readonly objective: string
      readonly audience: string
      readonly content: string
      readonly constraints: string
      readonly references: ReadonlyArray<string>
    }
    readonly decisions?: ReadonlyArray<{
      readonly id: string
      readonly text: string
      readonly revision?: string
      readonly feedback?: string
    }>
    readonly questions?: ReadonlyArray<string>
    readonly scenarios?: ReadonlyArray<{
      readonly params?: { readonly [x: string]: { readonly [x: string]: string | number | boolean } }
      readonly device?: {
        readonly battery?: { readonly level: number | "Infinity" | "-Infinity" | "NaN"; readonly charging: boolean }
        readonly network?: "online" | "slow" | "offline"
        readonly location?: {
          readonly latitude: number | "Infinity" | "-Infinity" | "NaN"
          readonly longitude: number | "Infinity" | "-Infinity" | "NaN"
          readonly accuracy?: number | "Infinity" | "-Infinity" | "NaN"
        }
        readonly orientation?: {
          readonly alpha: number | "Infinity" | "-Infinity" | "NaN"
          readonly beta: number | "Infinity" | "-Infinity" | "NaN"
          readonly gamma: number | "Infinity" | "-Infinity" | "NaN"
        }
        readonly clock?: string
      }
      readonly id: string
      readonly name: string
      readonly variant?: string
      readonly screen?: string
      readonly selector: string
      readonly state: "loading" | "empty" | "error" | "populated" | "edge"
      readonly actions: ReadonlyArray<{
        readonly selector: string
        readonly action: "click" | "fill" | "press"
        readonly value?: string
      }>
      readonly notApplicable?: string
    }>
    readonly targets?: ReadonlyArray<{ readonly path: string; readonly role: string }>
    readonly designSystem?: string | { readonly [x: string]: JsonValue }
    readonly entry?: string
    readonly tweaks?: { readonly [x: string]: string }
  }["controls"]
  readonly presets?: {
    readonly notes?: ReadonlyArray<{
      readonly feedback: string
      readonly index: number
      readonly status: "resolved" | "partial" | "unresolved" | "accepted"
      readonly reason?: string
      readonly evidence?: { readonly job: string }
    }>
    readonly addressed?: ReadonlyArray<{ readonly feedback: string; readonly index: number; readonly summary: string }>
    readonly by?: "reviewer"
    readonly controls?: ReadonlyArray<{
      readonly id: string
      readonly name: string
      readonly selector: string
      readonly variant?: string
      readonly fields: ReadonlyArray<
        | { readonly id: string; readonly name: string; readonly type: "text"; readonly default: string }
        | { readonly id: string; readonly name: string; readonly type: "boolean"; readonly default: boolean }
        | {
            readonly id: string
            readonly name: string
            readonly type: "number"
            readonly default: number
            readonly min?: number
            readonly max?: number
          }
        | {
            readonly id: string
            readonly name: string
            readonly type: "select"
            readonly default: string
            readonly options: ReadonlyArray<string>
          }
      >
    }>
    readonly presets?: ReadonlyArray<{
      readonly id: string
      readonly name: string
      readonly variant?: string
      readonly values: { readonly [x: string]: { readonly [x: string]: string | number | boolean } }
    }>
    readonly name?: string
    readonly target?: "web" | "app" | "presentation" | "creative"
    readonly artboard?: { readonly width: number; readonly height: number }
    readonly platform?: "ios" | "android"
    readonly brief?: {
      readonly objective: string
      readonly audience: string
      readonly content: string
      readonly constraints: string
      readonly references: ReadonlyArray<string>
    }
    readonly decisions?: ReadonlyArray<{
      readonly id: string
      readonly text: string
      readonly revision?: string
      readonly feedback?: string
    }>
    readonly questions?: ReadonlyArray<string>
    readonly scenarios?: ReadonlyArray<{
      readonly params?: { readonly [x: string]: { readonly [x: string]: string | number | boolean } }
      readonly device?: {
        readonly battery?: { readonly level: number | "Infinity" | "-Infinity" | "NaN"; readonly charging: boolean }
        readonly network?: "online" | "slow" | "offline"
        readonly location?: {
          readonly latitude: number | "Infinity" | "-Infinity" | "NaN"
          readonly longitude: number | "Infinity" | "-Infinity" | "NaN"
          readonly accuracy?: number | "Infinity" | "-Infinity" | "NaN"
        }
        readonly orientation?: {
          readonly alpha: number | "Infinity" | "-Infinity" | "NaN"
          readonly beta: number | "Infinity" | "-Infinity" | "NaN"
          readonly gamma: number | "Infinity" | "-Infinity" | "NaN"
        }
        readonly clock?: string
      }
      readonly id: string
      readonly name: string
      readonly variant?: string
      readonly screen?: string
      readonly selector: string
      readonly state: "loading" | "empty" | "error" | "populated" | "edge"
      readonly actions: ReadonlyArray<{
        readonly selector: string
        readonly action: "click" | "fill" | "press"
        readonly value?: string
      }>
      readonly notApplicable?: string
    }>
    readonly targets?: ReadonlyArray<{ readonly path: string; readonly role: string }>
    readonly designSystem?: string | { readonly [x: string]: JsonValue }
    readonly entry?: string
    readonly tweaks?: { readonly [x: string]: string }
  }["presets"]
  readonly name?: {
    readonly notes?: ReadonlyArray<{
      readonly feedback: string
      readonly index: number
      readonly status: "resolved" | "partial" | "unresolved" | "accepted"
      readonly reason?: string
      readonly evidence?: { readonly job: string }
    }>
    readonly addressed?: ReadonlyArray<{ readonly feedback: string; readonly index: number; readonly summary: string }>
    readonly by?: "reviewer"
    readonly controls?: ReadonlyArray<{
      readonly id: string
      readonly name: string
      readonly selector: string
      readonly variant?: string
      readonly fields: ReadonlyArray<
        | { readonly id: string; readonly name: string; readonly type: "text"; readonly default: string }
        | { readonly id: string; readonly name: string; readonly type: "boolean"; readonly default: boolean }
        | {
            readonly id: string
            readonly name: string
            readonly type: "number"
            readonly default: number
            readonly min?: number
            readonly max?: number
          }
        | {
            readonly id: string
            readonly name: string
            readonly type: "select"
            readonly default: string
            readonly options: ReadonlyArray<string>
          }
      >
    }>
    readonly presets?: ReadonlyArray<{
      readonly id: string
      readonly name: string
      readonly variant?: string
      readonly values: { readonly [x: string]: { readonly [x: string]: string | number | boolean } }
    }>
    readonly name?: string
    readonly target?: "web" | "app" | "presentation" | "creative"
    readonly artboard?: { readonly width: number; readonly height: number }
    readonly platform?: "ios" | "android"
    readonly brief?: {
      readonly objective: string
      readonly audience: string
      readonly content: string
      readonly constraints: string
      readonly references: ReadonlyArray<string>
    }
    readonly decisions?: ReadonlyArray<{
      readonly id: string
      readonly text: string
      readonly revision?: string
      readonly feedback?: string
    }>
    readonly questions?: ReadonlyArray<string>
    readonly scenarios?: ReadonlyArray<{
      readonly params?: { readonly [x: string]: { readonly [x: string]: string | number | boolean } }
      readonly device?: {
        readonly battery?: { readonly level: number | "Infinity" | "-Infinity" | "NaN"; readonly charging: boolean }
        readonly network?: "online" | "slow" | "offline"
        readonly location?: {
          readonly latitude: number | "Infinity" | "-Infinity" | "NaN"
          readonly longitude: number | "Infinity" | "-Infinity" | "NaN"
          readonly accuracy?: number | "Infinity" | "-Infinity" | "NaN"
        }
        readonly orientation?: {
          readonly alpha: number | "Infinity" | "-Infinity" | "NaN"
          readonly beta: number | "Infinity" | "-Infinity" | "NaN"
          readonly gamma: number | "Infinity" | "-Infinity" | "NaN"
        }
        readonly clock?: string
      }
      readonly id: string
      readonly name: string
      readonly variant?: string
      readonly screen?: string
      readonly selector: string
      readonly state: "loading" | "empty" | "error" | "populated" | "edge"
      readonly actions: ReadonlyArray<{
        readonly selector: string
        readonly action: "click" | "fill" | "press"
        readonly value?: string
      }>
      readonly notApplicable?: string
    }>
    readonly targets?: ReadonlyArray<{ readonly path: string; readonly role: string }>
    readonly designSystem?: string | { readonly [x: string]: JsonValue }
    readonly entry?: string
    readonly tweaks?: { readonly [x: string]: string }
  }["name"]
  readonly target?: {
    readonly notes?: ReadonlyArray<{
      readonly feedback: string
      readonly index: number
      readonly status: "resolved" | "partial" | "unresolved" | "accepted"
      readonly reason?: string
      readonly evidence?: { readonly job: string }
    }>
    readonly addressed?: ReadonlyArray<{ readonly feedback: string; readonly index: number; readonly summary: string }>
    readonly by?: "reviewer"
    readonly controls?: ReadonlyArray<{
      readonly id: string
      readonly name: string
      readonly selector: string
      readonly variant?: string
      readonly fields: ReadonlyArray<
        | { readonly id: string; readonly name: string; readonly type: "text"; readonly default: string }
        | { readonly id: string; readonly name: string; readonly type: "boolean"; readonly default: boolean }
        | {
            readonly id: string
            readonly name: string
            readonly type: "number"
            readonly default: number
            readonly min?: number
            readonly max?: number
          }
        | {
            readonly id: string
            readonly name: string
            readonly type: "select"
            readonly default: string
            readonly options: ReadonlyArray<string>
          }
      >
    }>
    readonly presets?: ReadonlyArray<{
      readonly id: string
      readonly name: string
      readonly variant?: string
      readonly values: { readonly [x: string]: { readonly [x: string]: string | number | boolean } }
    }>
    readonly name?: string
    readonly target?: "web" | "app" | "presentation" | "creative"
    readonly artboard?: { readonly width: number; readonly height: number }
    readonly platform?: "ios" | "android"
    readonly brief?: {
      readonly objective: string
      readonly audience: string
      readonly content: string
      readonly constraints: string
      readonly references: ReadonlyArray<string>
    }
    readonly decisions?: ReadonlyArray<{
      readonly id: string
      readonly text: string
      readonly revision?: string
      readonly feedback?: string
    }>
    readonly questions?: ReadonlyArray<string>
    readonly scenarios?: ReadonlyArray<{
      readonly params?: { readonly [x: string]: { readonly [x: string]: string | number | boolean } }
      readonly device?: {
        readonly battery?: { readonly level: number | "Infinity" | "-Infinity" | "NaN"; readonly charging: boolean }
        readonly network?: "online" | "slow" | "offline"
        readonly location?: {
          readonly latitude: number | "Infinity" | "-Infinity" | "NaN"
          readonly longitude: number | "Infinity" | "-Infinity" | "NaN"
          readonly accuracy?: number | "Infinity" | "-Infinity" | "NaN"
        }
        readonly orientation?: {
          readonly alpha: number | "Infinity" | "-Infinity" | "NaN"
          readonly beta: number | "Infinity" | "-Infinity" | "NaN"
          readonly gamma: number | "Infinity" | "-Infinity" | "NaN"
        }
        readonly clock?: string
      }
      readonly id: string
      readonly name: string
      readonly variant?: string
      readonly screen?: string
      readonly selector: string
      readonly state: "loading" | "empty" | "error" | "populated" | "edge"
      readonly actions: ReadonlyArray<{
        readonly selector: string
        readonly action: "click" | "fill" | "press"
        readonly value?: string
      }>
      readonly notApplicable?: string
    }>
    readonly targets?: ReadonlyArray<{ readonly path: string; readonly role: string }>
    readonly designSystem?: string | { readonly [x: string]: JsonValue }
    readonly entry?: string
    readonly tweaks?: { readonly [x: string]: string }
  }["target"]
  readonly artboard?: {
    readonly notes?: ReadonlyArray<{
      readonly feedback: string
      readonly index: number
      readonly status: "resolved" | "partial" | "unresolved" | "accepted"
      readonly reason?: string
      readonly evidence?: { readonly job: string }
    }>
    readonly addressed?: ReadonlyArray<{ readonly feedback: string; readonly index: number; readonly summary: string }>
    readonly by?: "reviewer"
    readonly controls?: ReadonlyArray<{
      readonly id: string
      readonly name: string
      readonly selector: string
      readonly variant?: string
      readonly fields: ReadonlyArray<
        | { readonly id: string; readonly name: string; readonly type: "text"; readonly default: string }
        | { readonly id: string; readonly name: string; readonly type: "boolean"; readonly default: boolean }
        | {
            readonly id: string
            readonly name: string
            readonly type: "number"
            readonly default: number
            readonly min?: number
            readonly max?: number
          }
        | {
            readonly id: string
            readonly name: string
            readonly type: "select"
            readonly default: string
            readonly options: ReadonlyArray<string>
          }
      >
    }>
    readonly presets?: ReadonlyArray<{
      readonly id: string
      readonly name: string
      readonly variant?: string
      readonly values: { readonly [x: string]: { readonly [x: string]: string | number | boolean } }
    }>
    readonly name?: string
    readonly target?: "web" | "app" | "presentation" | "creative"
    readonly artboard?: { readonly width: number; readonly height: number }
    readonly platform?: "ios" | "android"
    readonly brief?: {
      readonly objective: string
      readonly audience: string
      readonly content: string
      readonly constraints: string
      readonly references: ReadonlyArray<string>
    }
    readonly decisions?: ReadonlyArray<{
      readonly id: string
      readonly text: string
      readonly revision?: string
      readonly feedback?: string
    }>
    readonly questions?: ReadonlyArray<string>
    readonly scenarios?: ReadonlyArray<{
      readonly params?: { readonly [x: string]: { readonly [x: string]: string | number | boolean } }
      readonly device?: {
        readonly battery?: { readonly level: number | "Infinity" | "-Infinity" | "NaN"; readonly charging: boolean }
        readonly network?: "online" | "slow" | "offline"
        readonly location?: {
          readonly latitude: number | "Infinity" | "-Infinity" | "NaN"
          readonly longitude: number | "Infinity" | "-Infinity" | "NaN"
          readonly accuracy?: number | "Infinity" | "-Infinity" | "NaN"
        }
        readonly orientation?: {
          readonly alpha: number | "Infinity" | "-Infinity" | "NaN"
          readonly beta: number | "Infinity" | "-Infinity" | "NaN"
          readonly gamma: number | "Infinity" | "-Infinity" | "NaN"
        }
        readonly clock?: string
      }
      readonly id: string
      readonly name: string
      readonly variant?: string
      readonly screen?: string
      readonly selector: string
      readonly state: "loading" | "empty" | "error" | "populated" | "edge"
      readonly actions: ReadonlyArray<{
        readonly selector: string
        readonly action: "click" | "fill" | "press"
        readonly value?: string
      }>
      readonly notApplicable?: string
    }>
    readonly targets?: ReadonlyArray<{ readonly path: string; readonly role: string }>
    readonly designSystem?: string | { readonly [x: string]: JsonValue }
    readonly entry?: string
    readonly tweaks?: { readonly [x: string]: string }
  }["artboard"]
  readonly platform?: {
    readonly notes?: ReadonlyArray<{
      readonly feedback: string
      readonly index: number
      readonly status: "resolved" | "partial" | "unresolved" | "accepted"
      readonly reason?: string
      readonly evidence?: { readonly job: string }
    }>
    readonly addressed?: ReadonlyArray<{ readonly feedback: string; readonly index: number; readonly summary: string }>
    readonly by?: "reviewer"
    readonly controls?: ReadonlyArray<{
      readonly id: string
      readonly name: string
      readonly selector: string
      readonly variant?: string
      readonly fields: ReadonlyArray<
        | { readonly id: string; readonly name: string; readonly type: "text"; readonly default: string }
        | { readonly id: string; readonly name: string; readonly type: "boolean"; readonly default: boolean }
        | {
            readonly id: string
            readonly name: string
            readonly type: "number"
            readonly default: number
            readonly min?: number
            readonly max?: number
          }
        | {
            readonly id: string
            readonly name: string
            readonly type: "select"
            readonly default: string
            readonly options: ReadonlyArray<string>
          }
      >
    }>
    readonly presets?: ReadonlyArray<{
      readonly id: string
      readonly name: string
      readonly variant?: string
      readonly values: { readonly [x: string]: { readonly [x: string]: string | number | boolean } }
    }>
    readonly name?: string
    readonly target?: "web" | "app" | "presentation" | "creative"
    readonly artboard?: { readonly width: number; readonly height: number }
    readonly platform?: "ios" | "android"
    readonly brief?: {
      readonly objective: string
      readonly audience: string
      readonly content: string
      readonly constraints: string
      readonly references: ReadonlyArray<string>
    }
    readonly decisions?: ReadonlyArray<{
      readonly id: string
      readonly text: string
      readonly revision?: string
      readonly feedback?: string
    }>
    readonly questions?: ReadonlyArray<string>
    readonly scenarios?: ReadonlyArray<{
      readonly params?: { readonly [x: string]: { readonly [x: string]: string | number | boolean } }
      readonly device?: {
        readonly battery?: { readonly level: number | "Infinity" | "-Infinity" | "NaN"; readonly charging: boolean }
        readonly network?: "online" | "slow" | "offline"
        readonly location?: {
          readonly latitude: number | "Infinity" | "-Infinity" | "NaN"
          readonly longitude: number | "Infinity" | "-Infinity" | "NaN"
          readonly accuracy?: number | "Infinity" | "-Infinity" | "NaN"
        }
        readonly orientation?: {
          readonly alpha: number | "Infinity" | "-Infinity" | "NaN"
          readonly beta: number | "Infinity" | "-Infinity" | "NaN"
          readonly gamma: number | "Infinity" | "-Infinity" | "NaN"
        }
        readonly clock?: string
      }
      readonly id: string
      readonly name: string
      readonly variant?: string
      readonly screen?: string
      readonly selector: string
      readonly state: "loading" | "empty" | "error" | "populated" | "edge"
      readonly actions: ReadonlyArray<{
        readonly selector: string
        readonly action: "click" | "fill" | "press"
        readonly value?: string
      }>
      readonly notApplicable?: string
    }>
    readonly targets?: ReadonlyArray<{ readonly path: string; readonly role: string }>
    readonly designSystem?: string | { readonly [x: string]: JsonValue }
    readonly entry?: string
    readonly tweaks?: { readonly [x: string]: string }
  }["platform"]
  readonly brief?: {
    readonly notes?: ReadonlyArray<{
      readonly feedback: string
      readonly index: number
      readonly status: "resolved" | "partial" | "unresolved" | "accepted"
      readonly reason?: string
      readonly evidence?: { readonly job: string }
    }>
    readonly addressed?: ReadonlyArray<{ readonly feedback: string; readonly index: number; readonly summary: string }>
    readonly by?: "reviewer"
    readonly controls?: ReadonlyArray<{
      readonly id: string
      readonly name: string
      readonly selector: string
      readonly variant?: string
      readonly fields: ReadonlyArray<
        | { readonly id: string; readonly name: string; readonly type: "text"; readonly default: string }
        | { readonly id: string; readonly name: string; readonly type: "boolean"; readonly default: boolean }
        | {
            readonly id: string
            readonly name: string
            readonly type: "number"
            readonly default: number
            readonly min?: number
            readonly max?: number
          }
        | {
            readonly id: string
            readonly name: string
            readonly type: "select"
            readonly default: string
            readonly options: ReadonlyArray<string>
          }
      >
    }>
    readonly presets?: ReadonlyArray<{
      readonly id: string
      readonly name: string
      readonly variant?: string
      readonly values: { readonly [x: string]: { readonly [x: string]: string | number | boolean } }
    }>
    readonly name?: string
    readonly target?: "web" | "app" | "presentation" | "creative"
    readonly artboard?: { readonly width: number; readonly height: number }
    readonly platform?: "ios" | "android"
    readonly brief?: {
      readonly objective: string
      readonly audience: string
      readonly content: string
      readonly constraints: string
      readonly references: ReadonlyArray<string>
    }
    readonly decisions?: ReadonlyArray<{
      readonly id: string
      readonly text: string
      readonly revision?: string
      readonly feedback?: string
    }>
    readonly questions?: ReadonlyArray<string>
    readonly scenarios?: ReadonlyArray<{
      readonly params?: { readonly [x: string]: { readonly [x: string]: string | number | boolean } }
      readonly device?: {
        readonly battery?: { readonly level: number | "Infinity" | "-Infinity" | "NaN"; readonly charging: boolean }
        readonly network?: "online" | "slow" | "offline"
        readonly location?: {
          readonly latitude: number | "Infinity" | "-Infinity" | "NaN"
          readonly longitude: number | "Infinity" | "-Infinity" | "NaN"
          readonly accuracy?: number | "Infinity" | "-Infinity" | "NaN"
        }
        readonly orientation?: {
          readonly alpha: number | "Infinity" | "-Infinity" | "NaN"
          readonly beta: number | "Infinity" | "-Infinity" | "NaN"
          readonly gamma: number | "Infinity" | "-Infinity" | "NaN"
        }
        readonly clock?: string
      }
      readonly id: string
      readonly name: string
      readonly variant?: string
      readonly screen?: string
      readonly selector: string
      readonly state: "loading" | "empty" | "error" | "populated" | "edge"
      readonly actions: ReadonlyArray<{
        readonly selector: string
        readonly action: "click" | "fill" | "press"
        readonly value?: string
      }>
      readonly notApplicable?: string
    }>
    readonly targets?: ReadonlyArray<{ readonly path: string; readonly role: string }>
    readonly designSystem?: string | { readonly [x: string]: JsonValue }
    readonly entry?: string
    readonly tweaks?: { readonly [x: string]: string }
  }["brief"]
  readonly decisions?: {
    readonly notes?: ReadonlyArray<{
      readonly feedback: string
      readonly index: number
      readonly status: "resolved" | "partial" | "unresolved" | "accepted"
      readonly reason?: string
      readonly evidence?: { readonly job: string }
    }>
    readonly addressed?: ReadonlyArray<{ readonly feedback: string; readonly index: number; readonly summary: string }>
    readonly by?: "reviewer"
    readonly controls?: ReadonlyArray<{
      readonly id: string
      readonly name: string
      readonly selector: string
      readonly variant?: string
      readonly fields: ReadonlyArray<
        | { readonly id: string; readonly name: string; readonly type: "text"; readonly default: string }
        | { readonly id: string; readonly name: string; readonly type: "boolean"; readonly default: boolean }
        | {
            readonly id: string
            readonly name: string
            readonly type: "number"
            readonly default: number
            readonly min?: number
            readonly max?: number
          }
        | {
            readonly id: string
            readonly name: string
            readonly type: "select"
            readonly default: string
            readonly options: ReadonlyArray<string>
          }
      >
    }>
    readonly presets?: ReadonlyArray<{
      readonly id: string
      readonly name: string
      readonly variant?: string
      readonly values: { readonly [x: string]: { readonly [x: string]: string | number | boolean } }
    }>
    readonly name?: string
    readonly target?: "web" | "app" | "presentation" | "creative"
    readonly artboard?: { readonly width: number; readonly height: number }
    readonly platform?: "ios" | "android"
    readonly brief?: {
      readonly objective: string
      readonly audience: string
      readonly content: string
      readonly constraints: string
      readonly references: ReadonlyArray<string>
    }
    readonly decisions?: ReadonlyArray<{
      readonly id: string
      readonly text: string
      readonly revision?: string
      readonly feedback?: string
    }>
    readonly questions?: ReadonlyArray<string>
    readonly scenarios?: ReadonlyArray<{
      readonly params?: { readonly [x: string]: { readonly [x: string]: string | number | boolean } }
      readonly device?: {
        readonly battery?: { readonly level: number | "Infinity" | "-Infinity" | "NaN"; readonly charging: boolean }
        readonly network?: "online" | "slow" | "offline"
        readonly location?: {
          readonly latitude: number | "Infinity" | "-Infinity" | "NaN"
          readonly longitude: number | "Infinity" | "-Infinity" | "NaN"
          readonly accuracy?: number | "Infinity" | "-Infinity" | "NaN"
        }
        readonly orientation?: {
          readonly alpha: number | "Infinity" | "-Infinity" | "NaN"
          readonly beta: number | "Infinity" | "-Infinity" | "NaN"
          readonly gamma: number | "Infinity" | "-Infinity" | "NaN"
        }
        readonly clock?: string
      }
      readonly id: string
      readonly name: string
      readonly variant?: string
      readonly screen?: string
      readonly selector: string
      readonly state: "loading" | "empty" | "error" | "populated" | "edge"
      readonly actions: ReadonlyArray<{
        readonly selector: string
        readonly action: "click" | "fill" | "press"
        readonly value?: string
      }>
      readonly notApplicable?: string
    }>
    readonly targets?: ReadonlyArray<{ readonly path: string; readonly role: string }>
    readonly designSystem?: string | { readonly [x: string]: JsonValue }
    readonly entry?: string
    readonly tweaks?: { readonly [x: string]: string }
  }["decisions"]
  readonly questions?: {
    readonly notes?: ReadonlyArray<{
      readonly feedback: string
      readonly index: number
      readonly status: "resolved" | "partial" | "unresolved" | "accepted"
      readonly reason?: string
      readonly evidence?: { readonly job: string }
    }>
    readonly addressed?: ReadonlyArray<{ readonly feedback: string; readonly index: number; readonly summary: string }>
    readonly by?: "reviewer"
    readonly controls?: ReadonlyArray<{
      readonly id: string
      readonly name: string
      readonly selector: string
      readonly variant?: string
      readonly fields: ReadonlyArray<
        | { readonly id: string; readonly name: string; readonly type: "text"; readonly default: string }
        | { readonly id: string; readonly name: string; readonly type: "boolean"; readonly default: boolean }
        | {
            readonly id: string
            readonly name: string
            readonly type: "number"
            readonly default: number
            readonly min?: number
            readonly max?: number
          }
        | {
            readonly id: string
            readonly name: string
            readonly type: "select"
            readonly default: string
            readonly options: ReadonlyArray<string>
          }
      >
    }>
    readonly presets?: ReadonlyArray<{
      readonly id: string
      readonly name: string
      readonly variant?: string
      readonly values: { readonly [x: string]: { readonly [x: string]: string | number | boolean } }
    }>
    readonly name?: string
    readonly target?: "web" | "app" | "presentation" | "creative"
    readonly artboard?: { readonly width: number; readonly height: number }
    readonly platform?: "ios" | "android"
    readonly brief?: {
      readonly objective: string
      readonly audience: string
      readonly content: string
      readonly constraints: string
      readonly references: ReadonlyArray<string>
    }
    readonly decisions?: ReadonlyArray<{
      readonly id: string
      readonly text: string
      readonly revision?: string
      readonly feedback?: string
    }>
    readonly questions?: ReadonlyArray<string>
    readonly scenarios?: ReadonlyArray<{
      readonly params?: { readonly [x: string]: { readonly [x: string]: string | number | boolean } }
      readonly device?: {
        readonly battery?: { readonly level: number | "Infinity" | "-Infinity" | "NaN"; readonly charging: boolean }
        readonly network?: "online" | "slow" | "offline"
        readonly location?: {
          readonly latitude: number | "Infinity" | "-Infinity" | "NaN"
          readonly longitude: number | "Infinity" | "-Infinity" | "NaN"
          readonly accuracy?: number | "Infinity" | "-Infinity" | "NaN"
        }
        readonly orientation?: {
          readonly alpha: number | "Infinity" | "-Infinity" | "NaN"
          readonly beta: number | "Infinity" | "-Infinity" | "NaN"
          readonly gamma: number | "Infinity" | "-Infinity" | "NaN"
        }
        readonly clock?: string
      }
      readonly id: string
      readonly name: string
      readonly variant?: string
      readonly screen?: string
      readonly selector: string
      readonly state: "loading" | "empty" | "error" | "populated" | "edge"
      readonly actions: ReadonlyArray<{
        readonly selector: string
        readonly action: "click" | "fill" | "press"
        readonly value?: string
      }>
      readonly notApplicable?: string
    }>
    readonly targets?: ReadonlyArray<{ readonly path: string; readonly role: string }>
    readonly designSystem?: string | { readonly [x: string]: JsonValue }
    readonly entry?: string
    readonly tweaks?: { readonly [x: string]: string }
  }["questions"]
  readonly scenarios?: {
    readonly notes?: ReadonlyArray<{
      readonly feedback: string
      readonly index: number
      readonly status: "resolved" | "partial" | "unresolved" | "accepted"
      readonly reason?: string
      readonly evidence?: { readonly job: string }
    }>
    readonly addressed?: ReadonlyArray<{ readonly feedback: string; readonly index: number; readonly summary: string }>
    readonly by?: "reviewer"
    readonly controls?: ReadonlyArray<{
      readonly id: string
      readonly name: string
      readonly selector: string
      readonly variant?: string
      readonly fields: ReadonlyArray<
        | { readonly id: string; readonly name: string; readonly type: "text"; readonly default: string }
        | { readonly id: string; readonly name: string; readonly type: "boolean"; readonly default: boolean }
        | {
            readonly id: string
            readonly name: string
            readonly type: "number"
            readonly default: number
            readonly min?: number
            readonly max?: number
          }
        | {
            readonly id: string
            readonly name: string
            readonly type: "select"
            readonly default: string
            readonly options: ReadonlyArray<string>
          }
      >
    }>
    readonly presets?: ReadonlyArray<{
      readonly id: string
      readonly name: string
      readonly variant?: string
      readonly values: { readonly [x: string]: { readonly [x: string]: string | number | boolean } }
    }>
    readonly name?: string
    readonly target?: "web" | "app" | "presentation" | "creative"
    readonly artboard?: { readonly width: number; readonly height: number }
    readonly platform?: "ios" | "android"
    readonly brief?: {
      readonly objective: string
      readonly audience: string
      readonly content: string
      readonly constraints: string
      readonly references: ReadonlyArray<string>
    }
    readonly decisions?: ReadonlyArray<{
      readonly id: string
      readonly text: string
      readonly revision?: string
      readonly feedback?: string
    }>
    readonly questions?: ReadonlyArray<string>
    readonly scenarios?: ReadonlyArray<{
      readonly params?: { readonly [x: string]: { readonly [x: string]: string | number | boolean } }
      readonly device?: {
        readonly battery?: { readonly level: number | "Infinity" | "-Infinity" | "NaN"; readonly charging: boolean }
        readonly network?: "online" | "slow" | "offline"
        readonly location?: {
          readonly latitude: number | "Infinity" | "-Infinity" | "NaN"
          readonly longitude: number | "Infinity" | "-Infinity" | "NaN"
          readonly accuracy?: number | "Infinity" | "-Infinity" | "NaN"
        }
        readonly orientation?: {
          readonly alpha: number | "Infinity" | "-Infinity" | "NaN"
          readonly beta: number | "Infinity" | "-Infinity" | "NaN"
          readonly gamma: number | "Infinity" | "-Infinity" | "NaN"
        }
        readonly clock?: string
      }
      readonly id: string
      readonly name: string
      readonly variant?: string
      readonly screen?: string
      readonly selector: string
      readonly state: "loading" | "empty" | "error" | "populated" | "edge"
      readonly actions: ReadonlyArray<{
        readonly selector: string
        readonly action: "click" | "fill" | "press"
        readonly value?: string
      }>
      readonly notApplicable?: string
    }>
    readonly targets?: ReadonlyArray<{ readonly path: string; readonly role: string }>
    readonly designSystem?: string | { readonly [x: string]: JsonValue }
    readonly entry?: string
    readonly tweaks?: { readonly [x: string]: string }
  }["scenarios"]
  readonly targets?: {
    readonly notes?: ReadonlyArray<{
      readonly feedback: string
      readonly index: number
      readonly status: "resolved" | "partial" | "unresolved" | "accepted"
      readonly reason?: string
      readonly evidence?: { readonly job: string }
    }>
    readonly addressed?: ReadonlyArray<{ readonly feedback: string; readonly index: number; readonly summary: string }>
    readonly by?: "reviewer"
    readonly controls?: ReadonlyArray<{
      readonly id: string
      readonly name: string
      readonly selector: string
      readonly variant?: string
      readonly fields: ReadonlyArray<
        | { readonly id: string; readonly name: string; readonly type: "text"; readonly default: string }
        | { readonly id: string; readonly name: string; readonly type: "boolean"; readonly default: boolean }
        | {
            readonly id: string
            readonly name: string
            readonly type: "number"
            readonly default: number
            readonly min?: number
            readonly max?: number
          }
        | {
            readonly id: string
            readonly name: string
            readonly type: "select"
            readonly default: string
            readonly options: ReadonlyArray<string>
          }
      >
    }>
    readonly presets?: ReadonlyArray<{
      readonly id: string
      readonly name: string
      readonly variant?: string
      readonly values: { readonly [x: string]: { readonly [x: string]: string | number | boolean } }
    }>
    readonly name?: string
    readonly target?: "web" | "app" | "presentation" | "creative"
    readonly artboard?: { readonly width: number; readonly height: number }
    readonly platform?: "ios" | "android"
    readonly brief?: {
      readonly objective: string
      readonly audience: string
      readonly content: string
      readonly constraints: string
      readonly references: ReadonlyArray<string>
    }
    readonly decisions?: ReadonlyArray<{
      readonly id: string
      readonly text: string
      readonly revision?: string
      readonly feedback?: string
    }>
    readonly questions?: ReadonlyArray<string>
    readonly scenarios?: ReadonlyArray<{
      readonly params?: { readonly [x: string]: { readonly [x: string]: string | number | boolean } }
      readonly device?: {
        readonly battery?: { readonly level: number | "Infinity" | "-Infinity" | "NaN"; readonly charging: boolean }
        readonly network?: "online" | "slow" | "offline"
        readonly location?: {
          readonly latitude: number | "Infinity" | "-Infinity" | "NaN"
          readonly longitude: number | "Infinity" | "-Infinity" | "NaN"
          readonly accuracy?: number | "Infinity" | "-Infinity" | "NaN"
        }
        readonly orientation?: {
          readonly alpha: number | "Infinity" | "-Infinity" | "NaN"
          readonly beta: number | "Infinity" | "-Infinity" | "NaN"
          readonly gamma: number | "Infinity" | "-Infinity" | "NaN"
        }
        readonly clock?: string
      }
      readonly id: string
      readonly name: string
      readonly variant?: string
      readonly screen?: string
      readonly selector: string
      readonly state: "loading" | "empty" | "error" | "populated" | "edge"
      readonly actions: ReadonlyArray<{
        readonly selector: string
        readonly action: "click" | "fill" | "press"
        readonly value?: string
      }>
      readonly notApplicable?: string
    }>
    readonly targets?: ReadonlyArray<{ readonly path: string; readonly role: string }>
    readonly designSystem?: string | { readonly [x: string]: JsonValue }
    readonly entry?: string
    readonly tweaks?: { readonly [x: string]: string }
  }["targets"]
  readonly designSystem?: {
    readonly notes?: ReadonlyArray<{
      readonly feedback: string
      readonly index: number
      readonly status: "resolved" | "partial" | "unresolved" | "accepted"
      readonly reason?: string
      readonly evidence?: { readonly job: string }
    }>
    readonly addressed?: ReadonlyArray<{ readonly feedback: string; readonly index: number; readonly summary: string }>
    readonly by?: "reviewer"
    readonly controls?: ReadonlyArray<{
      readonly id: string
      readonly name: string
      readonly selector: string
      readonly variant?: string
      readonly fields: ReadonlyArray<
        | { readonly id: string; readonly name: string; readonly type: "text"; readonly default: string }
        | { readonly id: string; readonly name: string; readonly type: "boolean"; readonly default: boolean }
        | {
            readonly id: string
            readonly name: string
            readonly type: "number"
            readonly default: number
            readonly min?: number
            readonly max?: number
          }
        | {
            readonly id: string
            readonly name: string
            readonly type: "select"
            readonly default: string
            readonly options: ReadonlyArray<string>
          }
      >
    }>
    readonly presets?: ReadonlyArray<{
      readonly id: string
      readonly name: string
      readonly variant?: string
      readonly values: { readonly [x: string]: { readonly [x: string]: string | number | boolean } }
    }>
    readonly name?: string
    readonly target?: "web" | "app" | "presentation" | "creative"
    readonly artboard?: { readonly width: number; readonly height: number }
    readonly platform?: "ios" | "android"
    readonly brief?: {
      readonly objective: string
      readonly audience: string
      readonly content: string
      readonly constraints: string
      readonly references: ReadonlyArray<string>
    }
    readonly decisions?: ReadonlyArray<{
      readonly id: string
      readonly text: string
      readonly revision?: string
      readonly feedback?: string
    }>
    readonly questions?: ReadonlyArray<string>
    readonly scenarios?: ReadonlyArray<{
      readonly params?: { readonly [x: string]: { readonly [x: string]: string | number | boolean } }
      readonly device?: {
        readonly battery?: { readonly level: number | "Infinity" | "-Infinity" | "NaN"; readonly charging: boolean }
        readonly network?: "online" | "slow" | "offline"
        readonly location?: {
          readonly latitude: number | "Infinity" | "-Infinity" | "NaN"
          readonly longitude: number | "Infinity" | "-Infinity" | "NaN"
          readonly accuracy?: number | "Infinity" | "-Infinity" | "NaN"
        }
        readonly orientation?: {
          readonly alpha: number | "Infinity" | "-Infinity" | "NaN"
          readonly beta: number | "Infinity" | "-Infinity" | "NaN"
          readonly gamma: number | "Infinity" | "-Infinity" | "NaN"
        }
        readonly clock?: string
      }
      readonly id: string
      readonly name: string
      readonly variant?: string
      readonly screen?: string
      readonly selector: string
      readonly state: "loading" | "empty" | "error" | "populated" | "edge"
      readonly actions: ReadonlyArray<{
        readonly selector: string
        readonly action: "click" | "fill" | "press"
        readonly value?: string
      }>
      readonly notApplicable?: string
    }>
    readonly targets?: ReadonlyArray<{ readonly path: string; readonly role: string }>
    readonly designSystem?: string | { readonly [x: string]: JsonValue }
    readonly entry?: string
    readonly tweaks?: { readonly [x: string]: string }
  }["designSystem"]
  readonly entry?: {
    readonly notes?: ReadonlyArray<{
      readonly feedback: string
      readonly index: number
      readonly status: "resolved" | "partial" | "unresolved" | "accepted"
      readonly reason?: string
      readonly evidence?: { readonly job: string }
    }>
    readonly addressed?: ReadonlyArray<{ readonly feedback: string; readonly index: number; readonly summary: string }>
    readonly by?: "reviewer"
    readonly controls?: ReadonlyArray<{
      readonly id: string
      readonly name: string
      readonly selector: string
      readonly variant?: string
      readonly fields: ReadonlyArray<
        | { readonly id: string; readonly name: string; readonly type: "text"; readonly default: string }
        | { readonly id: string; readonly name: string; readonly type: "boolean"; readonly default: boolean }
        | {
            readonly id: string
            readonly name: string
            readonly type: "number"
            readonly default: number
            readonly min?: number
            readonly max?: number
          }
        | {
            readonly id: string
            readonly name: string
            readonly type: "select"
            readonly default: string
            readonly options: ReadonlyArray<string>
          }
      >
    }>
    readonly presets?: ReadonlyArray<{
      readonly id: string
      readonly name: string
      readonly variant?: string
      readonly values: { readonly [x: string]: { readonly [x: string]: string | number | boolean } }
    }>
    readonly name?: string
    readonly target?: "web" | "app" | "presentation" | "creative"
    readonly artboard?: { readonly width: number; readonly height: number }
    readonly platform?: "ios" | "android"
    readonly brief?: {
      readonly objective: string
      readonly audience: string
      readonly content: string
      readonly constraints: string
      readonly references: ReadonlyArray<string>
    }
    readonly decisions?: ReadonlyArray<{
      readonly id: string
      readonly text: string
      readonly revision?: string
      readonly feedback?: string
    }>
    readonly questions?: ReadonlyArray<string>
    readonly scenarios?: ReadonlyArray<{
      readonly params?: { readonly [x: string]: { readonly [x: string]: string | number | boolean } }
      readonly device?: {
        readonly battery?: { readonly level: number | "Infinity" | "-Infinity" | "NaN"; readonly charging: boolean }
        readonly network?: "online" | "slow" | "offline"
        readonly location?: {
          readonly latitude: number | "Infinity" | "-Infinity" | "NaN"
          readonly longitude: number | "Infinity" | "-Infinity" | "NaN"
          readonly accuracy?: number | "Infinity" | "-Infinity" | "NaN"
        }
        readonly orientation?: {
          readonly alpha: number | "Infinity" | "-Infinity" | "NaN"
          readonly beta: number | "Infinity" | "-Infinity" | "NaN"
          readonly gamma: number | "Infinity" | "-Infinity" | "NaN"
        }
        readonly clock?: string
      }
      readonly id: string
      readonly name: string
      readonly variant?: string
      readonly screen?: string
      readonly selector: string
      readonly state: "loading" | "empty" | "error" | "populated" | "edge"
      readonly actions: ReadonlyArray<{
        readonly selector: string
        readonly action: "click" | "fill" | "press"
        readonly value?: string
      }>
      readonly notApplicable?: string
    }>
    readonly targets?: ReadonlyArray<{ readonly path: string; readonly role: string }>
    readonly designSystem?: string | { readonly [x: string]: JsonValue }
    readonly entry?: string
    readonly tweaks?: { readonly [x: string]: string }
  }["entry"]
  readonly tweaks?: {
    readonly notes?: ReadonlyArray<{
      readonly feedback: string
      readonly index: number
      readonly status: "resolved" | "partial" | "unresolved" | "accepted"
      readonly reason?: string
      readonly evidence?: { readonly job: string }
    }>
    readonly addressed?: ReadonlyArray<{ readonly feedback: string; readonly index: number; readonly summary: string }>
    readonly by?: "reviewer"
    readonly controls?: ReadonlyArray<{
      readonly id: string
      readonly name: string
      readonly selector: string
      readonly variant?: string
      readonly fields: ReadonlyArray<
        | { readonly id: string; readonly name: string; readonly type: "text"; readonly default: string }
        | { readonly id: string; readonly name: string; readonly type: "boolean"; readonly default: boolean }
        | {
            readonly id: string
            readonly name: string
            readonly type: "number"
            readonly default: number
            readonly min?: number
            readonly max?: number
          }
        | {
            readonly id: string
            readonly name: string
            readonly type: "select"
            readonly default: string
            readonly options: ReadonlyArray<string>
          }
      >
    }>
    readonly presets?: ReadonlyArray<{
      readonly id: string
      readonly name: string
      readonly variant?: string
      readonly values: { readonly [x: string]: { readonly [x: string]: string | number | boolean } }
    }>
    readonly name?: string
    readonly target?: "web" | "app" | "presentation" | "creative"
    readonly artboard?: { readonly width: number; readonly height: number }
    readonly platform?: "ios" | "android"
    readonly brief?: {
      readonly objective: string
      readonly audience: string
      readonly content: string
      readonly constraints: string
      readonly references: ReadonlyArray<string>
    }
    readonly decisions?: ReadonlyArray<{
      readonly id: string
      readonly text: string
      readonly revision?: string
      readonly feedback?: string
    }>
    readonly questions?: ReadonlyArray<string>
    readonly scenarios?: ReadonlyArray<{
      readonly params?: { readonly [x: string]: { readonly [x: string]: string | number | boolean } }
      readonly device?: {
        readonly battery?: { readonly level: number | "Infinity" | "-Infinity" | "NaN"; readonly charging: boolean }
        readonly network?: "online" | "slow" | "offline"
        readonly location?: {
          readonly latitude: number | "Infinity" | "-Infinity" | "NaN"
          readonly longitude: number | "Infinity" | "-Infinity" | "NaN"
          readonly accuracy?: number | "Infinity" | "-Infinity" | "NaN"
        }
        readonly orientation?: {
          readonly alpha: number | "Infinity" | "-Infinity" | "NaN"
          readonly beta: number | "Infinity" | "-Infinity" | "NaN"
          readonly gamma: number | "Infinity" | "-Infinity" | "NaN"
        }
        readonly clock?: string
      }
      readonly id: string
      readonly name: string
      readonly variant?: string
      readonly screen?: string
      readonly selector: string
      readonly state: "loading" | "empty" | "error" | "populated" | "edge"
      readonly actions: ReadonlyArray<{
        readonly selector: string
        readonly action: "click" | "fill" | "press"
        readonly value?: string
      }>
      readonly notApplicable?: string
    }>
    readonly targets?: ReadonlyArray<{ readonly path: string; readonly role: string }>
    readonly designSystem?: string | { readonly [x: string]: JsonValue }
    readonly entry?: string
    readonly tweaks?: { readonly [x: string]: string }
  }["tweaks"]
}

export type SessionDesignUpdateOutput = { data: DesignInfo }["data"]

export type SessionDesignRefreshInput = {
  readonly sessionID: { readonly sessionID: string; readonly designID: string }["sessionID"]
  readonly designID: { readonly sessionID: string; readonly designID: string }["designID"]
}

export type SessionDesignRefreshOutput = { data: DesignInfo }["data"]

export type SessionDesignApproveInput = {
  readonly sessionID: { readonly sessionID: string; readonly designID: string }["sessionID"]
  readonly designID: { readonly sessionID: string; readonly designID: string }["designID"]
  readonly revision: {
    readonly revision: string
    readonly variant?: { readonly id: string; readonly name: string }
    readonly screenshot?: string
  }["revision"]
  readonly variant?: {
    readonly revision: string
    readonly variant?: { readonly id: string; readonly name: string }
    readonly screenshot?: string
  }["variant"]
  readonly screenshot?: {
    readonly revision: string
    readonly variant?: { readonly id: string; readonly name: string }
    readonly screenshot?: string
  }["screenshot"]
}

export type SessionDesignApproveOutput = {
  data: { plan: string; revision: string; agent: "design" | "plan"; resume: boolean }
}["data"]

export type SessionDesignReopenInput = {
  readonly sessionID: { readonly sessionID: string; readonly designID: string }["sessionID"]
  readonly designID: { readonly sessionID: string; readonly designID: string }["designID"]
}

export type SessionDesignReopenOutput = { data: DesignInfo }["data"]

export type SessionDesignRevisionsInput = {
  readonly sessionID: { readonly sessionID: string; readonly designID: string }["sessionID"]
  readonly designID: { readonly sessionID: string; readonly designID: string }["designID"]
}

export type SessionDesignRevisionsOutput = { data: Array<DesignRevision> }["data"]

export type SessionDesignFeedbackInput = {
  readonly sessionID: { readonly sessionID: string; readonly designID: string }["sessionID"]
  readonly designID: { readonly sessionID: string; readonly designID: string }["designID"]
}

export type SessionDesignFeedbackOutput = { data: Array<DesignFeedback> }["data"]

export type SessionDesignAssetsInput = {
  readonly sessionID: { readonly sessionID: string; readonly designID: string }["sessionID"]
  readonly designID: { readonly sessionID: string; readonly designID: string }["designID"]
}

export type SessionDesignAssetsOutput = { data: Array<DesignAsset> }["data"]

export type SessionRemoveInput = { readonly sessionID: { readonly sessionID: string }["sessionID"] }

export type SessionRemoveOutput = void

export type SessionDesignRevisionInput = {
  readonly sessionID: {
    readonly sessionID: string
    readonly designID: string
    readonly revisionID: string
  }["sessionID"]
  readonly designID: { readonly sessionID: string; readonly designID: string; readonly revisionID: string }["designID"]
  readonly revisionID: {
    readonly sessionID: string
    readonly designID: string
    readonly revisionID: string
  }["revisionID"]
}

export type SessionDesignRevisionOutput = { data: DesignRevision }["data"]

export type SessionForkInput = {
  readonly sessionID: { readonly sessionID: string }["sessionID"]
  readonly before?: { readonly before?: string | undefined }["before"]
}

export type SessionForkOutput = { data: SessionInfo1 }["data"]

export type SessionSwitchAgentInput = {
  readonly sessionID: { readonly sessionID: string }["sessionID"]
  readonly agent: { readonly agent: string }["agent"]
}

export type SessionSwitchAgentOutput = void

export type SessionSwitchModelInput = {
  readonly sessionID: { readonly sessionID: string }["sessionID"]
  readonly model: {
    readonly model: {
      readonly id: string
      readonly providerID: string
      readonly variant?: string
      readonly connection?:
        | { readonly type: "credential"; readonly id: string }
        | { readonly type: "env"; readonly name: string }
    }
  }["model"]
}

export type SessionSwitchModelOutput = void

export type SessionUpdateInput = {
  readonly sessionID: { readonly sessionID: string }["sessionID"]
  readonly title?: {
    readonly title?: string | undefined
    readonly threadGroup?: string | undefined
    readonly metadata?: { readonly [x: string]: JsonValue } | undefined
    readonly permissions?:
      | ReadonlyArray<{ readonly action: string; readonly resource: string; readonly effect: "allow" | "deny" | "ask" }>
      | undefined
  }["title"]
  readonly threadGroup?: {
    readonly title?: string | undefined
    readonly threadGroup?: string | undefined
    readonly metadata?: { readonly [x: string]: JsonValue } | undefined
    readonly permissions?:
      | ReadonlyArray<{ readonly action: string; readonly resource: string; readonly effect: "allow" | "deny" | "ask" }>
      | undefined
  }["threadGroup"]
  readonly metadata?: {
    readonly title?: string | undefined
    readonly threadGroup?: string | undefined
    readonly metadata?: { readonly [x: string]: JsonValue } | undefined
    readonly permissions?:
      | ReadonlyArray<{ readonly action: string; readonly resource: string; readonly effect: "allow" | "deny" | "ask" }>
      | undefined
  }["metadata"]
  readonly permissions?: {
    readonly title?: string | undefined
    readonly threadGroup?: string | undefined
    readonly metadata?: { readonly [x: string]: JsonValue } | undefined
    readonly permissions?:
      | ReadonlyArray<{ readonly action: string; readonly resource: string; readonly effect: "allow" | "deny" | "ask" }>
      | undefined
  }["permissions"]
}

export type SessionUpdateOutput = void

export type SessionMoveInput = {
  readonly sessionID: { readonly sessionID: string }["sessionID"]
  readonly directory: { readonly directory: string; readonly delivery?: ("steer" | "queue") | undefined }["directory"]
  readonly delivery?: { readonly directory: string; readonly delivery?: ("steer" | "queue") | undefined }["delivery"]
}

export type SessionMoveOutput = void

export type SessionPromptInput = {
  readonly sessionID: { readonly sessionID: string }["sessionID"]
  readonly id?: {
    readonly id?: string | null
    readonly text: string
    readonly files?: ReadonlyArray<{
      readonly uri: string
      readonly name?: string
      readonly description?: string
      readonly mention?: { readonly start: number; readonly end: number; readonly text: string }
    }>
    readonly agents?: ReadonlyArray<{
      readonly name: string
      readonly mention?: { readonly start: number; readonly end: number; readonly text: string }
    }>
    readonly skills?: ReadonlyArray<{
      readonly id: string
      readonly mention?: { readonly start: number; readonly end: number; readonly text: string }
    }>
    readonly metadata?: { readonly [x: string]: JsonValue }
    readonly delivery?: ("steer" | "queue") | null
    readonly resume?: boolean | null
  }["id"]
  readonly text: {
    readonly id?: string | null
    readonly text: string
    readonly files?: ReadonlyArray<{
      readonly uri: string
      readonly name?: string
      readonly description?: string
      readonly mention?: { readonly start: number; readonly end: number; readonly text: string }
    }>
    readonly agents?: ReadonlyArray<{
      readonly name: string
      readonly mention?: { readonly start: number; readonly end: number; readonly text: string }
    }>
    readonly skills?: ReadonlyArray<{
      readonly id: string
      readonly mention?: { readonly start: number; readonly end: number; readonly text: string }
    }>
    readonly metadata?: { readonly [x: string]: JsonValue }
    readonly delivery?: ("steer" | "queue") | null
    readonly resume?: boolean | null
  }["text"]
  readonly files?: {
    readonly id?: string | null
    readonly text: string
    readonly files?: ReadonlyArray<{
      readonly uri: string
      readonly name?: string
      readonly description?: string
      readonly mention?: { readonly start: number; readonly end: number; readonly text: string }
    }>
    readonly agents?: ReadonlyArray<{
      readonly name: string
      readonly mention?: { readonly start: number; readonly end: number; readonly text: string }
    }>
    readonly skills?: ReadonlyArray<{
      readonly id: string
      readonly mention?: { readonly start: number; readonly end: number; readonly text: string }
    }>
    readonly metadata?: { readonly [x: string]: JsonValue }
    readonly delivery?: ("steer" | "queue") | null
    readonly resume?: boolean | null
  }["files"]
  readonly agents?: {
    readonly id?: string | null
    readonly text: string
    readonly files?: ReadonlyArray<{
      readonly uri: string
      readonly name?: string
      readonly description?: string
      readonly mention?: { readonly start: number; readonly end: number; readonly text: string }
    }>
    readonly agents?: ReadonlyArray<{
      readonly name: string
      readonly mention?: { readonly start: number; readonly end: number; readonly text: string }
    }>
    readonly skills?: ReadonlyArray<{
      readonly id: string
      readonly mention?: { readonly start: number; readonly end: number; readonly text: string }
    }>
    readonly metadata?: { readonly [x: string]: JsonValue }
    readonly delivery?: ("steer" | "queue") | null
    readonly resume?: boolean | null
  }["agents"]
  readonly skills?: {
    readonly id?: string | null
    readonly text: string
    readonly files?: ReadonlyArray<{
      readonly uri: string
      readonly name?: string
      readonly description?: string
      readonly mention?: { readonly start: number; readonly end: number; readonly text: string }
    }>
    readonly agents?: ReadonlyArray<{
      readonly name: string
      readonly mention?: { readonly start: number; readonly end: number; readonly text: string }
    }>
    readonly skills?: ReadonlyArray<{
      readonly id: string
      readonly mention?: { readonly start: number; readonly end: number; readonly text: string }
    }>
    readonly metadata?: { readonly [x: string]: JsonValue }
    readonly delivery?: ("steer" | "queue") | null
    readonly resume?: boolean | null
  }["skills"]
  readonly metadata?: {
    readonly id?: string | null
    readonly text: string
    readonly files?: ReadonlyArray<{
      readonly uri: string
      readonly name?: string
      readonly description?: string
      readonly mention?: { readonly start: number; readonly end: number; readonly text: string }
    }>
    readonly agents?: ReadonlyArray<{
      readonly name: string
      readonly mention?: { readonly start: number; readonly end: number; readonly text: string }
    }>
    readonly skills?: ReadonlyArray<{
      readonly id: string
      readonly mention?: { readonly start: number; readonly end: number; readonly text: string }
    }>
    readonly metadata?: { readonly [x: string]: JsonValue }
    readonly delivery?: ("steer" | "queue") | null
    readonly resume?: boolean | null
  }["metadata"]
  readonly delivery?: {
    readonly id?: string | null
    readonly text: string
    readonly files?: ReadonlyArray<{
      readonly uri: string
      readonly name?: string
      readonly description?: string
      readonly mention?: { readonly start: number; readonly end: number; readonly text: string }
    }>
    readonly agents?: ReadonlyArray<{
      readonly name: string
      readonly mention?: { readonly start: number; readonly end: number; readonly text: string }
    }>
    readonly skills?: ReadonlyArray<{
      readonly id: string
      readonly mention?: { readonly start: number; readonly end: number; readonly text: string }
    }>
    readonly metadata?: { readonly [x: string]: JsonValue }
    readonly delivery?: ("steer" | "queue") | null
    readonly resume?: boolean | null
  }["delivery"]
  readonly resume?: {
    readonly id?: string | null
    readonly text: string
    readonly files?: ReadonlyArray<{
      readonly uri: string
      readonly name?: string
      readonly description?: string
      readonly mention?: { readonly start: number; readonly end: number; readonly text: string }
    }>
    readonly agents?: ReadonlyArray<{
      readonly name: string
      readonly mention?: { readonly start: number; readonly end: number; readonly text: string }
    }>
    readonly skills?: ReadonlyArray<{
      readonly id: string
      readonly mention?: { readonly start: number; readonly end: number; readonly text: string }
    }>
    readonly metadata?: { readonly [x: string]: JsonValue }
    readonly delivery?: ("steer" | "queue") | null
    readonly resume?: boolean | null
  }["resume"]
}

export type SessionPromptOutput = { data: SessionInboxUser }["data"]

export type SessionCommandInput = {
  readonly sessionID: { readonly sessionID: string }["sessionID"]
  readonly name: {
    readonly name: string
    readonly text: string
    readonly files?: ReadonlyArray<{
      readonly uri: string
      readonly name?: string
      readonly description?: string
      readonly mention?: { readonly start: number; readonly end: number; readonly text: string }
    }>
    readonly agents?: ReadonlyArray<{
      readonly name: string
      readonly mention?: { readonly start: number; readonly end: number; readonly text: string }
    }>
    readonly skills?: ReadonlyArray<{
      readonly id: string
      readonly mention?: { readonly start: number; readonly end: number; readonly text: string }
    }>
    readonly metadata?: { readonly [x: string]: JsonValue }
    readonly delivery?: ("steer" | "queue") | null
  }["name"]
  readonly text: {
    readonly name: string
    readonly text: string
    readonly files?: ReadonlyArray<{
      readonly uri: string
      readonly name?: string
      readonly description?: string
      readonly mention?: { readonly start: number; readonly end: number; readonly text: string }
    }>
    readonly agents?: ReadonlyArray<{
      readonly name: string
      readonly mention?: { readonly start: number; readonly end: number; readonly text: string }
    }>
    readonly skills?: ReadonlyArray<{
      readonly id: string
      readonly mention?: { readonly start: number; readonly end: number; readonly text: string }
    }>
    readonly metadata?: { readonly [x: string]: JsonValue }
    readonly delivery?: ("steer" | "queue") | null
  }["text"]
  readonly files?: {
    readonly name: string
    readonly text: string
    readonly files?: ReadonlyArray<{
      readonly uri: string
      readonly name?: string
      readonly description?: string
      readonly mention?: { readonly start: number; readonly end: number; readonly text: string }
    }>
    readonly agents?: ReadonlyArray<{
      readonly name: string
      readonly mention?: { readonly start: number; readonly end: number; readonly text: string }
    }>
    readonly skills?: ReadonlyArray<{
      readonly id: string
      readonly mention?: { readonly start: number; readonly end: number; readonly text: string }
    }>
    readonly metadata?: { readonly [x: string]: JsonValue }
    readonly delivery?: ("steer" | "queue") | null
  }["files"]
  readonly agents?: {
    readonly name: string
    readonly text: string
    readonly files?: ReadonlyArray<{
      readonly uri: string
      readonly name?: string
      readonly description?: string
      readonly mention?: { readonly start: number; readonly end: number; readonly text: string }
    }>
    readonly agents?: ReadonlyArray<{
      readonly name: string
      readonly mention?: { readonly start: number; readonly end: number; readonly text: string }
    }>
    readonly skills?: ReadonlyArray<{
      readonly id: string
      readonly mention?: { readonly start: number; readonly end: number; readonly text: string }
    }>
    readonly metadata?: { readonly [x: string]: JsonValue }
    readonly delivery?: ("steer" | "queue") | null
  }["agents"]
  readonly skills?: {
    readonly name: string
    readonly text: string
    readonly files?: ReadonlyArray<{
      readonly uri: string
      readonly name?: string
      readonly description?: string
      readonly mention?: { readonly start: number; readonly end: number; readonly text: string }
    }>
    readonly agents?: ReadonlyArray<{
      readonly name: string
      readonly mention?: { readonly start: number; readonly end: number; readonly text: string }
    }>
    readonly skills?: ReadonlyArray<{
      readonly id: string
      readonly mention?: { readonly start: number; readonly end: number; readonly text: string }
    }>
    readonly metadata?: { readonly [x: string]: JsonValue }
    readonly delivery?: ("steer" | "queue") | null
  }["skills"]
  readonly metadata?: {
    readonly name: string
    readonly text: string
    readonly files?: ReadonlyArray<{
      readonly uri: string
      readonly name?: string
      readonly description?: string
      readonly mention?: { readonly start: number; readonly end: number; readonly text: string }
    }>
    readonly agents?: ReadonlyArray<{
      readonly name: string
      readonly mention?: { readonly start: number; readonly end: number; readonly text: string }
    }>
    readonly skills?: ReadonlyArray<{
      readonly id: string
      readonly mention?: { readonly start: number; readonly end: number; readonly text: string }
    }>
    readonly metadata?: { readonly [x: string]: JsonValue }
    readonly delivery?: ("steer" | "queue") | null
  }["metadata"]
  readonly delivery?: {
    readonly name: string
    readonly text: string
    readonly files?: ReadonlyArray<{
      readonly uri: string
      readonly name?: string
      readonly description?: string
      readonly mention?: { readonly start: number; readonly end: number; readonly text: string }
    }>
    readonly agents?: ReadonlyArray<{
      readonly name: string
      readonly mention?: { readonly start: number; readonly end: number; readonly text: string }
    }>
    readonly skills?: ReadonlyArray<{
      readonly id: string
      readonly mention?: { readonly start: number; readonly end: number; readonly text: string }
    }>
    readonly metadata?: { readonly [x: string]: JsonValue }
    readonly delivery?: ("steer" | "queue") | null
  }["delivery"]
}

export type SessionCommandOutput = void

export type SessionSkillInput = {
  readonly sessionID: { readonly sessionID: string }["sessionID"]
  readonly id: { readonly id: string; readonly resume?: boolean | undefined }["id"]
  readonly resume?: { readonly id: string; readonly resume?: boolean | undefined }["resume"]
}

export type SessionSkillOutput = void

export type SessionSyntheticInput = {
  readonly sessionID: { readonly sessionID: string }["sessionID"]
  readonly id?: {
    readonly id?: string | null
    readonly text: string
    readonly description?: string | null
    readonly metadata?: { readonly [x: string]: JsonValue }
    readonly delivery?: ("steer" | "queue") | null
    readonly resume?: boolean | null
  }["id"]
  readonly text: {
    readonly id?: string | null
    readonly text: string
    readonly description?: string | null
    readonly metadata?: { readonly [x: string]: JsonValue }
    readonly delivery?: ("steer" | "queue") | null
    readonly resume?: boolean | null
  }["text"]
  readonly description?: {
    readonly id?: string | null
    readonly text: string
    readonly description?: string | null
    readonly metadata?: { readonly [x: string]: JsonValue }
    readonly delivery?: ("steer" | "queue") | null
    readonly resume?: boolean | null
  }["description"]
  readonly metadata?: {
    readonly id?: string | null
    readonly text: string
    readonly description?: string | null
    readonly metadata?: { readonly [x: string]: JsonValue }
    readonly delivery?: ("steer" | "queue") | null
    readonly resume?: boolean | null
  }["metadata"]
  readonly delivery?: {
    readonly id?: string | null
    readonly text: string
    readonly description?: string | null
    readonly metadata?: { readonly [x: string]: JsonValue }
    readonly delivery?: ("steer" | "queue") | null
    readonly resume?: boolean | null
  }["delivery"]
  readonly resume?: {
    readonly id?: string | null
    readonly text: string
    readonly description?: string | null
    readonly metadata?: { readonly [x: string]: JsonValue }
    readonly delivery?: ("steer" | "queue") | null
    readonly resume?: boolean | null
  }["resume"]
}

export type SessionSyntheticOutput = { data: SessionInboxSynthetic }["data"]

export type SessionShellInput = {
  readonly sessionID: { readonly sessionID: string }["sessionID"]
  readonly id?: { readonly id?: string | undefined; readonly command: string }["id"]
  readonly command: { readonly id?: string | undefined; readonly command: string }["command"]
}

export type SessionShellOutput = void

export type SessionCompactInput = {
  readonly sessionID: { readonly sessionID: string }["sessionID"]
  readonly id?: {
    readonly id?: string | undefined
    readonly delivery?: ("steer" | "queue") | undefined
    readonly focus?: string | undefined
  }["id"]
  readonly delivery?: {
    readonly id?: string | undefined
    readonly delivery?: ("steer" | "queue") | undefined
    readonly focus?: string | undefined
  }["delivery"]
  readonly focus?: {
    readonly id?: string | undefined
    readonly delivery?: ("steer" | "queue") | undefined
    readonly focus?: string | undefined
  }["focus"]
}

export type SessionCompactOutput = { data: SessionInboxCompaction }["data"]

export type SessionWaitInput = { readonly sessionID: { readonly sessionID: string }["sessionID"] }

export type SessionWaitOutput = void

export type SessionRevertStageInput = {
  readonly sessionID: { readonly sessionID: string }["sessionID"]
  readonly messageID: { readonly messageID: string; readonly files?: boolean | undefined }["messageID"]
  readonly files?: { readonly messageID: string; readonly files?: boolean | undefined }["files"]
}

export type SessionRevertStageOutput = { data: SessionRevert }["data"]

export type SessionRevertClearInput = { readonly sessionID: { readonly sessionID: string }["sessionID"] }

export type SessionRevertClearOutput = void

export type SessionRevertCommitInput = { readonly sessionID: { readonly sessionID: string }["sessionID"] }

export type SessionRevertCommitOutput = void

export type SessionContextInput = { readonly sessionID: { readonly sessionID: string }["sessionID"] }

export type SessionContextOutput = { data: Array<SessionMessageInfo> }["data"]

export type SessionDiffInput = {
  readonly sessionID: { readonly sessionID: string }["sessionID"]
  readonly scope?: {
    readonly scope?: "session" | undefined
    readonly from?: string | undefined
    readonly to?: string | undefined
    readonly context?: number | undefined
  }["scope"]
  readonly from?: {
    readonly scope?: "session" | undefined
    readonly from?: string | undefined
    readonly to?: string | undefined
    readonly context?: number | undefined
  }["from"]
  readonly to?: {
    readonly scope?: "session" | undefined
    readonly from?: string | undefined
    readonly to?: string | undefined
    readonly context?: number | undefined
  }["to"]
  readonly context?: {
    readonly scope?: "session" | undefined
    readonly from?: string | undefined
    readonly to?: string | undefined
    readonly context?: number | undefined
  }["context"]
}

export type SessionDiffOutput = { data: Array<FileDiffInfo> }["data"]

export type SessionInboxListInput = { readonly sessionID: { readonly sessionID: string }["sessionID"] }

export type SessionInboxListOutput = { data: Array<SessionInboxInfo> }["data"]

export type SessionInboxCancelInput = {
  readonly sessionID: { readonly sessionID: string; readonly inboxID: string }["sessionID"]
  readonly inboxID: { readonly sessionID: string; readonly inboxID: string }["inboxID"]
}

export type SessionInboxCancelOutput = void

export type SessionInboxUpdateInput = {
  readonly sessionID: { readonly sessionID: string; readonly inboxID: string }["sessionID"]
  readonly inboxID: { readonly sessionID: string; readonly inboxID: string }["inboxID"]
  readonly delivery: { readonly delivery: "steer" | "queue" }["delivery"]
}

export type SessionInboxUpdateOutput = void

export type SessionInstructionsEntryListInput = { readonly sessionID: { readonly sessionID: string }["sessionID"] }

export type SessionInstructionsEntryListOutput = { data: Array<InstructionEntryInfo> }["data"]

export type SessionInstructionsEntryPutInput = {
  readonly sessionID: { readonly sessionID: string; readonly key: string }["sessionID"]
  readonly key: { readonly sessionID: string; readonly key: string }["key"]
  readonly value: { readonly value: JsonValue }["value"]
}

export type SessionInstructionsEntryPutOutput = void

export type SessionInstructionsEntryRemoveInput = {
  readonly sessionID: { readonly sessionID: string; readonly key: string }["sessionID"]
  readonly key: { readonly sessionID: string; readonly key: string }["key"]
}

export type SessionInstructionsEntryRemoveOutput = void

export type SessionGenerateInput = {
  readonly sessionID: { readonly sessionID: string }["sessionID"]
  readonly prompt: { readonly prompt: string }["prompt"]
}

export type SessionGenerateOutput = SessionGenerateResponse["data"]

export type SessionLogInput = {
  readonly sessionID: { readonly sessionID: string }["sessionID"]
  readonly after?: { readonly after?: number | undefined; readonly follow?: boolean | undefined }["after"]
  readonly follow?: { readonly after?: number | undefined; readonly follow?: boolean | undefined }["follow"]
}

export type SessionLogOutput = SessionLogItem

export type SessionWakeInput = { readonly sessionID: { readonly sessionID: string }["sessionID"] }

export type SessionWakeOutput = void

export type SessionInterruptInput = {
  readonly sessionID: { readonly sessionID: string }["sessionID"]
  readonly resume?: { readonly resume?: boolean | undefined }["resume"]
}

export type SessionInterruptOutput = SessionInterruptResponse

export type SessionBackgroundInput = { readonly sessionID: { readonly sessionID: string }["sessionID"] }

export type SessionBackgroundOutput = void

export type SessionMessageGetInput = {
  readonly sessionID: { readonly sessionID: string; readonly messageID: string }["sessionID"]
  readonly messageID: { readonly sessionID: string; readonly messageID: string }["messageID"]
}

export type SessionMessageGetOutput = { data: SessionMessageInfo }["data"]

export type SessionFormListInput = { readonly sessionID: { readonly sessionID: string }["sessionID"] }

export type SessionFormListOutput = { data: Array<FormInfo> }["data"]

export type SessionFormCreateInput = {
  readonly sessionID: { readonly sessionID: string }["sessionID"]
  readonly id?: {
    readonly id?: string | null
    readonly title: string
    readonly metadata?: { readonly [x: string]: JsonValue }
    readonly fields: readonly [
      (
        | {
            readonly key: string
            readonly title?: string
            readonly description?: string
            readonly required?: boolean
            readonly hidden?: boolean
            readonly when?: ReadonlyArray<{
              readonly key: string
              readonly op: "eq" | "neq"
              readonly value: string | number | "Infinity" | "-Infinity" | "NaN" | boolean
            }>
            readonly type: "string"
            readonly format?: "email" | "uri" | "date" | "date-time"
            readonly minLength?: number
            readonly maxLength?: number
            readonly pattern?: string
            readonly placeholder?: string
            readonly default?: string
            readonly options?: ReadonlyArray<{
              readonly value: string
              readonly label: string
              readonly description?: string
            }>
            readonly custom?: boolean
          }
        | {
            readonly key: string
            readonly title?: string
            readonly description?: string
            readonly required?: boolean
            readonly hidden?: boolean
            readonly when?: ReadonlyArray<{
              readonly key: string
              readonly op: "eq" | "neq"
              readonly value: string | number | "Infinity" | "-Infinity" | "NaN" | boolean
            }>
            readonly type: "number"
            readonly minimum?: number | "Infinity" | "-Infinity" | "NaN"
            readonly maximum?: number | "Infinity" | "-Infinity" | "NaN"
            readonly default?: number | "Infinity" | "-Infinity" | "NaN"
          }
        | {
            readonly key: string
            readonly title?: string
            readonly description?: string
            readonly required?: boolean
            readonly hidden?: boolean
            readonly when?: ReadonlyArray<{
              readonly key: string
              readonly op: "eq" | "neq"
              readonly value: string | number | "Infinity" | "-Infinity" | "NaN" | boolean
            }>
            readonly type: "integer"
            readonly minimum?: number | "Infinity" | "-Infinity" | "NaN"
            readonly maximum?: number | "Infinity" | "-Infinity" | "NaN"
            readonly default?: number | "Infinity" | "-Infinity" | "NaN"
          }
        | {
            readonly key: string
            readonly title?: string
            readonly description?: string
            readonly required?: boolean
            readonly hidden?: boolean
            readonly when?: ReadonlyArray<{
              readonly key: string
              readonly op: "eq" | "neq"
              readonly value: string | number | "Infinity" | "-Infinity" | "NaN" | boolean
            }>
            readonly type: "boolean"
            readonly default?: boolean
          }
        | {
            readonly key: string
            readonly title?: string
            readonly description?: string
            readonly required?: boolean
            readonly hidden?: boolean
            readonly when?: ReadonlyArray<{
              readonly key: string
              readonly op: "eq" | "neq"
              readonly value: string | number | "Infinity" | "-Infinity" | "NaN" | boolean
            }>
            readonly type: "multiselect"
            readonly options: ReadonlyArray<{
              readonly value: string
              readonly label: string
              readonly description?: string
            }>
            readonly minItems?: number
            readonly maxItems?: number
            readonly custom?: boolean
            readonly default?: ReadonlyArray<string>
          }
        | {
            readonly key: string
            readonly type: "external"
            readonly url: string
            readonly title?: string
            readonly description?: string
          }
      ),
      ...Array<
        | {
            readonly key: string
            readonly title?: string
            readonly description?: string
            readonly required?: boolean
            readonly hidden?: boolean
            readonly when?: ReadonlyArray<{
              readonly key: string
              readonly op: "eq" | "neq"
              readonly value: string | number | "Infinity" | "-Infinity" | "NaN" | boolean
            }>
            readonly type: "string"
            readonly format?: "email" | "uri" | "date" | "date-time"
            readonly minLength?: number
            readonly maxLength?: number
            readonly pattern?: string
            readonly placeholder?: string
            readonly default?: string
            readonly options?: ReadonlyArray<{
              readonly value: string
              readonly label: string
              readonly description?: string
            }>
            readonly custom?: boolean
          }
        | {
            readonly key: string
            readonly title?: string
            readonly description?: string
            readonly required?: boolean
            readonly hidden?: boolean
            readonly when?: ReadonlyArray<{
              readonly key: string
              readonly op: "eq" | "neq"
              readonly value: string | number | "Infinity" | "-Infinity" | "NaN" | boolean
            }>
            readonly type: "number"
            readonly minimum?: number | "Infinity" | "-Infinity" | "NaN"
            readonly maximum?: number | "Infinity" | "-Infinity" | "NaN"
            readonly default?: number | "Infinity" | "-Infinity" | "NaN"
          }
        | {
            readonly key: string
            readonly title?: string
            readonly description?: string
            readonly required?: boolean
            readonly hidden?: boolean
            readonly when?: ReadonlyArray<{
              readonly key: string
              readonly op: "eq" | "neq"
              readonly value: string | number | "Infinity" | "-Infinity" | "NaN" | boolean
            }>
            readonly type: "integer"
            readonly minimum?: number | "Infinity" | "-Infinity" | "NaN"
            readonly maximum?: number | "Infinity" | "-Infinity" | "NaN"
            readonly default?: number | "Infinity" | "-Infinity" | "NaN"
          }
        | {
            readonly key: string
            readonly title?: string
            readonly description?: string
            readonly required?: boolean
            readonly hidden?: boolean
            readonly when?: ReadonlyArray<{
              readonly key: string
              readonly op: "eq" | "neq"
              readonly value: string | number | "Infinity" | "-Infinity" | "NaN" | boolean
            }>
            readonly type: "boolean"
            readonly default?: boolean
          }
        | {
            readonly key: string
            readonly title?: string
            readonly description?: string
            readonly required?: boolean
            readonly hidden?: boolean
            readonly when?: ReadonlyArray<{
              readonly key: string
              readonly op: "eq" | "neq"
              readonly value: string | number | "Infinity" | "-Infinity" | "NaN" | boolean
            }>
            readonly type: "multiselect"
            readonly options: ReadonlyArray<{
              readonly value: string
              readonly label: string
              readonly description?: string
            }>
            readonly minItems?: number
            readonly maxItems?: number
            readonly custom?: boolean
            readonly default?: ReadonlyArray<string>
          }
        | {
            readonly key: string
            readonly type: "external"
            readonly url: string
            readonly title?: string
            readonly description?: string
          }
      >,
    ]
  }["id"]
  readonly title: {
    readonly id?: string | null
    readonly title: string
    readonly metadata?: { readonly [x: string]: JsonValue }
    readonly fields: readonly [
      (
        | {
            readonly key: string
            readonly title?: string
            readonly description?: string
            readonly required?: boolean
            readonly hidden?: boolean
            readonly when?: ReadonlyArray<{
              readonly key: string
              readonly op: "eq" | "neq"
              readonly value: string | number | "Infinity" | "-Infinity" | "NaN" | boolean
            }>
            readonly type: "string"
            readonly format?: "email" | "uri" | "date" | "date-time"
            readonly minLength?: number
            readonly maxLength?: number
            readonly pattern?: string
            readonly placeholder?: string
            readonly default?: string
            readonly options?: ReadonlyArray<{
              readonly value: string
              readonly label: string
              readonly description?: string
            }>
            readonly custom?: boolean
          }
        | {
            readonly key: string
            readonly title?: string
            readonly description?: string
            readonly required?: boolean
            readonly hidden?: boolean
            readonly when?: ReadonlyArray<{
              readonly key: string
              readonly op: "eq" | "neq"
              readonly value: string | number | "Infinity" | "-Infinity" | "NaN" | boolean
            }>
            readonly type: "number"
            readonly minimum?: number | "Infinity" | "-Infinity" | "NaN"
            readonly maximum?: number | "Infinity" | "-Infinity" | "NaN"
            readonly default?: number | "Infinity" | "-Infinity" | "NaN"
          }
        | {
            readonly key: string
            readonly title?: string
            readonly description?: string
            readonly required?: boolean
            readonly hidden?: boolean
            readonly when?: ReadonlyArray<{
              readonly key: string
              readonly op: "eq" | "neq"
              readonly value: string | number | "Infinity" | "-Infinity" | "NaN" | boolean
            }>
            readonly type: "integer"
            readonly minimum?: number | "Infinity" | "-Infinity" | "NaN"
            readonly maximum?: number | "Infinity" | "-Infinity" | "NaN"
            readonly default?: number | "Infinity" | "-Infinity" | "NaN"
          }
        | {
            readonly key: string
            readonly title?: string
            readonly description?: string
            readonly required?: boolean
            readonly hidden?: boolean
            readonly when?: ReadonlyArray<{
              readonly key: string
              readonly op: "eq" | "neq"
              readonly value: string | number | "Infinity" | "-Infinity" | "NaN" | boolean
            }>
            readonly type: "boolean"
            readonly default?: boolean
          }
        | {
            readonly key: string
            readonly title?: string
            readonly description?: string
            readonly required?: boolean
            readonly hidden?: boolean
            readonly when?: ReadonlyArray<{
              readonly key: string
              readonly op: "eq" | "neq"
              readonly value: string | number | "Infinity" | "-Infinity" | "NaN" | boolean
            }>
            readonly type: "multiselect"
            readonly options: ReadonlyArray<{
              readonly value: string
              readonly label: string
              readonly description?: string
            }>
            readonly minItems?: number
            readonly maxItems?: number
            readonly custom?: boolean
            readonly default?: ReadonlyArray<string>
          }
        | {
            readonly key: string
            readonly type: "external"
            readonly url: string
            readonly title?: string
            readonly description?: string
          }
      ),
      ...Array<
        | {
            readonly key: string
            readonly title?: string
            readonly description?: string
            readonly required?: boolean
            readonly hidden?: boolean
            readonly when?: ReadonlyArray<{
              readonly key: string
              readonly op: "eq" | "neq"
              readonly value: string | number | "Infinity" | "-Infinity" | "NaN" | boolean
            }>
            readonly type: "string"
            readonly format?: "email" | "uri" | "date" | "date-time"
            readonly minLength?: number
            readonly maxLength?: number
            readonly pattern?: string
            readonly placeholder?: string
            readonly default?: string
            readonly options?: ReadonlyArray<{
              readonly value: string
              readonly label: string
              readonly description?: string
            }>
            readonly custom?: boolean
          }
        | {
            readonly key: string
            readonly title?: string
            readonly description?: string
            readonly required?: boolean
            readonly hidden?: boolean
            readonly when?: ReadonlyArray<{
              readonly key: string
              readonly op: "eq" | "neq"
              readonly value: string | number | "Infinity" | "-Infinity" | "NaN" | boolean
            }>
            readonly type: "number"
            readonly minimum?: number | "Infinity" | "-Infinity" | "NaN"
            readonly maximum?: number | "Infinity" | "-Infinity" | "NaN"
            readonly default?: number | "Infinity" | "-Infinity" | "NaN"
          }
        | {
            readonly key: string
            readonly title?: string
            readonly description?: string
            readonly required?: boolean
            readonly hidden?: boolean
            readonly when?: ReadonlyArray<{
              readonly key: string
              readonly op: "eq" | "neq"
              readonly value: string | number | "Infinity" | "-Infinity" | "NaN" | boolean
            }>
            readonly type: "integer"
            readonly minimum?: number | "Infinity" | "-Infinity" | "NaN"
            readonly maximum?: number | "Infinity" | "-Infinity" | "NaN"
            readonly default?: number | "Infinity" | "-Infinity" | "NaN"
          }
        | {
            readonly key: string
            readonly title?: string
            readonly description?: string
            readonly required?: boolean
            readonly hidden?: boolean
            readonly when?: ReadonlyArray<{
              readonly key: string
              readonly op: "eq" | "neq"
              readonly value: string | number | "Infinity" | "-Infinity" | "NaN" | boolean
            }>
            readonly type: "boolean"
            readonly default?: boolean
          }
        | {
            readonly key: string
            readonly title?: string
            readonly description?: string
            readonly required?: boolean
            readonly hidden?: boolean
            readonly when?: ReadonlyArray<{
              readonly key: string
              readonly op: "eq" | "neq"
              readonly value: string | number | "Infinity" | "-Infinity" | "NaN" | boolean
            }>
            readonly type: "multiselect"
            readonly options: ReadonlyArray<{
              readonly value: string
              readonly label: string
              readonly description?: string
            }>
            readonly minItems?: number
            readonly maxItems?: number
            readonly custom?: boolean
            readonly default?: ReadonlyArray<string>
          }
        | {
            readonly key: string
            readonly type: "external"
            readonly url: string
            readonly title?: string
            readonly description?: string
          }
      >,
    ]
  }["title"]
  readonly metadata?: {
    readonly id?: string | null
    readonly title: string
    readonly metadata?: { readonly [x: string]: JsonValue }
    readonly fields: readonly [
      (
        | {
            readonly key: string
            readonly title?: string
            readonly description?: string
            readonly required?: boolean
            readonly hidden?: boolean
            readonly when?: ReadonlyArray<{
              readonly key: string
              readonly op: "eq" | "neq"
              readonly value: string | number | "Infinity" | "-Infinity" | "NaN" | boolean
            }>
            readonly type: "string"
            readonly format?: "email" | "uri" | "date" | "date-time"
            readonly minLength?: number
            readonly maxLength?: number
            readonly pattern?: string
            readonly placeholder?: string
            readonly default?: string
            readonly options?: ReadonlyArray<{
              readonly value: string
              readonly label: string
              readonly description?: string
            }>
            readonly custom?: boolean
          }
        | {
            readonly key: string
            readonly title?: string
            readonly description?: string
            readonly required?: boolean
            readonly hidden?: boolean
            readonly when?: ReadonlyArray<{
              readonly key: string
              readonly op: "eq" | "neq"
              readonly value: string | number | "Infinity" | "-Infinity" | "NaN" | boolean
            }>
            readonly type: "number"
            readonly minimum?: number | "Infinity" | "-Infinity" | "NaN"
            readonly maximum?: number | "Infinity" | "-Infinity" | "NaN"
            readonly default?: number | "Infinity" | "-Infinity" | "NaN"
          }
        | {
            readonly key: string
            readonly title?: string
            readonly description?: string
            readonly required?: boolean
            readonly hidden?: boolean
            readonly when?: ReadonlyArray<{
              readonly key: string
              readonly op: "eq" | "neq"
              readonly value: string | number | "Infinity" | "-Infinity" | "NaN" | boolean
            }>
            readonly type: "integer"
            readonly minimum?: number | "Infinity" | "-Infinity" | "NaN"
            readonly maximum?: number | "Infinity" | "-Infinity" | "NaN"
            readonly default?: number | "Infinity" | "-Infinity" | "NaN"
          }
        | {
            readonly key: string
            readonly title?: string
            readonly description?: string
            readonly required?: boolean
            readonly hidden?: boolean
            readonly when?: ReadonlyArray<{
              readonly key: string
              readonly op: "eq" | "neq"
              readonly value: string | number | "Infinity" | "-Infinity" | "NaN" | boolean
            }>
            readonly type: "boolean"
            readonly default?: boolean
          }
        | {
            readonly key: string
            readonly title?: string
            readonly description?: string
            readonly required?: boolean
            readonly hidden?: boolean
            readonly when?: ReadonlyArray<{
              readonly key: string
              readonly op: "eq" | "neq"
              readonly value: string | number | "Infinity" | "-Infinity" | "NaN" | boolean
            }>
            readonly type: "multiselect"
            readonly options: ReadonlyArray<{
              readonly value: string
              readonly label: string
              readonly description?: string
            }>
            readonly minItems?: number
            readonly maxItems?: number
            readonly custom?: boolean
            readonly default?: ReadonlyArray<string>
          }
        | {
            readonly key: string
            readonly type: "external"
            readonly url: string
            readonly title?: string
            readonly description?: string
          }
      ),
      ...Array<
        | {
            readonly key: string
            readonly title?: string
            readonly description?: string
            readonly required?: boolean
            readonly hidden?: boolean
            readonly when?: ReadonlyArray<{
              readonly key: string
              readonly op: "eq" | "neq"
              readonly value: string | number | "Infinity" | "-Infinity" | "NaN" | boolean
            }>
            readonly type: "string"
            readonly format?: "email" | "uri" | "date" | "date-time"
            readonly minLength?: number
            readonly maxLength?: number
            readonly pattern?: string
            readonly placeholder?: string
            readonly default?: string
            readonly options?: ReadonlyArray<{
              readonly value: string
              readonly label: string
              readonly description?: string
            }>
            readonly custom?: boolean
          }
        | {
            readonly key: string
            readonly title?: string
            readonly description?: string
            readonly required?: boolean
            readonly hidden?: boolean
            readonly when?: ReadonlyArray<{
              readonly key: string
              readonly op: "eq" | "neq"
              readonly value: string | number | "Infinity" | "-Infinity" | "NaN" | boolean
            }>
            readonly type: "number"
            readonly minimum?: number | "Infinity" | "-Infinity" | "NaN"
            readonly maximum?: number | "Infinity" | "-Infinity" | "NaN"
            readonly default?: number | "Infinity" | "-Infinity" | "NaN"
          }
        | {
            readonly key: string
            readonly title?: string
            readonly description?: string
            readonly required?: boolean
            readonly hidden?: boolean
            readonly when?: ReadonlyArray<{
              readonly key: string
              readonly op: "eq" | "neq"
              readonly value: string | number | "Infinity" | "-Infinity" | "NaN" | boolean
            }>
            readonly type: "integer"
            readonly minimum?: number | "Infinity" | "-Infinity" | "NaN"
            readonly maximum?: number | "Infinity" | "-Infinity" | "NaN"
            readonly default?: number | "Infinity" | "-Infinity" | "NaN"
          }
        | {
            readonly key: string
            readonly title?: string
            readonly description?: string
            readonly required?: boolean
            readonly hidden?: boolean
            readonly when?: ReadonlyArray<{
              readonly key: string
              readonly op: "eq" | "neq"
              readonly value: string | number | "Infinity" | "-Infinity" | "NaN" | boolean
            }>
            readonly type: "boolean"
            readonly default?: boolean
          }
        | {
            readonly key: string
            readonly title?: string
            readonly description?: string
            readonly required?: boolean
            readonly hidden?: boolean
            readonly when?: ReadonlyArray<{
              readonly key: string
              readonly op: "eq" | "neq"
              readonly value: string | number | "Infinity" | "-Infinity" | "NaN" | boolean
            }>
            readonly type: "multiselect"
            readonly options: ReadonlyArray<{
              readonly value: string
              readonly label: string
              readonly description?: string
            }>
            readonly minItems?: number
            readonly maxItems?: number
            readonly custom?: boolean
            readonly default?: ReadonlyArray<string>
          }
        | {
            readonly key: string
            readonly type: "external"
            readonly url: string
            readonly title?: string
            readonly description?: string
          }
      >,
    ]
  }["metadata"]
  readonly fields: {
    readonly id?: string | null
    readonly title: string
    readonly metadata?: { readonly [x: string]: JsonValue }
    readonly fields: readonly [
      (
        | {
            readonly key: string
            readonly title?: string
            readonly description?: string
            readonly required?: boolean
            readonly hidden?: boolean
            readonly when?: ReadonlyArray<{
              readonly key: string
              readonly op: "eq" | "neq"
              readonly value: string | number | "Infinity" | "-Infinity" | "NaN" | boolean
            }>
            readonly type: "string"
            readonly format?: "email" | "uri" | "date" | "date-time"
            readonly minLength?: number
            readonly maxLength?: number
            readonly pattern?: string
            readonly placeholder?: string
            readonly default?: string
            readonly options?: ReadonlyArray<{
              readonly value: string
              readonly label: string
              readonly description?: string
            }>
            readonly custom?: boolean
          }
        | {
            readonly key: string
            readonly title?: string
            readonly description?: string
            readonly required?: boolean
            readonly hidden?: boolean
            readonly when?: ReadonlyArray<{
              readonly key: string
              readonly op: "eq" | "neq"
              readonly value: string | number | "Infinity" | "-Infinity" | "NaN" | boolean
            }>
            readonly type: "number"
            readonly minimum?: number | "Infinity" | "-Infinity" | "NaN"
            readonly maximum?: number | "Infinity" | "-Infinity" | "NaN"
            readonly default?: number | "Infinity" | "-Infinity" | "NaN"
          }
        | {
            readonly key: string
            readonly title?: string
            readonly description?: string
            readonly required?: boolean
            readonly hidden?: boolean
            readonly when?: ReadonlyArray<{
              readonly key: string
              readonly op: "eq" | "neq"
              readonly value: string | number | "Infinity" | "-Infinity" | "NaN" | boolean
            }>
            readonly type: "integer"
            readonly minimum?: number | "Infinity" | "-Infinity" | "NaN"
            readonly maximum?: number | "Infinity" | "-Infinity" | "NaN"
            readonly default?: number | "Infinity" | "-Infinity" | "NaN"
          }
        | {
            readonly key: string
            readonly title?: string
            readonly description?: string
            readonly required?: boolean
            readonly hidden?: boolean
            readonly when?: ReadonlyArray<{
              readonly key: string
              readonly op: "eq" | "neq"
              readonly value: string | number | "Infinity" | "-Infinity" | "NaN" | boolean
            }>
            readonly type: "boolean"
            readonly default?: boolean
          }
        | {
            readonly key: string
            readonly title?: string
            readonly description?: string
            readonly required?: boolean
            readonly hidden?: boolean
            readonly when?: ReadonlyArray<{
              readonly key: string
              readonly op: "eq" | "neq"
              readonly value: string | number | "Infinity" | "-Infinity" | "NaN" | boolean
            }>
            readonly type: "multiselect"
            readonly options: ReadonlyArray<{
              readonly value: string
              readonly label: string
              readonly description?: string
            }>
            readonly minItems?: number
            readonly maxItems?: number
            readonly custom?: boolean
            readonly default?: ReadonlyArray<string>
          }
        | {
            readonly key: string
            readonly type: "external"
            readonly url: string
            readonly title?: string
            readonly description?: string
          }
      ),
      ...Array<
        | {
            readonly key: string
            readonly title?: string
            readonly description?: string
            readonly required?: boolean
            readonly hidden?: boolean
            readonly when?: ReadonlyArray<{
              readonly key: string
              readonly op: "eq" | "neq"
              readonly value: string | number | "Infinity" | "-Infinity" | "NaN" | boolean
            }>
            readonly type: "string"
            readonly format?: "email" | "uri" | "date" | "date-time"
            readonly minLength?: number
            readonly maxLength?: number
            readonly pattern?: string
            readonly placeholder?: string
            readonly default?: string
            readonly options?: ReadonlyArray<{
              readonly value: string
              readonly label: string
              readonly description?: string
            }>
            readonly custom?: boolean
          }
        | {
            readonly key: string
            readonly title?: string
            readonly description?: string
            readonly required?: boolean
            readonly hidden?: boolean
            readonly when?: ReadonlyArray<{
              readonly key: string
              readonly op: "eq" | "neq"
              readonly value: string | number | "Infinity" | "-Infinity" | "NaN" | boolean
            }>
            readonly type: "number"
            readonly minimum?: number | "Infinity" | "-Infinity" | "NaN"
            readonly maximum?: number | "Infinity" | "-Infinity" | "NaN"
            readonly default?: number | "Infinity" | "-Infinity" | "NaN"
          }
        | {
            readonly key: string
            readonly title?: string
            readonly description?: string
            readonly required?: boolean
            readonly hidden?: boolean
            readonly when?: ReadonlyArray<{
              readonly key: string
              readonly op: "eq" | "neq"
              readonly value: string | number | "Infinity" | "-Infinity" | "NaN" | boolean
            }>
            readonly type: "integer"
            readonly minimum?: number | "Infinity" | "-Infinity" | "NaN"
            readonly maximum?: number | "Infinity" | "-Infinity" | "NaN"
            readonly default?: number | "Infinity" | "-Infinity" | "NaN"
          }
        | {
            readonly key: string
            readonly title?: string
            readonly description?: string
            readonly required?: boolean
            readonly hidden?: boolean
            readonly when?: ReadonlyArray<{
              readonly key: string
              readonly op: "eq" | "neq"
              readonly value: string | number | "Infinity" | "-Infinity" | "NaN" | boolean
            }>
            readonly type: "boolean"
            readonly default?: boolean
          }
        | {
            readonly key: string
            readonly title?: string
            readonly description?: string
            readonly required?: boolean
            readonly hidden?: boolean
            readonly when?: ReadonlyArray<{
              readonly key: string
              readonly op: "eq" | "neq"
              readonly value: string | number | "Infinity" | "-Infinity" | "NaN" | boolean
            }>
            readonly type: "multiselect"
            readonly options: ReadonlyArray<{
              readonly value: string
              readonly label: string
              readonly description?: string
            }>
            readonly minItems?: number
            readonly maxItems?: number
            readonly custom?: boolean
            readonly default?: ReadonlyArray<string>
          }
        | {
            readonly key: string
            readonly type: "external"
            readonly url: string
            readonly title?: string
            readonly description?: string
          }
      >,
    ]
  }["fields"]
}

export type SessionFormCreateOutput = { data: FormInfo }["data"]

export type SessionFormGetInput = {
  readonly sessionID: { readonly sessionID: string; readonly formID: string }["sessionID"]
  readonly formID: { readonly sessionID: string; readonly formID: string }["formID"]
}

export type SessionFormGetOutput = { data: FormDetail }["data"]

export type SessionFormReplyInput = {
  readonly sessionID: { readonly sessionID: string; readonly formID: string }["sessionID"]
  readonly formID: { readonly sessionID: string; readonly formID: string }["formID"]
  readonly answer: {
    readonly answer: { readonly [x: string]: string | number | boolean | ReadonlyArray<string> }
  }["answer"]
}

export type SessionFormReplyOutput = void

export type SessionFormCancelInput = {
  readonly sessionID: { readonly sessionID: string; readonly formID: string }["sessionID"]
  readonly formID: { readonly sessionID: string; readonly formID: string }["formID"]
  readonly message?: { readonly message?: string | undefined }["message"]
}

export type SessionFormCancelOutput = void

export type SessionEnvironmentInput = {
  readonly sessionID: { readonly sessionID: string }["sessionID"]
  readonly variables: { readonly variables: { readonly [x: string]: string } }["variables"]
}

export type SessionEnvironmentOutput = void

export type SessionViewInput = {
  readonly sessionID: { readonly sessionID: string }["sessionID"]
  readonly idle: { readonly idle: number }["idle"]
}

export type SessionViewOutput = void

export type MessageListInput = {
  readonly sessionID: { readonly sessionID: string }["sessionID"]
  readonly limit?: {
    readonly limit?: number | undefined
    readonly order?: "asc" | "desc" | undefined
    readonly cursor?: string | undefined
    readonly type?:
      | "agent-switched"
      | "model-switched"
      | "location-switched"
      | "user"
      | "synthetic"
      | "system"
      | "skill"
      | "shell"
      | "assistant"
      | "compaction"
      | undefined
  }["limit"]
  readonly order?: {
    readonly limit?: number | undefined
    readonly order?: "asc" | "desc" | undefined
    readonly cursor?: string | undefined
    readonly type?:
      | "agent-switched"
      | "model-switched"
      | "location-switched"
      | "user"
      | "synthetic"
      | "system"
      | "skill"
      | "shell"
      | "assistant"
      | "compaction"
      | undefined
  }["order"]
  readonly cursor?: {
    readonly limit?: number | undefined
    readonly order?: "asc" | "desc" | undefined
    readonly cursor?: string | undefined
    readonly type?:
      | "agent-switched"
      | "model-switched"
      | "location-switched"
      | "user"
      | "synthetic"
      | "system"
      | "skill"
      | "shell"
      | "assistant"
      | "compaction"
      | undefined
  }["cursor"]
  readonly type?: {
    readonly limit?: number | undefined
    readonly order?: "asc" | "desc" | undefined
    readonly cursor?: string | undefined
    readonly type?:
      | "agent-switched"
      | "model-switched"
      | "location-switched"
      | "user"
      | "synthetic"
      | "system"
      | "skill"
      | "shell"
      | "assistant"
      | "compaction"
      | undefined
  }["type"]
}

export type MessageListOutput = SessionMessagesResponse

export type ModelListInput = {
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
}

export type ModelListOutput = { location: LocationPublicRef; data: Array<ModelInfo> }

export type ModelDefaultInput = {
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
}

export type ModelDefaultOutput = { location: LocationPublicRef; data: ModelInfo | null }

export type GenerateTextInput = {
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
  readonly prompt: {
    readonly prompt: string
    readonly model?: {
      readonly id: string
      readonly providerID: string
      readonly variant?: string
      readonly connection?:
        | { readonly type: "credential"; readonly id: string }
        | { readonly type: "env"; readonly name: string }
    } | null
    readonly check?: boolean | null
  }["prompt"]
  readonly model?: {
    readonly prompt: string
    readonly model?: {
      readonly id: string
      readonly providerID: string
      readonly variant?: string
      readonly connection?:
        | { readonly type: "credential"; readonly id: string }
        | { readonly type: "env"; readonly name: string }
    } | null
    readonly check?: boolean | null
  }["model"]
  readonly check?: {
    readonly prompt: string
    readonly model?: {
      readonly id: string
      readonly providerID: string
      readonly variant?: string
      readonly connection?:
        | { readonly type: "credential"; readonly id: string }
        | { readonly type: "env"; readonly name: string }
    } | null
    readonly check?: boolean | null
  }["check"]
}

export type GenerateTextOutput = GenerateTextResponse["data"]

export type ProviderRefreshInput = {
  readonly providerID: { readonly providerID: string }["providerID"]
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
}

export type ProviderRefreshOutput = { location: LocationPublicRef; data: void }

export type ProviderListInput = {
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
}

export type ProviderListOutput = { location: LocationPublicRef; data: Array<ProviderInfo> }

export type ProviderGetInput = {
  readonly providerID: { readonly providerID: string }["providerID"]
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
}

export type ProviderGetOutput = { location: LocationPublicRef; data: ProviderInfo }

export type ProviderRemoveInput = {
  readonly providerID: { readonly providerID: string }["providerID"]
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
  readonly dryRun: { readonly dryRun: boolean }["dryRun"]
}

export type ProviderRemoveOutput = { location: LocationPublicRef; data: ProviderRemovalResult }

export type IntegrationCheckInput = {
  readonly integrationID: { readonly integrationID: string }["integrationID"]
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
}

export type IntegrationCheckOutput = ConnectionCheckReport

export type IntegrationConsoleOrganizationsInput = {
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
}

export type IntegrationConsoleOrganizationsOutput = {
  location: LocationPublicRef
  data: Array<{
    credentialID: string
    server: string
    email: string
    active: boolean
    activeID?: string | undefined
    orgs: Array<{ id: string; name: string }>
  }>
}

export type IntegrationConsoleOrganizationSelectInput = {
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
  readonly credentialID: { readonly credentialID: string; readonly orgID: string }["credentialID"]
  readonly orgID: { readonly credentialID: string; readonly orgID: string }["orgID"]
}

export type IntegrationConsoleOrganizationSelectOutput = void

export type IntegrationListInput = {
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
}

export type IntegrationListOutput = { location: LocationPublicRef; data: Array<IntegrationInfo> }

export type IntegrationGetInput = {
  readonly integrationID: { readonly integrationID: string }["integrationID"]
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
}

export type IntegrationGetOutput = { location: LocationPublicRef; data: IntegrationInfo }

export type IntegrationWellknownAddInput = {
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
  readonly url: { readonly url: string }["url"]
}

export type IntegrationWellknownAddOutput = void

export type IntegrationConnectKeyInput = {
  readonly integrationID: { readonly integrationID: string }["integrationID"]
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
  readonly key: {
    readonly key: string
    readonly answer?: { readonly [x: string]: string | number | boolean | ReadonlyArray<string> } | undefined
    readonly label?: string | undefined
  }["key"]
  readonly answer?: {
    readonly key: string
    readonly answer?: { readonly [x: string]: string | number | boolean | ReadonlyArray<string> } | undefined
    readonly label?: string | undefined
  }["answer"]
  readonly label?: {
    readonly key: string
    readonly answer?: { readonly [x: string]: string | number | boolean | ReadonlyArray<string> } | undefined
    readonly label?: string | undefined
  }["label"]
}

export type IntegrationConnectKeyOutput = void

export type IntegrationConnectExternalInput = {
  readonly integrationID: { readonly integrationID: string }["integrationID"]
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
  readonly methodID: {
    readonly methodID: string
    readonly answer?: { readonly [x: string]: string | number | boolean | ReadonlyArray<string> } | undefined
    readonly label?: string | undefined
  }["methodID"]
  readonly answer?: {
    readonly methodID: string
    readonly answer?: { readonly [x: string]: string | number | boolean | ReadonlyArray<string> } | undefined
    readonly label?: string | undefined
  }["answer"]
  readonly label?: {
    readonly methodID: string
    readonly answer?: { readonly [x: string]: string | number | boolean | ReadonlyArray<string> } | undefined
    readonly label?: string | undefined
  }["label"]
}

export type IntegrationConnectExternalOutput = void

export type IntegrationOauthConnectInput = {
  readonly integrationID: { readonly integrationID: string }["integrationID"]
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
  readonly methodID: {
    readonly methodID: string
    readonly answer?: { readonly [x: string]: string | number | boolean | ReadonlyArray<string> } | undefined
    readonly label?: string | undefined
  }["methodID"]
  readonly answer?: {
    readonly methodID: string
    readonly answer?: { readonly [x: string]: string | number | boolean | ReadonlyArray<string> } | undefined
    readonly label?: string | undefined
  }["answer"]
  readonly label?: {
    readonly methodID: string
    readonly answer?: { readonly [x: string]: string | number | boolean | ReadonlyArray<string> } | undefined
    readonly label?: string | undefined
  }["label"]
}

export type IntegrationOauthConnectOutput = { location: LocationPublicRef; data: IntegrationAttempt }

export type IntegrationOauthStatusInput = {
  readonly integrationID: { readonly integrationID: string; readonly attemptID: string }["integrationID"]
  readonly attemptID: { readonly integrationID: string; readonly attemptID: string }["attemptID"]
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
}

export type IntegrationOauthStatusOutput = { location: LocationPublicRef; data: IntegrationAttemptStatus }

export type IntegrationOauthCompleteInput = {
  readonly integrationID: { readonly integrationID: string; readonly attemptID: string }["integrationID"]
  readonly attemptID: { readonly integrationID: string; readonly attemptID: string }["attemptID"]
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
  readonly code?: { readonly code?: string | undefined }["code"]
}

export type IntegrationOauthCompleteOutput = void

export type IntegrationOauthCancelInput = {
  readonly integrationID: { readonly integrationID: string; readonly attemptID: string }["integrationID"]
  readonly attemptID: { readonly integrationID: string; readonly attemptID: string }["attemptID"]
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
}

export type IntegrationOauthCancelOutput = void

export type IntegrationCommandConnectInput = {
  readonly integrationID: { readonly integrationID: string }["integrationID"]
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
  readonly methodID: { readonly methodID: string; readonly label?: string | undefined }["methodID"]
  readonly label?: { readonly methodID: string; readonly label?: string | undefined }["label"]
}

export type IntegrationCommandConnectOutput = { location: LocationPublicRef; data: IntegrationCommandAttempt }

export type IntegrationCommandStatusInput = {
  readonly integrationID: { readonly integrationID: string; readonly attemptID: string }["integrationID"]
  readonly attemptID: { readonly integrationID: string; readonly attemptID: string }["attemptID"]
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
}

export type IntegrationCommandStatusOutput = { location: LocationPublicRef; data: IntegrationCommandAttemptStatus }

export type IntegrationCommandCancelInput = {
  readonly integrationID: { readonly integrationID: string; readonly attemptID: string }["integrationID"]
  readonly attemptID: { readonly integrationID: string; readonly attemptID: string }["attemptID"]
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
}

export type IntegrationCommandCancelOutput = void

export type McpListInput = {
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
}

export type McpListOutput = { location: LocationPublicRef; data: Array<McpServer> }

export type McpToolsInput = {
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
}

export type McpToolsOutput = { location: LocationPublicRef; data: Array<McpTool> }

export type McpAddInput = {
  readonly server: { readonly server: string }["server"]
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
  readonly config: {
    readonly config:
      | {
          readonly type: "local"
          readonly media?: {
            readonly [x: string]: {
              readonly operations: ReadonlyArray<"generate" | "edit" | "reference">
              readonly formats: ReadonlyArray<string>
              readonly transparency: boolean
            }
          }
          readonly command: ReadonlyArray<string>
          readonly cwd?: string
          readonly environment?: { readonly [x: string]: string }
          readonly disabled?: boolean
          readonly skills?: boolean
          readonly codemode?: boolean
          readonly timeout?: { readonly startup?: number; readonly catalog?: number; readonly execution?: number }
          readonly protocol?: "legacy" | "auto" | "2026-07-28"
        }
      | {
          readonly type: "remote"
          readonly pool?: boolean
          readonly media?: {
            readonly [x: string]: {
              readonly operations: ReadonlyArray<"generate" | "edit" | "reference">
              readonly formats: ReadonlyArray<string>
              readonly transparency: boolean
            }
          }
          readonly url: string
          readonly headers?: { readonly [x: string]: string }
          readonly oauth?:
            | {
                readonly client_id?: string
                readonly client_secret?: string
                readonly scope?: string
                readonly callback_port?: number
                readonly redirect_uri?: string
                readonly auth_server_metadata_url?: string
              }
            | false
          readonly disabled?: boolean
          readonly skills?: boolean
          readonly codemode?: boolean
          readonly timeout?: { readonly startup?: number; readonly catalog?: number; readonly execution?: number }
          readonly protocol?: "legacy" | "auto" | "2026-07-28"
        }
  }["config"]
}

export type McpAddOutput = void

export type McpRemoveInput = {
  readonly server: { readonly server: string }["server"]
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
}

export type McpRemoveOutput = void

export type McpConnectInput = {
  readonly server: { readonly server: string }["server"]
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
}

export type McpConnectOutput = void

export type McpDisconnectInput = {
  readonly server: { readonly server: string }["server"]
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
}

export type McpDisconnectOutput = void

export type McpRestartInput = {
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
}

export type McpRestartOutput = void

export type McpReloadInput = {
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
}

export type McpReloadOutput = void

export type McpResourceCatalogInput = {
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
}

export type McpResourceCatalogOutput = { location: LocationPublicRef; data: McpResourceCatalog }

export type CredentialListOutput = { data: Array<CredentialEntry> }["data"]

export type CredentialCreateInput = {
  readonly id?: {
    readonly id?: string
    readonly integrationID: string
    readonly label?: string
    readonly value:
      | {
          readonly type: "oauth"
          readonly methodID: string
          readonly refresh: string
          readonly access: string
          readonly expires: number
          readonly metadata?: { readonly [x: string]: JsonValue }
        }
      | {
          readonly type: "key"
          readonly key: string
          readonly metadata?: { readonly [x: string]: JsonValue }
          readonly configuration?: {
            readonly [x: string]: string | number | "Infinity" | "-Infinity" | "NaN" | boolean | ReadonlyArray<string>
          }
        }
      | {
          readonly type: "external"
          readonly methodID: string
          readonly metadata?: { readonly [x: string]: JsonValue }
        }
    readonly activate?: boolean
  }["id"]
  readonly integrationID: {
    readonly id?: string
    readonly integrationID: string
    readonly label?: string
    readonly value:
      | {
          readonly type: "oauth"
          readonly methodID: string
          readonly refresh: string
          readonly access: string
          readonly expires: number
          readonly metadata?: { readonly [x: string]: JsonValue }
        }
      | {
          readonly type: "key"
          readonly key: string
          readonly metadata?: { readonly [x: string]: JsonValue }
          readonly configuration?: {
            readonly [x: string]: string | number | "Infinity" | "-Infinity" | "NaN" | boolean | ReadonlyArray<string>
          }
        }
      | {
          readonly type: "external"
          readonly methodID: string
          readonly metadata?: { readonly [x: string]: JsonValue }
        }
    readonly activate?: boolean
  }["integrationID"]
  readonly label?: {
    readonly id?: string
    readonly integrationID: string
    readonly label?: string
    readonly value:
      | {
          readonly type: "oauth"
          readonly methodID: string
          readonly refresh: string
          readonly access: string
          readonly expires: number
          readonly metadata?: { readonly [x: string]: JsonValue }
        }
      | {
          readonly type: "key"
          readonly key: string
          readonly metadata?: { readonly [x: string]: JsonValue }
          readonly configuration?: {
            readonly [x: string]: string | number | "Infinity" | "-Infinity" | "NaN" | boolean | ReadonlyArray<string>
          }
        }
      | {
          readonly type: "external"
          readonly methodID: string
          readonly metadata?: { readonly [x: string]: JsonValue }
        }
    readonly activate?: boolean
  }["label"]
  readonly value: {
    readonly id?: string
    readonly integrationID: string
    readonly label?: string
    readonly value:
      | {
          readonly type: "oauth"
          readonly methodID: string
          readonly refresh: string
          readonly access: string
          readonly expires: number
          readonly metadata?: { readonly [x: string]: JsonValue }
        }
      | {
          readonly type: "key"
          readonly key: string
          readonly metadata?: { readonly [x: string]: JsonValue }
          readonly configuration?: {
            readonly [x: string]: string | number | "Infinity" | "-Infinity" | "NaN" | boolean | ReadonlyArray<string>
          }
        }
      | {
          readonly type: "external"
          readonly methodID: string
          readonly metadata?: { readonly [x: string]: JsonValue }
        }
    readonly activate?: boolean
  }["value"]
  readonly activate?: {
    readonly id?: string
    readonly integrationID: string
    readonly label?: string
    readonly value:
      | {
          readonly type: "oauth"
          readonly methodID: string
          readonly refresh: string
          readonly access: string
          readonly expires: number
          readonly metadata?: { readonly [x: string]: JsonValue }
        }
      | {
          readonly type: "key"
          readonly key: string
          readonly metadata?: { readonly [x: string]: JsonValue }
          readonly configuration?: {
            readonly [x: string]: string | number | "Infinity" | "-Infinity" | "NaN" | boolean | ReadonlyArray<string>
          }
        }
      | {
          readonly type: "external"
          readonly methodID: string
          readonly metadata?: { readonly [x: string]: JsonValue }
        }
    readonly activate?: boolean
  }["activate"]
}

export type CredentialCreateOutput = { data: CredentialEntry }["data"]

export type CredentialUpdateInput = {
  readonly credentialID: { readonly credentialID: string }["credentialID"]
  readonly label?: {
    readonly label?: string
    readonly value?:
      | {
          readonly type: "oauth"
          readonly methodID: string
          readonly refresh: string
          readonly access: string
          readonly expires: number
          readonly metadata?: { readonly [x: string]: JsonValue }
        }
      | {
          readonly type: "key"
          readonly key: string
          readonly metadata?: { readonly [x: string]: JsonValue }
          readonly configuration?: {
            readonly [x: string]: string | number | "Infinity" | "-Infinity" | "NaN" | boolean | ReadonlyArray<string>
          }
        }
      | {
          readonly type: "external"
          readonly methodID: string
          readonly metadata?: { readonly [x: string]: JsonValue }
        }
  }["label"]
  readonly value?: {
    readonly label?: string
    readonly value?:
      | {
          readonly type: "oauth"
          readonly methodID: string
          readonly refresh: string
          readonly access: string
          readonly expires: number
          readonly metadata?: { readonly [x: string]: JsonValue }
        }
      | {
          readonly type: "key"
          readonly key: string
          readonly metadata?: { readonly [x: string]: JsonValue }
          readonly configuration?: {
            readonly [x: string]: string | number | "Infinity" | "-Infinity" | "NaN" | boolean | ReadonlyArray<string>
          }
        }
      | {
          readonly type: "external"
          readonly methodID: string
          readonly metadata?: { readonly [x: string]: JsonValue }
        }
  }["value"]
}

export type CredentialUpdateOutput = void

export type CredentialActivateInput = { readonly credentialID: { readonly credentialID: string }["credentialID"] }

export type CredentialActivateOutput = void

export type CredentialRemoveInput = { readonly credentialID: { readonly credentialID: string }["credentialID"] }

export type CredentialRemoveOutput = void

export type ProjectListInput = { readonly archived?: { readonly archived?: boolean | undefined }["archived"] }

export type ProjectListOutput = Array<Project>

export type ProjectUpdateInput = {
  readonly projectID: { readonly projectID: string }["projectID"]
  readonly canonical?: {
    readonly canonical?: string
    readonly name?: string
    readonly icon?: { readonly url?: string; readonly override?: string; readonly color?: string }
    readonly commands?: { readonly start?: string }
  }["canonical"]
  readonly name?: {
    readonly canonical?: string
    readonly name?: string
    readonly icon?: { readonly url?: string; readonly override?: string; readonly color?: string }
    readonly commands?: { readonly start?: string }
  }["name"]
  readonly icon?: {
    readonly canonical?: string
    readonly name?: string
    readonly icon?: { readonly url?: string; readonly override?: string; readonly color?: string }
    readonly commands?: { readonly start?: string }
  }["icon"]
  readonly commands?: {
    readonly canonical?: string
    readonly name?: string
    readonly icon?: { readonly url?: string; readonly override?: string; readonly color?: string }
    readonly commands?: { readonly start?: string }
  }["commands"]
}

export type ProjectUpdateOutput = Project

export type ProjectRemoveInput = { readonly projectID: { readonly projectID: string }["projectID"] }

export type ProjectRemoveOutput = void

export type FormListInput = {
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
}

export type FormListOutput = { location: LocationPublicRef; data: Array<FormInfo> }

export type PermissionRequestListInput = {
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
}

export type PermissionRequestListOutput = { location: LocationPublicRef; data: Array<PermissionRequest> }

export type PermissionSavedListInput = { readonly projectID?: { readonly projectID?: string | undefined }["projectID"] }

export type PermissionSavedListOutput = { data: Array<PermissionSavedInfo> }["data"]

export type PermissionSavedRemoveInput = { readonly id: { readonly id: string }["id"] }

export type PermissionSavedRemoveOutput = void

export type PermissionCreateInput = {
  readonly sessionID: { readonly sessionID: string }["sessionID"]
  readonly id?: {
    readonly id?: string | null
    readonly action: string
    readonly resources: ReadonlyArray<string>
    readonly save?: ReadonlyArray<string>
    readonly metadata?: { readonly [x: string]: JsonValue }
    readonly source?: { readonly type: "tool"; readonly messageID: string; readonly id: string }
    readonly agent?: string | null
  }["id"]
  readonly action: {
    readonly id?: string | null
    readonly action: string
    readonly resources: ReadonlyArray<string>
    readonly save?: ReadonlyArray<string>
    readonly metadata?: { readonly [x: string]: JsonValue }
    readonly source?: { readonly type: "tool"; readonly messageID: string; readonly id: string }
    readonly agent?: string | null
  }["action"]
  readonly resources: {
    readonly id?: string | null
    readonly action: string
    readonly resources: ReadonlyArray<string>
    readonly save?: ReadonlyArray<string>
    readonly metadata?: { readonly [x: string]: JsonValue }
    readonly source?: { readonly type: "tool"; readonly messageID: string; readonly id: string }
    readonly agent?: string | null
  }["resources"]
  readonly save?: {
    readonly id?: string | null
    readonly action: string
    readonly resources: ReadonlyArray<string>
    readonly save?: ReadonlyArray<string>
    readonly metadata?: { readonly [x: string]: JsonValue }
    readonly source?: { readonly type: "tool"; readonly messageID: string; readonly id: string }
    readonly agent?: string | null
  }["save"]
  readonly metadata?: {
    readonly id?: string | null
    readonly action: string
    readonly resources: ReadonlyArray<string>
    readonly save?: ReadonlyArray<string>
    readonly metadata?: { readonly [x: string]: JsonValue }
    readonly source?: { readonly type: "tool"; readonly messageID: string; readonly id: string }
    readonly agent?: string | null
  }["metadata"]
  readonly source?: {
    readonly id?: string | null
    readonly action: string
    readonly resources: ReadonlyArray<string>
    readonly save?: ReadonlyArray<string>
    readonly metadata?: { readonly [x: string]: JsonValue }
    readonly source?: { readonly type: "tool"; readonly messageID: string; readonly id: string }
    readonly agent?: string | null
  }["source"]
  readonly agent?: {
    readonly id?: string | null
    readonly action: string
    readonly resources: ReadonlyArray<string>
    readonly save?: ReadonlyArray<string>
    readonly metadata?: { readonly [x: string]: JsonValue }
    readonly source?: { readonly type: "tool"; readonly messageID: string; readonly id: string }
    readonly agent?: string | null
  }["agent"]
}

export type PermissionCreateOutput = { data: { id: string; effect: PermissionEffect } }["data"]

export type PermissionListInput = { readonly sessionID: { readonly sessionID: string }["sessionID"] }

export type PermissionListOutput = { data: Array<PermissionRequest> }["data"]

export type PermissionGetInput = {
  readonly sessionID: { readonly sessionID: string; readonly requestID: string }["sessionID"]
  readonly requestID: { readonly sessionID: string; readonly requestID: string }["requestID"]
}

export type PermissionGetOutput = { data: PermissionRequest }["data"]

export type PermissionReplyInput = {
  readonly sessionID: { readonly sessionID: string; readonly requestID: string }["sessionID"]
  readonly requestID: { readonly sessionID: string; readonly requestID: string }["requestID"]
  readonly decision: {
    readonly decision: "once" | "always" | "reject"
    readonly message?: string | undefined
  }["decision"]
  readonly message?: {
    readonly decision: "once" | "always" | "reject"
    readonly message?: string | undefined
  }["message"]
}

export type PermissionReplyOutput = void

export type FileReadInput = {
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
  readonly path: string
}

export type FileReadOutput = globalThis.Uint8Array

export type FileListInput = {
  readonly location?: {
    readonly location?: { readonly directory?: string | undefined } | undefined
    readonly path?: string | undefined
  }["location"]
  readonly path?: {
    readonly location?: { readonly directory?: string | undefined } | undefined
    readonly path?: string | undefined
  }["path"]
}

export type FileListOutput = { location: LocationPublicRef; data: Array<FileSystemEntry> }

export type FileFindInput = {
  readonly location?: {
    readonly location?: { readonly directory?: string | undefined } | undefined
    readonly query: string
    readonly type?: "file" | "directory" | undefined
    readonly limit?: number | undefined
  }["location"]
  readonly query: {
    readonly location?: { readonly directory?: string | undefined } | undefined
    readonly query: string
    readonly type?: "file" | "directory" | undefined
    readonly limit?: number | undefined
  }["query"]
  readonly type?: {
    readonly location?: { readonly directory?: string | undefined } | undefined
    readonly query: string
    readonly type?: "file" | "directory" | undefined
    readonly limit?: number | undefined
  }["type"]
  readonly limit?: {
    readonly location?: { readonly directory?: string | undefined } | undefined
    readonly query: string
    readonly type?: "file" | "directory" | undefined
    readonly limit?: number | undefined
  }["limit"]
}

export type FileFindOutput = { location: LocationPublicRef; data: Array<FileSystemEntry> }

export type FileEditorSearchInput = {
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
  readonly kind: {
    readonly kind: "files" | "text" | "symbols" | "outline" | "problems"
    readonly query: string
    readonly path?: string | undefined
  }["kind"]
  readonly query: {
    readonly kind: "files" | "text" | "symbols" | "outline" | "problems"
    readonly query: string
    readonly path?: string | undefined
  }["query"]
  readonly path?: {
    readonly kind: "files" | "text" | "symbols" | "outline" | "problems"
    readonly query: string
    readonly path?: string | undefined
  }["path"]
}

export type FileEditorSearchOutput = { location: LocationPublicRef; data: FileSystemEditorResults }

export type FileEditorNavigateInput = {
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
  readonly path: {
    readonly path: string
    readonly text: string
    readonly line: number
    readonly character: number
    readonly operation: "definition" | "references" | "hover" | "rename"
    readonly name?: string | undefined
  }["path"]
  readonly text: {
    readonly path: string
    readonly text: string
    readonly line: number
    readonly character: number
    readonly operation: "definition" | "references" | "hover" | "rename"
    readonly name?: string | undefined
  }["text"]
  readonly line: {
    readonly path: string
    readonly text: string
    readonly line: number
    readonly character: number
    readonly operation: "definition" | "references" | "hover" | "rename"
    readonly name?: string | undefined
  }["line"]
  readonly character: {
    readonly path: string
    readonly text: string
    readonly line: number
    readonly character: number
    readonly operation: "definition" | "references" | "hover" | "rename"
    readonly name?: string | undefined
  }["character"]
  readonly operation: {
    readonly path: string
    readonly text: string
    readonly line: number
    readonly character: number
    readonly operation: "definition" | "references" | "hover" | "rename"
    readonly name?: string | undefined
  }["operation"]
  readonly name?: {
    readonly path: string
    readonly text: string
    readonly line: number
    readonly character: number
    readonly operation: "definition" | "references" | "hover" | "rename"
    readonly name?: string | undefined
  }["name"]
}

export type FileEditorNavigateOutput = { location: LocationPublicRef; data: FileSystemEditorNavigation }

export type FileEditorCheckInput = {
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
  readonly path: { readonly path: string; readonly text: string }["path"]
  readonly text: { readonly path: string; readonly text: string }["text"]
}

export type FileEditorCheckOutput = { location: LocationPublicRef; data: FileSystemEditorDiagnostics }

export type FileSaveReviewInput = {
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
  readonly path: { readonly path: string; readonly original: string; readonly text: string }["path"]
  readonly original: { readonly path: string; readonly original: string; readonly text: string }["original"]
  readonly text: { readonly path: string; readonly original: string; readonly text: string }["text"]
}

export type FileSaveReviewOutput = { location: LocationPublicRef; data: FileSystemReviewResult }

export type FileWriteInput = {
  readonly location?: {
    readonly location?: { readonly directory?: string | undefined } | undefined
    readonly path: string
  }["location"]
  readonly path: {
    readonly location?: { readonly directory?: string | undefined } | undefined
    readonly path: string
  }["path"]
  readonly payload: globalThis.Uint8Array
}

export type FileWriteOutput = { location: LocationPublicRef; data: FileSystemWrite }

export type CommandListInput = {
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
}

export type CommandListOutput = { location: LocationPublicRef; data: Array<CommandInfo> }

export type SkillListInput = {
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
}

export type SkillListOutput = { location: LocationPublicRef; data: Array<SkillInfo> }

export type RpcCallInput = {
  readonly rpcID: { readonly rpcID: string; readonly method: string }["rpcID"]
  readonly method: { readonly rpcID: string; readonly method: string }["method"]
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
  readonly input?: { readonly input: JsonValue }["input"]
}

export type RpcCallOutput = RpcOutput

export type EventSubscribeInput = {
  readonly epoch?: { readonly epoch?: string | undefined; readonly cursor?: number | undefined }["epoch"]
  readonly cursor?: { readonly epoch?: string | undefined; readonly cursor?: number | undefined }["cursor"]
}

export type EventSubscribeOutput = V2Event

export type EventAckInput = {
  readonly epoch: { readonly epoch: string; readonly cursor: number }["epoch"]
  readonly cursor: { readonly epoch: string; readonly cursor: number }["cursor"]
}

export type EventAckOutput = void

export type PtyListInput = {
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
}

export type PtyListOutput = { location: LocationPublicRef; data: Array<Pty> }

export type PtyCreateInput = {
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
  readonly command?: {
    readonly command?: string
    readonly args?: ReadonlyArray<string>
    readonly cwd?: string
    readonly title?: string
    readonly env?: { readonly [x: string]: string }
  }["command"]
  readonly args?: {
    readonly command?: string
    readonly args?: ReadonlyArray<string>
    readonly cwd?: string
    readonly title?: string
    readonly env?: { readonly [x: string]: string }
  }["args"]
  readonly cwd?: {
    readonly command?: string
    readonly args?: ReadonlyArray<string>
    readonly cwd?: string
    readonly title?: string
    readonly env?: { readonly [x: string]: string }
  }["cwd"]
  readonly title?: {
    readonly command?: string
    readonly args?: ReadonlyArray<string>
    readonly cwd?: string
    readonly title?: string
    readonly env?: { readonly [x: string]: string }
  }["title"]
  readonly env?: {
    readonly command?: string
    readonly args?: ReadonlyArray<string>
    readonly cwd?: string
    readonly title?: string
    readonly env?: { readonly [x: string]: string }
  }["env"]
}

export type PtyCreateOutput = { location: LocationPublicRef; data: Pty }

export type PtyGetInput = {
  readonly ptyID: { readonly ptyID: string }["ptyID"]
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
}

export type PtyGetOutput = { location: LocationPublicRef; data: Pty }

export type PtyUpdateInput = {
  readonly ptyID: { readonly ptyID: string }["ptyID"]
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
  readonly title?: {
    readonly title?: string
    readonly size?: { readonly rows: number; readonly cols: number }
  }["title"]
  readonly size?: { readonly title?: string; readonly size?: { readonly rows: number; readonly cols: number } }["size"]
}

export type PtyUpdateOutput = { location: LocationPublicRef; data: Pty }

export type PtyRemoveInput = {
  readonly ptyID: { readonly ptyID: string }["ptyID"]
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
}

export type PtyRemoveOutput = void

export type PtyConnectTokenInput = {
  readonly ptyID: { readonly ptyID: string }["ptyID"]
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
  readonly "x-opencode-ticket"?: { readonly "x-opencode-ticket"?: string | undefined }["x-opencode-ticket"]
}

export type PtyConnectTokenOutput = { location: LocationPublicRef; data: PtyTicketConnectToken }

export type ExperimentalPersistentPtyReadInput = {
  readonly sessionID: { readonly sessionID: string }["sessionID"]
  readonly lines?: { readonly lines?: number | undefined }["lines"]
}

export type ExperimentalPersistentPtyReadOutput = { data: PersistentPtyReadResult | null }["data"]

export type ExperimentalPersistentPtyListInput = { readonly sessionID: { readonly sessionID: string }["sessionID"] }

export type ExperimentalPersistentPtyListOutput = { data: Array<PersistentPtyInfo> }["data"]

export type ExperimentalPersistentPtyCreateInput = {
  readonly sessionID: { readonly sessionID: string }["sessionID"]
  readonly command?: {
    readonly command?: string
    readonly args: ReadonlyArray<string>
    readonly cwd?: string
    readonly title: string
    readonly env: { readonly [x: string]: string }
    readonly size?: { readonly cols: number; readonly rows: number }
  }["command"]
  readonly args: {
    readonly command?: string
    readonly args: ReadonlyArray<string>
    readonly cwd?: string
    readonly title: string
    readonly env: { readonly [x: string]: string }
    readonly size?: { readonly cols: number; readonly rows: number }
  }["args"]
  readonly cwd?: {
    readonly command?: string
    readonly args: ReadonlyArray<string>
    readonly cwd?: string
    readonly title: string
    readonly env: { readonly [x: string]: string }
    readonly size?: { readonly cols: number; readonly rows: number }
  }["cwd"]
  readonly title: {
    readonly command?: string
    readonly args: ReadonlyArray<string>
    readonly cwd?: string
    readonly title: string
    readonly env: { readonly [x: string]: string }
    readonly size?: { readonly cols: number; readonly rows: number }
  }["title"]
  readonly env: {
    readonly command?: string
    readonly args: ReadonlyArray<string>
    readonly cwd?: string
    readonly title: string
    readonly env: { readonly [x: string]: string }
    readonly size?: { readonly cols: number; readonly rows: number }
  }["env"]
  readonly size?: {
    readonly command?: string
    readonly args: ReadonlyArray<string>
    readonly cwd?: string
    readonly title: string
    readonly env: { readonly [x: string]: string }
    readonly size?: { readonly cols: number; readonly rows: number }
  }["size"]
}

export type ExperimentalPersistentPtyCreateOutput = { data: PersistentPtyInfo }["data"]

export type ExperimentalPersistentPtyShutdownOutput = void

export type ExperimentalPersistentPtyHandoffOutput = { handoff: PersistentPtyHandoff | null }

export type ExperimentalPersistentPtyGetInput = { readonly ptyID: { readonly ptyID: string }["ptyID"] }

export type ExperimentalPersistentPtyGetOutput = { data: PersistentPtyInfo }["data"]

export type ExperimentalPersistentPtyUpdateInput = {
  readonly ptyID: { readonly ptyID: string }["ptyID"]
  readonly attachmentID?: {
    readonly attachmentID?: string
    readonly size: { readonly cols: number; readonly rows: number }
  }["attachmentID"]
  readonly size: {
    readonly attachmentID?: string
    readonly size: { readonly cols: number; readonly rows: number }
  }["size"]
}

export type ExperimentalPersistentPtyUpdateOutput = { data: PersistentPtyInfo }["data"]

export type ExperimentalPersistentPtySnapshotInput = { readonly ptyID: { readonly ptyID: string }["ptyID"] }

export type ExperimentalPersistentPtySnapshotOutput = { data: PersistentPtySnapshot }["data"]

export type ExperimentalPersistentPtyRemoveInput = { readonly ptyID: { readonly ptyID: string }["ptyID"] }

export type ExperimentalPersistentPtyRemoveOutput = void

export type ExperimentalPersistentPtyConnectTokenInput = {
  readonly ptyID: { readonly ptyID: string }["ptyID"]
  readonly "x-opencode-ticket"?: { readonly "x-opencode-ticket"?: string | undefined }["x-opencode-ticket"]
}

export type ExperimentalPersistentPtyConnectTokenOutput = { data: PtyTicketConnectToken }["data"]

export type ExperimentalMediaGetInput = { readonly hash: { readonly hash: string }["hash"] }

export type ExperimentalMediaGetOutput = globalThis.Uint8Array

export type ShellListInput = {
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
}

export type ShellListOutput = { location: LocationPublicRef; data: Array<ShellInfo1> }

export type ShellCreateInput = {
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
  readonly command: {
    readonly command: string
    readonly cwd?: string
    readonly timeout?: number
    readonly metadata?: { readonly [x: string]: JsonValue }
  }["command"]
  readonly cwd?: {
    readonly command: string
    readonly cwd?: string
    readonly timeout?: number
    readonly metadata?: { readonly [x: string]: JsonValue }
  }["cwd"]
  readonly timeout?: {
    readonly command: string
    readonly cwd?: string
    readonly timeout?: number
    readonly metadata?: { readonly [x: string]: JsonValue }
  }["timeout"]
  readonly metadata?: {
    readonly command: string
    readonly cwd?: string
    readonly timeout?: number
    readonly metadata?: { readonly [x: string]: JsonValue }
  }["metadata"]
}

export type ShellCreateOutput = { location: LocationPublicRef; data: ShellInfo1 }

export type ShellGetInput = {
  readonly id: { readonly id: string }["id"]
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
}

export type ShellGetOutput = { location: LocationPublicRef; data: ShellInfo1 }

export type ShellOutputInput = {
  readonly id: { readonly id: string }["id"]
  readonly location?: {
    readonly location?: { readonly directory?: string | undefined } | undefined
    readonly cursor?: number | undefined
    readonly limit?: number | undefined
  }["location"]
  readonly cursor?: {
    readonly location?: { readonly directory?: string | undefined } | undefined
    readonly cursor?: number | undefined
    readonly limit?: number | undefined
  }["cursor"]
  readonly limit?: {
    readonly location?: { readonly directory?: string | undefined } | undefined
    readonly cursor?: number | undefined
    readonly limit?: number | undefined
  }["limit"]
}

export type ShellOutputOutput = {
  location: LocationPublicRef
  data: { output: string; cursor: number; size: number; truncated: boolean }
}

export type ShellRemoveInput = {
  readonly id: { readonly id: string }["id"]
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
}

export type ShellRemoveOutput = void

export type ReferenceListInput = {
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
}

export type ReferenceListOutput = { location: LocationPublicRef; data: Array<ReferenceInfo> }

export type WorktreeListInput = { readonly projectID: { readonly projectID: string }["projectID"] }

export type WorktreeListOutput = WorktreeList

export type WorktreeCreateInput = {
  readonly projectID: {
    readonly projectID: string
    readonly from?: string
    readonly branch?: string
    readonly directory?: string
    readonly name?: string
  }["projectID"]
  readonly from?: {
    readonly projectID: string
    readonly from?: string
    readonly branch?: string
    readonly directory?: string
    readonly name?: string
  }["from"]
  readonly branch?: {
    readonly projectID: string
    readonly from?: string
    readonly branch?: string
    readonly directory?: string
    readonly name?: string
  }["branch"]
  readonly directory?: {
    readonly projectID: string
    readonly from?: string
    readonly branch?: string
    readonly directory?: string
    readonly name?: string
  }["directory"]
  readonly name?: {
    readonly projectID: string
    readonly from?: string
    readonly branch?: string
    readonly directory?: string
    readonly name?: string
  }["name"]
}

export type WorktreeCreateOutput = WorktreeInfo

export type WorktreeRemoveInput = {
  readonly projectID: { readonly projectID: string; readonly directory: string; readonly force: boolean }["projectID"]
  readonly directory: { readonly projectID: string; readonly directory: string; readonly force: boolean }["directory"]
  readonly force: { readonly projectID: string; readonly directory: string; readonly force: boolean }["force"]
}

export type WorktreeRemoveOutput = void

export type WorktreeRefreshInput = { readonly projectID: { readonly projectID: string }["projectID"] }

export type WorktreeRefreshOutput = void

export type VcsInitInput = {
  readonly location?: {
    readonly location?: { readonly directory?: string | undefined } | undefined
    readonly provider?: string | undefined
  }["location"]
  readonly provider?: {
    readonly location?: { readonly directory?: string | undefined } | undefined
    readonly provider?: string | undefined
  }["provider"]
}

export type VcsInitOutput = void

export type VcsGetInput = {
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
}

export type VcsGetOutput = { location: LocationPublicRef; data: VcsInfo }

export type VcsBaseInput = {
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
}

export type VcsBaseOutput = { location: LocationPublicRef; data: VcsBase | null }

export type VcsStatusInput = {
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
}

export type VcsStatusOutput = { location: LocationPublicRef; data: Array<VcsFileStatus> }

export type VcsBranchListInput = {
  readonly location?: {
    readonly location?: { readonly directory?: string | undefined } | undefined
    readonly search?: string | undefined
    readonly limit?: number | undefined
  }["location"]
  readonly search?: {
    readonly location?: { readonly directory?: string | undefined } | undefined
    readonly search?: string | undefined
    readonly limit?: number | undefined
  }["search"]
  readonly limit?: {
    readonly location?: { readonly directory?: string | undefined } | undefined
    readonly search?: string | undefined
    readonly limit?: number | undefined
  }["limit"]
}

export type VcsBranchListOutput = { location: LocationPublicRef; data: VcsBranchList }

export type VcsDiffInput = {
  readonly location?: {
    readonly location?: { readonly directory?: string | undefined } | undefined
    readonly mode: "working" | "branch" | "committed"
    readonly base?: string | undefined
    readonly context?: number | undefined
  }["location"]
  readonly mode: {
    readonly location?: { readonly directory?: string | undefined } | undefined
    readonly mode: "working" | "branch" | "committed"
    readonly base?: string | undefined
    readonly context?: number | undefined
  }["mode"]
  readonly base?: {
    readonly location?: { readonly directory?: string | undefined } | undefined
    readonly mode: "working" | "branch" | "committed"
    readonly base?: string | undefined
    readonly context?: number | undefined
  }["base"]
  readonly context?: {
    readonly location?: { readonly directory?: string | undefined } | undefined
    readonly mode: "working" | "branch" | "committed"
    readonly base?: string | undefined
    readonly context?: number | undefined
  }["context"]
}

export type VcsDiffOutput = { location: LocationPublicRef; data: Array<FileDiffInfo> }

export type DebugRgFilesInput = {
  readonly location?: {
    readonly location?: { readonly directory?: string | undefined } | undefined
    readonly glob?: string | undefined
    readonly query?: string | undefined
    readonly limit?: number | undefined
  }["location"]
  readonly glob?: {
    readonly location?: { readonly directory?: string | undefined } | undefined
    readonly glob?: string | undefined
    readonly query?: string | undefined
    readonly limit?: number | undefined
  }["glob"]
  readonly query?: {
    readonly location?: { readonly directory?: string | undefined } | undefined
    readonly glob?: string | undefined
    readonly query?: string | undefined
    readonly limit?: number | undefined
  }["query"]
  readonly limit?: {
    readonly location?: { readonly directory?: string | undefined } | undefined
    readonly glob?: string | undefined
    readonly query?: string | undefined
    readonly limit?: number | undefined
  }["limit"]
}

export type DebugRgFilesOutput = Array<FileSystemEntry>

export type DebugRgSearchInput = {
  readonly location?: {
    readonly location?: { readonly directory?: string | undefined } | undefined
    readonly pattern: string
    readonly glob?: string | undefined
    readonly limit?: number | undefined
  }["location"]
  readonly pattern: {
    readonly location?: { readonly directory?: string | undefined } | undefined
    readonly pattern: string
    readonly glob?: string | undefined
    readonly limit?: number | undefined
  }["pattern"]
  readonly glob?: {
    readonly location?: { readonly directory?: string | undefined } | undefined
    readonly pattern: string
    readonly glob?: string | undefined
    readonly limit?: number | undefined
  }["glob"]
  readonly limit?: {
    readonly location?: { readonly directory?: string | undefined } | undefined
    readonly pattern: string
    readonly glob?: string | undefined
    readonly limit?: number | undefined
  }["limit"]
}

export type DebugRgSearchOutput = Array<FileSystemMatch>

export type DebugTodosInput = { readonly sessionID: { readonly sessionID: string }["sessionID"] }

export type DebugTodosOutput = {
  sessionID: string
  tasks: Array<{
    id: string
    status: string
    priority: string
    content: string
    revision?: number | undefined
    source?: { type: string; messageID: string; quote: string; paraphrase?: string | undefined } | undefined
    criterion?: string | undefined
    evidence?: string | undefined
    reason?: string | undefined
    scopeChange?: { messageID: string; quote: string; paraphrase?: string | undefined } | undefined
    refusals: number
  }>
  errors: Array<{ time: string; kind: string; message: string; callID: string }>
}

export type DebugGuardsInput = {
  readonly since?: { readonly since?: number | undefined; readonly limit?: number | undefined }["since"]
  readonly limit?: { readonly since?: number | undefined; readonly limit?: number | undefined }["limit"]
}

export type DebugGuardsOutput = {
  summary: Array<{
    guard:
      | "stall"
      | "tool_timeout"
      | "loop"
      | "steps"
      | "aux"
      | "orphan"
      | "goal"
      | "compaction"
      | "budget"
      | "intelligence"
      | "stop_loss"
    action: "warn" | "correct" | "stop"
    count: number
  }>
  recent: Array<{
    id: string
    sessionID: string
    guard:
      | "stall"
      | "tool_timeout"
      | "loop"
      | "steps"
      | "aux"
      | "orphan"
      | "goal"
      | "compaction"
      | "budget"
      | "intelligence"
      | "stop_loss"
    action: "warn" | "correct" | "stop"
    subject?: string | undefined
    detail: string
    at: number
  }>
}

export type DebugLocationListOutput = Array<LocationPublicRef>

export type DebugLocationEvictInput = {
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
}

export type DebugLocationEvictOutput = void

export type WebsearchProvidersInput = {
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
}

export type WebsearchProvidersOutput = { location: LocationPublicRef; data: Array<WebSearchProvider> }

export type WebsearchQueryInput = {
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
  readonly query: { readonly query: string; readonly providerID?: string }["query"]
  readonly providerID?: { readonly query: string; readonly providerID?: string }["providerID"]
}

export type WebsearchQueryOutput = {
  location: LocationPublicRef
  data: { providerID: string; results: Array<WebSearchResult> }
}

export type ConfigGetInput = {
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
}

export type ConfigGetOutput = Array<ConfigEntry>

export type ConfigShellsOutput = Array<ConfigShellOption>

export type ConfigUpdateInput = {
  readonly shell?: {
    readonly shell?: string | null
    readonly voice?: {
      readonly provider: "openai" | "openrouter" | "elevenlabs" | "deepgram" | "openai-compatible"
      readonly mode?: "batch" | "realtime"
      readonly model: string
      readonly connection?:
        | { readonly type: "credential"; readonly id: string }
        | { readonly type: "env"; readonly name: string }
      readonly baseURL?: string
      readonly language?: string
    } | null
  }["shell"]
  readonly voice?: {
    readonly shell?: string | null
    readonly voice?: {
      readonly provider: "openai" | "openrouter" | "elevenlabs" | "deepgram" | "openai-compatible"
      readonly mode?: "batch" | "realtime"
      readonly model: string
      readonly connection?:
        | { readonly type: "credential"; readonly id: string }
        | { readonly type: "env"; readonly name: string }
      readonly baseURL?: string
      readonly language?: string
    } | null
  }["voice"]
}

export type ConfigUpdateOutput = void

export type VoiceConnectionsInput = {
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
}

export type VoiceConnectionsOutput = { data: Array<VoiceSavedConnection> }["data"]

export type VoiceConnectInput = {
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
  readonly label: { readonly label: string; readonly key: string }["label"]
  readonly key: { readonly label: string; readonly key: string }["key"]
}

export type VoiceConnectOutput = { data: VoiceSavedConnection }["data"]

export type VoiceModelsInput = {
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
  readonly provider: {
    readonly provider: "openai" | "openrouter" | "elevenlabs" | "deepgram" | "openai-compatible"
    readonly connection?:
      | { readonly type: "credential"; readonly id: string }
      | { readonly type: "env"; readonly name: string }
    readonly baseURL?: string
  }["provider"]
  readonly connection?: {
    readonly provider: "openai" | "openrouter" | "elevenlabs" | "deepgram" | "openai-compatible"
    readonly connection?:
      | { readonly type: "credential"; readonly id: string }
      | { readonly type: "env"; readonly name: string }
    readonly baseURL?: string
  }["connection"]
  readonly baseURL?: {
    readonly provider: "openai" | "openrouter" | "elevenlabs" | "deepgram" | "openai-compatible"
    readonly connection?:
      | { readonly type: "credential"; readonly id: string }
      | { readonly type: "env"; readonly name: string }
    readonly baseURL?: string
  }["baseURL"]
}

export type VoiceModelsOutput = { data: Array<{ id: string; name: string }> }["data"]

export type VoiceTranscribeInput = {
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
  readonly audio: { readonly audio: string }["audio"]
}

export type VoiceTranscribeOutput = { data: { text: string } }["data"]

export type VoiceRealtimeInput = {
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
}

export type VoiceRealtimeOutput = { data: VoiceRealtimeAccess }["data"]

export type HookStatusInput = {
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
}

export type HookStatusOutput = { location: LocationPublicRef; data: HookStatus }

export type HookTrustInput = {
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
}

export type HookTrustOutput = { location: LocationPublicRef; data: HookTrust }

export type HookRevokeInput = {
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
}

export type HookRevokeOutput = { location: LocationPublicRef; data: HookTrust }

export type HookImportInput = {
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
}

export type HookImportOutput = { location: LocationPublicRef; data: HookImportResult }

export type LspStatusInput = {
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
}

export type LspStatusOutput = { location: LocationPublicRef; data: Array<LSPStatus> }

export type LspDiagnosticsInput = {
  readonly location?: {
    readonly location?: { readonly directory?: string | undefined } | undefined
    readonly path: string
  }["location"]
  readonly path: {
    readonly location?: { readonly directory?: string | undefined } | undefined
    readonly path: string
  }["path"]
}

export type LspDiagnosticsOutput = { location: LocationPublicRef; data: { [x: string]: Array<LSPDiagnostic> } }

export type LspSymbolsInput = {
  readonly location?: {
    readonly location?: { readonly directory?: string | undefined } | undefined
    readonly query: string
  }["location"]
  readonly query: {
    readonly location?: { readonly directory?: string | undefined } | undefined
    readonly query: string
  }["query"]
}

export type LspSymbolsOutput = { location: LocationPublicRef; data: Array<any> }

export type LspDocumentSymbolsInput = {
  readonly location?: {
    readonly location?: { readonly directory?: string | undefined } | undefined
    readonly path: string
  }["location"]
  readonly path: {
    readonly location?: { readonly directory?: string | undefined } | undefined
    readonly path: string
  }["path"]
}

export type LspDocumentSymbolsOutput = { location: LocationPublicRef; data: Array<any> }

export type FormatterStatusInput = {
  readonly location?: { readonly location?: { readonly directory?: string | undefined } | undefined }["location"]
}

export type FormatterStatusOutput = { location: LocationPublicRef; data: Array<FormatterStatus> }

export type ServerIntelligenceArtifactsInput = { readonly sessionID: { readonly sessionID: string }["sessionID"] }

export type ServerIntelligenceArtifactsOutput = Array<IntelligenceArtifact>

export type ServerIntelligenceReviewLearningInput = {
  readonly id: { readonly id: string }["id"]
  readonly sessionID: { readonly sessionID: string }["sessionID"]
  readonly status: { readonly status: "approved" | "rejected"; readonly reason?: string }["status"]
  readonly reason?: { readonly status: "approved" | "rejected"; readonly reason?: string }["reason"]
}

export type ServerIntelligenceReviewLearningOutput = IntelligenceArtifact

export type ServerIntelligenceSessionModeInput = {
  readonly sessionID: { readonly sessionID: string }["sessionID"]
  readonly reasoning: { readonly reasoning: ("single" | "dual" | "observe") | null }["reasoning"]
}

export type ServerIntelligenceSessionModeOutput = IntelligenceSettings

export type ServerIntelligenceEvidenceInput = {
  readonly id: { readonly id: string }["id"]
  readonly sessionID: { readonly sessionID: string }["sessionID"]
}

export type ServerIntelligenceEvidenceOutput = JsonValue

export type ServerIntelligenceHistoryInput = {
  readonly sessionID: { readonly sessionID: string; readonly limit?: number | undefined }["sessionID"]
  readonly limit?: { readonly sessionID: string; readonly limit?: number | undefined }["limit"]
}

export type ServerIntelligenceHistoryOutput = Array<IntelligenceEvaluation>

export type ServerIntelligenceStatusInput = {
  readonly sessionID?: { readonly sessionID?: string | undefined }["sessionID"]
}

export type ServerIntelligenceStatusOutput = IntelligenceStatus

export type ServerIntelligenceSaveInput = {
  readonly settings: {
    readonly settings: {
      readonly enabled: boolean
      readonly reasoning?: "single" | "dual" | "observe"
      readonly onboarding: "pending" | "deferred" | "completed"
      readonly principal?: {
        readonly id: string
        readonly providerID: string
        readonly variant?: string
        readonly connection?:
          | { readonly type: "credential"; readonly id: string }
          | { readonly type: "env"; readonly name: string }
      }
      readonly fast?: {
        readonly id: string
        readonly providerID: string
        readonly variant?: string
        readonly connection?:
          | { readonly type: "credential"; readonly id: string }
          | { readonly type: "env"; readonly name: string }
      }
      readonly evaluator?: {
        readonly transport:
          | "opencode-zen"
          | "openrouter"
          | "typesafe"
          | "red-router"
          | "cloudflare-ai-gateway"
          | "vercel"
          | "vivgrid"
          | "nano-gpt"
        readonly baseURL: string
        readonly model: string
        readonly credentialID?: string
        readonly endpoint?: "systemone" | "decisions"
      }
    }
    readonly apiKey?: string
  }["settings"]
  readonly apiKey?: {
    readonly settings: {
      readonly enabled: boolean
      readonly reasoning?: "single" | "dual" | "observe"
      readonly onboarding: "pending" | "deferred" | "completed"
      readonly principal?: {
        readonly id: string
        readonly providerID: string
        readonly variant?: string
        readonly connection?:
          | { readonly type: "credential"; readonly id: string }
          | { readonly type: "env"; readonly name: string }
      }
      readonly fast?: {
        readonly id: string
        readonly providerID: string
        readonly variant?: string
        readonly connection?:
          | { readonly type: "credential"; readonly id: string }
          | { readonly type: "env"; readonly name: string }
      }
      readonly evaluator?: {
        readonly transport:
          | "opencode-zen"
          | "openrouter"
          | "typesafe"
          | "red-router"
          | "cloudflare-ai-gateway"
          | "vercel"
          | "vivgrid"
          | "nano-gpt"
        readonly baseURL: string
        readonly model: string
        readonly credentialID?: string
        readonly endpoint?: "systemone" | "decisions"
      }
    }
    readonly apiKey?: string
  }["apiKey"]
}

export type ServerIntelligenceSaveOutput = IntelligenceSettings

export type ServerIntelligenceDiscoverInput = {
  readonly evaluator: {
    readonly evaluator: {
      readonly transport:
        | "opencode-zen"
        | "openrouter"
        | "typesafe"
        | "red-router"
        | "cloudflare-ai-gateway"
        | "vercel"
        | "vivgrid"
        | "nano-gpt"
      readonly baseURL: string
      readonly model?: string
      readonly credentialID?: string
      readonly endpoint?: "systemone" | "decisions"
    }
    readonly apiKey?: string
  }["evaluator"]
  readonly apiKey?: {
    readonly evaluator: {
      readonly transport:
        | "opencode-zen"
        | "openrouter"
        | "typesafe"
        | "red-router"
        | "cloudflare-ai-gateway"
        | "vercel"
        | "vivgrid"
        | "nano-gpt"
      readonly baseURL: string
      readonly model?: string
      readonly credentialID?: string
      readonly endpoint?: "systemone" | "decisions"
    }
    readonly apiKey?: string
  }["apiKey"]
}

export type ServerIntelligenceDiscoverOutput = IntelligenceModels

export type ServerIntelligenceProbeInput = {
  readonly evaluator: {
    readonly evaluator: {
      readonly transport:
        | "opencode-zen"
        | "openrouter"
        | "typesafe"
        | "red-router"
        | "cloudflare-ai-gateway"
        | "vercel"
        | "vivgrid"
        | "nano-gpt"
      readonly baseURL: string
      readonly model: string
      readonly credentialID?: string
      readonly endpoint?: "systemone" | "decisions"
    }
    readonly apiKey?: string
  }["evaluator"]
  readonly apiKey?: {
    readonly evaluator: {
      readonly transport:
        | "opencode-zen"
        | "openrouter"
        | "typesafe"
        | "red-router"
        | "cloudflare-ai-gateway"
        | "vercel"
        | "vivgrid"
        | "nano-gpt"
      readonly baseURL: string
      readonly model: string
      readonly credentialID?: string
      readonly endpoint?: "systemone" | "decisions"
    }
    readonly apiKey?: string
  }["apiKey"]
}

export type ServerIntelligenceProbeOutput = IntelligenceCheck

export type WorkersPlanInput = {
  readonly planner?: {
    readonly planner?: string
    readonly prompt: string
    readonly directory: string
    readonly workers: ReadonlyArray<string>
    readonly check: "git" | "bun test" | "cargo test" | "npm test"
  }["planner"]
  readonly prompt: {
    readonly planner?: string
    readonly prompt: string
    readonly directory: string
    readonly workers: ReadonlyArray<string>
    readonly check: "git" | "bun test" | "cargo test" | "npm test"
  }["prompt"]
  readonly directory: {
    readonly planner?: string
    readonly prompt: string
    readonly directory: string
    readonly workers: ReadonlyArray<string>
    readonly check: "git" | "bun test" | "cargo test" | "npm test"
  }["directory"]
  readonly workers: {
    readonly planner?: string
    readonly prompt: string
    readonly directory: string
    readonly workers: ReadonlyArray<string>
    readonly check: "git" | "bun test" | "cargo test" | "npm test"
  }["workers"]
  readonly check: {
    readonly planner?: string
    readonly prompt: string
    readonly directory: string
    readonly workers: ReadonlyArray<string>
    readonly check: "git" | "bun test" | "cargo test" | "npm test"
  }["check"]
}

export type WorkersPlanOutput = WorkerPlan

export type WorkersPlansOutput = Array<WorkerPlan>

export type WorkersReviewPlanInput = { readonly id: { readonly id: string }["id"] }

export type WorkersReviewPlanOutput = WorkerPlan

export type WorkersAdvancePlanInput = {
  readonly id: { readonly id: string }["id"]
  readonly revision: {
    readonly revision: number
    readonly action: "run" | "apply" | "cancel" | "ours" | "theirs" | "verify" | "repair"
    readonly head: string
  }["revision"]
  readonly action: {
    readonly revision: number
    readonly action: "run" | "apply" | "cancel" | "ours" | "theirs" | "verify" | "repair"
    readonly head: string
  }["action"]
  readonly head: {
    readonly revision: number
    readonly action: "run" | "apply" | "cancel" | "ours" | "theirs" | "verify" | "repair"
    readonly head: string
  }["head"]
}

export type WorkersAdvancePlanOutput = WorkerPlan

export type WorkersPlanWorkspaceInput = {
  readonly plan: {
    readonly plan: string
    readonly task: string
    readonly directory: string
    readonly operation: "prepare" | "collect" | "discard"
    readonly base: string
    readonly patch?: string
    readonly tree: string
  }["plan"]
  readonly task: {
    readonly plan: string
    readonly task: string
    readonly directory: string
    readonly operation: "prepare" | "collect" | "discard"
    readonly base: string
    readonly patch?: string
    readonly tree: string
  }["task"]
  readonly directory: {
    readonly plan: string
    readonly task: string
    readonly directory: string
    readonly operation: "prepare" | "collect" | "discard"
    readonly base: string
    readonly patch?: string
    readonly tree: string
  }["directory"]
  readonly operation: {
    readonly plan: string
    readonly task: string
    readonly directory: string
    readonly operation: "prepare" | "collect" | "discard"
    readonly base: string
    readonly patch?: string
    readonly tree: string
  }["operation"]
  readonly base: {
    readonly plan: string
    readonly task: string
    readonly directory: string
    readonly operation: "prepare" | "collect" | "discard"
    readonly base: string
    readonly patch?: string
    readonly tree: string
  }["base"]
  readonly patch?: {
    readonly plan: string
    readonly task: string
    readonly directory: string
    readonly operation: "prepare" | "collect" | "discard"
    readonly base: string
    readonly patch?: string
    readonly tree: string
  }["patch"]
  readonly tree: {
    readonly plan: string
    readonly task: string
    readonly directory: string
    readonly operation: "prepare" | "collect" | "discard"
    readonly base: string
    readonly patch?: string
    readonly tree: string
  }["tree"]
}

export type WorkersPlanWorkspaceOutput = WorkerPlanCheckout

export type WorkersInviteInput = {
  readonly id: { readonly id: string; readonly tags: ReadonlyArray<string> }["id"]
  readonly tags: { readonly id: string; readonly tags: ReadonlyArray<string> }["tags"]
}

export type WorkersInviteOutput = WorkerInvitation

export type WorkersRevokeInvitationInput = { readonly code: { readonly code: string }["code"] }

export type WorkersRevokeInvitationOutput = void

export type WorkersEnrollInput = {
  readonly code: {
    readonly code: string
    readonly url: string
    readonly password: string
    readonly directories: ReadonlyArray<string>
  }["code"]
  readonly url: {
    readonly code: string
    readonly url: string
    readonly password: string
    readonly directories: ReadonlyArray<string>
  }["url"]
  readonly password: {
    readonly code: string
    readonly url: string
    readonly password: string
    readonly directories: ReadonlyArray<string>
  }["password"]
  readonly directories: {
    readonly code: string
    readonly url: string
    readonly password: string
    readonly directories: ReadonlyArray<string>
  }["directories"]
}

export type WorkersEnrollOutput = WorkerStatus

export type WorkersTunnelOutput = boolean

export type WorkersControlInput = {
  readonly id: { readonly id: string }["id"]
  readonly payload:
    | { readonly kind: "cancel"; readonly task: string }
    | { readonly kind: "interrupt"; readonly task: string }
    | {
        readonly kind: "prompt"
        readonly task: string
        readonly id: string
        readonly text: string
        readonly delivery: "steer" | "queue"
      }
}

export type WorkersControlOutput = void

export type WorkersMemoryInput = { readonly id: { readonly id: string }["id"] }

export type WorkersMemoryOutput = MemorySnapshot

export type WorkersMemoryCapturesInput = { readonly id: { readonly id: string }["id"] }

export type WorkersMemoryCapturesOutput = Array<{
  id: string
  kind: "heap" | "cpu" | "samples"
  target: { kind: "server" } | { kind: "process"; pid: number; label?: string }
  state: "pending" | "running" | "completed" | "failed" | "cancelled"
  createdAt: number
  startedAt?: number
  completedAt?: number
  expiresAt: number
  size?: number
  error?: string
  filename?: string
}>

export type WorkersStartMemoryCaptureInput = {
  readonly id: { readonly id: string }["id"]
  readonly kind: {
    readonly kind: "heap" | "cpu" | "samples"
    readonly target:
      | { readonly kind: "server" }
      | { readonly kind: "process"; readonly pid: number; readonly label?: string }
    readonly durationMs?: number
    readonly retentionMs?: number
  }["kind"]
  readonly target: {
    readonly kind: "heap" | "cpu" | "samples"
    readonly target:
      | { readonly kind: "server" }
      | { readonly kind: "process"; readonly pid: number; readonly label?: string }
    readonly durationMs?: number
    readonly retentionMs?: number
  }["target"]
  readonly durationMs?: {
    readonly kind: "heap" | "cpu" | "samples"
    readonly target:
      | { readonly kind: "server" }
      | { readonly kind: "process"; readonly pid: number; readonly label?: string }
    readonly durationMs?: number
    readonly retentionMs?: number
  }["durationMs"]
  readonly retentionMs?: {
    readonly kind: "heap" | "cpu" | "samples"
    readonly target:
      | { readonly kind: "server" }
      | { readonly kind: "process"; readonly pid: number; readonly label?: string }
    readonly durationMs?: number
    readonly retentionMs?: number
  }["retentionMs"]
}

export type WorkersStartMemoryCaptureOutput = {
  id: string
  kind: "heap" | "cpu" | "samples"
  target: { kind: "server" } | { kind: "process"; pid: number; label?: string }
  state: "pending" | "running" | "completed" | "failed" | "cancelled"
  createdAt: number
  startedAt?: number
  completedAt?: number
  expiresAt: number
  size?: number
  error?: string
  filename?: string
}

export type WorkersCancelMemoryCaptureInput = {
  readonly id: { readonly id: string; readonly captureID: string }["id"]
  readonly captureID: { readonly id: string; readonly captureID: string }["captureID"]
}

export type WorkersCancelMemoryCaptureOutput = {
  id: string
  kind: "heap" | "cpu" | "samples"
  target: { kind: "server" } | { kind: "process"; pid: number; label?: string }
  state: "pending" | "running" | "completed" | "failed" | "cancelled"
  createdAt: number
  startedAt?: number
  completedAt?: number
  expiresAt: number
  size?: number
  error?: string
  filename?: string
}

export type WorkersDeleteMemoryCaptureInput = {
  readonly id: { readonly id: string; readonly captureID: string }["id"]
  readonly captureID: { readonly id: string; readonly captureID: string }["captureID"]
}

export type WorkersDeleteMemoryCaptureOutput = void

export type WorkersDownloadMemoryCaptureInput = {
  readonly id: { readonly id: string; readonly captureID: string }["id"]
  readonly captureID: { readonly id: string; readonly captureID: string }["captureID"]
}

export type WorkersDownloadMemoryCaptureOutput = globalThis.Uint8Array

export type WorkersResourcesInput = { readonly id: { readonly id: string }["id"] }

export type WorkersResourcesOutput = HostResourcesSnapshot

export type WorkersAttentionInput = { readonly id: { readonly id: string }["id"] }

export type WorkersAttentionOutput = WorkerInbox

export type WorkersAnswerInput = {
  readonly id: { readonly id: string }["id"]
  readonly payload:
    | {
        readonly kind: "permission"
        readonly task: string
        readonly requestID: string
        readonly decision: "once" | "always" | "reject"
      }
    | {
        readonly kind: "question"
        readonly task: string
        readonly formID: string
        readonly answer: { readonly [x: string]: string | number | boolean | ReadonlyArray<string> }
      }
    | { readonly kind: "cancel"; readonly task: string; readonly formID: string }
}

export type WorkersAnswerOutput = void

export type WorkersListOutput = WorkerSnapshot

export type WorkersLocalAddInput = {
  readonly id: {
    readonly id: string
    readonly directories: ReadonlyArray<string>
    readonly tags: ReadonlyArray<string>
    readonly resourceID?: string
    readonly kind: "local"
  }["id"]
  readonly directories: {
    readonly id: string
    readonly directories: ReadonlyArray<string>
    readonly tags: ReadonlyArray<string>
    readonly resourceID?: string
    readonly kind: "local"
  }["directories"]
  readonly tags: {
    readonly id: string
    readonly directories: ReadonlyArray<string>
    readonly tags: ReadonlyArray<string>
    readonly resourceID?: string
    readonly kind: "local"
  }["tags"]
  readonly resourceID?: {
    readonly id: string
    readonly directories: ReadonlyArray<string>
    readonly tags: ReadonlyArray<string>
    readonly resourceID?: string
    readonly kind: "local"
  }["resourceID"]
  readonly kind: {
    readonly id: string
    readonly directories: ReadonlyArray<string>
    readonly tags: ReadonlyArray<string>
    readonly resourceID?: string
    readonly kind: "local"
  }["kind"]
}

export type WorkersLocalAddOutput = WorkerStatus

export type WorkersAddInput = {
  readonly id: {
    readonly id: string
    readonly directories: ReadonlyArray<string>
    readonly tags: ReadonlyArray<string>
    readonly resourceID?: string
    readonly url: string
    readonly password: string
    readonly environmentID?: string
    readonly environmentProxy?: boolean
  }["id"]
  readonly directories: {
    readonly id: string
    readonly directories: ReadonlyArray<string>
    readonly tags: ReadonlyArray<string>
    readonly resourceID?: string
    readonly url: string
    readonly password: string
    readonly environmentID?: string
    readonly environmentProxy?: boolean
  }["directories"]
  readonly tags: {
    readonly id: string
    readonly directories: ReadonlyArray<string>
    readonly tags: ReadonlyArray<string>
    readonly resourceID?: string
    readonly url: string
    readonly password: string
    readonly environmentID?: string
    readonly environmentProxy?: boolean
  }["tags"]
  readonly resourceID?: {
    readonly id: string
    readonly directories: ReadonlyArray<string>
    readonly tags: ReadonlyArray<string>
    readonly resourceID?: string
    readonly url: string
    readonly password: string
    readonly environmentID?: string
    readonly environmentProxy?: boolean
  }["resourceID"]
  readonly url: {
    readonly id: string
    readonly directories: ReadonlyArray<string>
    readonly tags: ReadonlyArray<string>
    readonly resourceID?: string
    readonly url: string
    readonly password: string
    readonly environmentID?: string
    readonly environmentProxy?: boolean
  }["url"]
  readonly password: {
    readonly id: string
    readonly directories: ReadonlyArray<string>
    readonly tags: ReadonlyArray<string>
    readonly resourceID?: string
    readonly url: string
    readonly password: string
    readonly environmentID?: string
    readonly environmentProxy?: boolean
  }["password"]
  readonly environmentID?: {
    readonly id: string
    readonly directories: ReadonlyArray<string>
    readonly tags: ReadonlyArray<string>
    readonly resourceID?: string
    readonly url: string
    readonly password: string
    readonly environmentID?: string
    readonly environmentProxy?: boolean
  }["environmentID"]
  readonly environmentProxy?: {
    readonly id: string
    readonly directories: ReadonlyArray<string>
    readonly tags: ReadonlyArray<string>
    readonly resourceID?: string
    readonly url: string
    readonly password: string
    readonly environmentID?: string
    readonly environmentProxy?: boolean
  }["environmentProxy"]
}

export type WorkersAddOutput = WorkerStatus

export type WorkersRemoveInput = { readonly id: { readonly id: string }["id"] }

export type WorkersRemoveOutput = void

export type WorkersProbeInput = { readonly id: { readonly id: string }["id"] }

export type WorkersProbeOutput = WorkerStatus

export type WorkersSubmitInput = {
  readonly tasks: {
    readonly tasks: ReadonlyArray<{
      readonly id: string
      readonly prompt: string
      readonly tags?: ReadonlyArray<string>
      readonly worker?: string
      readonly agent?: string
      readonly model?: { readonly providerID: string; readonly id: string }
      readonly resources?: { readonly cpu: number; readonly memoryBytes: number; readonly maxCpuUtilization?: number }
    }>
  }["tasks"]
}

export type WorkersSubmitOutput = WorkerBatch

export type WorkersRecoverInput = {
  readonly id: { readonly id: string }["id"]
  readonly task: { readonly task: string }["task"]
}

export type WorkersRecoverOutput = WorkerBatch

export type WorkersCollectInput = {
  readonly id: { readonly id: string }["id"]
  readonly task: { readonly task: string }["task"]
}

export type WorkersCollectOutput = WorkerArtifact

export type WorkerLeaseAcquireInput = {
  readonly directory: {
    readonly directory: string
    readonly owner: string
    readonly sessionID: string
    readonly messageID: string
    readonly holder: string
    readonly recover?: { readonly owner: string; readonly holder: string; readonly generation: number }
  }["directory"]
  readonly owner: {
    readonly directory: string
    readonly owner: string
    readonly sessionID: string
    readonly messageID: string
    readonly holder: string
    readonly recover?: { readonly owner: string; readonly holder: string; readonly generation: number }
  }["owner"]
  readonly sessionID: {
    readonly directory: string
    readonly owner: string
    readonly sessionID: string
    readonly messageID: string
    readonly holder: string
    readonly recover?: { readonly owner: string; readonly holder: string; readonly generation: number }
  }["sessionID"]
  readonly messageID: {
    readonly directory: string
    readonly owner: string
    readonly sessionID: string
    readonly messageID: string
    readonly holder: string
    readonly recover?: { readonly owner: string; readonly holder: string; readonly generation: number }
  }["messageID"]
  readonly holder: {
    readonly directory: string
    readonly owner: string
    readonly sessionID: string
    readonly messageID: string
    readonly holder: string
    readonly recover?: { readonly owner: string; readonly holder: string; readonly generation: number }
  }["holder"]
  readonly recover?: {
    readonly directory: string
    readonly owner: string
    readonly sessionID: string
    readonly messageID: string
    readonly holder: string
    readonly recover?: { readonly owner: string; readonly holder: string; readonly generation: number }
  }["recover"]
}

export type WorkerLeaseAcquireOutput = WorkerLeaseResult

export type WorkerLeaseRenewInput = {
  readonly directory: {
    readonly directory: string
    readonly owner: string
    readonly sessionID: string
    readonly messageID: string
    readonly holder: string
    readonly generation: number
    readonly expiresAt: number
    readonly remainingMs: number
  }["directory"]
  readonly owner: {
    readonly directory: string
    readonly owner: string
    readonly sessionID: string
    readonly messageID: string
    readonly holder: string
    readonly generation: number
    readonly expiresAt: number
    readonly remainingMs: number
  }["owner"]
  readonly sessionID: {
    readonly directory: string
    readonly owner: string
    readonly sessionID: string
    readonly messageID: string
    readonly holder: string
    readonly generation: number
    readonly expiresAt: number
    readonly remainingMs: number
  }["sessionID"]
  readonly messageID: {
    readonly directory: string
    readonly owner: string
    readonly sessionID: string
    readonly messageID: string
    readonly holder: string
    readonly generation: number
    readonly expiresAt: number
    readonly remainingMs: number
  }["messageID"]
  readonly holder: {
    readonly directory: string
    readonly owner: string
    readonly sessionID: string
    readonly messageID: string
    readonly holder: string
    readonly generation: number
    readonly expiresAt: number
    readonly remainingMs: number
  }["holder"]
  readonly generation: {
    readonly directory: string
    readonly owner: string
    readonly sessionID: string
    readonly messageID: string
    readonly holder: string
    readonly generation: number
    readonly expiresAt: number
    readonly remainingMs: number
  }["generation"]
  readonly expiresAt: {
    readonly directory: string
    readonly owner: string
    readonly sessionID: string
    readonly messageID: string
    readonly holder: string
    readonly generation: number
    readonly expiresAt: number
    readonly remainingMs: number
  }["expiresAt"]
  readonly remainingMs: {
    readonly directory: string
    readonly owner: string
    readonly sessionID: string
    readonly messageID: string
    readonly holder: string
    readonly generation: number
    readonly expiresAt: number
    readonly remainingMs: number
  }["remainingMs"]
}

export type WorkerLeaseRenewOutput = WorkerLeaseInfo

export type WorkerLeaseReleaseInput = {
  readonly directory: {
    readonly directory: string
    readonly owner: string
    readonly sessionID: string
    readonly messageID: string
    readonly holder: string
    readonly generation: number
    readonly expiresAt: number
    readonly remainingMs: number
  }["directory"]
  readonly owner: {
    readonly directory: string
    readonly owner: string
    readonly sessionID: string
    readonly messageID: string
    readonly holder: string
    readonly generation: number
    readonly expiresAt: number
    readonly remainingMs: number
  }["owner"]
  readonly sessionID: {
    readonly directory: string
    readonly owner: string
    readonly sessionID: string
    readonly messageID: string
    readonly holder: string
    readonly generation: number
    readonly expiresAt: number
    readonly remainingMs: number
  }["sessionID"]
  readonly messageID: {
    readonly directory: string
    readonly owner: string
    readonly sessionID: string
    readonly messageID: string
    readonly holder: string
    readonly generation: number
    readonly expiresAt: number
    readonly remainingMs: number
  }["messageID"]
  readonly holder: {
    readonly directory: string
    readonly owner: string
    readonly sessionID: string
    readonly messageID: string
    readonly holder: string
    readonly generation: number
    readonly expiresAt: number
    readonly remainingMs: number
  }["holder"]
  readonly generation: {
    readonly directory: string
    readonly owner: string
    readonly sessionID: string
    readonly messageID: string
    readonly holder: string
    readonly generation: number
    readonly expiresAt: number
    readonly remainingMs: number
  }["generation"]
  readonly expiresAt: {
    readonly directory: string
    readonly owner: string
    readonly sessionID: string
    readonly messageID: string
    readonly holder: string
    readonly generation: number
    readonly expiresAt: number
    readonly remainingMs: number
  }["expiresAt"]
  readonly remainingMs: {
    readonly directory: string
    readonly owner: string
    readonly sessionID: string
    readonly messageID: string
    readonly holder: string
    readonly generation: number
    readonly expiresAt: number
    readonly remainingMs: number
  }["remainingMs"]
}

export type WorkerLeaseReleaseOutput = void

export type HarnessToolActivityInput = {
  readonly cursor?: { readonly cursor?: string; readonly runID?: string }["cursor"]
  readonly runID?: { readonly cursor?: string; readonly runID?: string }["runID"]
}

export type HarnessToolActivityOutput = HarnessToolActivity

export type HarnessDelegationResponseInput = {
  readonly sessionID: { readonly sessionID: string; readonly requestID: string }["sessionID"]
  readonly requestID: { readonly sessionID: string; readonly requestID: string }["requestID"]
  readonly cursor?: { readonly cursor?: string }["cursor"]
}

export type HarnessDelegationResponseOutput = HarnessDelegationResponse | null

export type HarnessDelegationActivityInput = {
  readonly sessionID: { readonly sessionID: string }["sessionID"]
  readonly cursor?: { readonly cursor?: string }["cursor"]
}

export type HarnessDelegationActivityOutput = HarnessDelegationActivity

export type HarnessReconcileInput = { readonly runID: { readonly runID: string }["runID"] }

export type HarnessReconcileOutput = HarnessRun

export type HarnessInstallInput = {
  readonly driver: { readonly driver: "claude" | "codex" | "acp" | "antigravity" }["driver"]
}

export type HarnessInstallOutput = HarnessProvider

export type HarnessCancelLoginInput = {
  readonly providerInstanceID: { readonly providerInstanceID: string }["providerInstanceID"]
}

export type HarnessCancelLoginOutput = void

export type HarnessListOutput = HarnessSnapshot

export type HarnessConfigureInput = {
  readonly id?: {
    readonly id?: string
    readonly driver: "claude" | "codex" | "acp" | "antigravity"
    readonly label?: string
    readonly executable: string
    readonly home?: string
    readonly idleTimeoutMs?: number
    readonly environment?: { readonly [x: string]: string }
    readonly arguments?: ReadonlyArray<string>
  }["id"]
  readonly driver: {
    readonly id?: string
    readonly driver: "claude" | "codex" | "acp" | "antigravity"
    readonly label?: string
    readonly executable: string
    readonly home?: string
    readonly idleTimeoutMs?: number
    readonly environment?: { readonly [x: string]: string }
    readonly arguments?: ReadonlyArray<string>
  }["driver"]
  readonly label?: {
    readonly id?: string
    readonly driver: "claude" | "codex" | "acp" | "antigravity"
    readonly label?: string
    readonly executable: string
    readonly home?: string
    readonly idleTimeoutMs?: number
    readonly environment?: { readonly [x: string]: string }
    readonly arguments?: ReadonlyArray<string>
  }["label"]
  readonly executable: {
    readonly id?: string
    readonly driver: "claude" | "codex" | "acp" | "antigravity"
    readonly label?: string
    readonly executable: string
    readonly home?: string
    readonly idleTimeoutMs?: number
    readonly environment?: { readonly [x: string]: string }
    readonly arguments?: ReadonlyArray<string>
  }["executable"]
  readonly home?: {
    readonly id?: string
    readonly driver: "claude" | "codex" | "acp" | "antigravity"
    readonly label?: string
    readonly executable: string
    readonly home?: string
    readonly idleTimeoutMs?: number
    readonly environment?: { readonly [x: string]: string }
    readonly arguments?: ReadonlyArray<string>
  }["home"]
  readonly idleTimeoutMs?: {
    readonly id?: string
    readonly driver: "claude" | "codex" | "acp" | "antigravity"
    readonly label?: string
    readonly executable: string
    readonly home?: string
    readonly idleTimeoutMs?: number
    readonly environment?: { readonly [x: string]: string }
    readonly arguments?: ReadonlyArray<string>
  }["idleTimeoutMs"]
  readonly environment?: {
    readonly id?: string
    readonly driver: "claude" | "codex" | "acp" | "antigravity"
    readonly label?: string
    readonly executable: string
    readonly home?: string
    readonly idleTimeoutMs?: number
    readonly environment?: { readonly [x: string]: string }
    readonly arguments?: ReadonlyArray<string>
  }["environment"]
  readonly arguments?: {
    readonly id?: string
    readonly driver: "claude" | "codex" | "acp" | "antigravity"
    readonly label?: string
    readonly executable: string
    readonly home?: string
    readonly idleTimeoutMs?: number
    readonly environment?: { readonly [x: string]: string }
    readonly arguments?: ReadonlyArray<string>
  }["arguments"]
}

export type HarnessConfigureOutput = HarnessProvider

export type HarnessProbeInput = {
  readonly providerInstanceID: { readonly providerInstanceID: string }["providerInstanceID"]
}

export type HarnessProbeOutput = HarnessProvider

export type HarnessLoginInput = {
  readonly providerInstanceID: { readonly providerInstanceID: string }["providerInstanceID"]
}

export type HarnessLoginOutput = HarnessLogin

export type HarnessLoginStatusInput = {
  readonly providerInstanceID: { readonly providerInstanceID: string }["providerInstanceID"]
}

export type HarnessLoginStatusOutput = HarnessLogin

export type HarnessOpenInput = {
  readonly driver: {
    readonly driver: "claude" | "codex" | "acp" | "antigravity"
    readonly mcpServers?: ReadonlyArray<string>
    readonly providerInstanceID?: string
    readonly directory: string
    readonly model?: string
    readonly effort?: "low" | "medium" | "high" | "xhigh" | "max"
    readonly permissionMode?: "default" | "acceptEdits" | "plan" | "auto" | "bypassPermissions"
    readonly backgroundWait?: boolean
    readonly delegation?: boolean
    readonly computerUse?: { readonly hostID: string; readonly capabilityID: string; readonly server?: string }
  }["driver"]
  readonly mcpServers?: {
    readonly driver: "claude" | "codex" | "acp" | "antigravity"
    readonly mcpServers?: ReadonlyArray<string>
    readonly providerInstanceID?: string
    readonly directory: string
    readonly model?: string
    readonly effort?: "low" | "medium" | "high" | "xhigh" | "max"
    readonly permissionMode?: "default" | "acceptEdits" | "plan" | "auto" | "bypassPermissions"
    readonly backgroundWait?: boolean
    readonly delegation?: boolean
    readonly computerUse?: { readonly hostID: string; readonly capabilityID: string; readonly server?: string }
  }["mcpServers"]
  readonly providerInstanceID?: {
    readonly driver: "claude" | "codex" | "acp" | "antigravity"
    readonly mcpServers?: ReadonlyArray<string>
    readonly providerInstanceID?: string
    readonly directory: string
    readonly model?: string
    readonly effort?: "low" | "medium" | "high" | "xhigh" | "max"
    readonly permissionMode?: "default" | "acceptEdits" | "plan" | "auto" | "bypassPermissions"
    readonly backgroundWait?: boolean
    readonly delegation?: boolean
    readonly computerUse?: { readonly hostID: string; readonly capabilityID: string; readonly server?: string }
  }["providerInstanceID"]
  readonly directory: {
    readonly driver: "claude" | "codex" | "acp" | "antigravity"
    readonly mcpServers?: ReadonlyArray<string>
    readonly providerInstanceID?: string
    readonly directory: string
    readonly model?: string
    readonly effort?: "low" | "medium" | "high" | "xhigh" | "max"
    readonly permissionMode?: "default" | "acceptEdits" | "plan" | "auto" | "bypassPermissions"
    readonly backgroundWait?: boolean
    readonly delegation?: boolean
    readonly computerUse?: { readonly hostID: string; readonly capabilityID: string; readonly server?: string }
  }["directory"]
  readonly model?: {
    readonly driver: "claude" | "codex" | "acp" | "antigravity"
    readonly mcpServers?: ReadonlyArray<string>
    readonly providerInstanceID?: string
    readonly directory: string
    readonly model?: string
    readonly effort?: "low" | "medium" | "high" | "xhigh" | "max"
    readonly permissionMode?: "default" | "acceptEdits" | "plan" | "auto" | "bypassPermissions"
    readonly backgroundWait?: boolean
    readonly delegation?: boolean
    readonly computerUse?: { readonly hostID: string; readonly capabilityID: string; readonly server?: string }
  }["model"]
  readonly effort?: {
    readonly driver: "claude" | "codex" | "acp" | "antigravity"
    readonly mcpServers?: ReadonlyArray<string>
    readonly providerInstanceID?: string
    readonly directory: string
    readonly model?: string
    readonly effort?: "low" | "medium" | "high" | "xhigh" | "max"
    readonly permissionMode?: "default" | "acceptEdits" | "plan" | "auto" | "bypassPermissions"
    readonly backgroundWait?: boolean
    readonly delegation?: boolean
    readonly computerUse?: { readonly hostID: string; readonly capabilityID: string; readonly server?: string }
  }["effort"]
  readonly permissionMode?: {
    readonly driver: "claude" | "codex" | "acp" | "antigravity"
    readonly mcpServers?: ReadonlyArray<string>
    readonly providerInstanceID?: string
    readonly directory: string
    readonly model?: string
    readonly effort?: "low" | "medium" | "high" | "xhigh" | "max"
    readonly permissionMode?: "default" | "acceptEdits" | "plan" | "auto" | "bypassPermissions"
    readonly backgroundWait?: boolean
    readonly delegation?: boolean
    readonly computerUse?: { readonly hostID: string; readonly capabilityID: string; readonly server?: string }
  }["permissionMode"]
  readonly backgroundWait?: {
    readonly driver: "claude" | "codex" | "acp" | "antigravity"
    readonly mcpServers?: ReadonlyArray<string>
    readonly providerInstanceID?: string
    readonly directory: string
    readonly model?: string
    readonly effort?: "low" | "medium" | "high" | "xhigh" | "max"
    readonly permissionMode?: "default" | "acceptEdits" | "plan" | "auto" | "bypassPermissions"
    readonly backgroundWait?: boolean
    readonly delegation?: boolean
    readonly computerUse?: { readonly hostID: string; readonly capabilityID: string; readonly server?: string }
  }["backgroundWait"]
  readonly delegation?: {
    readonly driver: "claude" | "codex" | "acp" | "antigravity"
    readonly mcpServers?: ReadonlyArray<string>
    readonly providerInstanceID?: string
    readonly directory: string
    readonly model?: string
    readonly effort?: "low" | "medium" | "high" | "xhigh" | "max"
    readonly permissionMode?: "default" | "acceptEdits" | "plan" | "auto" | "bypassPermissions"
    readonly backgroundWait?: boolean
    readonly delegation?: boolean
    readonly computerUse?: { readonly hostID: string; readonly capabilityID: string; readonly server?: string }
  }["delegation"]
  readonly computerUse?: {
    readonly driver: "claude" | "codex" | "acp" | "antigravity"
    readonly mcpServers?: ReadonlyArray<string>
    readonly providerInstanceID?: string
    readonly directory: string
    readonly model?: string
    readonly effort?: "low" | "medium" | "high" | "xhigh" | "max"
    readonly permissionMode?: "default" | "acceptEdits" | "plan" | "auto" | "bypassPermissions"
    readonly backgroundWait?: boolean
    readonly delegation?: boolean
    readonly computerUse?: { readonly hostID: string; readonly capabilityID: string; readonly server?: string }
  }["computerUse"]
}

export type HarnessOpenOutput = HarnessRun

export type HarnessComputerUseTicketInput = {
  readonly runID: { readonly runID: string }["runID"]
  readonly hostID: { readonly hostID: string }["hostID"]
}

export type HarnessComputerUseTicketOutput = HarnessComputerUseTicket

export type HarnessComputerUseMessageInput = {
  readonly runID: { readonly runID: string }["runID"]
  readonly ticket: { readonly ticket: string; readonly hostID: string; readonly message: JsonValue }["ticket"]
  readonly hostID: { readonly ticket: string; readonly hostID: string; readonly message: JsonValue }["hostID"]
  readonly message: { readonly ticket: string; readonly hostID: string; readonly message: JsonValue }["message"]
}

export type HarnessComputerUseMessageOutput = JsonValue | null

export type HarnessRevokeComputerUseInput = { readonly runID: { readonly runID: string }["runID"] }

export type HarnessRevokeComputerUseOutput = HarnessRun

export type HarnessReadInput = { readonly runID: { readonly runID: string }["runID"] }

export type HarnessReadOutput = HarnessDetail

export type HarnessPromptInput = {
  readonly runID: { readonly runID: string }["runID"]
  readonly id: {
    readonly id: string
    readonly text: string
    readonly images?: ReadonlyArray<{
      readonly mediaType: "image/png" | "image/jpeg" | "image/gif" | "image/webp"
      readonly data: string
    }>
    readonly delivery: "steer" | "queue"
  }["id"]
  readonly text: {
    readonly id: string
    readonly text: string
    readonly images?: ReadonlyArray<{
      readonly mediaType: "image/png" | "image/jpeg" | "image/gif" | "image/webp"
      readonly data: string
    }>
    readonly delivery: "steer" | "queue"
  }["text"]
  readonly images?: {
    readonly id: string
    readonly text: string
    readonly images?: ReadonlyArray<{
      readonly mediaType: "image/png" | "image/jpeg" | "image/gif" | "image/webp"
      readonly data: string
    }>
    readonly delivery: "steer" | "queue"
  }["images"]
  readonly delivery: {
    readonly id: string
    readonly text: string
    readonly images?: ReadonlyArray<{
      readonly mediaType: "image/png" | "image/jpeg" | "image/gif" | "image/webp"
      readonly data: string
    }>
    readonly delivery: "steer" | "queue"
  }["delivery"]
}

export type HarnessPromptOutput = void

export type HarnessAnswerInput = {
  readonly runID: { readonly runID: string }["runID"]
  readonly request: {
    readonly request: string
    readonly allow: boolean
    readonly answers: { readonly [x: string]: string }
    readonly session?: boolean
    readonly message?: string
  }["request"]
  readonly allow: {
    readonly request: string
    readonly allow: boolean
    readonly answers: { readonly [x: string]: string }
    readonly session?: boolean
    readonly message?: string
  }["allow"]
  readonly answers: {
    readonly request: string
    readonly allow: boolean
    readonly answers: { readonly [x: string]: string }
    readonly session?: boolean
    readonly message?: string
  }["answers"]
  readonly session?: {
    readonly request: string
    readonly allow: boolean
    readonly answers: { readonly [x: string]: string }
    readonly session?: boolean
    readonly message?: string
  }["session"]
  readonly message?: {
    readonly request: string
    readonly allow: boolean
    readonly answers: { readonly [x: string]: string }
    readonly session?: boolean
    readonly message?: string
  }["message"]
}

export type HarnessAnswerOutput = void

export type HarnessInterruptInput = { readonly runID: { readonly runID: string }["runID"] }

export type HarnessInterruptOutput = void

export type HarnessResumeInput = { readonly runID: { readonly runID: string }["runID"] }

export type HarnessResumeOutput = HarnessRun

export type HarnessForkInput = { readonly runID: { readonly runID: string }["runID"] }

export type HarnessForkOutput = HarnessRun

export type HarnessCloseInput = { readonly runID: { readonly runID: string }["runID"] }

export type HarnessCloseOutput = void

export type AgentToolsListOutput = AgentToolsSnapshot

export type AgentToolsConfigureInput = {
  readonly id: {
    readonly id: "rift" | "browser-control" | "terminal-control" | "computer-use"
    readonly settings: {
      readonly enabled: boolean
      readonly command?: ReadonlyArray<string>
      readonly timeout?: number
      readonly copyAll?: boolean
    }
  }["id"]
  readonly settings: {
    readonly id: "rift" | "browser-control" | "terminal-control" | "computer-use"
    readonly settings: {
      readonly enabled: boolean
      readonly command?: ReadonlyArray<string>
      readonly timeout?: number
      readonly copyAll?: boolean
    }
  }["settings"]
}

export type AgentToolsConfigureOutput = AgentToolsStatus

export type AgentToolsInstallInput = {
  readonly id: { readonly id: "rift" | "browser-control" | "terminal-control" | "computer-use" }["id"]
}

export type AgentToolsInstallOutput = AgentToolsStatus

export type AgentToolsProbeInput = {
  readonly id: { readonly id: "rift" | "browser-control" | "terminal-control" | "computer-use" }["id"]
}

export type AgentToolsProbeOutput = AgentToolsStatus

export type AgentToolsBrowserExtensionInput = { readonly action: { readonly action: "prepare" | "install" }["action"] }

export type AgentToolsBrowserExtensionOutput = AgentToolsStatus

export type AgentToolsInitializeInput = { readonly directory: { readonly directory: string }["directory"] }

export type AgentToolsInitializeOutput = JsonValue

export type UsageReporterSnapshotOutput = UsageReporterSnapshot

export type UsageReporterConfigureInput = {
  readonly enabled: {
    readonly enabled: boolean
    readonly transport: "webhook" | "reddb"
    readonly url: string
    readonly queue: string
    readonly secret?: string
  }["enabled"]
  readonly transport: {
    readonly enabled: boolean
    readonly transport: "webhook" | "reddb"
    readonly url: string
    readonly queue: string
    readonly secret?: string
  }["transport"]
  readonly url: {
    readonly enabled: boolean
    readonly transport: "webhook" | "reddb"
    readonly url: string
    readonly queue: string
    readonly secret?: string
  }["url"]
  readonly queue: {
    readonly enabled: boolean
    readonly transport: "webhook" | "reddb"
    readonly url: string
    readonly queue: string
    readonly secret?: string
  }["queue"]
  readonly secret?: {
    readonly enabled: boolean
    readonly transport: "webhook" | "reddb"
    readonly url: string
    readonly queue: string
    readonly secret?: string
  }["secret"]
}

export type UsageReporterConfigureOutput = UsageReporterSnapshot

export type UsageReporterFlushOutput = UsageReporterSnapshot

export type UsageReporterRetryInput = {
  readonly id: { readonly id: string }["id"]
  readonly destination?: { readonly destination?: "original" | "current" | undefined }["destination"]
}

export type UsageReporterRetryOutput = UsageReporterSnapshot

export type WorkerEnvironmentsListOutput = WorkerEnvironmentSnapshot

export type WorkerEnvironmentsCreateInput = {
  readonly id: {
    readonly id: string
    readonly repository: string
    readonly ref: string
    readonly image: string
    readonly cpu: number
    readonly memoryMiB: number
    readonly setup?: string
    readonly provider?: { readonly integrationID: string; readonly key: string }
  }["id"]
  readonly repository: {
    readonly id: string
    readonly repository: string
    readonly ref: string
    readonly image: string
    readonly cpu: number
    readonly memoryMiB: number
    readonly setup?: string
    readonly provider?: { readonly integrationID: string; readonly key: string }
  }["repository"]
  readonly ref: {
    readonly id: string
    readonly repository: string
    readonly ref: string
    readonly image: string
    readonly cpu: number
    readonly memoryMiB: number
    readonly setup?: string
    readonly provider?: { readonly integrationID: string; readonly key: string }
  }["ref"]
  readonly image: {
    readonly id: string
    readonly repository: string
    readonly ref: string
    readonly image: string
    readonly cpu: number
    readonly memoryMiB: number
    readonly setup?: string
    readonly provider?: { readonly integrationID: string; readonly key: string }
  }["image"]
  readonly cpu: {
    readonly id: string
    readonly repository: string
    readonly ref: string
    readonly image: string
    readonly cpu: number
    readonly memoryMiB: number
    readonly setup?: string
    readonly provider?: { readonly integrationID: string; readonly key: string }
  }["cpu"]
  readonly memoryMiB: {
    readonly id: string
    readonly repository: string
    readonly ref: string
    readonly image: string
    readonly cpu: number
    readonly memoryMiB: number
    readonly setup?: string
    readonly provider?: { readonly integrationID: string; readonly key: string }
  }["memoryMiB"]
  readonly setup?: {
    readonly id: string
    readonly repository: string
    readonly ref: string
    readonly image: string
    readonly cpu: number
    readonly memoryMiB: number
    readonly setup?: string
    readonly provider?: { readonly integrationID: string; readonly key: string }
  }["setup"]
  readonly provider?: {
    readonly id: string
    readonly repository: string
    readonly ref: string
    readonly image: string
    readonly cpu: number
    readonly memoryMiB: number
    readonly setup?: string
    readonly provider?: { readonly integrationID: string; readonly key: string }
  }["provider"]
}

export type WorkerEnvironmentsCreateOutput = WorkerEnvironmentInfo

export type WorkerEnvironmentsBuildInput = { readonly version: { readonly version: string }["version"] }

export type WorkerEnvironmentsBuildOutput = { image: string }

export type WorkerEnvironmentsStartInput = { readonly id: { readonly id: string }["id"] }

export type WorkerEnvironmentsStartOutput = WorkerEnvironmentInfo

export type WorkerEnvironmentsRegisterInput = {
  readonly id: { readonly id: string }["id"]
  readonly resourceID?: { readonly resourceID?: string }["resourceID"]
}

export type WorkerEnvironmentsRegisterOutput = WorkerStatus

export type WorkerEnvironmentsStopInput = { readonly id: { readonly id: string }["id"] }

export type WorkerEnvironmentsStopOutput = WorkerEnvironmentInfo

export type WorkerEnvironmentsRemoveInput = {
  readonly id: { readonly id: string }["id"]
  readonly purge: { readonly purge: boolean }["purge"]
}

export type WorkerEnvironmentsRemoveOutput = void

export type WorkerEnvironmentsRequestInput = {
  readonly id: { readonly id: string }["id"]
  readonly method: {
    readonly method: "GET" | "POST" | "PUT" | "PATCH" | "DELETE"
    readonly path: string
    readonly body?: string
    readonly fence?: { readonly owner: string; readonly holder: string; readonly generation: number }
  }["method"]
  readonly path: {
    readonly method: "GET" | "POST" | "PUT" | "PATCH" | "DELETE"
    readonly path: string
    readonly body?: string
    readonly fence?: { readonly owner: string; readonly holder: string; readonly generation: number }
  }["path"]
  readonly body?: {
    readonly method: "GET" | "POST" | "PUT" | "PATCH" | "DELETE"
    readonly path: string
    readonly body?: string
    readonly fence?: { readonly owner: string; readonly holder: string; readonly generation: number }
  }["body"]
  readonly fence?: {
    readonly method: "GET" | "POST" | "PUT" | "PATCH" | "DELETE"
    readonly path: string
    readonly body?: string
    readonly fence?: { readonly owner: string; readonly holder: string; readonly generation: number }
  }["fence"]
}

export type WorkerEnvironmentsRequestOutput = WorkerEnvironmentResponse

export type ProjectEnvironmentsListInput = { readonly directory: { readonly directory: string }["directory"] }

export type ProjectEnvironmentsListOutput = ProjectEnvironmentSnapshot

export type ProjectEnvironmentsSaveInput = {
  readonly directory: {
    readonly directory: string
    readonly expectedRevision: number
    readonly definition: {
      readonly id: string
      readonly name: string
      readonly backend: "compose" | "commands"
      readonly composeFile: string
      readonly prepare: string
      readonly start: string
      readonly stop: string
      readonly validate: string
      readonly timeoutSeconds: number
      readonly secrets: { readonly [x: string]: string }
    }
  }["directory"]
  readonly expectedRevision: {
    readonly directory: string
    readonly expectedRevision: number
    readonly definition: {
      readonly id: string
      readonly name: string
      readonly backend: "compose" | "commands"
      readonly composeFile: string
      readonly prepare: string
      readonly start: string
      readonly stop: string
      readonly validate: string
      readonly timeoutSeconds: number
      readonly secrets: { readonly [x: string]: string }
    }
  }["expectedRevision"]
  readonly definition: {
    readonly directory: string
    readonly expectedRevision: number
    readonly definition: {
      readonly id: string
      readonly name: string
      readonly backend: "compose" | "commands"
      readonly composeFile: string
      readonly prepare: string
      readonly start: string
      readonly stop: string
      readonly validate: string
      readonly timeoutSeconds: number
      readonly secrets: { readonly [x: string]: string }
    }
  }["definition"]
}

export type ProjectEnvironmentsSaveOutput = ProjectEnvironmentRecipe

export type ProjectEnvironmentsRunInput = {
  readonly directory: {
    readonly directory: string
    readonly recipeID: string
    readonly action: "prepare" | "start" | "stop" | "recreate" | "validate" | "reconcile"
    readonly revision: number
    readonly requestID: string
    readonly confirmReconciled?: boolean
  }["directory"]
  readonly recipeID: {
    readonly directory: string
    readonly recipeID: string
    readonly action: "prepare" | "start" | "stop" | "recreate" | "validate" | "reconcile"
    readonly revision: number
    readonly requestID: string
    readonly confirmReconciled?: boolean
  }["recipeID"]
  readonly action: {
    readonly directory: string
    readonly recipeID: string
    readonly action: "prepare" | "start" | "stop" | "recreate" | "validate" | "reconcile"
    readonly revision: number
    readonly requestID: string
    readonly confirmReconciled?: boolean
  }["action"]
  readonly revision: {
    readonly directory: string
    readonly recipeID: string
    readonly action: "prepare" | "start" | "stop" | "recreate" | "validate" | "reconcile"
    readonly revision: number
    readonly requestID: string
    readonly confirmReconciled?: boolean
  }["revision"]
  readonly requestID: {
    readonly directory: string
    readonly recipeID: string
    readonly action: "prepare" | "start" | "stop" | "recreate" | "validate" | "reconcile"
    readonly revision: number
    readonly requestID: string
    readonly confirmReconciled?: boolean
  }["requestID"]
  readonly confirmReconciled?: {
    readonly directory: string
    readonly recipeID: string
    readonly action: "prepare" | "start" | "stop" | "recreate" | "validate" | "reconcile"
    readonly revision: number
    readonly requestID: string
    readonly confirmReconciled?: boolean
  }["confirmReconciled"]
}

export type ProjectEnvironmentsRunOutput = ProjectEnvironmentInfo

export type WorktreeLifecycleArchiveInput = {
  readonly projectID: { readonly projectID: string; readonly directory: string; readonly head: string }["projectID"]
  readonly directory: { readonly projectID: string; readonly directory: string; readonly head: string }["directory"]
  readonly head: { readonly projectID: string; readonly directory: string; readonly head: string }["head"]
}

export type WorktreeLifecycleArchiveOutput = WorktreeArchive

export type WorktreeLifecycleArchivesInput = { readonly projectID: { readonly projectID: string }["projectID"] }

export type WorktreeLifecycleArchivesOutput = Array<WorktreeArchive>

export type WorktreeLifecycleInspectInput = {
  readonly projectID: { readonly projectID: string; readonly directory: string; readonly target: string }["projectID"]
  readonly directory: { readonly projectID: string; readonly directory: string; readonly target: string }["directory"]
  readonly target: { readonly projectID: string; readonly directory: string; readonly target: string }["target"]
}

export type WorktreeLifecycleInspectOutput = WorktreeReview

export type WorktreeLifecycleIntegrateInput = {
  readonly projectID: {
    readonly projectID: string
    readonly directory: string
    readonly target: string
    readonly head: string
    readonly targetHead: string
  }["projectID"]
  readonly directory: {
    readonly projectID: string
    readonly directory: string
    readonly target: string
    readonly head: string
    readonly targetHead: string
  }["directory"]
  readonly target: {
    readonly projectID: string
    readonly directory: string
    readonly target: string
    readonly head: string
    readonly targetHead: string
  }["target"]
  readonly head: {
    readonly projectID: string
    readonly directory: string
    readonly target: string
    readonly head: string
    readonly targetHead: string
  }["head"]
  readonly targetHead: {
    readonly projectID: string
    readonly directory: string
    readonly target: string
    readonly head: string
    readonly targetHead: string
  }["targetHead"]
}

export type WorktreeLifecycleIntegrateOutput = WorktreeReview

export type WorktreeLifecyclePrepareIntegrationInput = {
  readonly projectID: {
    readonly projectID: string
    readonly target: string
    readonly targetHead: string
    readonly sources: ReadonlyArray<{ readonly directory: string; readonly head: string }>
  }["projectID"]
  readonly target: {
    readonly projectID: string
    readonly target: string
    readonly targetHead: string
    readonly sources: ReadonlyArray<{ readonly directory: string; readonly head: string }>
  }["target"]
  readonly targetHead: {
    readonly projectID: string
    readonly target: string
    readonly targetHead: string
    readonly sources: ReadonlyArray<{ readonly directory: string; readonly head: string }>
  }["targetHead"]
  readonly sources: {
    readonly projectID: string
    readonly target: string
    readonly targetHead: string
    readonly sources: ReadonlyArray<{ readonly directory: string; readonly head: string }>
  }["sources"]
}

export type WorktreeLifecyclePrepareIntegrationOutput = WorktreeIntegrationCandidate

export type WorktreeLifecycleApplyIntegrationInput = {
  readonly projectID: {
    readonly projectID: string
    readonly target: string
    readonly targetHead: string
    readonly sources: ReadonlyArray<{ readonly directory: string; readonly head: string }>
    readonly candidateHead: string
  }["projectID"]
  readonly target: {
    readonly projectID: string
    readonly target: string
    readonly targetHead: string
    readonly sources: ReadonlyArray<{ readonly directory: string; readonly head: string }>
    readonly candidateHead: string
  }["target"]
  readonly targetHead: {
    readonly projectID: string
    readonly target: string
    readonly targetHead: string
    readonly sources: ReadonlyArray<{ readonly directory: string; readonly head: string }>
    readonly candidateHead: string
  }["targetHead"]
  readonly sources: {
    readonly projectID: string
    readonly target: string
    readonly targetHead: string
    readonly sources: ReadonlyArray<{ readonly directory: string; readonly head: string }>
    readonly candidateHead: string
  }["sources"]
  readonly candidateHead: {
    readonly projectID: string
    readonly target: string
    readonly targetHead: string
    readonly sources: ReadonlyArray<{ readonly directory: string; readonly head: string }>
    readonly candidateHead: string
  }["candidateHead"]
}

export type WorktreeLifecycleApplyIntegrationOutput = WorktreeIntegrationCandidate

export type WorktreeLifecycleCheckpointInput = {
  readonly projectID: { readonly projectID: string; readonly directory: string; readonly message: string }["projectID"]
  readonly directory: { readonly projectID: string; readonly directory: string; readonly message: string }["directory"]
  readonly message: { readonly projectID: string; readonly directory: string; readonly message: string }["message"]
}

export type WorktreeLifecycleCheckpointOutput = string

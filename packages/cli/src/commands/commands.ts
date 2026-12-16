import { Argument, Flag, GlobalFlag } from "effect/unstable/cli"
import { Schema } from "effect"
import { Spec } from "../framework/spec"
import { Updater } from "../services/updater"
import { name } from "@opencode/util/product"
import { RemoteTunnel } from "../services/remote-tunnel"

export const PrintLogs = GlobalFlag.setting("print-logs")({
  flag: Flag.boolean("print-logs").pipe(
    Flag.withDescription("Print logs to stderr (server logs require --standalone)"),
    Flag.withDefault(false),
  ),
})

export const Verbose = GlobalFlag.setting("verbose")({
  flag: Flag.boolean("verbose").pipe(
    Flag.withDescription("Trace startup phases to stderr and log activity at debug level (also REDCODE_VERBOSE=1)"),
    Flag.withDefault(false),
  ),
})

declare const OPENCODE_CLI_NAME: string | undefined

const ServerParams = {
  standalone: Flag.boolean("standalone").pipe(
    Flag.withDescription("Run with a private server instead of the background service"),
    Flag.withDefault(false),
  ),
  server: Flag.string("server").pipe(
    Flag.withDescription("Connect to a server URL instead of the background service"),
    Flag.optional,
  ),
}

const PermissionParams = {
  auto: Flag.boolean("auto").pipe(
    Flag.withDescription(
      "Auto-approve permission prompts that no rule denies; the repository guard still refuses destructive Git commands",
    ),
    Flag.withDefault(false),
  ),
  yolo: Flag.boolean("yolo").pipe(
    Flag.withDescription(
      "Like --auto, and also lift the repository guard for destructive Git commands (dangerous); deny rules, secret protection and automatic worktrees still apply",
    ),
    Flag.withDefault(false),
  ),
  dangerouslySkipPermissions: Flag.boolean("dangerously-skip-permissions").pipe(
    Flag.withDefault(false),
    Flag.withHidden,
  ),
}

const WorktreeParams = {
  tmp: Flag.boolean("tmp").pipe(
    Flag.withDescription(
      "Put automatic session worktrees in the temporary directory instead of the managed worktrees directory",
    ),
    Flag.withDefault(false),
  ),
}

const reasoningFlag = (description: string) =>
  Flag.choice("reasoning", ["single", "dual", "observe"]).pipe(Flag.withDescription(description), Flag.optional)

const ReasoningParams = {
  reasoning: reasoningFlag(
    "Reasoning mode for this invocation, like REDCODE_REASONING (requires --standalone; the background service keeps its own mode)",
  ),
}

const Root = Spec.make(typeof OPENCODE_CLI_NAME === "string" ? OPENCODE_CLI_NAME : "opencode", {
  description: `${name} command line interface`,
  params: {
    ...ServerParams,
    ...PermissionParams,
    ...WorktreeParams,
    ...ReasoningParams,
    directory: Argument.string("directory").pipe(
      Argument.withDescription(`Directory to start ${name} in`),
      Argument.optional,
    ),
    continue: Flag.boolean("continue").pipe(
      Flag.withAlias("c"),
      Flag.withDescription("Continue the last session"),
      Flag.withDefault(false),
    ),
    session: Flag.string("session").pipe(
      Flag.withAlias("s"),
      Flag.withDescription("Session ID to continue"),
      Flag.optional,
    ),
    fork: Flag.boolean("fork").pipe(Flag.withDescription("Fork the session when continuing"), Flag.withDefault(false)),
    prompt: Flag.string("prompt").pipe(Flag.withDescription("Prompt to use"), Flag.optional),
    agent: Flag.string("agent").pipe(Flag.withDescription("Agent to use for a new session"), Flag.optional),
    model: Flag.string("model").pipe(Flag.withDescription("Model for a new session"), Flag.optional),
  },
  commands: [
    Spec.make("migrate", {
      description: "Inspect and explicitly convert older Redcode files without changing the source",
      commands: [
        Spec.make("inspect", {
          description: "Inspect conversion compatibility without writing files",
          params: {
            source: Argument.string("source"),
            kind: Flag.choice("kind", ["config", "history", "theme", "display"]),
            json: Flag.boolean("json").pipe(Flag.withDefault(false)),
          },
        }),
        Spec.make("convert", {
          description: "Convert an older file to a new destination; existing files are never overwritten",
          params: {
            source: Argument.string("source"),
            kind: Flag.choice("kind", ["config", "history", "theme", "display"]),
            output: Flag.string("output"),
          },
        }),
      ],
    }),
    Spec.make("tools", {
      description: "Configure optional agent tools on the connected host",
      params: {
        ...ServerParams,
        action: Argument.string("action").pipe(Argument.optional),
        id: Argument.string("tool").pipe(Argument.optional),
        command: Flag.string("command-json").pipe(
          Flag.optional,
          Flag.withDescription("Custom command as a JSON array"),
        ),
        timeout: Flag.integer("timeout").pipe(
          Flag.optional,
          Flag.withDescription("Tool execution timeout in milliseconds"),
        ),
        copyAll: Flag.boolean("copy-all").pipe(Flag.optional, Flag.withDescription("Include caches in Rift snapshots")),
        resetCommand: Flag.boolean("reset-command").pipe(
          Flag.withDefault(false),
          Flag.withDescription("Use the managed installation instead of a custom command"),
        ),
        directory: Flag.string("directory").pipe(
          Flag.optional,
          Flag.withDescription("Rift source directory on the connected host"),
        ),
      },
    }),
    Spec.make("restart", { description: "Restart the background server, including when it is unresponsive" }),
    Spec.make("upgrade", {
      description: `Upgrade ${name} to the latest or a specific version`,
      aliases: ["update"],
      params: {
        target: Argument.string("target").pipe(
          Argument.withDescription("Version to upgrade to (with or without a leading v)"),
          Argument.optional,
        ),
        method: Flag.choice("method", Updater.methods).pipe(
          Flag.withAlias("m"),
          Flag.withDescription("Installation method to use"),
          Flag.optional,
        ),
      },
    }),
    Spec.make("uninstall", {
      description: `Uninstall ${name} and remove all related files`,
      params: {
        keepConfig: Flag.boolean("keep-config").pipe(
          Flag.withAlias("c"),
          Flag.withDescription("Keep configuration files"),
          Flag.withDefault(false),
        ),
        keepData: Flag.boolean("keep-data").pipe(
          Flag.withAlias("d"),
          Flag.withDescription("Keep session data and snapshots"),
          Flag.withDefault(false),
        ),
        dryRun: Flag.boolean("dry-run").pipe(
          Flag.withDescription("Show what would be removed without removing"),
          Flag.withDefault(false),
        ),
        force: Flag.boolean("force").pipe(
          Flag.withAlias("f"),
          Flag.withDescription("Skip confirmation prompts"),
          Flag.withDefault(false),
        ),
      },
    }),
    Spec.make("acp", {
      description: "Start an Agent Client Protocol server",
      params: {
        ...ServerParams,
        login: Flag.boolean("login").pipe(
          Flag.withDescription("Run auth login instead of starting the server"),
          Flag.withDefault(false),
        ),
      },
    }),
    Spec.make("review", {
      description: "Run or schedule an autonomous read-only code/PR review (locally, on Workers, or via Automation)",
      params: {
        ...ServerParams,
        target: Argument.string("target").pipe(
          Argument.withDescription("PR URL, PR number, commit SHA, or branch (defaults to uncommitted changes)"),
          Argument.optional,
        ),
        repo: Flag.string("repo").pipe(
          Flag.optional,
          Flag.withDescription("GitHub repository (owner/name) for PR inspection or watch mode"),
        ),
        focus: Flag.string("focus").pipe(
          Flag.optional,
          Flag.withDescription("Optional extra review focus (e.g. 'security and concurrency')"),
        ),
        post: Flag.boolean("post").pipe(
          Flag.withDefault(false),
          Flag.withDescription("Allow proposing GitHub PR comments (always gated behind a human checkpoint)"),
        ),
        worker: Flag.string("worker").pipe(
          Flag.optional,
          Flag.withDescription("Offload the review task to a specific Worker Pool worker ID"),
        ),
        tag: Flag.string("tag").pipe(
          Flag.atMost(16),
          Flag.withDescription("Offload the review task to any Worker Pool worker matching these tags (e.g. k8s, arm64)"),
        ),
        wait: Flag.boolean("wait").pipe(
          Flag.withDefault(false),
          Flag.withDescription("Wait for an offloaded Worker Pool review to finish and print its verdict"),
        ),
        watch: Flag.integer("watch").pipe(
          Flag.withSchema(Schema.Int.check(Schema.isBetween({ minimum: 1, maximum: 1440 }))),
          Flag.optional,
          Flag.withDescription("Schedule a recurring autonomous PR watcher every N minutes via Redcode Automations"),
        ),
        model: Flag.string("model").pipe(
          Flag.withAlias("m"),
          Flag.optional,
          Flag.withDescription("Model to use in provider/model format"),
        ),
        format: Flag.choice("format", ["default", "json"]).pipe(
          Flag.withDefault("default"),
          Flag.withDescription("Output format (use 'json' for structured CI output)"),
        ),
      },
    }),
    Spec.make("api", {
      description: "Make a request to the running server",
      params: {
        ...ServerParams,
        request: Argument.string("operation | method path").pipe(
          Argument.withDescription("OpenAPI operation ID, or an HTTP method followed by a path"),
          Argument.variadic({ min: 1, max: 2 }),
        ),
        data: Flag.string("data").pipe(Flag.withAlias("d"), Flag.withDescription("Request body"), Flag.optional),
        header: Flag.string("header").pipe(
          Flag.withAlias("H"),
          Flag.withDescription("Request header in name:value form"),
          Flag.atMost(100),
        ),
        param: Flag.keyValuePair("param").pipe(Flag.withDescription("OpenAPI path or query parameter"), Flag.optional),
      },
    }),
    Spec.make("debug", {
      description: "Debugging and troubleshooting tools",
      commands: [
        Spec.make("agents", { description: "List all agents" }),
        Spec.make("config", { description: "List configuration sources" }),
        Spec.make("lsp", {
          description: "Inspect language servers",
          commands: [
            Spec.make("status", { description: "List language server status" }),
            Spec.make("diagnostics", {
              description: "Get diagnostics for a file",
              params: { file: Argument.string("file") },
            }),
            Spec.make("symbols", {
              description: "Search workspace symbols",
              params: { query: Argument.string("query") },
            }),
            Spec.make("document-symbols", {
              description: "Get symbols from a file",
              params: { file: Argument.string("file") },
            }),
          ],
        }),
        Spec.make("formatter", { description: "List formatter status" }),
        Spec.make("file", {
          description: "File system debugging utilities",
          commands: [
            Spec.make("read", {
              description: "Read file contents as JSON",
              params: { path: Argument.string("path") },
            }),
            Spec.make("list", {
              description: "List files in a directory",
              params: { path: Argument.string("path") },
            }),
            Spec.make("search", {
              description: "Search files by query",
              params: { query: Argument.string("query") },
            }),
          ],
        }),
        Spec.make("skill", { description: "List all available skills" }),
        Spec.make("limits", {
          description: "Inspect input limits learned from providers",
          params: {
            json: Flag.boolean("json").pipe(Flag.withDefault(false)),
            forget: Flag.string("forget").pipe(Flag.optional),
          },
        }),
        Spec.make("guards", {
          description: "Inspect session guard interventions",
          params: {
            days: Flag.integer("days").pipe(
              Flag.withSchema(Schema.Int.check(Schema.isGreaterThanOrEqualTo(0))),
              Flag.withDescription("Look back this many days"),
              Flag.withDefault(7),
            ),
            limit: Flag.integer("limit").pipe(
              Flag.withSchema(Schema.Int.check(Schema.isGreaterThanOrEqualTo(1))),
              Flag.withDescription("Number of recent interventions"),
              Flag.withDefault(20),
            ),
            json: Flag.boolean("json").pipe(Flag.withDefault(false)),
          },
        }),
        Spec.make("startup", {
          description: "Print startup phase timings",
          params: {
            json: Flag.boolean("json").pipe(Flag.withDescription("Print the phases as JSON"), Flag.withDefault(false)),
          },
        }),
        Spec.make("memory", {
          description: "Show memory use, database size and session counts",
          params: {
            json: Flag.boolean("json").pipe(Flag.withDescription("Print the report as JSON"), Flag.withDefault(false)),
          },
        }),
        Spec.make("todos", {
          description: "Show session tasks, sources, evidence, and refused updates",
          params: {
            sessionID: Argument.string("sessionID").pipe(Argument.optional),
            json: Flag.boolean("json").pipe(Flag.withDefault(false)),
          },
        }),
        Spec.make("rg", {
          description: "Ripgrep debugging utilities",
          commands: [
            Spec.make("files", {
              description: "List files using ripgrep",
              params: {
                query: Flag.string("query").pipe(Flag.optional),
                glob: Flag.string("glob").pipe(Flag.optional),
                limit: Flag.integer("limit").pipe(
                  Flag.withSchema(Schema.Int.check(Schema.isGreaterThanOrEqualTo(1))),
                  Flag.withDefault(10_000),
                ),
              },
            }),
            Spec.make("search", {
              description: "Search file contents using ripgrep",
              params: {
                pattern: Argument.string("pattern"),
                glob: Flag.string("glob").pipe(Flag.atMost(100)),
                limit: Flag.integer("limit").pipe(
                  Flag.withSchema(Schema.Int.check(Schema.isGreaterThanOrEqualTo(1))),
                  Flag.withDefault(10_000),
                ),
              },
            }),
          ],
        }),
        Spec.make("logs", {
          description: "Print or open the diagnostic log",
          params: {
            path: Flag.boolean("path").pipe(
              Flag.withDescription("Print only the log file path"),
              Flag.withDefault(false),
            ),
            open: Flag.boolean("open").pipe(
              Flag.withDescription("Open the log with the system handler"),
              Flag.withDefault(false),
            ),
          },
        }),
        Spec.make("paths", {
          description: "Show global paths (data, config, cache, state)",
          params: {
            name: Argument.choice("name", [
              "db",
              "home",
              "data",
              "config",
              "cache",
              "state",
              "tmp",
              "bin",
              "log",
              "repos",
            ]).pipe(
              Argument.withDescription(
                "Print only one path: db, home, data, config, cache, state, tmp, bin, log, repos",
              ),
              Argument.optional,
            ),
          },
        }),
      ],
    }),
    Spec.make("auth", {
      description: "manage integrations and credentials",
      aliases: ["providers"],
      commands: [
        Spec.make("export", {
          description: "print stored credentials, including secrets, as JSON",
          params: {
            ...ServerParams,
            target: Argument.string("target").pipe(
              Argument.withDescription("Integration ID or name (exports every integration when omitted)"),
              Argument.optional,
            ),
          },
        }),
        Spec.make("import", {
          description: "import credentials exported by auth export",
          params: {
            ...ServerParams,
            file: Argument.string("file").pipe(
              Argument.withDescription("JSON file to import (reads stdin when omitted)"),
              Argument.optional,
            ),
          },
        }),

        Spec.make("list", {
          description: "list integrations and credentials",
          params: {
            ...ServerParams,
            format: Flag.choice("format", ["default", "json"]).pipe(
              Flag.withDescription("Output format"),
              Flag.withDefault("default"),
            ),
          },
        }),
        Spec.make("check", {
          description: "test the active remote API and show HTTP status, latency, received bytes and catalog size",
          params: {
            ...ServerParams,
            target: Argument.string("target").pipe(
              Argument.withDescription("Integration ID or name"),
              Argument.optional,
            ),
          },
        }),
        Spec.make("login", {
          description: "connect an integration",
          params: {
            ...ServerParams,
            target: Argument.string("target").pipe(
              Argument.withDescription("Integration ID, name, or well-known provider URL"),
              Argument.optional,
            ),
            method: Flag.string("method").pipe(Flag.withDescription("Authentication method ID"), Flag.optional),
            answer: Flag.string("answer").pipe(
              Flag.withDescription("Provider form answer (key=value; repeat for multiple fields)"),
              Flag.atMost(100),
            ),
          },
        }),
        Spec.make("logout", {
          description: "log out of a saved account",
          params: {
            ...ServerParams,
            target: Argument.string("target").pipe(
              Argument.withDescription("Integration ID or name"),
              Argument.optional,
            ),
            credential: Argument.string("credential").pipe(
              Argument.withDescription("Credential ID or label (opens an account picker when omitted)"),
              Argument.optional,
            ),
          },
        }),
        Spec.make("switch", {
          description: "switch the active account for an integration",
          params: {
            ...ServerParams,
            target: Argument.string("target").pipe(
              Argument.withDescription("Integration ID or name"),
              Argument.optional,
            ),
            credential: Argument.string("credential").pipe(
              Argument.withDescription("Credential ID or label (opens an account picker when omitted)"),
              Argument.optional,
            ),
          },
        }),
        Spec.make("remove", {
          description: "Remove a provider, its credentials, and global settings that use it",
          params: {
            ...ServerParams,
            target: Argument.string("provider").pipe(Argument.optional),
            yes: Flag.boolean("yes").pipe(Flag.withAlias("y"), Flag.withDefault(false)),
          },
        }),
      ],
    }),
    Spec.make("workers", {
      description: "Distribute tasks across independent Redcode servers",
      params: {},
      commands: [
        Spec.make("join", {
          description: "Enroll this machine with a coordinator invitation",
          params: {
            invitation: Argument.string("invitation"),
            url: Flag.string("url").pipe(
              Flag.optional,
              Flag.withDescription("This worker's address as reached by the coordinator"),
            ),
            directory: Flag.string("directory").pipe(
              Flag.optional,
              Flag.withDescription("Absolute checkout directory to register"),
            ),
          },
        }),
        Spec.make("connect", {
          description: "Connect this machine to a coordinator over an outbound reverse WebSocket tunnel (NAT/K8s friendly)",
          params: {
            invitation: Argument.string("invitation").pipe(Argument.optional),
            coordinator: Flag.string("coordinator").pipe(
              Flag.optional,
              Flag.withDescription("Coordinator base URL when reconnecting with --id and --token"),
            ),
            id: Flag.string("id").pipe(
              Flag.optional,
              Flag.withDescription("Registered tunnel worker ID when reconnecting"),
            ),
            token: Flag.string("token").pipe(
              Flag.optional,
              Flag.withDescription("Scoped worker reconnect token (or set REDCODE_WORKER_TOKEN)"),
            ),
            tokenFile: Flag.string("token-file").pipe(
              Flag.optional,
              Flag.withDescription("Path to persist/load scoped tunnel reconnect credentials (ideal for K8s PVCs)"),
            ),
            directory: Flag.string("directory").pipe(
              Flag.optional,
              Flag.withDescription("Absolute checkout directory to expose on initial invitation enrollment"),
            ),
            standalone: Flag.boolean("standalone").pipe(
              Flag.withDescription("Start an isolated loopback Redcode server inside this process (ideal for K8s Pods)"),
            ),
            healthPort: Flag.integer("health-port").pipe(
              Flag.withSchema(Schema.Int.check(Schema.isBetween({ minimum: 1, maximum: 65535 }))),
              Flag.optional,
              Flag.withDescription("Expose /healthz and /readyz HTTP probes on this port for Kubernetes"),
            ),
          },
        }),
        Spec.make("add", {
          description: "Register a worker checkout; credentials stay in an environment variable",
          params: {
            config: Flag.string("config").pipe(Flag.withDescription("Worker registry JSON file")),
            id: Argument.string("id"),
            url: Flag.string("url"),
            directory: Flag.string("directory").pipe(Flag.withDescription("Absolute checkout path on the worker")),
            passwordEnv: Flag.string("password-env"),
            tag: Flag.string("tag").pipe(Flag.atMost(32)),
          },
        }),
        Spec.make("list", {
          description: "List workers and probe their system information",
          params: { config: Flag.string("config") },
        }),
        Spec.make("remove", {
          description: "Remove a worker registration without stopping its server",
          params: { config: Flag.string("config"), id: Argument.string("id") },
        }),
        Spec.make("run", {
          description: "Dispatch a task manifest, or observe its previously assigned Sessions",
          params: {
            config: Flag.string("config"),
            manifest: Argument.string("manifest"),
            report: Flag.string("report").pipe(Flag.withDescription("Persistent batch journal JSON file")),
            timeout: Flag.integer("timeout").pipe(
              Flag.withSchema(Schema.Int.check(Schema.isGreaterThanOrEqualTo(1))),
              Flag.withDefault(300),
              Flag.withDescription("Seconds to observe each Session; unfinished work keeps its checkout reserved"),
            ),
          },
        }),
        Spec.make("recover", {
          description: "Recover ambiguous admission on its original worker using the saved IDs",
          params: {
            task: Argument.string("task"),
            config: Flag.string("config"),
            manifest: Flag.string("manifest"),
            report: Flag.string("report"),
            timeout: Flag.integer("timeout").pipe(
              Flag.withSchema(Schema.Int.check(Schema.isGreaterThanOrEqualTo(1))),
              Flag.withDefault(300),
            ),
          },
        }),
        Spec.make("cancel", {
          description: "Cancel an unassigned queued task without releasing uncertain assigned work",
          params: {
            task: Argument.string("task"),
            config: Flag.string("config"),
            manifest: Flag.string("manifest"),
            report: Flag.string("report"),
          },
        }),
        Spec.make("collect", {
          description: "Export a finished worker task's text patches and response for review",
          params: {
            task: Argument.string("task"),
            config: Flag.string("config"),
            manifest: Flag.string("manifest"),
            report: Flag.string("report"),
            output: Flag.string("output").pipe(
              Flag.withDescription("New output directory; existing directories are never overwritten"),
            ),
          },
        }),
      ],
    }),
    Spec.make("console", {
      description: `manage ${name} Console organizations`,
      commands: [
        Spec.make("serve", {
          description: "Run the local Redcode Console on a separate loopback listener",
          params: {
            port: Flag.integer("port").pipe(
              Flag.withSchema(Schema.Int.check(Schema.isGreaterThanOrEqualTo(1), Schema.isLessThanOrEqualTo(65535))),
              Flag.withDefault(35556),
            ),
            database: Flag.string("database").pipe(
              Flag.withDescription("Console database file; defaults to console.db in the Redcode data directory"),
              Flag.optional,
            ),
          },
        }),
        Spec.make("orgs", { description: "list organizations for the active Console account", params: ServerParams }),
        Spec.make("switch", {
          description: "switch the active Console organization",
          params: {
            ...ServerParams,
            org: Argument.string("org").pipe(Argument.withDescription("Organization ID"), Argument.optional),
            account: Flag.string("account").pipe(Flag.withDescription("Console credential ID"), Flag.optional),
          },
        }),
        Spec.make("open", { description: "open the active Console account in a browser", params: ServerParams }),
      ],
    }),
    Spec.make("setup", {
      description: "configure System Two and optional System One reasoning",
      params: ServerParams,
    }),
    Spec.make("mcp", {
      description: "Manage MCP (Model Context Protocol) servers",
      commands: [
        Spec.make("serve", {
          description: "Serve a Redcode-owned MCP bridge",
          commands: [
            Spec.make("computer-use", {
              description: "Serve the Computer Use binding for one explicit harness session and host over stdio",
              params: {
                ...ServerParams,
                session: Flag.string("session").pipe(Flag.withDescription("Harness run ID")),
                host: Flag.string("host").pipe(Flag.withDescription("Stable execution host ID")),
              },
            }),
          ],
        }),
        Spec.make("list", { description: "List configured MCP servers and their status", params: ServerParams }),
        Spec.make("connect", {
          aliases: ["enable"],
          description: "Connect an MCP server for this server run; does not change saved configuration",
          params: { ...ServerParams, name: Argument.string("name") },
        }),
        Spec.make("disconnect", {
          aliases: ["disable"],
          description: "Disconnect an MCP server for this server run; does not delete credentials or configuration",
          params: { ...ServerParams, name: Argument.string("name") },
        }),
        Spec.make("reconnect", {
          description: "Disconnect and reconnect one MCP server; running calls to it may fail",
          params: { ...ServerParams, name: Argument.string("name") },
        }),
        Spec.make("restart", {
          description: "Reconnect every enabled MCP server in this project; running calls may fail",
          params: ServerParams,
        }),
        Spec.make("reload", { description: "Reload saved MCP configuration for this project", params: ServerParams }),
        Spec.make("add", {
          description: "Add an MCP server to your configuration",
          params: {
            name: Argument.string("name").pipe(Argument.withDescription("Name of the MCP server")),
            command: Argument.string("command").pipe(
              Argument.withDescription("Command and arguments for a local server, passed after --"),
              Argument.variadic({ min: 0 }),
            ),
            url: Flag.string("url").pipe(Flag.withDescription("URL for a remote MCP server"), Flag.optional),
            header: Flag.keyValuePair("header").pipe(
              Flag.withDescription("HTTP header for a remote server, as name=value"),
              Flag.optional,
            ),
            env: Flag.keyValuePair("env").pipe(
              Flag.withDescription("Environment variable for a local server, as name=value"),
              Flag.optional,
            ),
            global: Flag.boolean("global").pipe(
              Flag.withDescription("Write to the global config instead of the project config"),
              Flag.withDefault(false),
            ),
            config: Flag.string("config").pipe(
              Flag.withDescription("Write to this specific JSON or JSONC configuration file"),
              Flag.optional,
            ),
          },
        }),
        Spec.make("remove", {
          aliases: ["rm"],
          description: "Remove an MCP server from project configuration; preserves saved credentials",
          params: {
            name: Argument.string("name"),
            global: Flag.boolean("global").pipe(
              Flag.withDescription("Remove global definitions instead of project definitions"),
              Flag.withDefault(false),
            ),
            config: Flag.string("config").pipe(
              Flag.withDescription("Remove the definition only from this JSON or JSONC configuration file"),
              Flag.optional,
            ),
          },
        }),
        Spec.make("auth", {
          aliases: ["reauth"],
          description: "Authenticate with an OAuth-capable remote MCP server",
          params: {
            ...ServerParams,
            name: Argument.string("name").pipe(Argument.withDescription("Name of the MCP server"), Argument.optional),
          },
        }),
        Spec.make("logout", {
          description: "Remove stored OAuth credentials for an MCP server",
          params: {
            ...ServerParams,
            name: Argument.string("name").pipe(Argument.withDescription("Name of the MCP server")),
          },
        }),
      ],
    }),
    Spec.make("vault", {
      description: "Manage project .env secrets and automatic vault handling",
      commands: [
        Spec.make("enable", {
          description: "Enable automatic vault handling for this repository, or globally with --global",
          params: { global: Flag.boolean("global").pipe(Flag.withDefault(false)) },
        }),
        Spec.make("disable", {
          description: "Disable automatic vault handling for this repository, or globally with --global",
          params: { global: Flag.boolean("global").pipe(Flag.withDefault(false)) },
        }),
        Spec.make("set", {
          description: "Store a project .env secret, read from stdin when piped or from a hidden prompt",
          params: {
            server: ServerParams.server,
            name: Argument.string("name").pipe(
              Argument.withDescription("Secret name; lowercased with dashes, so GITHUB_TOKEN becomes github-token"),
            ),
          },
        }),
        Spec.make("import", {
          description: "Import NAME=value entries from a .env file into this project",
          params: {
            server: ServerParams.server,
            file: Argument.string("file").pipe(Argument.withDescription(".env file to import")),
          },
        }),
      ],
    }),
    Spec.make("plugin", {
      description: "Manage plugins",
      commands: [
        Spec.make("list", {
          description: "List plugins",
          params: {
            builtin: Flag.boolean("builtin").pipe(
              Flag.withDescription("Include built-in server plugins"),
              Flag.withDefault(false),
            ),
          },
        }),
        Spec.make("add", {
          description: "Install a plugin and add it to the global configuration",
          params: {
            package: Argument.string("package").pipe(Argument.withDescription("npm registry or Git package specifier")),
          },
        }),
        Spec.make("check", {
          description: "Check package plugins for updates",
          params: {
            target: Argument.string("target").pipe(
              Argument.withDescription("Configured package target"),
              Argument.optional,
            ),
          },
        }),
        Spec.make("update", {
          description: "Update package plugins",
          params: {
            target: Argument.string("target").pipe(
              Argument.withDescription("Configured package target; omit to update all outdated plugins"),
              Argument.optional,
            ),
          },
        }),
        Spec.make("remove", {
          description: "Remove a plugin from global configuration",
          params: {
            package: Argument.string("package").pipe(Argument.withDescription("configured package specifier")),
          },
        }),
      ],
    }),
    Spec.make("environments", {
      description: "Manage reusable project environment recipes on the selected server",
      commands: [
        Spec.make("list", {
          description: "List recipes and recorded worktree operations",
          params: {
            server: ServerParams.server,
            directory: Flag.string("directory").pipe(Flag.withDefault(process.cwd())),
          },
        }),
        Spec.make("save", {
          description: "Save a recipe; no commands run until an explicit operation",
          params: {
            server: ServerParams.server,
            directory: Flag.string("directory").pipe(Flag.withDefault(process.cwd())),
            id: Argument.string("id"),
            name: Flag.string("name"),
            backend: Flag.choice("backend", ["compose", "commands"]).pipe(Flag.withDefault("compose")),
            composeFile: Flag.string("compose-file").pipe(Flag.withDefault("compose.yaml")),
            prepare: Flag.string("prepare").pipe(Flag.withDefault("")),
            start: Flag.string("start").pipe(Flag.withDefault("")),
            stop: Flag.string("stop").pipe(Flag.withDefault("")),
            validate: Flag.string("validate"),
            timeout: Flag.integer("timeout").pipe(Flag.withDefault(300)),
            revision: Flag.integer("revision").pipe(Flag.withDefault(0)),
            secret: Flag.string("secret").pipe(Flag.atLeast(0)),
          },
        }),
        Spec.make("run", {
          description: "Run prepare, start, stop, recreate, validate or reconciliation",
          params: {
            server: ServerParams.server,
            directory: Flag.string("directory").pipe(Flag.withDefault(process.cwd())),
            id: Argument.string("id"),
            action: Argument.choice("action", ["prepare", "start", "stop", "recreate", "validate", "reconcile"]),
            revision: Flag.integer("revision"),
            yes: Flag.boolean("yes").pipe(Flag.withDefault(false)),
            confirmReconciled: Flag.boolean("confirm-reconciled").pipe(Flag.withDefault(false)),
            requestID: Flag.string("request-id").pipe(Flag.optional),
          },
        }),
      ],
    }),
    Spec.make("worktrees", {
      description: "Manage project worktrees",
      commands: [
        Spec.make("list", {
          description: "List worktrees with size, changes, branches, and sessions",
          params: {
            json: Flag.boolean("json").pipe(Flag.withDefault(false)),
            all: Flag.boolean("all").pipe(Flag.withDefault(false), Flag.withDescription("List linked checkouts across known local repositories")),
          },
        }),
        Spec.make("clean", {
          description: "Remove clean merged or stale worktrees",
          params: {
            merged: Flag.boolean("merged").pipe(Flag.withDefault(false)),
            stale: Flag.integer("stale").pipe(Flag.optional),
            dryRun: Flag.boolean("dry-run").pipe(Flag.withDefault(false)),
            yes: Flag.boolean("yes").pipe(Flag.withAlias("y"), Flag.withDefault(false)),
          },
        }),
        Spec.make("create", {
          description: "Create a worktree using the project's selected strategy",
          params: {
            branch: Flag.string("branch").pipe(Flag.optional),
            name: Flag.string("name").pipe(Flag.optional),
            from: Flag.string("from").pipe(Flag.optional),
            directory: Flag.string("directory").pipe(Flag.optional),
          },
        }),
        Spec.make("remove", {
          description: "Remove a worktree by path, name, or branch",
          params: {
            target: Argument.string("target"),
            force: Flag.boolean("force").pipe(Flag.withDefault(false)),
            deleteBranch: Flag.boolean("delete-branch").pipe(Flag.withDefault(false)),
          },
        }),
        Spec.make("refresh", { description: "Discover and reconcile project worktrees" }),
      ],
    }),
    Spec.make("project", {
      description: "Manage known projects",
      commands: [
        Spec.make("remove", {
          description: "Remove a project from the project list; resolving its directory restores it",
          params: {
            ...ServerParams,
            projectID: Argument.string("projectID").pipe(Argument.withDescription("Project ID to remove")),
            yes: Flag.boolean("yes").pipe(Flag.withAlias("y"), Flag.withDefault(false)),
          },
        }),
      ],
    }),
    Spec.make("pr", {
      description: `Check out a GitHub pull request and open ${name}`,
      params: { number: Argument.integer("number") },
    }),
    Spec.make("generate", {
      description: "Print the server OpenAPI document",
      params: ServerParams,
    }),
    Spec.make("agent", {
      description: "Manage agents",
      commands: [
        Spec.make("list", {
          description: "List available agents",
          params: ServerParams,
        }),
        Spec.make("create", {
          description: "Generate an agent configuration",
          params: {
            ...ServerParams,
            path: Flag.string("path").pipe(
              Flag.withDescription("Configuration directory in which to create agents/<name>.md"),
              Flag.optional,
            ),
            description: Flag.string("description").pipe(
              Flag.withDescription("What the agent should do"),
              Flag.optional,
            ),
            mode: Flag.choice("mode", ["all", "primary", "subagent"]).pipe(Flag.optional),
            permissions: Flag.string("permissions").pipe(
              Flag.withAlias("tools"),
              Flag.withDescription("Comma-separated tool permissions to allow; other listed tools are denied"),
              Flag.optional,
            ),
            model: Flag.string("model").pipe(
              Flag.withAlias("m"),
              Flag.withDescription("Generation model as provider/model"),
              Flag.optional,
            ),
          },
        }),
      ],
    }),
    Spec.make("models", {
      description: "List all available models",
      params: {
        ...ServerParams,
        refresh: Flag.boolean("refresh").pipe(Flag.withDescription("Refresh the server's public model catalog"), Flag.withDefault(false)),
        catalogStatus: Flag.boolean("catalog-status").pipe(Flag.withDescription("Show the server's model catalog source and last successful refresh"), Flag.withDefault(false)),
      },
    }),
    Spec.make("usage", {
      description: "Manage the local usage sidecar",
      commands: [
        Spec.make("path", {
          description: "Print the usage sidecar path, or the session database path with --database",
          params: {
            database: Flag.boolean("database").pipe(
              Flag.withDescription("Print the session database path"),
              Flag.withDefault(false),
            ),
          },
        }),
        Spec.make("backfill", {
          description: "Copy existing session usage into the local usage sidecar",
          params: {
            ...ServerParams,
            json: Flag.boolean("json").pipe(Flag.withDescription("Print the result as JSON"), Flag.withDefault(false)),
          },
        }),
      ],
    }),
    Spec.make("db", {
      description: "Database tools",
      commands: [
        Spec.make("path", { description: "Print the selected database path or URL" }),
        Spec.make("status", { description: "Show the selected database backend and verify connectivity" }),
        Spec.make("query", {
          description: "Run a SQL query or open the SQLite shell",
          params: {
            sql: Argument.string("sql").pipe(Argument.optional),
            format: Flag.choice("format", ["json", "tsv"]).pipe(Flag.withDefault("tsv")),
          },
        }),
        Spec.make("migrate", {
          description: "Copy the local SQLite database to RedDB and verify every table",
          params: {
            to: Flag.string("to").pipe(Flag.withDescription("Target RedDB URL")),
          },
        }),
        Spec.make("export-redcode", {
          description: "Export a historical RedDB database to a new SQLite file for explicit history conversion",
          params: {
            to: Flag.string("to").pipe(Flag.withDescription("New SQLite file path")),
          },
        }),
      ],
    }),
    Spec.make("stats", {
      description: "Show shareable usage statistics",
      params: {
        ...ServerParams,
        days: Flag.integer("days").pipe(
          Flag.withSchema(Schema.Int.check(Schema.isGreaterThanOrEqualTo(0))),
          Flag.withDescription("Show the last N days; 0 means today"),
          Flag.optional,
        ),
        year: Flag.integer("year").pipe(
          Flag.withSchema(Schema.Int.check(Schema.isBetween({ minimum: 1970, maximum: 9_999 }))),
          Flag.withDescription("Show a calendar year"),
          Flag.optional,
        ),
        all: Flag.boolean("all").pipe(Flag.withDescription("Show lifetime statistics"), Flag.withDefault(false)),
        project: Flag.string("project").pipe(
          Flag.withDescription('Filter by project ID, or use "." for the current project'),
          Flag.optional,
        ),
        models: Flag.boolean("models").pipe(Flag.withDescription("Show model usage"), Flag.withDefault(false)),
        tools: Flag.boolean("tools").pipe(Flag.withDescription("Show tool reliability"), Flag.withDefault(false)),
        cost: Flag.boolean("cost").pipe(Flag.withDescription("Show cost and token details"), Flag.withDefault(false)),
        full: Flag.boolean("full").pipe(Flag.withDescription("Show every detailed section"), Flag.withDefault(false)),
        limit: Flag.integer("limit").pipe(
          Flag.withSchema(Schema.Int.check(Schema.isGreaterThanOrEqualTo(1))),
          Flag.withDescription("Number of rows in detailed sections"),
          Flag.withDefault(5),
        ),
        json: Flag.boolean("json").pipe(Flag.withDescription("Output statistics as JSON"), Flag.withDefault(false)),
      },
    }),
    Spec.make("mini", {
      description: "Start the minimal interactive interface",
      params: {
        ...ServerParams,
        continue: Flag.boolean("continue").pipe(
          Flag.withAlias("c"),
          Flag.withDescription("Continue the last session"),
          Flag.withDefault(false),
        ),
        session: Flag.string("session").pipe(
          Flag.withAlias("s"),
          Flag.withDescription("Session ID to continue"),
          Flag.optional,
        ),
        fork: Flag.boolean("fork").pipe(
          Flag.withDescription("Fork the session when continuing"),
          Flag.withDefault(false),
        ),
        replay: Flag.boolean("replay").pipe(
          Flag.withDescription("Restore session history on resume and resize (disable with --no-replay)"),
          Flag.optional,
        ),
        replayLimit: Flag.integer("replay-limit").pipe(
          Flag.withDescription("Limit replay to the newest N messages (default: 200)"),
          Flag.optional,
        ),
        model: Flag.string("model").pipe(
          Flag.withAlias("m"),
          Flag.withDescription("Model to use in the format provider/model"),
          Flag.optional,
        ),
        agent: Flag.string("agent").pipe(Flag.withDescription("Agent to use"), Flag.optional),
        prompt: Flag.string("prompt").pipe(Flag.withDescription("Prompt to use"), Flag.optional),
        demo: Flag.boolean("demo").pipe(Flag.withDefault(false), Flag.withHidden),
      },
    }),
    Spec.make("run", {
      description: `Run ${name} with a message`,
      params: {
        ...ServerParams,
        message: Argument.string("message").pipe(
          Argument.withDescription("Message to send"),
          Argument.variadic({ min: 0 }),
        ),
        continue: Flag.boolean("continue").pipe(
          Flag.withAlias("c"),
          Flag.withDescription("Continue the last session"),
          Flag.withDefault(false),
        ),
        session: Flag.string("session").pipe(
          Flag.withAlias("s"),
          Flag.withDescription("Session ID to continue"),
          Flag.optional,
        ),
        fork: Flag.boolean("fork").pipe(
          Flag.withDescription("Fork the session before continuing"),
          Flag.withDefault(false),
        ),
        model: Flag.string("model").pipe(
          Flag.withAlias("m"),
          Flag.withDescription("Model to use in the format provider/model#variant"),
          Flag.optional,
        ),
        agent: Flag.string("agent").pipe(Flag.withDescription("Agent to use"), Flag.optional),
        format: Flag.choice("format", ["default", "json"]).pipe(
          Flag.withDescription("Output format"),
          Flag.withDefault("default"),
        ),
        file: Flag.string("file").pipe(
          Flag.withAlias("f"),
          Flag.withDescription("File to attach to the message"),
          Flag.atMost(100),
        ),
        title: Flag.string("title").pipe(Flag.withDescription("Session title"), Flag.optional),
        thinking: Flag.boolean("thinking").pipe(Flag.withDescription("Show thinking blocks"), Flag.withDefault(false)),
        maxCost: Flag.string("max-cost").pipe(
          Flag.withDescription("Stop once the session has spent this many US dollars, such as 2.50; exits 1"),
          Flag.optional,
        ),
        maxTokens: Flag.string("max-tokens").pipe(
          Flag.withDescription("Stop once the session has used this many tokens, such as 500k; exits 1"),
          Flag.optional,
        ),
        ...PermissionParams,
        ...WorktreeParams,
        ...ReasoningParams,
      },
    }),
    Spec.make("github", {
      description: "Manage the GitHub agent",
      commands: [
        Spec.make("install", { description: "Install the GitHub agent workflow in this repository" }),
        Spec.make("run", {
          description: "Run the GitHub agent for the current Actions event",
          params: {
            event: Flag.string("event").pipe(
              Flag.withDescription("GitHub event payload for a local run"),
              Flag.optional,
            ),
            token: Flag.string("token").pipe(Flag.withDescription("GitHub token for a local run"), Flag.optional),
          },
        }),
      ],
    }),
    Spec.make("session", {
      description: "Manage sessions",
      commands: [
        Spec.make("rebind-share", {
          description: "Restore the Console account and organization for an imported V1 share",
          params: {
            ...ServerParams,
            sessionID: Argument.string("sessionID").pipe(Argument.withDescription("Imported session ID")),
            credentialID: Argument.string("credentialID").pipe(
              Argument.withDescription("Console credential ID from console orgs"),
            ),
            orgID: Argument.string("orgID").pipe(Argument.withDescription("Console organization ID from console orgs")),
          },
        }),
        Spec.make("list", {
          description: "List top-level sessions in the current project, newest first",
          params: {
            ...ServerParams,
            search: Flag.string("search").pipe(
              Flag.withDescription("Match session words in any order, or an exact session ID"),
              Flag.optional,
            ),
            allProjects: Flag.boolean("all-projects").pipe(
              Flag.withDescription("Search every project on the selected server"),
              Flag.withDefault(false),
            ),
            archived: Flag.choice("archived", ["exclude", "include", "only"]).pipe(Flag.withDefault("exclude")),
            maxCount: Flag.integer("max-count").pipe(
              Flag.withAlias("n"),
              Flag.withSchema(Schema.Int.check(Schema.isGreaterThanOrEqualTo(1))),
              Flag.withDescription("Limit to N most recent sessions (default: 100)"),
              Flag.optional,
            ),
            format: Flag.choice("format", ["table", "json"]).pipe(
              Flag.withDescription("Output format"),
              Flag.withDefault("table"),
            ),
          },
        }),
        Spec.make("archive", {
          description: "Archive a settled session or restore it without starting execution",
          params: {
            ...ServerParams,
            sessionID: Argument.string("sessionID"),
            restore: Flag.boolean("restore").pipe(Flag.withDefault(false)),
            force: Flag.boolean("force").pipe(
              Flag.withDescription("Archive even when the session family still has pending work"),
              Flag.withDefault(false),
            ),
          },
        }),
        Spec.make("delete", {
          description: "Delete a session and its child sessions",
          params: {
            ...ServerParams,
            sessionID: Argument.string("sessionID").pipe(Argument.withDescription("Session ID to delete")),
          },
        }),
        Spec.make("export", {
          description: "Export session data as JSON",
          params: {
            ...ServerParams,
            session: Argument.string("session").pipe(
              Argument.withDescription("Session ID to export"),
              Argument.optional,
            ),
            sanitize: Flag.boolean("sanitize").pipe(
              Flag.withDescription("Redact sensitive transcript and file data"),
              Flag.withDefault(false),
            ),
          },
        }),
        Spec.make("import", {
          description: "Import session data from a JSON file or URL, or from another coding agent with --from",
          params: {
            ...ServerParams,
            file: Argument.string("file").pipe(
              Argument.withDescription("JSON file or URL to import, or the source session ID with --from"),
              Argument.optional,
            ),
            from: Flag.choice("from", ["opencode", "claude-code", "claude", "pi", "omp", "codex"]).pipe(
              Flag.withDescription(
                "Import a session from another coding agent's local history (claude is short for claude-code)",
              ),
              Flag.optional,
            ),
            latest: Flag.boolean("latest").pipe(
              Flag.withDescription("With --from, import the most recently updated session"),
              Flag.withDefault(false),
            ),
            pick: Flag.boolean("pick").pipe(
              Flag.withDescription("With --from, choose the session to import interactively"),
              Flag.withDefault(false),
            ),
            all: Flag.boolean("all").pipe(
              Flag.withDescription("With --from, consider sessions from every directory, not only the current one"),
              Flag.withDefault(false),
            ),
            directory: Flag.string("directory").pipe(
              Flag.withDescription("Directory in which to import the session"),
              Flag.optional,
            ),
          },
        }),
      ],
    }),
    Spec.make("service", {
      description: "Manage the background server",
      commands: [
        Spec.make("start", { description: "Start the background server" }),
        Spec.make("restart", { description: "Restart the background server" }),
        Spec.make("status", { description: "Show background server status" }),
        Spec.make("stop", { description: "Stop the background server" }),
        Spec.make("get", {
          description: "Get service configuration",
          params: {
            key: Argument.string("key").pipe(Argument.withDescription("Service setting or env"), Argument.optional),
            name: Argument.string("name").pipe(
              Argument.withDescription("Environment variable name"),
              Argument.optional,
            ),
          },
        }),
        Spec.make("set", {
          description: "Set service configuration",
          params: {
            key: Argument.string("key").pipe(Argument.withDescription("Service setting or env")),
            value: Argument.string("value").pipe(
              Argument.withDescription("Setting value or environment variable name"),
            ),
            nestedValue: Argument.string("env-value").pipe(
              Argument.withDescription("Environment variable value"),
              Argument.optional,
            ),
          },
        }),
        Spec.make("unset", {
          description: "Unset service configuration",
          params: {
            key: Argument.string("key").pipe(Argument.withDescription("Service setting or env")),
            name: Argument.string("name").pipe(
              Argument.withDescription("Environment variable name"),
              Argument.optional,
            ),
          },
        }),
      ],
    }),
    Spec.make("reload", {
      description: "Reload configuration",
      params: {
        ...ServerParams,
      },
    }),
    Spec.make("pair", {
      description: "Print one-time links to connect a browser or app",
      params: {
        relay: Flag.string("relay").pipe(
          Flag.withDescription(
            "OpenTunnel-compatible relay API origin; requires --remote and is saved for future pairing",
          ),
          Flag.mapTryCatch(
            RemoteTunnel.apiURL,
            () => "Expected an HTTPS relay origin, or HTTP loopback for development",
          ),
          Flag.optional,
        ),
        remote: Flag.boolean("remote").pipe(
          Flag.withDescription("Connect through an HTTPS tunnel (exposes the server to the internet)"),
          Flag.withDefault(false),
        ),
        yes: Flag.boolean("yes").pipe(
          Flag.withAlias("y"),
          Flag.withDescription("Accept exposing the server to the internet when remote access is first enabled"),
          Flag.withDefault(false),
        ),
        url: Flag.string("url").pipe(
          Flag.withDescription("Use an external HTTP(S) server URL in pairing links"),
          Flag.mapTryCatch(
            (value) => {
              const url = new URL(value)
              if (!["http:", "https:"].includes(url.protocol) || url.username || url.password || url.search || url.hash)
                throw new Error("Invalid pairing URL")
              return url.href.replace(/\/+$/, "")
            },
            () => "Expected an HTTP(S) server URL without credentials, query parameters, or a fragment",
          ),
          Flag.optional,
        ),
      },
    }),
    Spec.make("design", {
      description: "Start a Design session or open its browser review",
      params: {
        ...ServerParams,
        prompt: Argument.string("prompt | sessionID").pipe(Argument.variadic({ min: 0 })),
        session: Flag.string("session").pipe(Flag.withAlias("s"), Flag.optional),
        model: Flag.string("model").pipe(Flag.optional),
        directory: Flag.string("directory").pipe(Flag.optional),
        review: Flag.boolean("review").pipe(Flag.withDefault(false)),
        target: Flag.choice("target", ["web", "app", "presentation", "creative"]).pipe(
          Flag.withDescription("Design target for new designs; skips target detection (runs a private server)"),
          Flag.optional,
        ),
        platform: Flag.choice("platform", ["ios", "android"]).pipe(
          Flag.withDescription("App platform, with --target app"),
          Flag.optional,
        ),
        noOpen: Flag.boolean("no-open").pipe(
          Flag.withDescription("Print the review link without opening a browser"),
          Flag.withDefault(false),
        ),
      },
    }),
    Spec.make("desktop", {
      description: "Open Redcode Desktop, the desktop app of this installation",
      params: {
        rune: Flag.boolean("rune").pipe(
          Flag.withDescription("Use the Rune desktop for this launch"),
          Flag.withDefault(false),
        ),
        native: Flag.boolean("native").pipe(
          Flag.withDescription("Try the GPUI desktop (Beta) for this launch"),
          Flag.withDefault(false),
        ),
        electron: Flag.boolean("electron").pipe(
          Flag.withDescription("Use Electron for this launch"),
          Flag.withDefault(false),
        ),
        defaultEngine: Flag.choice("default", ["rune", "electron", "native"]).pipe(
          Flag.withDescription("Save the default desktop and exit without launching it"),
          Flag.optional,
        ),
        path: Flag.boolean("path").pipe(
          Flag.withDescription("Print the app's path (the .app bundle on macOS) and exit"),
          Flag.withDefault(false),
        ),
        refresh: Flag.boolean("refresh").pipe(
          Flag.withDescription("Prepare the app for this installation without opening it"),
          Flag.withDefault(false),
        ),
      },
    }),
    Spec.make("voice", {
      description: "Record locally and transcribe with your selected provider",
      params: {
        ...ServerParams,
        setup: Flag.boolean("setup").pipe(
          Flag.withDescription("Choose the dictation provider, connection, and model"),
          Flag.withDefault(false),
        ),
        noOpen: Flag.boolean("no-open").pipe(
          Flag.withDescription("Print the local recorder URL without opening it"),
          Flag.withDefault(false),
        ),
      },
    }),
    Spec.make("serve", {
      description: "Start the API and web server",
      params: {
        hostname: Flag.string("hostname").pipe(Flag.optional),
        accessConfig: Flag.string("access-config").pipe(
          Flag.withDescription("Console infrastructure authorization configuration file"),
          Flag.optional,
        ),
        port: Flag.integer("port").pipe(Flag.optional),
        cors: Flag.string("cors").pipe(
          Flag.withSchema(Schema.NonEmptyString),
          Flag.withDescription("Additional allowed CORS origin (repeat for multiple origins)"),
          Flag.atLeast(0),
        ),
        service: Flag.boolean("service").pipe(Flag.withDefault(false)),
        stdio: Flag.boolean("stdio").pipe(Flag.withDefault(false)),
        ...WorktreeParams,
        reasoning: reasoningFlag("Reasoning mode for this server, overriding the saved mode like REDCODE_REASONING"),
      },
    }),
    Spec.make("web", {
      description: "Start the API and web server and open the browser",
      params: {
        hostname: Flag.string("hostname").pipe(Flag.optional),
        port: Flag.integer("port").pipe(Flag.optional),
        cors: Flag.string("cors").pipe(
          Flag.withSchema(Schema.NonEmptyString),
          Flag.withDescription("Additional allowed CORS origin (repeat for multiple origins)"),
          Flag.atLeast(0),
        ),
      },
    }),
  ],
})

export const Commands = Root

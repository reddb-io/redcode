import { execFileSync } from "node:child_process"
import { createHash } from "node:crypto"
import { existsSync, mkdirSync, mkdtempSync, readFileSync, renameSync, rmSync, writeFileSync } from "node:fs"
import path from "node:path"
import { icon, prepare, root, symbol, workspace } from "./product"
import upstream from "./upstream.json"
import { homeSources, installHome } from "./home"
import { installNavigation, navigationSources } from "./navigation"

const patch = path.join(import.meta.dir, "redcode.patch")
const startup = path.join(import.meta.dir, "startup.patch")
const history = path.join(import.meta.dir, "history.patch")
const commands = path.join(import.meta.dir, "commands.patch")
const home = path.join(import.meta.dir, "home.patch")
const workspaceTabs = path.join(import.meta.dir, "workspace.patch")
const navigation = path.join(import.meta.dir, "navigation.patch")
const providers = path.join(import.meta.dir, "providers.patch")
const sessions = path.join(import.meta.dir, "sessions.patch")
const turns = path.join(import.meta.dir, "turns.patch")
const contextPatch = path.join(import.meta.dir, "context.patch")
const contextSource = path.join(root, "apps/shared/turn_context.rs")
const recovery = path.join(import.meta.dir, "settings-recovery.patch")
const catalogPatch = path.join(import.meta.dir, "provider-catalog.patch")
const responsiveness = path.join(import.meta.dir, "responsiveness.patch")
const accountModels = path.join(import.meta.dir, "account_models.rs")
const catalogSource = path.join(root, "apps/shared/model_catalog.rs")
const reporting = path.join(import.meta.dir, "reporting.rs")
const hostTools = path.join(import.meta.dir, "host_tools.rs")
const toolsContract = path.join(root, "apps/shared/host_tools.rs")
const reportingContract = path.join(root, "apps/shared/usage_reporting.rs")
const workbench = path.join(import.meta.dir, "workbench.rs")
const modules = [
  path.join(root, "apps/shared/agents_view.rs"),
  path.join(root, "apps/shared/agents_protocol.rs"),
  path.join(root, "apps/shared/agents_forms.rs"),
  path.join(root, "apps/shared/agents_history.rs"),
  path.join(root, "apps/shared/agents_operations.rs"),
  path.join(root, "apps/shared/agents_workspace.rs"),
  path.join(root, "apps/shared/agent_plans.rs"),
  path.join(import.meta.dir, "agents_fleet.rs"),
  path.join(import.meta.dir, "agents_charts.rs"),
  path.join(import.meta.dir, "agents.rs"),
  path.join(import.meta.dir, "agents_data.rs"),
  path.join(import.meta.dir, "agents_controls.rs"),
  path.join(root, "apps/shared/computer_use.rs"),
  path.join(root, "apps/shared/browser_tabs.rs"),
  path.join(import.meta.dir, "workspace.rs"),
  path.join(import.meta.dir, "devices.rs"),
  path.join(root, "apps/shared/agent_batch.rs"),
  path.join(import.meta.dir, "operations.rs"),
  path.join(root, "apps/shared/reasoning_setup.rs"),
  path.join(import.meta.dir, "turn_settings.rs"),
  path.join(import.meta.dir, "rename.rs"),
]
const retention = path.join(root, "apps/shared/retention.rs")
const marker = ".redcode-desktop"
const hash = createHash("sha256")
for (const file of [
  "upstream.json",
  "product.ts",
  "sync.ts",
  patch,
  startup,
  history,
  commands,
  workspaceTabs,
  navigation,
  providers,
  sessions,
  turns,
  contextPatch,
  contextSource,
  recovery,
  catalogPatch,
  responsiveness,
  accountModels,
  catalogSource,
  reporting,
  hostTools,
  toolsContract,
  reportingContract,
  ...navigationSources,
  home,
  "home.ts",
  ...homeSources,
  workbench,
  ...modules,
  retention,
]) {
  hash.update(readFileSync(path.resolve(import.meta.dir, file), "utf8").replaceAll("\r\n", "\n"))
}
const stamp = hash.update(readFileSync(icon)).update(readFileSync(symbol)).digest("hex")

function git(cwd: string, ...args: string[]) {
  return execFileSync("git", ["-c", "core.autocrlf=false", "-c", "core.longpaths=true", ...args], {
    cwd,
    encoding: "utf8",
    stdio: ["ignore", "pipe", "inherit"],
  }).trim()
}

function fetchSource(dir: string) {
  mkdirSync(dir)
  git(dir, "init", "--quiet")
  git(dir, "remote", "add", "origin", upstream.repository)
  git(dir, "config", "remote.origin.promisor", "true")
  git(dir, "config", "remote.origin.partialclonefilter", "blob:none")
  git(dir, "fetch", "--depth=1", "--no-tags", "--filter=blob:none", "origin", upstream.commit)
  git(dir, "sparse-checkout", "set", "--no-cone", "/packages/desktop/")
  git(dir, "checkout", "--quiet", "--detach", upstream.commit)
  return dir
}

export function sync(source?: string, destination = workspace) {
  const file = path.join(destination, marker)
  if (existsSync(file) && readFileSync(file, "utf8") === stamp) return
  if (existsSync(destination)) {
    throw new Error("Preserve local changes by moving the previous Rune workspace aside before syncing: " + destination)
  }
  const base = path.dirname(destination)
  mkdirSync(base, { recursive: true })
  const stage = mkdtempSync(path.join(base, ".rune-sync-"))
  try {
    const repo = source ? path.resolve(source) : fetchSource(path.join(stage, "upstream"))
    const tree = git(repo, "rev-parse", upstream.commit + ":packages/desktop")
    if (tree !== upstream.desktop) throw new Error("OpenCode desktop tree does not match upstream.json")
    const archive = path.join(stage, "desktop.tar")
    const dir = path.join(stage, "desktop")
    mkdirSync(dir)
    git(repo, "archive", "--format=tar", "--output=" + archive, tree)
    // GNU tar in Git Bash interprets drive letters in archive paths as remote hosts.
    execFileSync("tar", ["-xf", path.basename(archive), "-C", path.basename(dir)], { cwd: stage })
    const relative = path.relative(root, dir).split(path.sep).join("/")
    git(root, "apply", "--directory=" + relative, patch)
    git(root, "apply", "--directory=" + relative, startup)
    git(root, "apply", "--directory=" + relative, history)
    git(root, "apply", "--directory=" + relative, commands)
    git(root, "apply", "--directory=" + relative, home)
    git(root, "apply", "--directory=" + relative, workspaceTabs)
    git(root, "apply", "--directory=" + relative, navigation)
    git(root, "apply", "--directory=" + relative, providers)
    git(root, "apply", "--directory=" + relative, sessions)
    git(root, "apply", "--directory=" + relative, turns)
    git(root, "apply", "--directory=" + relative, contextPatch)
    git(root, "apply", "--directory=" + relative, recovery)
    git(root, "apply", "--directory=" + relative, catalogPatch)
    git(root, "apply", "--directory=" + relative, responsiveness)
    writeFileSync(path.join(dir, "features/connect/src/account_models.rs"), readFileSync(accountModels))
    writeFileSync(path.join(dir, "features/connect/src/model_catalog.rs"), readFileSync(catalogSource))
    writeFileSync(path.join(dir, "features/inbox/src/queue/turn_context.rs"), readFileSync(contextSource))
    installHome(dir)
    installNavigation(dir)
    const pages = path.join(dir, "features/settings/src/pages")
    writeFileSync(path.join(pages, "agent_tools.rs"), readFileSync(hostTools))
    writeFileSync(path.join(pages, "host_tools.rs"), readFileSync(toolsContract))
    writeFileSync(path.join(pages, "reporting.rs"), readFileSync(reporting))
    writeFileSync(path.join(pages, "usage_reporting.rs"), readFileSync(reportingContract))
    writeFileSync(
      path.join(pages, "reporting_tokens.rs"),
      readFileSync(path.join(dir, "apps/desktop/src/shell/view/navigation_tokens.rs")),
    )
    writeFileSync(path.join(dir, "apps/desktop/src/shell/commands/redcode.rs"), readFileSync(workbench))
    for (const file of modules)
      writeFileSync(path.join(dir, "apps/desktop/src/shell/commands", path.basename(file)), readFileSync(file))
    writeFileSync(path.join(dir, "apps/desktop/src/session/pages/cold_pack/retention.rs"), readFileSync(retention))
    prepare(dir)
    writeFileSync(path.join(dir, marker), stamp)
    renameSync(dir, destination)
  } finally {
    // Only remove our unique staging directory. The destination can contain a live Cargo build.
    rmSync(stage, { recursive: true, force: true, maxRetries: 3 })
  }
}

if (import.meta.main) {
  sync(process.argv[2])
  console.log("Redcode Rune source ready at " + workspace)
}

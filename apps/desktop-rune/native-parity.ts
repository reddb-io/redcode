// Build a review queue from the tagged Electron specs and the real native route tables.
import assert from "node:assert/strict"
import { execFileSync } from "node:child_process"
import { mkdirSync, readFileSync, writeFileSync } from "node:fs"
import path from "node:path"

const root = path.resolve(import.meta.dir, "../..")
const tag = "v0.94.3"
const read = (file: string) => readFileSync(path.join(root, file), "utf8")
const git = (...args: string[]) => execFileSync("git", args, { cwd: root, encoding: "utf8" }).trim()
type Entry = {
  kind: string
  area: string
  title: string
  file: string
  refs: Record<string, { line: number; declaration: string }>
}
const inventory: { rows: Entry[]; commits: Record<string, string> } = JSON.parse(
  read("target/electron-reference-945/inventory.json"),
)
const commit = git("rev-parse", tag + "^{commit}")
assert.equal(inventory.commits[tag], commit, "Stale Electron inventory")
const spec = inventory.rows.filter((r) => r.kind === "Desktop" && r.refs[tag])
assert.equal(spec.length, 445, "Review any changes to the tagged reference")
const screens = git("show", tag + ":packages/app/src/settings/pages.ts")
  .split("export const pageIcons = {")[1]!
  .split("} as const")[0]!
const keys = [...screens.matchAll(/^\s*"?([\w-]+)"?:/gm)].map((m) => m[1]!)
assert.equal(keys.length, 16)
const rune = "vendor/opencode-rune/features/settings/src/pages/route.rs"
const gpui = "apps/desktop-gpui/src/state.rs"
const rust = read(gpui).split("impl SettingsSection {")[1]!
const ids = (s: string) =>
  new Map([...s.matchAll(/(?:Page|Self)::(\w+)\s*=>\s*"([\w-]+)"/g)].map((m) => [m[2]!, m[1]!]))
const runeRoutes = ids(read(rune).split("pub fn id(")[1]!.split("\n    }")[0]!)
// Electron treats ?tab=agent-tools as an alias for Extensions → Tools.
const routing = git("show", tag + ":packages/app/src/settings/route.ts")
assert.ok(routing.includes('legacyTools ? "tools"') && routing.includes('legacyTools ? "extensions"'))
const extensions = read("vendor/opencode-rune/features/settings/src/pages/extensions.rs")
if (
  runeRoutes.has("extensions") &&
  extensions.includes('(ExtensionsTab::Tools, "tools"') &&
  extensions.includes("ExtensionsTab::Tools =>")
) {
  runeRoutes.set("agent-tools", "Extensions → Tools")
}
const gpuiRoutes = ids(rust.split("pub fn id(")[1]!.split("\n    }")[0]!)
const active = rust.split("pub const ALL:")[1]!.split("];")[0]!
const acceptance: Record<string, string> = {
  general: "Save follow-up behavior, relaunch and send from a busy session.",
  appearance: "Check density, fonts, contrast and scrolling in short windows.",
  voice: "Choose a server, rotate a key and test dictation, partial speech and cancellation.",
  notifications: "Verify desktop permission, sound, delivery and click routing after restart.",
  shortcuts: "Record a chord, resolve conflicts, cancel and restore the default.",
  projects: "Rename and clear fields during autosave. Reopen a nested LSP view.",
  workspaces: "Wait for session counts before deletion. Reopen and restore a worktree.",
  providers: "Use conditional login, device flow cancellation, two accounts and a failed generation.",
  models: "Refresh one account, search 348 models and restore effort in each tab.",
  reporting: "Reject a save, retry, reload, preserve the secret and retry both destinations. Repeat on a second host.",
  "agent-tools": "Select a remote host, explicitly install and probe a tool. Reload with local settings intact.",
  extensions: "Toggle MCP by workspace and verify lifecycle after reconnect.",
  servers: "Pair with a one-time link, recover a failed address and reject a spent link.",
  experimental: "Turn a flag on and off, checking the affected workflow after relaunch.",
  "gui-extensions": "Install a revision, activate in the selected project, isolate its view and uninstall.",
  about: "Check Redcode identity, OpenCode attribution, version and licenses.",
}
const routes = keys.map((id) => {
  assert.ok(acceptance[id], id)
  const g = gpuiRoutes.get(id)
  return {
    id,
    rune: runeRoutes.get(id) ?? null,
    gpui: g && active.includes("Self::" + g + ",") ? g : null,
    check: acceptance[id]!,
  }
})
// This is a navigation contract. A route alone never certifies a workflow.
for (const row of routes) {
  assert.ok(row.gpui, "Lost GPUI route " + row.id)
  if (!["voice", "gui-extensions"].includes(row.id)) assert.ok(row.rune, "Lost Rune route " + row.id)
}

const families = [
  [
    "P0",
    "Sign-in and catalog",
    "provider-catalog oauth-callback reasoning-models model-selection-flow",
    "Switch accounts without losing a draft. Test discovery, generation failure and restoration of model and effort.",
  ],
  [
    "P0",
    "Settings and hosts",
    "settings settings-search settings-wsl multi-server mcp-workspace-toggle",
    "Use two different hosts. Reopen a deep link, change a setting and verify only the selected host changed.",
  ],
  [
    "P0",
    "Prompt and recovery",
    "composer new-session session-queue session-request-docks",
    "Attach mixed context, interrupt, edit the queue, restart and approve a child request.",
  ],
  [
    "P1",
    "Navigation",
    "home navigation tabs command-palette session-location-sync subagent-child-navigation whats-new",
    "Reopen a session from Home, navigate to a child and back, then restart with multiple tabs.",
  ],
  [
    "P1",
    "Agent operations",
    "agents desktop-browser",
    "Observe a run, handle a permission, disconnect a worker and inspect the resulting work.",
  ],
  [
    "P1",
    "Workbench",
    "review design-embedded-review side-panels session-header shell-panel-spacing patch-border patch-sticky-header btw-sidebar",
    "Use both toolbars in a small window. Review, edit, fork, split and reopen the same files.",
  ],
  [
    "P1",
    "Voice",
    "voice voice-cli",
    "Configure and switch the speech provider, then start, cancel and recover a recording.",
  ],
  [
    "P1",
    "Terminal",
    "desktop-persistent-terminal terminal-input terminal-toolbar",
    "Reconnect a terminal after navigation. Check paste, shortcuts, resize and process lifetime.",
  ],
  [
    "P2",
    "History and streaming",
    "background-read-failure markdown-cache session-notice-truncation session-panel-scrollbar session-summary session-timeline-accessibility session-timeline-locale-projection session-timeline-reducer-projection session-timeline-tool-projection timeline-cache timeline-geometry timeline-history timeline-stream",
    "Stream tools, suspend a long tab and reload earlier history with the same scroll anchor and accessible controls.",
  ],
] as const
const owner = new Map<string, (typeof families)[number]>()
for (const family of families)
  for (const area of family[2].split(" ")) {
    assert.ok(!owner.has(area) && spec.some((r) => r.area === area), area)
    owner.set(area, family)
  }

const reporting = "apps/desktop-rune/reporting-smoke.ts"
const accounts = "apps/desktop-rune/provider-smoke.ts"
const headless = "apps/desktop-gpui/src/tests_headless.rs"
const auth = "apps/desktop-gpui/src/provider_setup.rs"
function proof(file: string, marker: string, note: string) {
  const source = read(file)
  const index = source.indexOf(marker)
  assert.ok(index >= 0, "Missing evidence in " + file + " for " + marker)
  return { file, line: source.slice(0, index).split("\n").length, note }
}
const cli = proof(reporting, "settings-provider-cli", "Compact Settings opens CLI configuration. No live sign-in.")
const reportingRune = proof(reporting, 'run("reopen"', "Save, reload, flush and retry on a loopback relay.")
const reportingGpui = proof(
  "apps/desktop-gpui/src/reporting.rs",
  "fn settings_server_round_trip",
  "Real GPUI controls with a loopback relay.",
)
const accountRune = proof(accounts, "Rune must activate", "Synthetic accounts on a disposable daemon.")
const accountGpui = proof(auth, "fn cancelling_removal", "Cancel removal and switch accounts against a recorder.")
const method = proof(
  headless,
  "fn provider_buttons_send",
  "Selected provider method and CLI instance reach the recorder.",
)
const model = proof(headless, "fn model_search_reaches", "Search 348 models from a draft and an existing thread.")
const toolbar = proof(
  headless,
  "fn session_and_workbench_tools",
  "Thread and workbench controls at 920 × 640 and 1320 × 860.",
)
const rail = proof(headless, "fn session_menu_floats", "Width restoration, toggle and rail in four densities.")
const source = proof(
  headless,
  "fn home_survives_session_refresh",
  "Home remains selected across reload and navigation.",
)
const toolRune = proof(
  reporting,
  "settings-extensions-tab-tools",
  "Enable, probe and disable with custom timeout and command.",
)
const toolGpui = proof(
  "apps/desktop-gpui/src/reporting.rs",
  "host-rift-probe",
  "GPUI actions and contract against an isolated host.",
)
const checks = [
  { name: "Agent tools", rune: toolRune, gpui: toolGpui, next: acceptance["agent-tools"] },
  {
    name: "Providers → CLI agent setup",
    rune: cli,
    gpui: method,
    next: "Verify login cancellation and a real turn per official integration.",
  },
  {
    name: "Providers → Account activation",
    rune: accountRune,
    gpui: accountGpui,
    next: "Change the active account elsewhere during a check and verify that the old account is never used.",
  },
  {
    name: "Model search",
    rune: null,
    gpui: model,
    next: "Compare favorites, recents, keyboard selection and account-specific models across tabs.",
  },
  { name: "Usage reporting", rune: reportingRune, gpui: reportingGpui, next: acceptance.reporting },
  {
    name: "Session tools",
    rune: null,
    gpui: toolbar,
    next: "Open two expanded toolbars with pending approvals, then activate every control.",
  },
  {
    name: "Session menu",
    rune: null,
    gpui: rail,
    next: "Drag the edge, reopen the panel, then restore the window size.",
  },
  {
    name: "Home",
    rune: null,
    gpui: source,
    next: "Compare live and historical filters, session drill-down and background updates.",
  },
]
type Evidence = ReturnType<typeof proof>
type Review = { state: "Open" | "Route gap" | "Partial"; detail?: string; evidence?: Evidence }
const open: Review = { state: "Open" }
const partial = (evidence: Evidence): Review => ({ state: "Partial", evidence })
function review(entry: Entry): [Review, Review] {
  const gap = (id: string): Review =>
    routes.find((row) => row.id === id)?.rune
      ? open
      : { state: "Route gap", detail: "No dedicated " + id + " settings route. Check alternate entry points." }
  if (entry.area === "voice" && /settings|configuration|voice keys/.test(entry.title)) return [gap("voice"), open]
  if (entry.area === "settings") {
    if (entry.title.startsWith("agent tools ")) return [partial(toolRune), partial(toolGpui)]
    if (entry.title.startsWith("usage reporting settings")) return [partial(reportingRune), partial(reportingGpui)]
    if (entry.title.startsWith("provider authentication keeps"))
      return [open, partial(proof(auth, "fn provider_key_form_sends", "Visible answers and hidden defaults only."))]
  }
  if (entry.area === "session-header" && entry.title.startsWith("session toolbar")) return [open, partial(toolbar)]
  return [open, open]
}
const rows = spec
  .map((entry) => {
    const [priority, group, , check] = owner.get(entry.area)!
    const [rune, gpui] = review(entry)
    const { line, declaration } = entry.refs[tag]!
    return {
      priority,
      group,
      area: entry.area,
      file: entry.file,
      line,
      declaration,
      title: entry.title,
      check,
      rune,
      gpui,
    }
  })
  .sort(
    (a, b) =>
      a.priority.localeCompare(b.priority) ||
      a.group.localeCompare(b.group) ||
      a.area.localeCompare(b.area) ||
      a.line - b.line,
  )
const out = path.join(root, "target/desktop-review")
mkdirSync(out, { recursive: true })
writeFileSync(path.join(out, "audit.json"), JSON.stringify({ tag, commit, routes, checks, rows }, null, 2))
const esc = (s: string) =>
  s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;").replaceAll('"', "&quot;")
const evidence = (e?: Evidence | null) =>
  e
    ? '<a href="../../' +
      esc(e.file) +
      '">' +
      esc(e.file.split("/").pop()!) +
      ":" +
      e.line +
      "</a><small>" +
      esc(e.note) +
      "</small>"
    : "Open"
const options = (items: string[]) =>
  [...new Set(items)]
    .sort()
    .map((x) => "<option>" + esc(x) + "</option>")
    .join("")
const route = (id: string | null) => (id ? esc(id) : "<strong>Route gap</strong>")
const state = (r: Review) =>
  r.state === "Open"
    ? "Open"
    : "<strong>" + r.state + "</strong><small>" + (r.evidence ? evidence(r.evidence) : esc(r.detail!)) + "</small>"
writeFileSync(
  path.join(out, "index.html"),
  `<!doctype html><html lang="en"><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Redcode · Native parity</title><style>
:root{color-scheme:dark;--bg:#101115;--panel:#181b21;--muted:#b4bbc7;--line:#303440}
body{font:15px/1.5 "Segoe UI",system-ui,sans-serif;color:#eff1f5;background:var(--bg);margin:0 auto;max-width:1310px;padding:24px}
h1{font-size:30px;letter-spacing:-.6px;margin:16px 0 0}h2{font-size:19px}a{color:#9fcaff}strong{color:#ffc083}
nav,.bar{display:flex;align-items:center;flex-wrap:wrap;gap:12px}nav b{color:#ff5274}nav{margin-bottom:18px}
input,select,button{font:inherit;color:inherit;background:var(--panel);border:1px solid #4c5360;border-radius:7px;padding:7px;max-width:100%}
button,summary{cursor:pointer}input{flex:1 1 220px}summary{font-weight:600;font-size:17px;padding:13px}
details,article{background:var(--panel);border-radius:10px;border:1px solid var(--line);margin:12px 0}
section,article{overflow:auto}article{max-height:66vh}table{border-collapse:collapse;width:100%;min-width:690px;table-layout:fixed}
th,td{text-align:left;padding:11px 13px;vertical-align:top;overflow-wrap:anywhere;border-bottom:1px solid var(--line)}
th{position:sticky;top:0;background:#232730}th:nth-child(2){width:19%}th:nth-child(3){width:19%}
small,p{color:var(--muted)}small{display:block;font-size:13px;margin-top:4px}tr:hover{background:#1f242e}output{font-variant-numeric:tabular-nums}
</style><body><nav><b>Redcode</b> / Desktop · Electron ${tag} <a href="../electron-reference-945/index.html">Historical source</a> <a href="audit.json">JSON</a></nav>
<h1>Native desktop review</h1>
<p>${rows.length} test declarations across ${owner.size} areas. One declaration may cover multiple scenarios. Presence in the route table and a linked test do not establish full parity.</p>
<details open><summary>Settings · ${routes.length} reference pages · Rune ${routes.filter((r) => r.rune).length} · GPUI ${routes.filter((r) => r.gpui).length}</summary>
<section><table><thead><tr><th>Electron ID</th><th>Rune route</th><th>GPUI route</th><th>Acceptance check</th></tr></thead>
<tbody>${routes.map((r) => "<tr><td>" + esc(r.id) + "</td><td>" + route(r.rune) + "</td><td>" + route(r.gpui) + "</td><td>" + esc(r.check) + "</td></tr>").join("")}</tbody></table></section></details>
<details><summary>Native test references · ${checks.length} workflows</summary><section><table><thead><tr><th>Flow</th><th>Rune</th><th>GPUI</th><th>Next check</th></tr></thead>
<tbody>${checks.map((c) => "<tr><td>" + esc(c.name) + "</td><td>" + evidence(c.rune) + "</td><td>" + evidence(c.gpui) + "</td><td>" + esc(c.next!) + "</td></tr>").join("")}</tbody></table></section></details>
<h2>Behavior review</h2><p>Open means unassessed. Partial indicates related coverage only. A route gap identifies missing navigation, even when another entry point may exist. Priorities are suggested review order.</p>
<form class="bar"><input aria-label="Search" placeholder="Search titles, files and checks" type="search">
<select aria-label="Area"><option value="">All areas</option>${options(rows.map((r) => r.area))}</select>
<select aria-label="Priority"><option value="">All priorities</option>${options(rows.map((r) => r.priority))}</select>
<select aria-label="Rune"><option value="">Rune · any</option>${options(rows.map((r) => r.rune.state))}</select>
<select aria-label="GPUI"><option value="">GPUI · any</option>${options(rows.map((r) => r.gpui.state))}</select>
<button type="reset">Reset</button><output aria-live="polite"></output></form>
<article><table><thead><tr><th>Electron behavior</th><th>Rune</th><th>GPUI</th><th>Review focus</th></tr></thead><tbody>
${rows.map((r) => "<tr><td>" + esc(r.title) + "<small>" + r.priority + " · " + esc(r.area) + ' · <a href="https://github.com/reddb-io/redcode/blob/' + commit + "/" + encodeURI(r.file) + "#L" + r.line + '">' + esc(r.file.split("/").pop()!) + ":" + r.line + "</a></small></td><td>" + state(r.rune) + "</td><td>" + state(r.gpui) + "</td><td>" + esc(r.group) + "<small>" + esc(r.check) + "</small></td></tr>").join("")}
</tbody></table></article><script>
const form=document.querySelector("form"),fields=[...form.querySelectorAll("input,select")],list=[...document.querySelectorAll("article tbody tr")];
const filters=${JSON.stringify(rows.map((r) => [r.area, r.priority, r.rune.state, r.gpui.state])).replaceAll("<", "\\u003c")};
const index=list.map(tr=>tr.textContent.toLowerCase());
function render(){
 const [search,...values]=fields.map(field=>field.value), terms=search.toLowerCase().trim().split(/\\s+/);
 let total=0;
 list.forEach((tr,i)=>{tr.hidden=!terms.every(word=>index[i].includes(word))||values.some((value,j)=>value&&value!==filters[i][j]);if(!tr.hidden)total++});
 document.querySelector("output").textContent=total+" / "+list.length;document.querySelector("article").scrollTop=0
}
form.oninput=render;form.onsubmit=e=>e.preventDefault();form.onreset=()=>queueMicrotask(render);render()
</script></body></html>`,
)
console.log({
  declarations: rows.length,
  areas: owner.size,
  missingRuneRoutes: routes.filter((r) => !r.rune).map((r) => r.id),
  out,
})

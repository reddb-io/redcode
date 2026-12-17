// Read tagged Git blobs without checking out a different desktop over the working tree.
import { execFileSync } from "node:child_process"
import { createHash } from "node:crypto"
import { mkdirSync, writeFileSync } from "node:fs"
import path from "node:path"
import ts from "typescript"

const root = path.resolve(import.meta.dir, "../..")
const output = path.join(root, "target", "electron-reference-945")
mkdirSync(output, { recursive: true })
const refs = ["v0.92.16", "v0.93.0", "v0.94.0", "v0.94.3"]
function git(args: string[], input?: string) {
  return execFileSync("git", args, { cwd: root, input, maxBuffer: 64 * 1024 * 1024 })
}
type Entry = {
  title: string
  kind: string
  area: string
  file: string
  refs: Record<string, { line: number; hash: string; declaration: string }>
}
const entries = new Map<string, Entry>()
const visited = new Map<string, string>()
const bodies = new Map<string, string>()
const commits: Record<string, string> = {}
const totals: Record<string, Record<string, number>> = {}
const types = ["Desktop", "Packaged", "IPC", "Mobile", "Performance", "Browser"]
for (const ref of refs) {
  const commit = git(["rev-parse", ref + "^{commit}"])
    .toString()
    .trim()
  commits[ref] = commit
  const files = git(["ls-tree", "-r", commit, "packages/app/e2e", "packages/desktop/src/shared/ipc-rpc"])
    .toString()
    .trim()
    .split("\n")
    .map((line) => {
      const [info, file] = line.split("\t")
      return { file, hash: info.split(" ")[2] }
    })
    .filter((item) => item.file?.endsWith(".spec.ts") || item.file?.includes("/shared/ipc-rpc/"))
  if (!files.some((f) => f.file.endsWith("/navigation.spec.ts"))) throw Error("Incomplete snapshot " + ref)
  const needed = files.filter((f) => !visited.has(f.hash))
  if (needed.length) {
    const packed = git(["cat-file", "--batch"], needed.map((f) => f.hash + "\n").join(""))
    let offset = 0
    for (const file of needed) {
      const end = packed.indexOf(10, offset)
      const [hash, type, length] = packed.toString("utf8", offset, end).split(" ")
      if (hash !== file.hash || type !== "blob") throw Error("Missing " + file.file)
      offset = end + 1
      visited.set(hash, packed.toString("utf8", offset, offset + Number(length)))
      offset += Number(length) + 1
    }
  }
  const counts = Object.fromEntries(types.map((k) => [k, 0]))
  for (const { file, hash } of files) {
    const code = visited.get(hash)!
    const source = ts.createSourceFile(file, code, ts.ScriptTarget.Latest, true)
    const area = path.basename(file).replace(/(\.spec)?\.ts$/, "")
    const kind = file.includes("/shared/ipc-rpc/")
      ? "IPC"
      : file.includes("/performance/")
        ? "Performance"
        : file.includes("/service-worker/")
          ? "Browser"
          : area.startsWith("mobile-")
            ? "Mobile"
            : file.includes("/packaged/")
              ? "Packaged"
              : "Desktop"
    const duplicates = new Map<string, number>()
    function walk(node: ts.Node) {
      if (ts.isCallExpression(node)) {
        const name = node.expression.getText(source)
        const first = node.arguments[0]
        const definition =
          kind === "IPC"
            ? name === "Rpc.make"
            : /^test(?:\.(?:skip|fixme|only|fail))?$/.test(name) &&
              node.arguments.length > 1 &&
              node.arguments.some((a) => ts.isArrowFunction(a) || ts.isFunctionExpression(a))
        if (definition && first) {
          const title = ts.isStringLiteralLike(first) ? first.text : first.getText(source)
          const line = source.getLineAndCharacterOfPosition(node.getStart(source)).line + 1
          const number = duplicates.get(title) ?? 0
          duplicates.set(title, number + 1)
          const key = [file, title, number].join("\0")
          const entry = entries.get(key) ?? { area, file, kind, title, refs: {} as Entry["refs"] }
          const body = node.getText(source)
          const declaration = createHash("sha256").update(body).digest("hex")
          bodies.set(declaration, body)
          entry.refs[ref] = { line, hash, declaration }
          entries.set(key, entry)
          counts[kind]++
        }
      }
      ts.forEachChild(node, walk)
    }
    walk(source)
  }
  totals[ref] = counts
  console.log(ref, commit.slice(0, 9), counts)
}
const rows = Array.from(entries.values()).sort((a, b) => a.file.localeCompare(b.file))
const latest = refs.at(-1)!
const summary = Object.fromEntries(types.map((kind) => [kind, rows.filter((r) => r.kind === kind).length]))
console.log(
  "Union",
  summary,
  "Older declarations absent under the same title and path",
  rows.filter((r) => !r.refs[latest]).length,
)
writeFileSync(path.join(output, "inventory.json"), JSON.stringify({ refs, commits, totals, summary, rows }, null, 2))

const escape = (s: string) =>
  s.replaceAll("&", "&amp;").replaceAll("<", "&lt;").replaceAll(">", "&gt;").replaceAll('"', "&quot;")
const areas = Array.from(new Set(rows.map((r) => r.area))).sort()
const body = rows
  .map((r) => {
    const where = refs
      .map((ref) => {
        const item = r.refs[ref]
        if (!item) return '<td class="none">—</td>'
        const url = "https://github.com/reddb-io/redcode/blob/" + commits[ref] + "/" + r.file + "#L" + item.line
        return (
          '<td><a href="' +
          escape(url) +
          '" target="_blank" rel="noreferrer" title="' +
          escape(r.file) +
          '">L' +
          item.line +
          "</a></td>"
        )
      })
      .join("")
    const versions = new Map<string, string[]>()
    for (const [ref, item] of Object.entries(r.refs)) {
      const tags = versions.get(item.declaration) ?? []
      tags.push(ref)
      versions.set(item.declaration, tags)
    }
    const changed = !r.refs[latest]
      ? "Earlier only"
      : !r.refs[refs[0]]
        ? "Added"
        : versions.size > 1
          ? "Modified"
          : "Unchanged"
    const source = [...versions]
      .reverse()
      .map(([id, tags]) => "<small>" + escape(tags.join(" · ")) + "</small><pre>" + escape(bodies.get(id)!) + "</pre>")
      .join("")
    return (
      '<tr data-kind="' +
      r.kind +
      '" data-area="' +
      escape(r.area) +
      '" data-change="' +
      changed +
      '"><td><span>' +
      r.kind +
      "</span>" +
      escape(r.area) +
      "</td><td><details><summary>" +
      escape(r.title) +
      "</summary><small>" +
      escape(r.file) +
      "</small>" +
      source +
      "</details></td>" +
      where +
      "</tr>"
    )
  })
  .join("")
const options = (list: string[]) => list.map((s) => "<option>" + escape(s) + "</option>").join("")
writeFileSync(
  path.join(output, "index.html"),
  `<!doctype html>
<html lang="en"><head><meta charset="utf-8"><meta name="viewport" content="width=device-width,initial-scale=1">
<title>Redcode · Desktop regression inventory</title>
<style>
:root{color-scheme:dark;--line:#31343b;--ink:#edf1f6;--muted:#adb5c4}
*{box-sizing:border-box}body{margin:0;background:#101114;color:var(--ink);font:14px/1.5 system-ui,sans-serif}
main{max-width:1410px;margin:auto;padding:32px clamp(16px,4vw,64px)}header{display:flex;align-items:center;gap:12px;font-weight:650}
b{background:#fa2347;color:white;border-radius:5px;padding:3px 8px}header small{margin-left:auto;font-size:13px;color:var(--muted)}h1{font-size:clamp(25px,3.4vw,40px);margin:30px 0 0;letter-spacing:-.04em}
p{max-width:85ch;color:var(--muted);margin:8px 0 24px}section{display:flex;flex-wrap:wrap;gap:6px;align-items:center;padding:14px 0;border-top:1px solid var(--line)}
select,button,input{font:inherit;background:#1e2127;color:inherit;border:1px solid #40444e;border-radius:7px;min-height:38px;padding:6px 10px}input{flex:1;min-width:180px}button{cursor:pointer}
output{font-variant-numeric:tabular-nums;color:var(--muted);padding-left:6px}
article{max-height:68vh;overflow:auto;border:1px solid var(--line);border-radius:9px}
table{width:100%;text-align:left;border-collapse:separate;border-spacing:0}
th{position:sticky;top:0;color:#dce3f0;background:#20232b;font-weight:550;white-space:nowrap}
td,th{padding:12px;border-bottom:1px solid var(--line)}td{vertical-align:middle}td:first-child{width:18%;overflow-wrap:anywhere;color:#cdd4df}
td:nth-child(2){min-width:240px}tr:hover td{background:#1a1c23}summary{cursor:pointer}summary:hover{color:#8fc9ff}
details small{display:block;color:var(--muted);margin:9px 0 0;overflow-wrap:anywhere}
pre{white-space:pre-wrap;overflow-wrap:anywhere;max-width:min(700px,60vw);background:#101114;max-height:360px;overflow:auto;margin:5px 0;padding:10px;font:12px/1.5 ui-monospace,monospace}
span{display:block;color:var(--muted);font-size:11px;text-transform:uppercase;letter-spacing:.08em}td a{display:inline-block;min-width:44px;color:#8fc9ff;font:13px ui-monospace,monospace;text-decoration:none}td a:hover{text-decoration:underline}.none{color:#808899}
</style></head><body><main><header><b>R</b>Redcode <small>Desktop / Historical reference</small></header>
<h1>Electron regression inventory</h1>
<p>Search behavior, controls and API calls across four releases. Expand a title to read the historical code offline. Line numbers open the tagged files on GitHub. Native coverage needs independent verification.</p>
<section><input id="q" type="search" placeholder="Search by action or screen" aria-label="Search by action or screen">
<select id="kind" aria-label="Type"><option value="">All surfaces</option>${options(types)}</select>
<select id="area" aria-label="Area"><option value="">All areas</option>${options(areas)}</select>
<select id="change" aria-label="History"><option value="">All history</option>${options(["Added", "Earlier only", "Modified", "Unchanged"])}</select>
<button id="clear">Reset</button><output aria-live="polite"></output></section>
<article><table><thead><tr><th>Area</th><th>Historical behavior or RPC</th>${refs.map((v) => "<th>" + v.slice(1) + "</th>").join("")}</tr></thead><tbody>${body}</tbody></table></article>
<p>Added and earlier-only entries compare the first and last releases by title and file. Modified means the declaration text changed, including formatting. A dash marks an absent entry. A loop contributes one declaration, even if it produces many cases.</p>
</main><script>
const fields=[...document.querySelectorAll('input,select')],rows=[...document.querySelectorAll('tbody tr')]
const index=rows.map(r=>r.textContent.toLowerCase())
function render(){
 const words=fields[0].value.toLowerCase().trim().split(/\\s+/)
 let total=0
 rows.forEach((tr,i)=>{
  tr.hidden=!words.every(w=>index[i].includes(w))||fields.slice(1).some(f=>f.value&&tr.dataset[f.id]!==f.value)
  if(!tr.hidden)total++
 })
 document.querySelector('output').textContent=total+' / '+rows.length
 document.querySelector('article').scrollTop=0
}
fields.forEach(f=>f.addEventListener('input',render))
document.querySelector('button').onclick=()=>{fields.forEach(f=>f.value='');render();fields[0].focus()}
render()
</script></body></html>`,
)

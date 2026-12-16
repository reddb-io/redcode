import { join, resolve } from "node:path"
import { pathToFileURL } from "node:url"

const app = resolve(import.meta.dir, "../../packages/app")
const kit = resolve(import.meta.dir, "../../packages/design-system")
const output = process.argv[2]
if (!output) throw Error("Missing output HTML path")
const result = await Bun.build({
  entrypoints: [join(import.meta.dir, "toolbar.tsx")],
  target: "browser",
  format: "iife",
  minify: true,
  define: { "process.env.NODE_ENV": JSON.stringify("production") },
  plugins: [
    {
      name: "workspace-react",
      setup(build) {
        build.onResolve({ filter: /^(react(-dom)?|@reddb-io\/design-system)(\/.*)?$/ }, ({ path }) => ({
          path: Bun.resolveSync(path, app),
        }))
      },
    },
  ],
})
if (!result.success) throw new AggregateError(result.logs, "Building preview toolbar")
const { compile } = await import(pathToFileURL(Bun.resolveSync("tailwindcss", app)).href)
// Keep this view offline. The native host supplies the system font.
const layers = await Bun.file(join(kit, "styles/application.css")).text()
const sheets = Array.from(layers.matchAll(/@import "([^"]+)";/g), ([, path]) => path)
  .filter((path) => !path.endsWith("/fonts.css"))
  .map((path) => join(kit, "styles", path))
const inputs = ["theme", "preflight"].map((name) => Bun.resolveSync(`tailwindcss/${name}.css`, app)).concat(sheets)
const styles = await Promise.all(inputs.map((file) => Bun.file(file).text()))
const tailwind = await compile(styles.join("\n") + "\n@tailwind utilities;")
const classes = await Bun.file(join(kit, "styles/candidates.txt")).text()
const css = tailwind.build(classes.split(/\s+/))
const js = await result.outputs[0].text()
await Bun.write(
  output,
  `<!doctype html><html lang="en" data-theme="application" data-density="compact" data-color-scheme="dark">
<meta charset="utf-8"><meta http-equiv="Content-Security-Policy" content="default-src 'none'; script-src 'unsafe-inline'; style-src 'unsafe-inline'; img-src data:; form-action 'none'; base-uri 'none'">
<style>${css}
body{background:var(--reddb-color-background);color:var(--reddb-color-foreground);font:14px 'Segoe UI',sans-serif}
main{padding:9px 14px}form,.actions{display:flex;gap:var(--reddb-spatial-gap-md);align-items:center}
form input{min-width:0;flex:1}button{cursor:pointer}section textarea{height:74px;resize:none;margin:8px 0}
.status{color:var(--reddb-color-ink-muted);font-size:12px;margin-top:6px;overflow:hidden;white-space:nowrap;text-overflow:ellipsis}
.actions{justify-content:flex-end;flex-wrap:wrap}
.quotes{max-height:120px;overflow:auto;display:grid;grid-template-columns:minmax(0,1fr);gap:var(--reddb-spatial-gap-sm);margin-top:var(--reddb-spatial-gap-sm)}
.quotes>[data-prose]{white-space:nowrap;overflow:hidden;text-overflow:ellipsis}
.quotes [data-prose],.quotes blockquote{min-width:0;overflow-wrap:anywhere}
.quote{display:flex;gap:var(--reddb-spatial-gap-sm);align-items:flex-start}
.quote>[data-prose]{flex:1}
.quote blockquote{white-space:pre-wrap}
main>[role=alert]{margin-block:var(--reddb-spatial-gap-sm)}
@media(max-width:440px){
  main{padding-inline:var(--reddb-spatial-inset-md)}
  form{flex-wrap:wrap}
  form input{order:2;flex:1 1 100%}
  form>button[type=button]{display:none}
  form>button[type=submit]{margin-left:auto}
  .actions{gap:var(--reddb-spatial-gap-sm)}
}
</style><body><div id="preview"></div><script type="module">${js.replaceAll(/<\/script/gi, "<\\/script")}</script></body></html>`,
)

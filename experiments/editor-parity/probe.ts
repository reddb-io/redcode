import { mkdir, mkdtemp, rm } from "node:fs/promises"
import { tmpdir } from "node:os"
import { basename, dirname, join, resolve } from "node:path"
import { createRequire } from "node:module"

const root = import.meta.dir
const requireDesktop = createRequire(join(root, "../../packages/desktop/package.json"))
const electron = requireDesktop("electron") as string
const outdir = join(root, ".out")
await mkdir(outdir, { recursive: true })
const build = await Bun.build({
  entrypoints: [join(root, "view.ts")],
  target: "browser",
  outdir,
  minify: true,
})
if (!build.success) throw new AggregateError(build.logs)
console.log("Lab renderer bytes (minified, uncompressed):", build.outputs[0].size)
const temp = resolve(tmpdir())
const prefix = "redcode-editor-probe-"
const home = await mkdtemp(join(temp, prefix))
try {
  const env = { ...process.env }
  delete env.ELECTRON_RUN_AS_NODE
  const child = Bun.spawn([electron, "--user-data-dir=" + home, join(root, "main.cjs")], {
    env,
    cwd: root,
    stdout: "inherit",
    stderr: "inherit",
  })
  process.exitCode = await child.exited
} finally {
  if (dirname(home) !== temp || !basename(home).startsWith(prefix)) throw new Error("Unexpected probe directory")
  await rm(home, { recursive: true, force: true, maxRetries: 5 })
}

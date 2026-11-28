import fs from "fs/promises"
import path from "path"
import { tmpdir } from "../test/fixture/tmpdir"
import { isolatedEnvironment } from "../test/fixture/isolated-env"

await using directory = await tmpdir("oc-")
const home = directory.path
const temporary = path.join(home, "tmp")
await fs.mkdir(temporary)

const environment = isolatedEnvironment(home, temporary)

const child = Bun.spawn({
  // Running inside the source checkout discovers the developer's ancestor project
  // configuration even when HOME/XDG are isolated. Keep discovery inside our fixture.
  cmd: [
    process.execPath,
    "test",
    "--preload",
    path.resolve("test/preload.ts"),
    "--only-failures",
    ...(process.argv.length > 2 ? process.argv.slice(2) : ["./test"]).map((arg) =>
      arg === "test" || arg.startsWith("test/") || arg.startsWith("./test") ? path.resolve(arg) : arg,
    ),
  ],
  cwd: home,
  env: environment,
  stdin: "inherit",
  stdout: "inherit",
  stderr: "inherit",
})
const interrupt = () => child.kill("SIGINT")
const terminate = () => child.kill("SIGTERM")
process.once("SIGINT", interrupt)
process.once("SIGTERM", terminate)
const result = await child.exited
process.off("SIGINT", interrupt)
process.off("SIGTERM", terminate)

// LCOV paths are relative to the isolated child cwd, which is removed on exit.
// Keep reports usable by coverage collectors running from the package directory.
const args = process.argv.slice(2)
const coverageIndex = args.indexOf("--coverage-dir")
const coverage =
  args.find((arg) => arg.startsWith("--coverage-dir="))?.slice("--coverage-dir=".length) ??
  (coverageIndex >= 0 ? args[coverageIndex + 1] : undefined)
if (args.includes("--coverage")) {
  const report = Bun.file(path.join(coverage ? path.resolve(home, coverage) : path.join(home, "coverage"), "lcov.info"))
  if (await report.exists())
    await Bun.write(
      report,
      (await report.text()).replace(/^SF:(.+)$/gm, (_, source: string) => `SF:${path.resolve(home, source.trim())}`),
    )
}

process.exitCode = result

#!/usr/bin/env bun

import { $ } from "bun"
import { chmod, mkdir, rm } from "fs/promises"
import path from "path"
import { Script } from "@opencode/script"
import { createSolidTransformPlugin } from "@opentui/solid/bun-plugin"
import type { BunPlugin } from "bun"
import pkg from "../package.json"
import { buildAppArchive } from "./app-assets"
import { verifyArtifact, verifySimulationGraph } from "./verify-artifact"
import { resolveOpencodePty } from "./opencode-pty"
import { stagePathSearch } from "./path-search-package"

const dir = path.resolve(import.meta.dirname, "..")
const redcode = process.env.REDCODE_BUILD === "1"
const binary = redcode ? "redcode" : "opencode"
const outdir = path.resolve(
  dir,
  process.argv.find((arg) => arg.startsWith("--outdir="))?.slice("--outdir=".length) ?? "dist",
)
if (outdir === dir) throw new Error("--outdir must not be the package directory")
process.chdir(dir)

await rm(outdir, { recursive: true, force: true })

const singleFlag = process.argv.includes("--single")
const baselineFlag = process.argv.includes("--baseline")
const requestedTarget = process.argv.find((arg) => arg.startsWith("--target="))?.slice("--target=".length)
const skipInstall = process.argv.includes("--skip-install")
const skipWebUi = process.argv.includes("--skip-web-ui") && process.env.REDCODE_PACKAGED_TEST !== "browser-profile"
// Console is a separate portable UI; regenerate it from the shared DS for every binary.
await $`bun run build:console`.cwd(path.resolve(dir, "../server"))
const solidPlugin = createSolidTransformPlugin()
const releaseAssets = new Map<string, Promise<Map<string, string>>>()
const sidecarDir = process.env.REDCODE_RPC_SIDECAR_DIR
if (redcode && Script.release && !sidecarDir)
  throw new Error("REDCODE_RPC_SIDECAR_DIR is required for a Redcode release build")

const allTargets: {
  os: string
  arch: "arm64" | "x64"
  abi?: "musl"
  avx2?: false
}[] = [
  { os: "linux", arch: "arm64" },
  { os: "linux", arch: "x64" },
  { os: "linux", arch: "x64", avx2: false },
  { os: "linux", arch: "arm64", abi: "musl" },
  { os: "linux", arch: "x64", abi: "musl" },
  { os: "linux", arch: "x64", abi: "musl", avx2: false },
  { os: "darwin", arch: "arm64" },
  { os: "darwin", arch: "x64" },
  { os: "darwin", arch: "x64", avx2: false },
  { os: "win32", arch: "arm64" },
  { os: "win32", arch: "x64" },
  { os: "win32", arch: "x64", avx2: false },
]

const candidates =
  requestedTarget !== undefined
    ? allTargets.filter((item) => targetName(item) === requestedTarget)
    : singleFlag
      ? allTargets.filter((item) => {
          if (item.os !== process.platform || item.arch !== process.arch) return false
          if (item.avx2 === false) return baselineFlag
          return item.abi === undefined
        })
      : allTargets
const targets = candidates.filter((item) => {
  const os = item.os === "win32" ? "WINDOWS" : item.os === "darwin" ? "MACOS" : "LINUX"
  return process.env[`ENABLE_${os}_${item.arch.toUpperCase()}`] !== "false"
})
if (!targets.length) throw new Error(`No enabled build targets: ${requestedTarget ?? "all"}`)

if (!skipInstall)
  await $`bun install --os="*" --cpu="*" @opentui/core@${pkg.dependencies["@opentui/core"]} @opencode-ai/pty@${pkg.dependencies["@opencode-ai/pty"]}`
const appArchive = await buildAppArchive(Script.channel, { skipBuild: skipWebUi })
const rasterWorker = await Bun.build({
  entrypoints: ["../core/src/design/raster-worker.ts"],
  target: "bun",
  format: "esm",
  minify: true,
})
if (!rasterWorker.success) throw new AggregateError(rasterWorker.logs, "Unable to bundle the Design raster worker")
const rasterWorkerPath = "design-raster-worker.js"
const photonWorkerPath = "photon-worker.js"
const rasterWorkerSource = await rasterWorker.outputs[0].text()
// Large content ships as embedded files rather than string literals: bytecode keeps a second copy of every
// literal, so a string costs the executable twice its size.
const embeddedDir = path.join(outdir, ".embedded")
const appFiles = await Promise.all(
  Object.entries(JSON.parse(appArchive) as Record<string, string>).map(async ([key, body], index) => {
    const file = path.join(embeddedDir, "app", `${index}.br`)
    await Bun.write(file, Buffer.from(body, "base64"))
    return [key, file] as const
  }),
)
const appAssetsPlugin: BunPlugin = {
  name: "opencode-app-assets",
  setup(build) {
    build.onResolve({ filter: /^virtual:opencode-app-assets$/ }, () => ({
      path: "opencode-app-assets",
      namespace: "opencode",
    }))
    build.onLoad({ filter: /^opencode-app-assets$/, namespace: "opencode" }, () => ({
      loader: "js",
      contents: [
        'import { readFileSync } from "node:fs"',
        ...appFiles.map(([, file], index) => `import a${index} from ${JSON.stringify(file)} with { type: "file" }`),
        `export default {${appFiles.map(([key], index) => `${JSON.stringify(key)}: () => readFileSync(a${index})`).join(",")}}`,
      ].join("\n"),
    }))
  },
}
// Stage the large text assets before Bun starts resolving imports. Writing them from
// concurrent onLoad callbacks lets the resolver see the directory before all files exist.
const largeTextFiles = new Map<string, string>()
for (const directory of ["../core/src/models-dev", "../core/src/design/vendor/legacy"]) {
  const cwd = path.resolve(dir, directory)
  for (const name of new Bun.Glob("*.txt").scanSync({ cwd, absolute: true })) {
    const sourcePath = path.normalize(name)
    const source = Bun.file(sourcePath)
    if (source.size < 256 * 1024) continue
    const file = path.join(embeddedDir, "text", `${largeTextFiles.size}.bin`)
    await Bun.write(file, source)
    largeTextFiles.set(sourcePath, file)
  }
}
const largeTextPlugin: BunPlugin = {
  name: "opencode-large-text",
  setup(build) {
    build.onLoad({ filter: /\.txt$/ }, async (args) => {
      const file = largeTextFiles.get(path.normalize(args.path))
      if (!file) return { loader: "text", contents: await Bun.file(args.path).text() }
      return {
        loader: "js",
        contents: `import { readFileSync } from "node:fs"
import file from ${JSON.stringify(file)} with { type: "file" }
export default readFileSync(file, "utf8")`,
      }
    })
  },
}

for (const item of targets) {
  const opencodePty = await resolveOpencodePty({
    platform: item.os,
    arch: item.arch,
    ...(item.os === "linux" ? { libc: item.abi ?? "glibc" } : {}),
  })
  const opencodePtyPlugin: BunPlugin = {
    name: "opencode-pty-binary",
    setup(build) {
      build.onLoad({ filter: /persistent-pty[/\\]pty-binding\.ts$/ }, () => ({
        loader: "js",
        contents: opencodePty
          ? `import file from ${JSON.stringify(opencodePty.source)} with { type: "file" }
export default { path: file, version: ${JSON.stringify(opencodePty.version)}, sha256: ${JSON.stringify(opencodePty.sha256)} }`
          : "export default undefined",
      }))
    },
  }
  const simulationInputs = new Set<string>()
  const simulationGraphPlugin: BunPlugin = {
    name: "opencode-simulation-graph",
    setup(build) {
      build.onLoad(
        { filter: /packages[/\\]simulation[/\\]src[/\\](frontend[/\\](simulation|server)|control-server)\.ts$/ },
        (args) => void simulationInputs.add(args.path),
      )
    },
  }
  const parcelWatcherPackage = `@parcel/watcher-${item.os}-${item.arch}${item.os === "linux" ? `-${item.abi ?? "glibc"}` : ""}`
  const parcelWatcherPlugin: BunPlugin = {
    name: "parcel-watcher-binding",
    setup(build) {
      build.onLoad({ filter: /filesystem[/\\]watcher-binding\.ts$/ }, () => ({
        contents: `export default () => require(${JSON.stringify(parcelWatcherPackage)})`,
        loader: "js",
      }))
    },
  }
  const target = targetName(item)
  const name = redcode ? target : target.replace(binary, "cli")
  const executablePath = await compileExecutable(item)
  console.log(`building ${name}`)
  const result = await Bun.build({
    entrypoints: [redcode ? "./src/redcode.ts" : "./src/index.ts", rasterWorkerPath, photonWorkerPath],
    files: {
      [rasterWorkerPath]: rasterWorkerSource,
      // A root entry keeps the worker beside the shared chunks that resolve its URL.
      [photonWorkerPath]: 'import "../core/src/image/photon-worker.ts"',
    },
    tsconfig: "./tsconfig.json",
    plugins: [
      appAssetsPlugin,
      largeTextPlugin,
      solidPlugin,
      parcelWatcherPlugin,
      opencodePtyPlugin,
      simulationGraphPlugin,
    ],
    external: ["node-gyp"],
    format: "esm",
    minify: true,
    bytecode: true,
    sourcemap: Script.channel === "dev" || Script.channel === "local" ? "inline" : "none",
    splitting: true,
    compile: {
      autoloadBunfig: false,
      autoloadDotenv: false,
      autoloadTsconfig: true,
      autoloadPackageJson: true,
      target: target.replace(binary, "bun") as Bun.Build.CompileTarget,
      ...(executablePath ? { executablePath } : {}),
      outfile: path.join(outdir, name, "bin", binary),
      execArgv: [
        "--smol",
        `--user-agent=${binary}/${Script.channel}/${Script.version}/cli`,
        "--use-system-ca",
        "--no-warnings",
        "--",
      ],
      windows: {},
    },
    define: {
      REDCODE_DESIGN_RUNTIME: "true",
      REDCODE_DESIGN_PROCESS_HOST: redcode ? "true" : "false",
      REDCODE_DESIGN_EMBEDDED: redcode ? "true" : "false",
      REDCODE_DESIGN_APP_VERSION: redcode ? JSON.stringify(Script.version) : "undefined",
      REDCODE_TARGET: redcode ? JSON.stringify(targetName(item).slice(`${binary}-`.length)) : "undefined",
      REDCODE_DESIGN_WORKER_PATH: JSON.stringify(
        `${item.os === "win32" ? "B:/~BUN/root/" : "/$bunfs/root/"}${rasterWorkerPath}`,
      ),
      OPENCODE_VERSION: `'${Script.version}'`,
      OPENCODE_CLI_NAME: JSON.stringify(binary),
      OPENCODE_CHANNEL: `'${Script.channel}'`,
      OPENCODE_ARTIFACT: JSON.stringify(redcode ? "redcode" : "cli"),
      OPENCODE_LIBC: item.os === "linux" ? `'${item.abi ?? "glibc"}'` : "undefined",
      // FFF_LIBC selects the fff native lib variant: "musl" or "gnu".
      FFF_LIBC: item.os === "linux" ? `'${item.abi ?? "gnu"}'` : "undefined",
      ...(item.os === "linux" ? { "process.env.OPENTUI_LIBC": JSON.stringify(item.abi ?? "glibc") } : {}),
    },
  })

  if (!result.success) {
    for (const log of result.logs) console.error(log)
    process.exit(1)
  }
  verifySimulationGraph(simulationInputs)

  await Bun.write(
    path.join(outdir, name, "package.json"),
    JSON.stringify(
      {
        name: redcode ? `@reddb-io/${name}` : `@opencode/${name}`,
        version: Script.version,
        license: "MIT",
        repository: {
          type: "git",
          url: redcode
            ? "git+https://github.com/reddb-io/redcode.git"
            : "git+https://github.com/anomalyco/opencode.git",
        },
        os: [item.os],
        cpu: [item.arch],
        ...(redcode && item.os === "linux" ? { libc: [item.abi ?? "glibc"] } : {}),
      },
      null,
      2,
    ),
  )
  if (redcode) {
    await Bun.write(path.join(outdir, name, "LICENSE"), Bun.file(path.join(dir, "../../LICENSE")))
    await Bun.write(path.join(outdir, name, "NOTICE"), Bun.file(path.join(dir, "../../NOTICE")))
  }
  if (sidecarDir) {
    const sidecarName =
      ["redcode-rpc-sidecar", item.os === "win32" ? "windows" : item.os, item.arch, item.abi]
        .filter(Boolean)
        .join("-") + (item.os === "win32" ? ".exe" : "")
    const source = path.join(sidecarDir, sidecarName)
    if (!(await Bun.file(source).exists())) throw new Error(`Missing staged RPC sidecar: ${source}`)
    const destination = path.join(outdir, name, "bin", `redcode-rpc-sidecar${item.os === "win32" ? ".exe" : ""}`)
    await Bun.write(destination, Bun.file(source))
    if (item.os !== "win32") await chmod(destination, 0o755)
  }
  const pathSearchDir = process.env.REDCODE_PATH_SEARCH_PACKAGE_DIR
  if (redcode && pathSearchDir)
    await stagePathSearch(pathSearchDir, targetName(item).slice(`${binary}-`.length), path.join(outdir, name, "bin"))
  await verifyArtifact(path.join(outdir, name))
}
await rm(embeddedDir, { recursive: true, force: true })

async function compileExecutable(item: (typeof allTargets)[number]) {
  const release = process.env.BUN_COMPILE_RELEASE
  if (!release) return

  const platform = item.os === "win32" ? "windows" : item.os
  const name = [
    "bun",
    platform,
    item.arch === "arm64" ? "aarch64" : item.arch,
    item.abi,
    item.avx2 === false ? "baseline" : undefined,
  ]
    .filter(Boolean)
    .join("-")
  const cache = path.join(outdir, ".bun", release)
  const executable = path.join(cache, name, item.os === "win32" ? "bun.exe" : "bun")
  if (await Bun.file(executable).exists()) return executable

  await mkdir(cache, { recursive: true })
  const archive = path.join(cache, `${name}.zip`)
  const assets = await compileReleaseAssets(release)
  const url = assets.get(`${name}.zip`)
  if (!url) throw new Error(`Bun release ${release} does not include ${name}.zip`)
  const token = process.env.GH_TOKEN ?? process.env.GITHUB_TOKEN
  const response = await fetch(url, {
    headers: { Accept: "application/octet-stream", ...(token ? { Authorization: `Bearer ${token}` } : {}) },
  })
  if (!response.ok) throw new Error(`Failed to download ${name} from Bun release ${release}: ${response.status}`)
  // Stream to disk instead of `Bun.write(archive, response)`: passing the Response object
  // hangs forever if it gets GC'd mid-download (https://github.com/oven-sh/bun/issues/40278).
  const sink = Bun.file(archive).writer()
  for await (const chunk of response.body!) await sink.write(chunk)
  await sink.end()
  await $`unzip -oq ${archive} -d ${cache}`
  await rm(archive)
  return executable
}

function compileReleaseAssets(release: string) {
  const existing = releaseAssets.get(release)
  if (existing) return existing
  const token = process.env.GH_TOKEN ?? process.env.GITHUB_TOKEN
  const pending = fetch(`https://api.github.com/repos/oven-sh/bun/releases/tags/${release}`, {
    headers: { Accept: "application/vnd.github+json", ...(token ? { Authorization: `Bearer ${token}` } : {}) },
  })
    .then(async (response) => {
      if (!response.ok) throw new Error(`Failed to resolve Bun release ${release}: ${response.status}`)
      const data: unknown = await response.json()
      if (typeof data !== "object" || data === null || !("assets" in data) || !Array.isArray(data.assets)) {
        throw new Error(`Bun release ${release} returned invalid metadata`)
      }
      return new Map(
        data.assets
          .filter(
            (asset): asset is { name: string; url: string } =>
              typeof asset === "object" &&
              asset !== null &&
              "name" in asset &&
              typeof asset.name === "string" &&
              "url" in asset &&
              typeof asset.url === "string",
          )
          .map((asset) => [asset.name, asset.url]),
      )
    })
    .catch((error) => {
      releaseAssets.delete(release)
      throw error
    })
  releaseAssets.set(release, pending)
  return pending
}

function targetName(item: (typeof allTargets)[number]) {
  return [
    binary,
    item.os === "win32" ? "windows" : item.os,
    item.arch,
    item.avx2 === false ? "baseline" : undefined,
    item.abi,
  ]
    .filter(Boolean)
    .join("-")
}

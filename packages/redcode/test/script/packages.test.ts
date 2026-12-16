import { expect, test } from "bun:test"
import { $ } from "bun"
import { BlobReader, TextWriter, ZipReader } from "@zip.js/zip.js"
import os from "node:os"
import path from "node:path"
import { mkdtemp, readdir, rm, utimes } from "node:fs/promises"
import { t } from "tar"
import { RedcodePackages } from "../../script/packages"

const version = "9.8.7"
const targets = [
  { target: "linux-x64", os: "linux", cpu: "x64", desktop: "linux-x64" },
  { target: "linux-x64-baseline", os: "linux", cpu: "x64", desktop: "linux-x64" },
  { target: "linux-x64-baseline-musl", os: "linux", cpu: "x64", desktop: undefined },
  { target: "linux-arm64-musl", os: "linux", cpu: "arm64", desktop: undefined },
  { target: "darwin-arm64", os: "darwin", cpu: "arm64", desktop: "darwin-arm64" },
  { target: "windows-arm64", os: "win32", cpu: "arm64", desktop: "windows-arm64" },
  { target: "linux-arm64", os: "linux", cpu: "arm64", desktop: "linux-arm64" },
  { target: "darwin-x64", os: "darwin", cpu: "x64", desktop: "darwin-x64" },
  { target: "windows-x64", os: "win32", cpu: "x64", desktop: "windows-x64" },
]
const desktops = [...new Set(targets.flatMap((item) => (item.desktop ? [item.desktop] : [])))]
function desktopFiles(target: string) {
  const windows = target.startsWith("windows-")
  const ext = windows ? ".exe" : ""
  return [
    "native/" + target + "/redcode-desktop" + ext,
    "rune/" + target + "/redcode-rune" + ext,
    "rune/" + target + "/redcode-rune-LICENSE",
    "rune/" + target + "/redcode-rune-THIRD_PARTY_NOTICES.md",
    ...(windows ? ["native/" + target + "/redcode-setup.exe", "native/" + target + "/redcode-preview.exe"] : []),
  ]
}

/**
 * A dist/ as `bun run build` leaves it, beside the whiteboard archive and the unpacked
 * desktop apps CI normalizes.
 */
async function fixture() {
  const root = await mkdtemp(path.join(os.tmpdir(), "redcode packages-"))
  const dist = path.join(root, "dist")
  const design = path.join(root, "design")
  const desktop = path.join(root, "desktop")
  await Promise.all(
    targets.map(async (item) => {
      const extension = item.target.startsWith("windows-") ? ".exe" : ""
      await Bun.write(
        path.join(dist, `redcode-${item.target}`, "package.json"),
        JSON.stringify({
          name: `@reddb-io/redcode-${item.target}`,
          version,
          license: "MIT",
          repository: { type: "git", url: "git+https://github.com/reddb-io/redcode.git" },
          os: [item.os],
          cpu: [item.cpu],
          ...(item.os === "linux" ? { libc: [item.target.endsWith("-musl") ? "musl" : "glibc"] } : {}),
        }),
      )
      await Bun.write(path.join(dist, `redcode-${item.target}`, "bin", `redcode${extension}`), `redcode ${item.target}`)
      await Bun.write(
        path.join(dist, `redcode-${item.target}`, "bin", `redcode-rpc-sidecar${extension}`),
        `sidecar ${item.target}`,
      )
      for (const name of RedcodePackages.nativeSearchFiles({ kind: "cli", target: item.target }))
        await Bun.write(path.join(dist, `redcode-${item.target}`, "bin", name), `native ${name}`)
    }),
  )
  for (const target of desktops)
    for (const file of desktopFiles(target))
      await Bun.write(
        path.join(desktop, file),
        file.includes("setup") ? "setup" : file.startsWith("rune/") ? "rune " + path.basename(file) : "native beta",
      )
  await Bun.write(
    path.join(dist, "redcode-package", "package.json"),
    JSON.stringify({ name: "@reddb-io/redcode", version }),
  )
  await Bun.write(path.join(design, `redcode-whiteboard-${version}.tar.gz`), "whiteboard")
  return {
    root,
    dist,
    design,
    desktop,
    [Symbol.asyncDispose]: () => rm(root, { recursive: true, force: true }),
  }
}

async function run(script: string, input: { dist: string; design: string; desktop: string }, ...args: string[]) {
  const child = Bun.spawn(
    [process.execPath, path.resolve(import.meta.dir, "../../script", script), `--dist=${input.dist}`, ...args],
    {
      env: {
        ...process.env,
        REDCODE_VERSION: version,
        REDCODE_DESIGN_DIST: input.design,
        REDCODE_DESKTOP_DIST: input.desktop,
      },
      stdout: "pipe",
      stderr: "pipe",
    },
  )
  const [code, stderr] = await Promise.all([child.exited, new Response(child.stderr).text()])
  if (code !== 0) throw new Error(`${script} exited with ${code}: ${stderr}`)
}

/** Lists an archive from its own directory: GNU tar on Windows reads `C:\...` as a remote host. */
async function list(directory: string, archive: string, verbose = false) {
  if (archive.endsWith(".zip")) {
    const reader = new ZipReader(new BlobReader(Bun.file(path.join(directory, archive))))
    try {
      return (await reader.getEntries()).map((entry) => entry.filename)
    } finally {
      await reader.close()
    }
  }
  const command = ["tar", verbose ? "-tvf" : "-tf", archive, ...(archive.endsWith(".gz") ? ["-z"] : [])]
  const child = Bun.spawn(command, { cwd: directory, stdout: "pipe" })
  const [code, stdout] = await Promise.all([child.exited, new Response(child.stdout).text()])
  if (code !== 0) throw new Error(`${command.join(" ")} exited with ${code}`)
  return stdout.split(/\r?\n/).filter(Boolean)
}

/** An archive's files and symlinks, without its directory entries. */
async function entries(directory: string, archive: string) {
  return (await list(directory, archive)).filter((entry) => !entry.endsWith("/")).toSorted()
}

function desktopEntries(target: string) {
  const files = [
    "redcode-native.json",
    "desktop-rune/redcode-rune-LICENSE",
    "desktop-rune/redcode-rune-THIRD_PARTY_NOTICES.md",
  ]
  if (target.startsWith("darwin-"))
    return [
      ...files,
      "desktop-rune/Redcode.app/Contents/Info.plist",
      "desktop-rune/Redcode.app/Contents/MacOS/redcode-rune",
      "desktop-native/Redcode GPUI.app/Contents/Info.plist",
      "desktop-native/Redcode GPUI.app/Contents/MacOS/redcode-desktop",
    ]
  if (target.startsWith("windows-"))
    return [
      ...files,
      "redcode-setup.exe",
      "redcode-preview.exe",
      "desktop-native/redcode-desktop.exe",
      "desktop-rune/redcode-rune.exe",
    ]
  return [...files, "desktop-native/redcode-desktop", "desktop-rune/redcode-rune"]
}

test("classifies native packages and leaves out the meta package", async () => {
  await using input = await fixture()
  const packages = await RedcodePackages.list(input.dist, version)
  expect(packages.map((item) => `${item.kind} ${item.target}`).toSorted()).toEqual(
    targets.map((item) => `cli ${item.target}`).toSorted(),
  )
  expect(RedcodePackages.binaries({ kind: "cli", target: "windows-arm64" })).toEqual([
    "redcode.exe",
    "redcode-rpc-sidecar.exe",
  ])
  expect(RedcodePackages.files({ kind: "cli", target: "linux-x64" })).toEqual([
    "bin/redcode",
    "bin/redcode-rpc-sidecar",
    "bin/libredcode_path_search.so",
    "bin/LICENSE.nucleo-matcher.txt",
    "bin/THIRD_PARTY_NOTICES.txt",
  ])
  await expect(RedcodePackages.list(input.dist, "0.0.1")).rejects.toThrow("Unexpected platform package")
})

test("npm installs one baseline native package for each Linux libc", async () => {
  await using input = await fixture()
  const packages = await RedcodePackages.list(input.dist, version)
  const tarballs = await Promise.all(
    RedcodePackages.installation(packages).map(async (item) => {
      const result = await $`npm pack --json --ignore-scripts`.cwd(item.dir).quiet()
      const filename = JSON.parse(result.stdout.toString())[0].filename as string
      return [item.manifest.name, `file:${path.join(item.dir, filename).replaceAll("\\", "/")}`] as const
    }),
  )
  for (const libc of ["glibc", "musl"]) {
    const directory = path.join(input.root, `npm-${libc}`)
    await Bun.write(
      path.join(directory, "package.json"),
      JSON.stringify({
        name: "redcode-installation-fixture",
        version: "1.0.0",
        private: true,
        optionalDependencies: Object.fromEntries(tarballs),
      }),
    )
    await $`npm install --offline --ignore-scripts --no-audit --no-fund --os=linux --cpu=x64 --libc=${libc}`
      .cwd(directory)
      .quiet()
    expect(await readdir(path.join(directory, "node_modules/@reddb-io"))).toEqual([
      `redcode-linux-x64-baseline${libc === "musl" ? "-musl" : ""}`,
    ])
  }
}, 45_000)

test("repack pins the stable meta package to unchanged native executables in the actual npm archives", async () => {
  await using input = await fixture()
  const native = path.join(input.dist, "redcode-linux-arm64-musl")
  const original = await Bun.file(path.join(native, "package.json")).json()
  const before = await Promise.all(
    ["redcode", "redcode-rpc-sidecar"].map((name) => Bun.file(path.join(native, "bin", name)).text()),
  )
  await run("publish.ts", input, "--pack-only", "--repack=linux-arm64-musl:1")
  const meta = path.join(input.dist, "redcode-package")
  const manifest = await Bun.file(path.join(meta, "package.json")).json()
  expect(manifest.version).toBe(version)
  expect(manifest.optionalDependencies[original.name]).toBe(`${version}-repack.1`)
  expect(manifest.optionalDependencies["@reddb-io/redcode-linux-x64-baseline"]).toBe(version)
  expect(await Bun.file(path.join(native, "package.json")).json()).toEqual({
    ...original,
    version: `${version}-repack.1`,
  })
  const tarball = (await readdir(native)).find((file) => file.endsWith(".tgz"))!
  for (const [index, name] of ["redcode", "redcode-rpc-sidecar"].entries())
    expect(await $`tar -xOf ${tarball} ${`package/bin/${name}`}`.cwd(native).text()).toBe(before[index]!)
  const packed = JSON.parse(await $`tar -xOf ${tarball} package/package.json`.cwd(native).text())
  expect(packed.version).toBe(`${version}-repack.1`)
  const mainTarball = (await readdir(meta)).find((file) => file.endsWith(".tgz"))!
  const main = JSON.parse(await $`tar -xOf ${mainTarball} package/package.json`.cwd(meta).text())
  expect(main.version).toBe(version)
  expect(main.optionalDependencies[original.name]).toBe(`${version}-repack.1`)
  const installation = path.join(input.root, "arm64-musl-installation")
  await Bun.write(
    path.join(installation, "package.json"),
    JSON.stringify({
      name: "repack-fixture",
      version,
      optionalDependencies: {
        [original.name]: `file:${path.join(native, tarball).replaceAll("\\", "/")}`,
      },
    }),
  )
  await $`npm install --offline --ignore-scripts --no-audit --no-fund --os=linux --cpu=arm64 --libc=musl`
    .cwd(installation)
    .quiet()
  expect(await Bun.file(path.join(installation, "node_modules", original.name, "bin/redcode")).text()).toBe(before[0]!)
}, 45_000)

test("repack rejects unknown targets and invalid revisions before modifying release metadata", async () => {
  await using input = await fixture()
  const packages = await RedcodePackages.list(input.dist, version)
  for (const specification of ["linux-arm64-musl:0", "linux-arm64-musl:1.1", "../../escape:1", "unknown:1"])
    await expect(RedcodePackages.repack(packages, specification)).rejects.toThrow()
  const original = await RedcodePackages.list(input.dist, version)
  expect(original.every((item) => item.manifest.version === version)).toBe(true)
})

test.each([
  { target: "linux-x64", desktop: "linux-x64" },
  { target: "linux-x64-baseline", desktop: "linux-x64" },
  { target: "linux-arm64-musl", desktop: undefined },
  { target: "linux-x64-baseline-musl", desktop: undefined },
  { target: "darwin-x64-baseline", desktop: "darwin-x64" },
  { target: "windows-arm64", desktop: "windows-arm64" },
])("maps the CLI target $target to its desktop app", (input) => {
  expect(RedcodePackages.desktopTarget(input.target)).toBe(input.desktop)
})

test("full archives include Desktop while server archives keep only Redcode and its sidecar", async () => {
  await using input = await fixture()
  const release = path.join(input.root, "release")
  await run("archive.ts", input, `--outdir=${release}`)
  for (const item of targets) {
    const windows = item.target.startsWith("windows-")
    const archive = `redcode-${item.target}.${windows ? "zip" : "tar.gz"}`
    expect(await entries(release, archive)).toEqual(
      [
        ...(windows ? ["redcode-rpc-sidecar.exe", "redcode.exe"] : ["redcode", "redcode-rpc-sidecar"]),
        ...RedcodePackages.nativeSearchFiles({ kind: "cli", target: item.target }),
        ...(item.desktop ? desktopEntries(item.desktop) : []),
      ].toSorted(),
    )
    const server = `redcode-server-${item.target}.${windows ? "zip" : "tar.gz"}`
    expect(await entries(release, server)).toEqual(
      [
        ...(windows ? ["redcode-rpc-sidecar.exe", "redcode.exe"] : ["redcode", "redcode-rpc-sidecar"]),
        ...RedcodePackages.nativeSearchFiles({ kind: "cli", target: item.target }),
      ].toSorted(),
    )
    if (windows) {
      const reader = new ZipReader(new BlobReader(Bun.file(path.join(release, archive))))
      try {
        const files = await reader.getEntries()
        const binary = files.find((entry) => !entry.directory && entry.filename === "redcode.exe")
        expect(await binary?.getData?.(new TextWriter())).toBe(`redcode ${item.target}`)
        const native = files.find((entry) => entry.filename === "desktop-native/redcode-desktop.exe")
        expect(await native?.getData?.(new TextWriter())).toBe("native beta")
        const rune = files.find((entry) => entry.filename === "desktop-rune/redcode-rune.exe")
        expect(await rune?.getData?.(new TextWriter())).toBe("rune redcode-rune.exe")
        const manifest = files.find((entry) => entry.filename === "redcode-native.json")
        const config = JSON.parse((await manifest?.getData?.(new TextWriter()))!)
        expect(config.target).toBe(item.target)
        expect(config.files["redcode-setup.exe"].size).toBe(5)
        expect(config.files["redcode-preview.exe"].size).toBeGreaterThan(0)
        expect(Object.keys(config.files)).toHaveLength(11)
        expect(files.some((entry) => entry.filename.startsWith("desktop/"))).toBe(false)
        expect(files.every((entry) => entry.lastModDate.getFullYear() === 1980)).toBe(true)
      } finally {
        await reader.close()
      }
    }
    if (!windows)
      await t({
        file: path.join(release, archive),
        onReadEntry: (entry) => {
          expect(entry.uid ?? 0).toBe(0)
          expect(entry.gid ?? 0).toBe(0)
          if (entry.type !== "Directory") expect(entry.mtime?.getTime()).toBe(0)
        },
      })
    if (process.platform === "win32" || windows || !item.desktop) continue
    const verbose = await list(release, archive, true)
    for (const executable of desktopEntries(item.desktop).filter((p) => /\/(redcode-rune|redcode-desktop)$/.test(p))) {
      expect(verbose.find((line) => line.endsWith(" " + executable))).toStartWith("-rwxr-xr-x")
    }
  }
  const whiteboard = `redcode-whiteboard-${version}.tar.gz`
  expect(await Bun.file(path.join(release, whiteboard)).text()).toBe("whiteboard")
  const sums = (await Bun.file(path.join(release, "SHA256SUMS")).text()).trim().split("\n")
  expect(sums.map((line) => line.split(/\s+/)[1]).toSorted()).toEqual(
    [
      ...targets.flatMap((item) =>
        ["", "server-"].map(
          (prefix) => `redcode-${prefix}${item.target}.${item.target.startsWith("windows-") ? "zip" : "tar.gz"}`,
        ),
      ),
      whiteboard,
    ].toSorted(),
  )
  const digest = new Bun.CryptoHasher("sha256")
    .update(await Bun.file(path.join(release, whiteboard)).bytes())
    .digest("hex")
  expect(sums).toContain(`${digest}  ${whiteboard}`)
  // Source timestamps and output staging order must not change the release checksums.
  for (const item of targets)
    for (const name of RedcodePackages.binaries({ kind: "cli", target: item.target }))
      await utimes(
        path.join(input.dist, `redcode-${item.target}`, "bin", name),
        new Date(1_000_000),
        new Date(1_000_000),
      )
  for (const target of desktops)
    for (const file of desktopFiles(target))
      await utimes(path.join(input.desktop, file), new Date(2_000_000), new Date(2_000_000))
  await run("archive.ts", input, `--outdir=${release}`)
  expect((await Bun.file(path.join(release, "SHA256SUMS")).text()).trim().split("\n")).toEqual(sums)
  expect((await readdir(release)).some((name) => name.startsWith(".desktop-"))).toBe(false)
})

test("archive rejects missing sidecars or Desktop before creating release files", async () => {
  await using windows = await fixture()
  await rm(path.join(windows.desktop, "rune", "windows-x64", "redcode-rune.exe"))
  await expect(run("archive.ts", windows, `--outdir=${path.join(windows.root, "release")}`)).rejects.toThrow(
    "Missing native desktop file:",
  )
  await using incomplete = await fixture()
  await rm(path.join(incomplete.dist, `redcode-${targets[0]!.target}`, "bin", "redcode-rpc-sidecar"))
  await expect(run("archive.ts", incomplete, `--outdir=${path.join(incomplete.root, "release")}`)).rejects.toThrow(
    "Missing release binary:",
  )
  expect(await readdir(incomplete.root)).not.toContain("release")
  await using desktop = await fixture()
  await rm(path.join(desktop.desktop, "native", "linux-x64"), { recursive: true })
  await expect(run("archive.ts", desktop, `--outdir=${path.join(desktop.root, "release")}`)).rejects.toThrow(
    "Missing native desktop file:",
  )
  expect(await readdir(desktop.root)).not.toContain("release")
})

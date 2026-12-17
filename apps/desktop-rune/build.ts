import { execFileSync } from "node:child_process"
import { copyFileSync, mkdirSync, readFileSync } from "node:fs"
import path from "node:path"
import { root, workspace } from "./product"
import { sync } from "./sync"

sync()
const release = process.argv.includes("--release")
const profile = release ? "release-quick" : "dev-fast"
const toolchain = Bun.TOML.parse(readFileSync(path.join(workspace, "rust-toolchain.toml"), "utf8")) as {
  toolchain: { channel: string }
}
const { version } = await Bun.file(path.join(root, "packages/redcode/package.json")).json()
const env = {
  ...process.env,
  ...(release ? { CARGO_PROFILE_RELEASE_QUICK_OPT_LEVEL: "s", CARGO_PROFILE_RELEASE_QUICK_STRIP: "symbols" } : {}),
  RUSTUP_TOOLCHAIN: toolchain.toolchain.channel,
  // Load precompiled built-ins in local runs too. Set this to 0 for disk-only plugin development.
  OPENCODE_RUNE_EMBED_PLUGINS: process.env.OPENCODE_RUNE_EMBED_PLUGINS ?? "1",
  OPENCODE_RUNE_WINDOW_TITLE: "Redcode",
  OPENCODE_RUNE_VERSION: process.env.REDCODE_VERSION || version,
  OPENCODE_RUNE_BUNDLE_ID: "io.reddb.redcode.rune",
  OPENCODE_RUNE_URL_SCHEME: process.platform === "win32" ? "redcode-rune" : "redcode",
}
const options = { cwd: workspace, env }
// A mise shim can override RUSTUP_TOOLCHAIN. Ask rustup for the pinned toolchain explicitly.
const cargo = ["run", toolchain.toolchain.channel, "cargo"]
const args = ["build", "--locked", "-p", "opencode-desktop", "--bin", "opencode-desktop", "--profile", profile]
if (!release)
  args.push(
    "--config",
    'profile.dev-fast.package."*".opt-level=0',
    // Plugin VMs initialize on the UI thread. Keep their interpreter optimized in dev builds.
    "--config",
    "profile.dev-fast.package.psychoscript.opt-level=2",
    "--config",
    "profile.dev-fast.build-override.opt-level=0",
  )
execFileSync("rustup", [...cargo, ...args], { ...options, stdio: "inherit" })

const metadata = execFileSync("rustup", [...cargo, "metadata", "--locked", "--no-deps", "--format-version=1"], {
  ...options,
  encoding: "utf8",
  maxBuffer: 8 * 1024 * 1024,
})
const target = JSON.parse(metadata).target_directory
const ext = process.platform === "win32" ? ".exe" : ""
const output = path.join(root, "target/release")
mkdirSync(output, { recursive: true })
const exe = path.join(output, "redcode-rune" + ext)
for (const name of ["LICENSE", "THIRD_PARTY_NOTICES.md"]) {
  copyFileSync(path.join(workspace, name), path.join(output, "redcode-rune-" + name))
}
copyFileSync(path.join(target, profile, "opencode-desktop" + ext), exe)
console.log("Built " + exe)

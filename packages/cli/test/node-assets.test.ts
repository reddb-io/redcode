import { expect, test } from "bun:test"
import { createHash } from "node:crypto"
import path from "node:path"
import { fileURLToPath } from "node:url"
import { collectNodeAssets } from "../script/node-assets"
import { resolveOpencodePty } from "../script/opencode-pty"
import { nodeTarget, shellParserWasmAssets } from "../src/node/target"
import { tmpdir } from "./fixture/tmpdir"

test("collects each SEA asset key once", async () => {
  const assets = await collectNodeAssets(nodeTarget(process.platform, process.arch))
  const keys = assets.map((asset) => asset.key)

  expect(new Set(keys).size).toBe(keys.length)
  const executable = process.platform === "win32" ? "opencode-pty/opencode-pty.exe" : "opencode-pty/opencode-pty"
  expect(keys.filter((key) => key === executable)).toHaveLength(1)
  expect(assets.filter((asset) => asset.key === shellParserWasmAssets.runtime)).toEqual([
    {
      key: shellParserWasmAssets.runtime,
      source: fileURLToPath(import.meta.resolve(shellParserWasmAssets.runtime)),
    },
  ])
})

test("includes the persistent terminal daemon for both Windows architectures", () => {
  expect(nodeTarget("win32", "x64").opencodePtyAsset).toBe("opencode-pty/opencode-pty.exe")
  expect(nodeTarget("win32", "arm64").opencodePtyAsset).toBe("opencode-pty/opencode-pty.exe")
})

test("selects the staged daemon for Windows x64 builds", async () => {
  await using fixture = await tmpdir()
  const local = process.env.OPENCODE_PTY_BIN
  const staged = process.env.REDCODE_PTY_WINDOWS_X64_BIN
  const daemon = path.join(fixture.path, "opencode-pty.exe")
  const contents = "optimized daemon fixture"
  await Bun.write(daemon, contents)
  const target = { platform: "win32", arch: "x64" }
  try {
    delete process.env.OPENCODE_PTY_BIN
    process.env.REDCODE_PTY_WINDOWS_X64_BIN = daemon
    expect(await resolveOpencodePty(target)).toEqual({
      source: daemon,
      version: "0.3.1-redcode.1",
      sha256: createHash("sha256").update(contents).digest("hex"),
    })
    process.env.REDCODE_PTY_WINDOWS_X64_BIN = path.join(fixture.path, "missing.exe")
    await expect(resolveOpencodePty(target)).rejects.toThrow("ENOENT")
  } finally {
    if (local === undefined) delete process.env.OPENCODE_PTY_BIN
    else process.env.OPENCODE_PTY_BIN = local
    if (staged === undefined) delete process.env.REDCODE_PTY_WINDOWS_X64_BIN
    else process.env.REDCODE_PTY_WINDOWS_X64_BIN = staged
  }
})

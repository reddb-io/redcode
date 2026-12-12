import { createHash } from "node:crypto"
import { chmod, mkdir, mkdtemp, rename, rm, stat } from "node:fs/promises"
import { tmpdir } from "node:os"
import path from "node:path"
import spawn from "cross-spawn"
import { z } from "zod"

export const ANTIGRAVITY_CLI_MANIFEST_BASE =
  "https://antigravity-cli-auto-updater-974169037036.us-central1.run.app/manifests"

const ManifestSchema = z.object({
  version: z.string().regex(/^\d+\.\d+\.\d+$/u),
  url: z.string().min(1),
  sha512: z.string().regex(/^[a-fA-F0-9]{128}$/u),
})

export interface AntigravityCliReleaseAsset {
  readonly version: string
  readonly url: string
  readonly sha512: string
  readonly executableName: string
  readonly format: "tar.gz" | "executable"
}

export function antigravityCliTarget(
  platform: NodeJS.Platform = process.platform,
  arch: string = process.arch,
  musl = false,
): string | null {
  if (!["darwin", "linux", "win32"].includes(platform) || !["x64", "arm64"].includes(arch)) {
    return null
  }
  const os = platform === "win32" ? "windows" : platform
  return `${os}_${arch === "x64" ? "amd64" : arch}${platform === "linux" && musl ? "_musl" : ""}`
}

export function parseAntigravityCliRelease(
  value: unknown,
  platform: NodeJS.Platform = process.platform,
  arch: string = process.arch,
  musl = false,
): AntigravityCliReleaseAsset | null {
  const parsed = ManifestSchema.safeParse(value)
  if (!parsed.success || antigravityCliTarget(platform, arch, musl) === null) return null
  const manifest = parsed.data
  const os = platform === "darwin" ? "mac" : platform === "win32" ? "windows" : "linux"
  const cpu = arch === "x64" ? "x64" : "arm64"
  const suffix = platform === "linux" && musl ? "_musl" : ""
  const extension = platform === "win32" ? "exe" : "tar.gz"
  const folder = `${platform === "win32" ? "windows" : platform}-${arch === "arm64" ? "arm" : "x64"}${suffix ? "-musl" : ""}`
  const prefix = `https://storage.googleapis.com/antigravity-public/antigravity-cli/${manifest.version}-`
  const rest = manifest.url.startsWith(prefix) ? manifest.url.slice(prefix.length) : ""
  if (!/^\d+\//u.test(rest) || rest.replace(/^\d+\//u, "") !== `${folder}/cli_${os}_${cpu}${suffix}.${extension}`) {
    return null
  }
  return {
    version: manifest.version,
    url: manifest.url,
    sha512: manifest.sha512.toLowerCase(),
    executableName: platform === "win32" ? "agy.exe" : "antigravity",
    format: platform === "win32" ? "executable" : "tar.gz",
  }
}

export function managedAntigravityBinDir(dataDir: string): string {
  return path.join(dataDir, "bin", "antigravity")
}

export function managedAntigravityExecutablePath(
  dataDir: string,
  platform: NodeJS.Platform = process.platform,
): string {
  return path.join(managedAntigravityBinDir(dataDir), platform === "win32" ? "agy.exe" : "antigravity")
}

export async function fileExists(filePath: string): Promise<boolean> {
  return stat(filePath)
    .then((entry) => entry.isFile())
    .catch(() => false)
}

/**
 * Resolves the Antigravity CLI executable following t3code's precedence:
 * explicit user path override -> Redcode managed binary -> PATH lookup (`agy`).
 */
export async function resolveAntigravityExecutable(
  configuredExecutable: string,
  dataDir: string,
  platform: NodeJS.Platform = process.platform,
): Promise<string> {
  const trimmed = configuredExecutable.trim()
  const isDefaultName = !trimmed || trimmed === "agy" || trimmed === "agy.exe" || trimmed === "antigravity"
  if (!isDefaultName) return trimmed
  const managed = managedAntigravityExecutablePath(dataDir, platform)
  if (await fileExists(managed)) return managed
  return trimmed || "agy"
}

export function verifySha512(bytes: Uint8Array, expectedHex: string): boolean {
  const actual = createHash("sha512").update(bytes).digest("hex").toLowerCase()
  return actual === expectedHex.toLowerCase()
}

function runTarExtract(archivePath: string, destinationDir: string): Promise<void> {
  return new Promise((resolve, reject) => {
    const child = spawn("tar", ["-xzf", archivePath, "-C", destinationDir], { windowsHide: true })
    let stderr = ""
    child.stderr?.on("data", (chunk: Buffer) => {
      stderr = (stderr + chunk.toString()).slice(-1000)
    })
    child.on("error", reject)
    child.on("exit", (code) => {
      if (code === 0) resolve()
      else reject(new Error(stderr.trim() || `tar exited with code ${code ?? "unknown"}`))
    })
  })
}

export async function installAntigravityCli(
  dataDir: string,
  options?: {
    platform?: NodeJS.Platform
    arch?: string
    musl?: boolean
    fetchImpl?: typeof fetch
  },
): Promise<{ version: string; executable: string }> {
  const platform = options?.platform ?? process.platform
  const arch = options?.arch ?? process.arch
  const musl = options?.musl ?? false
  const fetchImpl = options?.fetchImpl ?? fetch

  const target = antigravityCliTarget(platform, arch, musl)
  if (!target) {
    throw new Error(`Antigravity CLI managed install is not supported on ${platform}/${arch}`)
  }

  const manifestUrl = `${ANTIGRAVITY_CLI_MANIFEST_BASE}/${target}.json`
  const manifestRes = await fetchImpl(manifestUrl, {
    headers: { Accept: "application/json" },
    signal: AbortSignal.timeout(30_000),
  })
  if (!manifestRes.ok) {
    throw new Error(`Could not fetch Antigravity CLI manifest (${manifestRes.status})`)
  }
  const release = parseAntigravityCliRelease(await manifestRes.json(), platform, arch, musl)
  if (!release) {
    throw new Error(`Antigravity CLI manifest returned an invalid release descriptor for ${target}`)
  }

  const assetRes = await fetchImpl(release.url, {
    signal: AbortSignal.timeout(180_000),
  })
  if (!assetRes.ok) {
    throw new Error(`Could not download Antigravity CLI v${release.version} (${assetRes.status})`)
  }
  const bytes = new Uint8Array(await assetRes.arrayBuffer())
  if (!verifySha512(bytes, release.sha512)) {
    throw new Error(`Antigravity CLI v${release.version} failed SHA-512 verification`)
  }

  const binDir = managedAntigravityBinDir(dataDir)
  const targetExecutable = managedAntigravityExecutablePath(dataDir, platform)
  await mkdir(binDir, { recursive: true })

  const stageDir = await mkdtemp(path.join(tmpdir(), "redcode-agy-"))
  try {
    if (release.format === "executable") {
      const stagedExe = path.join(stageDir, release.executableName)
      await Bun.write(stagedExe, bytes)
      // On Windows, rename across drives fails with EXDEV; write directly into a sibling temp file then swap.
      const siblingTmp = `${targetExecutable}.tmp-${Date.now()}`
      await Bun.write(siblingTmp, bytes)
      await rm(targetExecutable, { force: true }).catch(() => undefined)
      await rename(siblingTmp, targetExecutable)
    } else {
      const archivePath = path.join(stageDir, "antigravity.tar.gz")
      await Bun.write(archivePath, bytes)
      const extractDir = path.join(stageDir, "extract")
      await mkdir(extractDir, { recursive: true })
      await runTarExtract(archivePath, extractDir)
      const extractedCandidate = path.join(extractDir, release.executableName)
      const fallbackCandidate = path.join(extractDir, "agy")
      const sourcePath = (await fileExists(extractedCandidate))
        ? extractedCandidate
        : (await fileExists(fallbackCandidate))
          ? fallbackCandidate
          : null
      if (!sourcePath) {
        throw new Error(`Downloaded Antigravity archive did not contain ${release.executableName}`)
      }
      const siblingTmp = `${targetExecutable}.tmp-${Date.now()}`
      await Bun.write(siblingTmp, Bun.file(sourcePath))
      await chmod(siblingTmp, 0o755)
      await rename(siblingTmp, targetExecutable)
    }
    return { version: release.version, executable: targetExecutable }
  } finally {
    await rm(stageDir, { recursive: true, force: true }).catch(() => undefined)
  }
}

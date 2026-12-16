import path from "node:path"
import { createHash } from "node:crypto"
import { constants, createReadStream } from "node:fs"
import { chmod, copyFile, mkdir, stat } from "node:fs/promises"

function files(target: string) {
  const win = target.startsWith("windows-")
  const mac = target.startsWith("darwin-")
  const ext = win ? ".exe" : ""
  const list = [
    {
      source: "native",
      name: "redcode-desktop" + ext,
      folder: mac ? "desktop-native/Redcode GPUI.app/Contents/MacOS" : "desktop-native",
      binary: true,
    },
    {
      source: "rune",
      name: "redcode-rune" + ext,
      folder: mac ? "desktop-rune/Redcode.app/Contents/MacOS" : "desktop-rune",
      binary: true,
    },
    { source: "rune", name: "redcode-rune-LICENSE", folder: "desktop-rune", binary: false },
    { source: "rune", name: "redcode-rune-THIRD_PARTY_NOTICES.md", folder: "desktop-rune", binary: false },
  ]
  if (win) {
    for (const name of ["redcode-setup.exe", "redcode-preview.exe"])
      list.push({ source: "native", name, folder: "", binary: true })
  }
  return list
}

export async function checkNative(desktops: string, target: string) {
  for (const { source, name } of files(target)) {
    const file = path.join(desktops, source, target, name)
    const info = await stat(file).catch(() => undefined)
    if (!info?.isFile() || !info.size) throw new Error("Missing native desktop file: " + file)
  }
}

function plist(executable: string, version: string) {
  const rune = executable === "redcode-rune"
  if (!/^[0-9][a-zA-Z0-9.+-]*$/.test(version)) throw new Error("Invalid desktop version")
  return `<?xml version="1.0" encoding="UTF-8"?>
<plist version="1.0"><dict>
  <key>CFBundleName</key><string>${rune ? "Redcode" : "Redcode GPUI"}</string>
  <key>CFBundleExecutable</key><string>${executable}</string>
  <key>CFBundleIdentifier</key><string>io.reddb.redcode.${rune ? "rune" : "gpui"}</string>
  <key>CFBundlePackageType</key><string>APPL</string>
  <key>CFBundleVersion</key><string>${version.split(/[-+]/)[0]}</string>
  <key>CFBundleShortVersionString</key><string>${version}</string>
  <key>NSHighResolutionCapable</key><true/>
  <key>NSMicrophoneUsageDescription</key><string>Record audio for dictation when requested.</string>
  ${rune ? "<key>CFBundleURLTypes</key><array><dict><key>CFBundleURLSchemes</key><array><string>redcode</string></array></dict></array>" : ""}
</dict></plist>
`
}

export async function stageNative(
  desktops: string,
  stage: string,
  target: string,
  version: string,
  binaries: string[],
) {
  const names = [...binaries]
  const platform = target.replace(/-baseline$/, "")
  for (const { source, name, folder, binary } of files(platform)) {
    const file = path.posix.join(folder, name)
    const dest = path.join(stage, file)
    await mkdir(path.dirname(dest), { recursive: true })
    await copyFile(path.join(desktops, source, platform, name), dest, constants.COPYFILE_FICLONE)
    if (binary && !platform.startsWith("windows-")) await chmod(dest, 0o755)
    if (binary && platform.startsWith("darwin-")) {
      const info = path.posix.join(folder, "../Info.plist")
      await Bun.write(path.join(stage, info), plist(name, version))
      names.push(info)
    }
    names.push(file)
  }
  const hashes: Record<string, { size: number; sha256: string }> = {}
  for (const name of names.sort()) {
    const file = path.join(stage, name)
    const hash = createHash("sha256")
    for await (const chunk of createReadStream(file, { highWaterMark: 1024 * 1024 })) hash.update(chunk)
    hashes[name] = { size: (await stat(file)).size, sha256: hash.digest("hex") }
  }
  await Bun.write(
    path.join(stage, "redcode-native.json"),
    JSON.stringify({ id: "io.reddb.redcode.native", target, version, files: hashes }),
  )
}

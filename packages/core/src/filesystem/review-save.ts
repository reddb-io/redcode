import { randomUUID } from "node:crypto"
import fs from "node:fs/promises"
import path from "node:path"
import type { FileSystem } from "@opencode/schema/filesystem"
import { FSUtil } from "@opencode/util/fs-util"
import { Redact } from "@opencode/util/redact"
import { Effect } from "effect"
import { FileMutation } from "../file-mutation.js"

const limit = 2 * 1024 * 1024

function encode(input: FileSystem.ReviewSave) {
  if (input.original.length > limit || input.text.length > limit) return
  const crlf = input.original.includes("\r\n")
  const rest = input.original.replaceAll("\r\n", "")

  if (rest.includes("\r") || (crlf && rest.includes("\n")) || input.text.includes("\r")) return
  if ([input.original, input.text].some((text) => text.includes("\0") || /[\uD800-\uDFFF]/u.test(text))) return

  const bom = input.original.startsWith("\uFEFF") ? "\uFEFF" : ""
  const next = bom + (crlf ? input.text.replaceAll("\n", "\r\n") : input.text)
  if (Buffer.byteLength(input.original) > limit || Buffer.byteLength(next) > limit) return
  if (Redact.containsSecret(input.original) || Redact.containsSecret(next)) return

  return Buffer.from(next)
}

async function replace(target: string, input: FileSystem.ReviewSave): Promise<FileSystem.ReviewResult> {
  const next = encode(input)
  if (!next) return { status: "unavailable" }
  const stat = await fs.lstat(target)

  if (!stat.isFile() || stat.nlink !== 1 || (stat.mode & 0o222) === 0) return { status: "unavailable" }
  if (path.relative(target, await fs.realpath(target)) !== "") return { status: "unavailable" }
  if (stat.size > limit) return { status: "conflict" }

  const expected = Buffer.from(input.original)
  const temp = path.join(path.dirname(target), ".redcode-" + randomUUID() + ".tmp")
  const handle = await fs.open(temp, "wx", 0o600)
  let committed = false
  try {
    try {
      await handle.writeFile(next)
      await handle.chmod(stat.mode & 0o777)
      await handle.sync()
    } finally {
      await handle.close()
    }

    // Serialize Redcode transactions and check again after staging. External writers
    // do not take this lock and can still race the final check and rename.
    const current = await fs.lstat(target)
    if (
      !current.isFile() ||
      current.nlink !== 1 ||
      current.dev !== stat.dev ||
      current.ino !== stat.ino ||
      current.mode !== stat.mode ||
      current.size > limit ||
      path.relative(target, await fs.realpath(target)) !== ""
    ) {
      return { status: "conflict" }
    }
    const actual = await fs.readFile(target)
    if (actual.equals(next)) return { status: "saved" }
    if (!actual.equals(expected)) return { status: "conflict" }
    await fs.rename(temp, target)
    committed = true
    return { status: "saved" }
  } finally {
    if (!committed) await fs.unlink(temp)
  }
}

export function saveReview(root: string, input: FileSystem.ReviewSave): Effect.Effect<FileSystem.ReviewResult> {
  const parts = input.path.split("/")
  if (parts.some((part) => !part || part === "." || part === ".." || /[:\\\u0000-\u001f]/.test(part))) {
    return Effect.succeed({ status: "unavailable" })
  }
  const target = path.resolve(root, input.path)
  if (!FSUtil.contains(root, target)) return Effect.succeed({ status: "unavailable" })

  return Effect.tryPromise({
    try: () => replace(target, input),
    catch: (error) => error,
  }).pipe(
    Effect.catch(() => Effect.succeed({ status: "unavailable" as const })),
    Effect.uninterruptible,
    FileMutation.withLock([target]),
  )
}

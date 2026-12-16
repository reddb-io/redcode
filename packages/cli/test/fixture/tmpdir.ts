import { mkdtemp, rm } from "node:fs/promises"
import os from "node:os"
import path from "node:path"

export async function tmpdir() {
  const directory = await mkdtemp(path.join(os.tmpdir(), "opencode-cli-test-"))
  return {
    path: directory,
    async [Symbol.asyncDispose]() {
      // Windows may briefly retain the image handle after a desktop fixture exits.
      await rm(directory, { recursive: true, force: true, maxRetries: 6, retryDelay: 150 })
    },
  }
}

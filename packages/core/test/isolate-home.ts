import { afterAll } from "bun:test"
import { mkdir } from "node:fs/promises"
import path from "node:path"
import { isolatedEnvironment } from "./fixture/isolated-env"
import { tmpdir } from "./fixture/tmpdir"

// The Core test runner already spawned us with an isolated environment.
if (!process.env.REDCODE_TEST_HOME && !process.env.OPENCODE_TEST_HOME) {
  const directory = await tmpdir("redcode-test-home-")
  afterAll(() => directory[Symbol.asyncDispose]())
  const temp = path.join(directory.path, "tmp")
  await mkdir(temp)
  const env: Record<string, string | undefined> = isolatedEnvironment(directory.path, temp)
  for (const name of Object.keys(process.env)) {
    if (env[name] === undefined) delete process.env[name]
  }
  for (const [name, value] of Object.entries(env)) {
    if (value !== undefined) process.env[name] = value
  }
}

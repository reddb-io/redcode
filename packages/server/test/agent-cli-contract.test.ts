import { expect, test } from "bun:test"
import { mkdir } from "node:fs/promises"
import path from "node:path"
import { tmpdir } from "../../core/test/fixture/tmpdir"
import { wire } from "../src/harness-wire"
import { CodexRuntimeProtocol } from "../src/agent-runtime/adapters/codex"
import { AntigravityRuntimeProtocol } from "../src/agent-runtime/adapters/antigravity"

// Explicit binaries only. Never log in or send a model request during this contract test.
for (const driver of ["codex", "antigravity"] as const) {
  const cli = driver === "codex" ? process.env.REDCODE_CODEX_CLI : process.env.REDCODE_AGY_CLI
  test.skipIf(!cli)(`${driver} public handshake with a temporary configuration directory`, async () => {
    await using tmp = await tmpdir("redcode-agent-handshake-")
    const home = path.join(tmp.path, "home")
    await mkdir(home)
    const connection = wire({
      executable: cli!,
      args: driver === "codex" ? ["app-server"] : ["acp", "--disable-telemetry"],
      directory: tmp.path,
      environment: {
        HOME: home,
        USERPROFILE: home,
        APPDATA: home,
        LOCALAPPDATA: home,
        XDG_CONFIG_HOME: home,
        CODEX_HOME: home,
        GEMINI_HOME: home,
        CODEX_API_KEY: "",
        OPENAI_API_KEY: "",
        GOOGLE_API_KEY: "",
        GEMINI_API_KEY: "",
        GOOGLE_APPLICATION_CREDENTIALS: "",
      },
      frame() {},
      exit() {},
    })
    try {
      if (driver === "codex") {
        await CodexRuntimeProtocol.initialize(connection, "0.0.0", false)
        const result = await connection.request("account/read", { refreshToken: false }, driver)
        expect(result.account).toBeNull()
      } else {
        const result = await AntigravityRuntimeProtocol.initialize(connection, "0.0.0")
        expect(result.agentVersion).toBeTruthy()
        expect(result.authMethodIds).toContain("oauth-personal")
      }
    } finally {
      await connection.close()
    }
  }, 45_000)
}

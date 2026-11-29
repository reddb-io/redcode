import assert from "node:assert/strict"
import { dlopen, ptr } from "bun:ffi"
import { spawn } from "../../src/pty/pty.bun"

if (process.argv[2] === "natural-exit") {
  await releasesExitedTerminals()
  process.exit(0)
}

const raw = process.argv[2] === "raw"
const pty = spawn(
  Bun.which("pwsh") ?? "powershell.exe",
  [
    "-NoLogo",
    "-NoProfile",
    ...(raw ? [] : ["-NoExit"]),
    "-Command",
    raw
      ? "[Console]::TreatControlCAsInput = $true; Write-Output 'PTY_RAW_READY'; $key = [Console]::ReadKey($true); Write-Output ('PTY_KEY:' + [int]$key.KeyChar)"
      : "Remove-Module PSReadLine -ErrorAction SilentlyContinue; function prompt { 'PTY_PROMPT> ' }",
  ],
  { name: "xterm-256color", cols: 160, rows: 24, env: { ...process.env, TERM: "xterm-256color" } },
)
const output = { text: "", cursor: 0 }
const listeners = new Set<() => void>()
const exited = Promise.withResolvers<number>()
pty.onExit((event) => exited.resolve(event.exitCode))
pty.onData((text) => {
  output.text += text
  listeners.forEach((check) => check())
})

try {
  if (raw) {
    await waitFor("PTY_RAW_READY")
    pty.write("\x03")
    await waitFor("PTY_KEY:3")
  }
  if (!raw) {
    await waitFor("PTY_PROMPT>")
    // Split markers so echoed command text cannot satisfy the output checks.
    pty.write("Write-Output ('PTY_' + 'BUSY'); Start-Sleep -Seconds 60; Write-Output ('PTY_' + 'COMPLETED')\r")
    await waitFor("PTY_BUSY")
    pty.write("\x03")
    await waitFor("PTY_PROMPT>")
    assert.ok(!output.text.includes("PTY_COMPLETED"))
    pty.write("Write-Output ('PTY_' + 'REUSED')\r")
    await waitFor("PTY_REUSED")
    await waitFor("PTY_PROMPT>")
    pty.write("exit 0\r")
  }
  assert.equal(await exited.promise, 0)
} finally {
  pty.kill()
}
process.exit(0)

function waitFor(text: string) {
  return new Promise<void>((resolve, reject) => {
    const timeout = setTimeout(() => {
      listeners.delete(check)
      reject(new Error(`Timed out waiting for ${JSON.stringify(text)}: ${output.text}`))
    }, 5_000)
    const check = () => {
      const index = output.text.indexOf(text, output.cursor)
      if (index === -1) return
      output.cursor = index + text.length
      listeners.delete(check)
      clearTimeout(timeout)
      resolve()
    }
    listeners.add(check)
    check()
  })
}

async function releasesExitedTerminals() {
  const kernel = dlopen("kernel32.dll", {
    GetCurrentProcess: { args: [], returns: "ptr" },
    GetProcessHandleCount: { args: ["ptr", "ptr"], returns: "i32" },
  })
  try {
    const processHandle = kernel.symbols.GetCurrentProcess()
    const count = new Uint32Array(1)
    const handles = () => {
      assert.equal(kernel.symbols.GetProcessHandleCount(processHandle, ptr(count)), 1)
      return count[0]
    }
    const run = async (explicitClose: boolean) => {
      const terminal = spawn(
        Bun.which("pwsh") ?? "powershell.exe",
        ["-NoLogo", "-NoProfile", "-Command", "exit 7"],
        { name: "xterm-256color" },
      )
      try {
        const event = await new Promise<number>((resolve) => terminal.onExit(({ exitCode }) => resolve(exitCode)))
        assert.equal(event, 7)
        if (explicitClose) terminal.kill()
      } catch (error) {
        terminal.kill()
        throw error
      }
    }
    await run(true)
    const growth = { automatic: 0, explicit: 0 }
    for (let iteration = 0; iteration < 6; iteration++) {
      const before = handles()
      await run(true)
      const afterControl = handles()
      await run(false)
      growth.explicit += afterControl - before
      growth.automatic += handles() - afterControl
    }
    // Both paths use the same ConPTY driver. Compare to explicit close so background
    // native handles common to both paths do not hide the leak specific to natural exits.
    assert.ok(
      growth.automatic <= growth.explicit,
      `natural PTY exit retained more handles than explicit close: ${JSON.stringify(growth)}`,
    )
  } finally {
    kernel.close()
  }
}

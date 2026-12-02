// Run with the repository's Electron executable. One renderer and one measured subscription per process.
const { app, BrowserWindow } = require("electron")
const { readFileSync, writeFileSync } = require("node:fs")
const { createServer } = require("node:http")
const { join } = require("node:path")
const { once } = require("node:events")

const [bundle, scenario, result, profile] = process.argv.slice(-4)
if (!["small", "medium", "large", "http"].includes(scenario)) throw Error("Unknown scenario")
app.setPath("userData", profile)
app.commandLine.appendSwitch("js-flags", "--expose-gc")
app.disableHardwareAcceleration()

async function run() {
  const assets = new Map([
    ["/", ["text/html", '<script type="module" src="/renderer.mjs"></script>']],
    ["/renderer.mjs", ["application/javascript", readFileSync(join(__dirname, "renderer.mjs"))]],
    ["/client.mjs", ["application/javascript", readFileSync(bundle)]],
  ])
  const frame =
    scenario === "http"
      ? Buffer.from(
          "id: bench\ndata: " +
            JSON.stringify({
              type: "test.output",
              data: { output: "abcdefghijklmnop".repeat((12 * 1024 * 1024) / 16) },
            }) +
            "\n\n",
        )
      : undefined
  const server = createServer((req, res) => {
    if (frame && req.url === "/api/event") {
      res.writeHead(200, { "content-type": "text/event-stream", "transfer-encoding": "chunked" })
      res.write(frame)
      res.end()
      return
    }
    const asset = assets.get(req.url.split("?")[0])
    if (asset) res.writeHead(200, { "content-type": asset[0] }).end(asset[1])
    else res.writeHead(404).end()
  })
  server.listen(0, "127.0.0.1")
  await once(server, "listening")
  try {
    const window = new BrowserWindow({
      show: false,
      webPreferences: {
        backgroundThrottling: false,
        preload: join(__dirname, "preload.cjs"),
        sandbox: false,
        contextIsolation: true,
      },
    })
    await window.loadURL(`http://127.0.0.1:${server.address().port}/?scenario=${scenario}`)
    await window.webContents.executeJavaScript(`new Promise((resolve, reject) => {
      const until = Date.now() + 15000
      function ready() {
        if (window.measure) resolve(true)
        else if (Date.now() > until) reject(Error("Renderer setup failed"))
        else setTimeout(ready, 10)
      }
      ready()
    })`)
    const pid = window.webContents.getOSProcessId()
    const sample = () => app.getAppMetrics().find((item) => item.pid === pid)
    const before = sample()
    const repeats = Number(process.env.REDCODE_EVENT_BENCH_REPEATS || 1)
    if (!Number.isSafeInteger(repeats) || repeats < 1) throw Error("Invalid number of subscriptions")
    const measured = await window.webContents.executeJavaScript(`window.measure(${repeats})`)
    const after = sample()
    writeFileSync(
      result,
      JSON.stringify({
        scenario,
        repeats,
        electron: process.versions.electron,
        chrome: process.versions.chrome,
        ...measured,
        // Windows records peak working set even when the subscriber is busy between samples.
        residentBeforeMiB: before.memory.workingSetSize / 1024,
        peakBeforeMiB: before.memory.peakWorkingSetSize / 1024,
        peakMiB: after.memory.peakWorkingSetSize / 1024,
      }),
    )
  } finally {
    server.close()
  }
}

app
  .whenReady()
  .then(run)
  .then(
    () => app.exit(0),
    (error) => {
      console.error(error)
      app.exit(1)
    },
  )

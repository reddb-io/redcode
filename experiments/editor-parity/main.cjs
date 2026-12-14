const { app, BrowserWindow } = require("electron")
const path = require("node:path")

app
  .whenReady()
  .then(async () => {
    const win = new BrowserWindow({
      width: 820,
      height: 460,
      useContentSize: true,
      show: false,
      webPreferences: { sandbox: true, contextIsolation: true, nodeIntegration: false, backgroundThrottling: false },
    })
    win.webContents.setWindowOpenHandler(() => ({ action: "deny" }))
    await win.loadFile(path.join(__dirname, "index.html"))
    const report = await win.webContents.executeJavaScript("window.probeResult")
    if (!report?.ok) throw new Error(report?.error ?? "Renderer failed")
    console.log("Electron " + process.versions.electron, report.lines.join("\n"))
    app.exit(0)
  })
  .catch((error) => {
    console.error(error)
    app.exit(1)
  })
setTimeout(() => {
  console.error("Editor probe timed out")
  app.exit(1)
}, 60000).unref()

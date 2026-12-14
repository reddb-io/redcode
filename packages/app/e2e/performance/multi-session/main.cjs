// Run the production renderer in an isolated Electron process tree.
const { app, BrowserWindow } = require("electron")
app.commandLine.appendSwitch("disable-renderer-backgrounding")
app.commandLine.appendSwitch("disable-background-timer-throttling")
app.commandLine.appendSwitch("disable-backgrounding-occluded-windows")
let window
app.whenReady().then(async () => {
  window = new BrowserWindow({
    show: false,
    width: 1320,
    height: 860,
    useContentSize: true,
    webPreferences: {
      offscreen: true,
      sandbox: true,
      contextIsolation: true,
      nodeIntegration: false,
      backgroundThrottling: false,
    },
  })
  window.webContents.setFrameRate(60)
  app.benchmarkPaints = 0
  window.webContents.on("paint", () => {
    app.benchmarkPaints++
  })
  await window.loadURL("about:blank")
})
app.on("window-all-closed", () => app.quit())

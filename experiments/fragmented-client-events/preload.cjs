const { contextBridge } = require("electron")

contextBridge.exposeInMainWorld("rendererCpuMicros", () => {
  const { user, system } = process.cpuUsage()
  return user + system
})

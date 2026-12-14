import config from "../playwright.config"

const port = Number(process.env.PLAYWRIGHT_PORT ?? 3000)
const build = process.env.REDCODE_PREBUILT === "1" ? "" : "bun run build && "

export default {
  ...config,
  testDir: ".",
  webServer: config.webServer && {
    ...config.webServer,
    command: build + `bun run serve -- --host 127.0.0.1 --port ${port} --strictPort`,
    timeout: 300_000,
  },
}

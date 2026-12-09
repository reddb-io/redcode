import { defineConfig } from "@playwright/test"

if (!process.env.REDCODE_QUIT_DESKTOP || !process.env.REDCODE_QUIT_CLI)
  throw new Error("Set REDCODE_QUIT_DESKTOP and REDCODE_QUIT_CLI to the packaged desktop and its CLI")

const suite = process.env.REDCODE_PACKAGED_TEST

export default defineConfig({
  testDir: "./packaged",
  testMatch:
    suite === "desktop-tool-views"
      ? "**/tool-views.spec.ts"
      : suite === "delegation"
      ? "**/delegation.spec.ts"
      : suite === "handoff"
      ? "**/design-handoff.spec.ts"
      : suite === "browser-profile"
        ? "**/browser-profile.spec.ts"
        : ["**/desktop-quit.spec.ts", "**/task-review.spec.ts", "**/home-activity.spec.ts"],
  outputDir: "./test-results-packaged-quit",
  workers: 1,
  retries: 0,
  timeout: 240_000,
  expect: { timeout: 20_000 },
  reporter: [["line"], ["json", { outputFile: "test-results-packaged-quit/results.json" }]],
})

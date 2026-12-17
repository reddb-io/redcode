# Coordinated session edits

An embedded host can expose `save_sources` to an agent that works on a bounded set of session files. One request carries full replacement sources for one or more files. A single permission check covers all targets. A host can run its own public configuration checks before publishing anything.

This optional SDK plugin keeps its files in a session project supplied by the host. Existing workspace tools such as `patch` continue to handle general filesystem edits. Installing this plugin does not grant access to a filesystem or change the default tools.

## Request

```json
{
  "files": [
    { "path": "config.json", "source": "{\"workers\": 4}" },
    { "path": "pool.js", "source": "export const size = config => config.workers" }
  ]
}
```

## Host registration

Install once in the application scope before location activation. In the example below, `projects` is a host-owned map of trusted project instances indexed by session ID. Populate it only for sessions that should see these files. Remove the entry on session disposal. The sample schema validates a numeric setting without executing any submitted program.

```ts
import { ToolFailure } from "@opencode/ai"
import type { Session } from "@opencode/schema/session"
import { createSourceProject, installSourceEditor } from "@opencode/core/tool/plugin/source-editor"
import { Effect, Option, Schema } from "effect"

const Config = Schema.Struct({ workers: Schema.Number })
const decode = Schema.decodeUnknownOption(Schema.fromJsonString(Config))
const projects = new Map<Session.ID, ReturnType<typeof createSourceProject>>()

export function prepare(id: Session.ID) {
  const project = createSourceProject({
    files: { "config.json": "{}", "pool.js": "", "README.md": "Read only" },
    editable: ["config.json", "pool.js"],
    validate: (candidate, paths) => Effect.sync(() => {
      if (!paths.includes("config.json")) return
      const result = decode(candidate["config.json"]!)
      if (Option.isNone(result)) return "Expected JSON with a numeric workers field. Retry the entire batch."
      const workers = result.value.workers
      if (!Number.isInteger(workers) || workers < 1 || workers > 32)
        return "Workers must be an integer from 1 through 32. Retry the entire batch."
      return undefined
    }),
  })
  projects.set(id, project)
  return project
}

export const register = installSourceEditor({
  open: (context) => {
    const project = projects.get(context.sessionID)
    if (!project) return Effect.fail(new ToolFailure({ message: "Unknown project" }))
    return project.open()
  },
})
```

The host can read the current immutable snapshot through `project.read()`. This helper keeps data in memory. It checks the original snapshot again when publishing. A competing commit during permission handling or validation makes the old candidate stale. A client receiving a stale error should read the latest revision and recompute its changes. Passing `single: true` exposes only `save_source({ path, source })` in this registration for single-file integrations.

## Contract

- Bind a distinct project per authorized session and location. Only supply files the session is allowed to stage. Use canonical project-relative names with forward slashes and an explicit editable list. An invocation may replace 1–16 existing files. Each source must contain non-whitespace text and at most 6,000 UTF-16 code units. Duplicate paths and unknown targets reject the entire request.
- After checking paths and requesting `edit` permission, the plugin runs `validate` (configuration), then `integration` (cross-file behavior), then `commit`. Both checks are optional and see the same frozen candidate, including unchanged files, and the ordered list of proposed paths. A configuration error skips integration.
- Return `undefined` to allow the proposal or a short public diagnostic to reject it. A failure returns `{ "saved": false, "stage": "integration", "error": "..." }` or the equivalent with `"configuration"`. Diagnostics are limited to 400 UTF-16 code units. No file from that request changes. Earlier successful requests stay committed. Use `ToolFailure` for service failures.
- For a custom host, return a `Workspace` from `open(context)` with `files`, `editable`, optional checks and `commit`. Capture an immutable revision per call. The host owns the single atomic commit and must reject stale changes. Preserve existing authorization, audit, file protection and rollback behavior.

## Cross-file checks

Supply `integration(candidate, paths)` to `createSourceProject` or the custom workspace. For a selector whose policy lists pending tasks A, B, C, test the public entry point with candidates C, unknown, A, C, B. Expect C, A, B. Reading the policy in board order would return A, B, C. Exercise both files together in an isolated runner with time and memory limits. Keep expected results in the host.

For staged single edits, the host can return `undefined` while required modules are pending and run the check once both are present. Recheck any subsequent edits against the latest accepted revision. The plugin never executes submitted code itself. Checks must have no write side effects. Keep private test cases and answers out of feedback and grade the final revision independently.

To disable the editor, remove the registration and restart the location. Run `bun test test/source-editor.test.ts` from `packages/core`.

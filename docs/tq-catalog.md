# Read-only session task queries

An embedded Redcode host can register `session_tasks` before activating locations. The tool is opt-in. No CLI command, default agent configuration or network service changes when the host omits registration.

## Register the adapter

Build the TypeScript package and the release `tq` executable in a trusted RedDB TOON checkout. The example assumes sibling source checkouts and an embedding script at the Redcode root. Use the actual module path and absolute executable path in your host. The catalog is an experimental external module.

```ts
import { Effect } from "effect"
import { install } from "@opencode/core/tool/plugin/tq-catalog"
import { taskCatalog } from "../toon/benchmarks/catalog/redcode.mjs"

const registerTaskQueries = (exe: string) =>
  Effect.gen(function* () {
    yield* install(() => taskCatalog({ exe }))
  })
```

Run this effect once inside the application layer with `SdkPlugins.Service` and `SessionTodoStore.Service`, before the first location activates. Each location gets a fresh in-memory catalog. Restart without the registration to disable it. An existing location retains its tools until disposed. No task data is migrated.

## Agent contract

Expose one task reader. Remove any separately registered `session_tasks` or `tq_tasks` before enabling this plugin. Hosts with a custom session store can use `createSessionTasks(open, read)`. The SDK installation uses the live session store. The original `create` and `name` exports still support the previous `tq_tasks` protocol for older embedders and comparison runs. Register only one version.

The host authorizes `todowrite` before each read. The current agent phase is selected through `SessionTodo.forAgent`. Every call reads a fresh snapshot. Only the ID, status and priority of visible tasks may be returned. There is no arbitrary filter, file, command, session or phase argument.

All fields are optional. Filters combine with AND.

| Field | Accepted values |
| --- | --- |
| `status` | `pending`, `in_progress`, `blocked`, `completed`, `cancelled` |
| `priority` | `high`, `medium`, `low` |
| `id` | 1–128 ASCII letters, digits, hyphens or underscores, matched exactly including leading zeros |
| `view` | `rows` (default), `ids`, `count` |

| Input | Example output |
| --- | --- |
| `{}` | `{"tasks":[{"id":"007","status":"blocked","priority":"high"}]}` |
| `{"priority":"high","status":"blocked","view":"ids"}` | `{"ids":["007"]}` |
| `{"status":"pending","view":"count"}` | `{"count":0}` |
| `{"id":"007"}` | `{"tasks":[{"id":"007","status":"blocked","priority":"high"}]}` |
| `{"id":"missing"}` | `{"tasks":[]}` |

An unfiltered rows request returns the minimal list directly. Other requests use reviewed tq templates. Rows and IDs share the same ID selection template. A specific ID is selected first and any additional conditions are applied to the matched row. Only templates are cached. Results follow input order. When a list is empty, has duplicate IDs or contains older tasks without IDs, the host applies the same conditions locally. Missing IDs are represented by `null` in row and ID views. Invalid arguments, denied reads and catalog errors fail the tool call.

Execution metadata records the route (`catalog`, `list`, `empty` or `legacy`), reuse and, when applicable, contract checks and invalidations. The first call for an operation validates the template on independent JSON and TOON fixtures.

## Local execution

The default `mode: "sync"` starts a blocking process on each check and query. With the matching TOON adapter, pass `taskCatalog({ exe, mode: "async" })` for a nonblocking process per invocation, or `mode: "persistent"` to keep one local tq process per active catalog. Both alternatives preserve the same ordered queue and schema checks. For persistent execution, build the version of tq supporting the experimental `--catalog-stdio` pipe. There is no listener. Each request carries fresh data and variable bindings. Only the trusted host chooses the execution mode.

Return a distinct catalog from each factory call. The plugin awaits its optional `close()` on scope disposal, allowing queued calls to finish before closing the pipe. A host managing a catalog outside the plugin must call `await catalog.close()` itself. To roll back, return to `sync` and restart the location before reverting the binary.

## Verification

From `packages/core` run `bun test test/tq-catalog.test.ts test/tq-catalog-sdk.test.ts test/tool-registry.test.ts`. From the TOON root run `pnpm benchmark:catalog:verify`. The SDK expects the companion adapter containing the four additional ID and intersection templates. Use the matching adapter and host together on rollback. No session data migration is needed.

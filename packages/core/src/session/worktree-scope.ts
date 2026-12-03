import { Effect } from "effect"
import { eq, sql } from "drizzle-orm"
import { Project } from "@opencode/schema/project"
import { Database } from "../database/database.js"
import { SessionTable } from "./sql.js"
import { owningWorktree, sameDirectory } from "@opencode/util/path"
import { ProjectTable } from "../project/sql.js"
import { WorktreeTable } from "../worktree/sql.js"

// Resolve ownership once per distinct stored directory, before aggregating messages or paginating sessions.
export const worktreeScope = Effect.fnUntraced(function* (
  db: Database.Interface["db"],
  project: Project.ID | undefined,
  root: string | undefined,
) {
  if (!root) return undefined
  if (!project) return sql`0`
  const canonical = yield* db
    .select({ root: ProjectTable.worktree })
    .from(ProjectTable)
    .where(eq(ProjectTable.id, project))
    .get()
    .pipe(Effect.orDie)
  if (!canonical) return sql`0`
  const registered = yield* db
    .select({ root: WorktreeTable.directory })
    .from(WorktreeTable)
    .where(eq(WorktreeTable.project_id, project))
    .pipe(Effect.orDie)
  const roots = [canonical.root, ...registered.map((row) => row.root)]
  if (!roots.some((item) => sameDirectory(item, root))) return sql`0`
  // Select the literal storage value so the JSON predicate also matches Windows paths after decoding.
  const stored = yield* db
    .selectDistinct({ directory: sql<string>`${SessionTable.directory}` })
    .from(SessionTable)
    .where(eq(SessionTable.project_id, project))
    .pipe(Effect.orDie)
  const matches = stored.flatMap(({ directory }) => {
    const owner = owningWorktree(directory, roots)
    return owner && sameDirectory(owner, root) ? [directory] : []
  })
  return sql`${SessionTable.directory} IN (SELECT value FROM json_each(${JSON.stringify(matches)}))`
})

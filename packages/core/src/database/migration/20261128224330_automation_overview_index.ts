import { Effect } from "effect"
import type { DatabaseMigration } from "../migration.js"

const migration: DatabaseMigration.Migration = {
  id: "20261128224330_automation_overview_index",
  up(tx) {
    return Effect.gen(function* () {
      yield* tx.run(
        `CREATE INDEX \`session_automation_overview_idx\` ON \`session_automation\` (\`created_at\`,\`id\`);`,
      )
    })
  },
}

export default migration

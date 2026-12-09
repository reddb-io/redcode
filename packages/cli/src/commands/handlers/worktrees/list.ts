import { EOL } from "node:os"
import { Effect } from "effect"
import { Commands } from "../../commands"
import { Runtime } from "../../../framework/runtime"
import { WorktreeInventory } from "@opencode/core/worktree/inventory"
import { inventory, inventoryAll } from "./inventory"

export default Runtime.handler(
  Commands.commands.worktrees.commands.list,
  Effect.fn("cli.worktrees.list")(function* (args) {
    if (args.all) {
      const report = yield* inventoryAll()
      if (args.json) {
        process.stdout.write(JSON.stringify(report, null, 2) + EOL)
        return
      }
      let previous: string | undefined
      for (const entry of report.worktrees) {
        if (entry.repository !== previous) process.stdout.write(EOL + entry.repository + EOL)
        previous = entry.repository
        const used = entry.activity ? new Date(entry.activity).toISOString() : "unknown"
        const details = [
          WorktreeInventory.state(entry),
          entry.branch ?? "detached",
          entry.locked && "locked",
          entry.current && "in use",
          !entry.registered && "external",
          entry.reclaimable && "reclaimable",
        ].filter(Boolean)
        process.stdout.write(
          `  ${entry.path}  ${details.join(" · ")}  |  Last use: ${used}  |  Size: ${WorktreeInventory.size(entry) ?? "unknown"}${EOL}`,
        )
      }
      if (!report.worktrees.length) process.stdout.write("No linked worktrees found." + EOL)
      process.stdout.write(
        `Estimated reclaimable: ${report.reclaimableBytes === null ? "unknown" : `${report.reclaimablePartial ? "≥" : ""}${WorktreeInventory.bytes(report.reclaimableBytes)}`}${EOL}`,
      )
      for (const warning of report.warnings) process.stderr.write(warning + EOL)
      return
    }
    const result = yield* inventory()
    if (args.json) {
      process.stdout.write(JSON.stringify(result, null, 2) + EOL)
      return
    }
    const rows = result.worktrees.map((entry) => {
      const details = [
        WorktreeInventory.state(entry),
        entry.temporary ? "tmp" : undefined,
        entry.current ? "current" : undefined,
        entry.locked ? "locked" : undefined,
        entry.registered ? undefined : "unregistered",
        entry.sessions.length ? `${entry.sessions.length} sessions` : undefined,
      ]
        .filter(Boolean)
        .join(" · ")
      return [
        entry.relative ?? (entry.primary ? "primary checkout" : entry.path),
        entry.branch ?? (entry.head.slice(0, 7) || "-"),
        WorktreeInventory.size(entry) ?? "-",
        details,
      ]
    })
    const widths = [0, 1, 2].map((column) => Math.max(0, ...rows.map((row) => (row[column] ?? "").length)))
    process.stdout.write(
      rows
        .map((row) =>
          row
            .map((cell, index) => (index < 3 ? cell.padEnd(widths[index] ?? 0) : cell))
            .join("  ")
            .trimEnd(),
        )
        .join(EOL) + EOL,
    )
  }),
)

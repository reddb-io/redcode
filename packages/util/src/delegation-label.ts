/** The executor requested by a launch call. Status and cancellation only carry an opaque task ID. */
export function delegationLabel(tool: string, input?: Record<string, unknown>) {
  if (!input) return
  if (tool === "external_delegate") {
    if (input.action !== "delegate" || input.driver === "redcode") return
  } else if (
    tool !== "redcode_delegate_task" &&
    tool !== "mcp__redcode__redcode_delegate_task" &&
    tool !== "redcode/redcode_delegate_task"
  )
    return

  const names = { codex: "Codex", claude: "Claude", redcode: "Redcode" } as const
  const driver = input.driver
  if (driver !== "codex" && driver !== "claude" && driver !== "redcode") return
  const executor = names[driver]
  const task = typeof input.task === "string" ? input.task.trim().replace(/\s+/g, " ") : ""
  const preview = task.length > 80 ? task.slice(0, 79).trimEnd() + "…" : task
  return preview ? `${executor} · ${preview}` : executor
}

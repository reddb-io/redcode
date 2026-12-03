import type { ServerCtx } from "@/runtime/server/runtime"

export function addProjects(context: ServerCtx, directories: string[]) {
  const directory = directories[0]

  if (!directory) return

  const known = context.projects.list()
  const unresolved = directories.filter((item) => !known.some((project) => project.worktree === item && project.id))
  if (unresolved.length) void context.sync.project.resolveDirectories(unresolved).catch(() => undefined)
  for (const item of directories) context.projects.open(item)
  context.projects.touch(directory)

  return directory
}

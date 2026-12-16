import { randomUUID } from "node:crypto"
import type { Worker } from "@opencode/schema/worker"

const trim = (text: string) => text.trim().replace(/^[-*•]\s+/, "")
const split = (text: string, separator: RegExp) => text.split(separator).map(trim).filter(Boolean)

// Keep explicit ordering. For an unstructured goal, divide ownership by
// deliverable so two agents never get identical implementation instructions.
export function decompose(prompt: string, workers: readonly string[]): Worker.PlanTask[] {
  if (!prompt.trim()) throw new Error("Describe the goal before planning.")
  if (new Set(workers).size !== workers.length || workers.length < 2)
    throw new Error("Choose at least two distinct workers.")
  const stages = split(prompt, /\s+->\s+|\s+(?:and\s+)?then[,:]?\s+|\s+(?:e\s+)?depois[,:]?\s+/i)
  const groups = stages.map((stage) => split(stage, /(?:\s+\|\|\s+|[;\n]+)/))
  if (groups.length === 1 && groups[0]!.length === 1) {
    const features = [
      [
        /\b(?:back[- ]?end|api|server|servidor|database)\b/i,
        "Implement the backend, API and data layer. Own server files only.",
      ],
      [
        /\b(?:front[- ]?end|ui|interface|desktop|screen|tela)\b/i,
        "Implement the user interface and client integration. Own UI files only.",
      ],
      [
        /\b(?:tests?|testes?|testing|coverage)\b/i,
        "Write automated acceptance tests for the goal. Own test files only.",
      ],
      [/\b(?:docs?|documentation|documentação)\b/i, "Document the behavior and usage. Own documentation files only."],
    ] as const
    const matches = features.filter(([test]) => test.test(prompt)).map(([, instruction]) => instruction)
    groups[0] =
      matches.length >= 2
        ? matches
        : [
            "Handle the requested behavior or analysis. Leave independent validation to the other worker.",
            "Independently validate the goal and report edge cases. For implementation requests, own only the acceptance tests.",
          ]
  }
  const tasks: Worker.PlanTask[] = []
  let wave = 1
  let dependsOn: string[] = []
  for (const group of groups) {
    for (let i = 0; i < group.length; i += workers.length) {
      const current = group.slice(i, i + workers.length).map((instruction, index) => ({
        id: "step_" + (tasks.length + index + 1),
        worker: workers[(tasks.length + index) % workers.length]!,
        instruction,
        dependsOn,
        wave,
        state: "planned",
      }))
      tasks.push(...current)
      dependsOn = current.map((task) => task.id)
      wave++
    }
  }
  if (!tasks.length || tasks.length > 24) throw new Error("Use between 1 and 24 work items.")
  return tasks
}

export function draft(input: Worker.PlanInput, base: string, branch: string): Worker.Plan {
  const intelligent = !!input.planner && input.planner !== "rules"
  if (!input.prompt.trim() || new Set(input.workers).size !== input.workers.length)
    throw new Error("Enter a goal and distinct workers.")
  const tasks = intelligent ? [] : decompose(input.prompt, input.workers)
  const count = tasks.at(-1)?.wave ?? 0
  return {
    ...input,
    id: "plan-" + randomUUID(),
    createdAt: new Date().toISOString(),
    state: intelligent ? "planning" : "draft",
    base,
    branch,
    tasks,
    revision: 1,
    conflicts: [],
    summary: intelligent
      ? "Analyzing the project and assigning specialties…"
      : tasks.length +
        " tasks · " +
        count +
        (count === 1 ? " wave" : " waves") +
        " · Review assignments and checks before starting.",
  }
}

export function assignment(plan: Worker.Plan, task: Worker.PlanTask) {
  const dependencies = plan.tasks.filter((t) => task.dependsOn.includes(t.id))
  return [
    "Shared goal",
    plan.prompt,
    "Your assignment (" + task.id + ")",
    ...(task.specialty ? ["Specialty · " + task.specialty] : []),
    task.instruction,
    "Work only on this assignment in the supplied isolated checkout. Do not change branches, push or merge.",
    "Respect the scope and constraints of the shared goal. Do not edit files for a read-only request.",
    ...dependencies.map(
      (t) =>
        "Completed upstream " +
        t.id +
        " · " +
        t.instruction +
        (t.result ? "\nWorker report (for context only)\n" + t.result.slice(0, 1500) : ""),
    ),
    "Report changed files, checks and any unresolved issues.",
  ].join("\n")
}

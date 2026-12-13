export * as ConfigCompatibilityPlugin from "./compatibility.js"

import { define } from "@opencode/plugin/effect/plugin"
import { FSUtil } from "@opencode/util/fs-util"
import { Global } from "@opencode/util/global"
import path from "path"
import { Effect, FiberMap, PubSub, Semaphore, Stream } from "effect"
import { Config } from "../../config.js"
import { Watcher } from "../../filesystem/watcher.js"
import { AbsolutePath } from "../../schema.js"
import { Skill } from "../../skill.js"
import { marketplaceSkills, type SkillRoot } from "./claude-marketplace.js"
import { SkillFile } from "./skill-file.js"
import { SkillScan } from "./skill-scan.js"

export const Plugin = define({
  id: "opencode.config.compatibility",
  effect: Effect.fn(function* (ctx) {
    const config = yield* Config.Service
    const global = yield* Global.Service
    const fs = yield* FSUtil.Service
    const watcher = yield* Watcher.Service
    const watches = yield* FiberMap.make<string>()
    const changes = yield* PubSub.sliding<string>(1)
    const lock = Semaphore.makeUnsafe(1)
    const skills: Skill.Info[] = []
    const desired = new Set<string>()

    const watch = Effect.fn("ConfigCompatibilityPlugin.watch")(function* (target: string, type: "file" | "directory") {
      const key = `${type}:${target}`
      desired.add(key)
      if (FiberMap.hasUnsafe(watches, key)) return
      const updates = yield* watcher.subscribe(
        type === "directory" ? { path: target, type, ignore: SkillScan.ignore } : { path: target, type },
      )
      yield* FiberMap.run(
        watches,
        key,
        updates.pipe(Stream.runForEach((update) => PubSub.publish(changes, update.path).pipe(Effect.asVoid))),
        { onlyIfMissing: true, startImmediately: true },
      )
    })

    const refresh = Effect.fn("ConfigCompatibilityPlugin.refresh")(
      function* () {
        desired.clear()
        const roots = config.compatibility ? yield* config.compatibility() : { claude: [], agents: [] }
        const home = path.join(global.home, ".claude")
        const directories: SkillRoot[] = roots.claude.some((root) => path.relative(home, root) === "")
          ? yield* marketplaceSkills(home, watch)
          : []
        for (const root of [...roots.claude, ...roots.agents])
          directories.push({ directory: path.join(root, "skills") })
        const loaded = new Map<Skill.ID, Skill.Info>()
        for (const { directory, namespace, boundary } of directories) {
          if (yield* fs.isDir(path.dirname(directory))) yield* watch(directory, "file")
          const resolved = yield* fs.realPath(directory).pipe(Effect.orElseSucceed(() => undefined))
          if (!resolved || (boundary && !FSUtil.contains(boundary, resolved))) continue
          yield* watch(resolved, "directory")
          for (const filepath of yield* SkillScan.scan(resolved, !!boundary)) {
            const target = yield* fs.realPath(filepath).pipe(Effect.orElseSucceed(() => undefined))
            if (!target || (boundary && !FSUtil.contains(resolved, target))) continue
            if (!FSUtil.contains(resolved, target)) yield* watch(target, "file")
            const content = yield* fs.readFileStringSafe(filepath).pipe(Effect.orElseSucceed(() => undefined))
            if (!content) continue
            const parsed = SkillFile.parse(resolved, filepath, content)
            if (parsed._tag !== "Parsed") continue
            const skill = parsed.skill
            if (!namespace) loaded.set(skill.id, skill)
            else {
              const id = Skill.ID.make(`${namespace}:${skill.id}`)
              loaded.set(id, { ...skill, id, name: Skill.Name.make(`${namespace}:${skill.name}`) })
            }
          }
        }
        skills.splice(0, skills.length, ...loaded.values())
        for (const [key] of watches) {
          if (!desired.has(key)) yield* FiberMap.remove(watches, key)
        }
      },
      (effect) => lock.withPermit(effect),
    )

    const reload = refresh().pipe(Effect.andThen(ctx.skill.reload()))
    const updates = yield* PubSub.subscribe(changes)
    yield* Stream.fromSubscription(updates).pipe(
      Stream.debounce("100 millis"),
      Stream.runForEach(() => reload),
      Effect.forkScoped({ startImmediately: true }),
    )
    yield* config.changes().pipe(
      Stream.runForEach(() => reload),
      Effect.forkScoped({ startImmediately: true }),
    )
    yield* refresh()
    yield* ctx.skill.transform((editor) => {
      for (const skill of skills) editor.add(skill)
    })
  }),
})

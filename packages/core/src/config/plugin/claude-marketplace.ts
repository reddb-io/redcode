import { FSUtil } from "@opencode/util/fs-util"
import { Effect, Option, Schema } from "effect"
import path from "node:path"

const record = Schema.Record(Schema.String, Schema.Unknown)
const decode = Schema.decodeUnknownOption(Schema.fromJsonString(record))
const isRecord = Schema.is(record)
const local = Schema.is(
  Schema.Struct({
    source: Schema.Struct({ source: Schema.Literal("directory"), path: Schema.optional(Schema.String) }),
    installLocation: Schema.optional(Schema.String),
  }),
)
const install = Schema.is(Schema.Struct({ scope: Schema.Literal("user"), installPath: Schema.String }))
const plugin = Schema.is(Schema.Struct({ name: Schema.String, source: Schema.String }))

export type SkillRoot = { directory: string; namespace?: string; boundary?: string }

// Only the user registry can opt into a marketplace. A project's own settings
// must never select paths elsewhere on the machine.
export const marketplaceSkills = Effect.fn("ClaudeMarketplace.skills")(function* (
  home: string,
  watch: (file: string, type: "file") => Effect.Effect<void>,
) {
  const fs = yield* FSUtil.Service
  const real = (file: string) => fs.realPath(file).pipe(Effect.orElseSucceed(() => undefined))
  const read = Effect.fnUntraced(function* (file: string) {
    if (yield* fs.isDir(path.dirname(file))) yield* watch(file, "file")
    const text = yield* fs.readFileStringSafe(file).pipe(Effect.orElseSucceed(() => undefined))
    return text ? Option.getOrUndefined(decode(text)) : undefined
  })
  const roots: SkillRoot[] = []
  const enabled = (yield* read(path.join(home, "settings.json")))?.enabledPlugins
  if (!isRecord(enabled) || !Object.values(enabled).includes(true)) return roots
  const registry = path.join(home, "plugins")
  const installed = (yield* read(path.join(registry, "installed_plugins.json")))?.plugins
  const markets = yield* read(path.join(registry, "known_marketplaces.json"))
  if (!isRecord(installed) || !markets) return roots
  const manifests = new Map<string, readonly unknown[]>()
  for (const [key, active] of Object.entries(enabled)) {
    if (active !== true) continue
    const match = /^([a-z0-9][\w.-]*)@([a-z0-9][\w.-]*)$/i.exec(key)
    if (!match) continue
    const [, name, market] = match
    const site = markets[market]
    const entries = installed[key]
    if (!local(site) || !Array.isArray(entries)) continue
    const location = site.installLocation ?? site.source.path
    if (!location || !path.isAbsolute(location)) continue
    const entry = entries.find(install)
    if (!entry) continue
    const root = yield* real(location)
    if (!root) continue
    if (!manifests.has(root)) {
      const manifest = path.join(root, ".claude-plugin", "marketplace.json")
      const target = yield* real(manifest)
      if (target && !FSUtil.contains(root, target)) continue
      const plugins = (yield* read(manifest))?.plugins
      manifests.set(root, Array.isArray(plugins) ? plugins : [])
    }
    const spec = manifests.get(root)?.find((item) => plugin(item) && item.name === name)
    if (!plugin(spec) || !spec.source.startsWith("./") || spec.source.split(/[\\/]/).includes("..")) continue
    const folder = path.resolve(root, spec.source)
    if (!FSUtil.contains(root, folder)) continue
    yield* watch(folder, "file")
    let boundary = yield* real(folder)
    if (boundary && !FSUtil.contains(root, boundary)) continue
    if (!boundary) {
      // A missing checkout can use its installed copy. An existing source
      // with no skills deliberately hides any removed skills in the cache.
      const cache = path.join(registry, "cache", market, name)
      if (!path.isAbsolute(entry.installPath) || !FSUtil.contains(cache, entry.installPath)) continue
      const target = yield* real(entry.installPath)
      if (!target || !FSUtil.contains(cache, target)) continue
      boundary = target
    }
    roots.push({ directory: path.join(boundary, "skills"), namespace: name, boundary })
  }
  return roots
})

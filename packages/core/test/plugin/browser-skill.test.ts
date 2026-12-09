import { expect } from "bun:test"
import { Effect } from "effect"
import BrowserPlugin from "@opencode/plugin-browser"
import { Plugin } from "@opencode/core/plugin"
import { PluginHost } from "@opencode/core/plugin/host"
import { Skill } from "@opencode/core/skill"
import { Tool } from "@opencode/core/tool"
import { testEffect } from "../lib/effect"
import { PluginTestLayer } from "./fixture"

testEffect(PluginTestLayer).live("the OpenCode browser plugin owns both its skill and its tools", () =>
  Effect.gen(function* () {
    const plugin = yield* Plugin.Service
    const host = yield* PluginHost.make(plugin)
    const skills = yield* Skill.Service
    const tools = yield* Tool.Service
    const id = Skill.ID.make("browser")
    yield* Effect.scoped(
      Effect.gen(function* () {
        yield* BrowserPlugin.effect(host)
        expect(yield* skills.get(id)).toMatchObject({ path: "skill://browser/SKILL.md" })
        expect((yield* tools.list()).some((tool) => tool.id === "browser_select")).toBeTrue()
      }),
    )
    expect(yield* skills.get(id)).toBeUndefined()
    expect((yield* tools.list()).some((tool) => tool.id === "browser_select")).toBeFalse()
  }),
)

import { Show } from "solid-js"
import { CreatorPlugin } from "@opencode/schema/creator-plugin"
import type { ServerCreatorPluginCreatorPluginInstallOutput } from "@opencode/client/promise"
import { Button } from "@opencode/ui/button"
import { SearchSelect } from "@opencode/ui/search-select"
import { useExtension, type ServerRef } from "../sdk"
import type definition from "./index"

type Info = ServerCreatorPluginCreatorPluginInstallOutput["data"]
type Preferences = Required<CreatorPlugin.Presentation>
export const colors = {
  neutral: undefined,
  accent: "var(--text-interactive-base)",
  red: "var(--text-on-critical-base, var(--icon-critical-base))",
  green: "var(--icon-success-active)",
  amber: "var(--icon-warning-active)",
}
export function usePresentation(server: () => ServerRef, plugin: () => Info) {
  const ctx = useExtension<typeof definition>()
  const store = ctx.stores.presentation
  const key = () => JSON.stringify([server().id, plugin().id])
  const overrides = () => store.value.plugins[key()]
  const value = (): Preferences => ({
    shortcut: "text",
    icon: "grid-plus",
    color: "neutral",
    placement: "right",
    ...plugin().panel?.presentation,
    ...overrides(),
  })
  function set<K extends keyof Preferences>(field: K, setting: Preferences[K]) {
    store.update((draft) => {
      draft.plugins[key()] = { ...draft.plugins[key()], [field]: setting }
    })
  }
  function reset() {
    store.update((draft) => {
      delete draft.plugins[key()]
    })
  }
  return { value, set, reset, overrides }
}
export function PresentationSettings(props: { server: ServerRef; item: Info }) {
  const ctx = useExtension<typeof definition>()
  const prefs = usePresentation(
    () => props.server,
    () => props.item,
  )
  function field<K extends keyof Preferences>(key: K, values: readonly Preferences[K][]) {
    return (
      <div class="min-w-0">
        <span class="mb-1 block text-11-medium text-ink-muted">{ctx.t("presentation." + key)}</span>
        <SearchSelect
          label={ctx.t("presentation." + key)}
          value={prefs.value()[key]}
          options={values.map((value) => ({ value, label: ctx.t("presentation.value." + value) }))}
          onChange={(value) => {
            const choice = values.find((v) => v === value)
            if (choice) prefs.set(key, choice)
          }}
        />
      </div>
    )
  }
  return (
    <details class="mt-2 text-12-regular">
      <summary class="cursor-pointer text-ink-muted">{ctx.t("presentation.settings")}</summary>
      <div class="mt-2 grid gap-2 sm:grid-cols-2">
        {field("shortcut", CreatorPlugin.shortcuts)}
        {field("placement", CreatorPlugin.placements)}
        <Show when={prefs.value().shortcut === "both" || prefs.value().shortcut === "icon"}>
          {field("icon", CreatorPlugin.icons)}
        </Show>
        <Show when={prefs.value().shortcut !== "hidden"}>{field("color", CreatorPlugin.colors)}</Show>
      </div>
      <Show when={prefs.overrides()}>
        <Button size="small" variant="ghost" onClick={prefs.reset}>
          {ctx.t("presentation.reset")}
        </Button>
      </Show>
    </details>
  )
}

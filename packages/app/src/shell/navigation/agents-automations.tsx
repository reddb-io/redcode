import type { AutomationOverview } from "@opencode/client/promise"
import { ServerCapabilities } from "@opencode/schema/server-capabilities"
import { Button } from "@opencode/ui/button"
import { useDialog } from "@opencode/ui/context/dialog"
import { Dialog, DialogBody, DialogFooter, DialogHeader, DialogTitle } from "@opencode/ui/dialog"
import { Key } from "@solid-primitives/keyed"
import { useInfiniteQuery, useQueryClient } from "@tanstack/solid-query"
import { createMemo, Match, onCleanup, Show, Switch } from "solid-js"
import { createStore } from "solid-js/store"
import { useLanguage } from "@/runtime/i18n/language"
import { ServerConnection, serverName } from "@/runtime/server/registry"
import { useGlobal } from "@/runtime/server/runtime"
import { sessionTitle } from "@/session/title"
import { errorMessage } from "@/shell/layout/helpers"
import { showToast } from "@/shell/notifications/toast"
import { useNavigation } from "./controller"

export default function AgentAutomations(props: { server: ServerConnection.Any }) {
  const language = useLanguage()
  const global = useGlobal()
  const navigation = useNavigation()
  const dialog = useDialog()
  const cache = useQueryClient()
  const key = () => ServerConnection.key(props.server)
  const queryKey = () => ["server-automation-overview", key()] as const
  const health = () => global.servers.health[key()]
  const supported = () =>
    ServerCapabilities.supports(health()?.capabilities, ServerCapabilities.Feature.automationOverview)
  const ready = () => !!health()?.healthy && supported()
  const api = () => global.ensureServerCtx(props.server).sdk.api
  const [pending, setPending] = createStore<Record<string, boolean | undefined>>({})
  const lifetime = { active: true }
  onCleanup(() => (lifetime.active = false))
  const query = useInfiniteQuery(() => ({
    queryKey: queryKey(),
    initialPageParam: undefined as string | undefined,
    queryFn: ({ signal, pageParam }) => api().server.automations({ cursor: pageParam }, { signal }),
    getNextPageParam: (page) => page.next,
    enabled: ready(),
    staleTime: 15_000,
    retry: false,
  }))
  const items = createMemo(() => query.data?.pages.flatMap((page) => page.data) ?? [])
  const perform = async (item: AutomationOverview, operation: () => Promise<unknown>) => {
    if (!lifetime.active || pending[item.id]) return
    setPending(item.id, true)
    try {
      await operation()
    } catch (error) {
      showToast({
        title: language.t("agents.automations.actionFailed"),
        description: errorMessage(error, language.t("common.requestFailed")),
      })
    } finally {
      setPending(item.id, undefined)
    }
  }
  const open = (item: AutomationOverview) => {
    void perform(item, async () => {
      const server = props.server
      const session = await api().session.get({ sessionID: item.sessionID })
      if (lifetime.active) navigation.session.open(session, { server })
    })
  }
  const control = (item: AutomationOverview) => {
    void perform(item, async () => {
      await api().automation.control({ sessionID: item.sessionID, automationID: item.id, enabled: !item.enabled })
      await cache.invalidateQueries({ queryKey: queryKey() })
    })
  }
  const remove = (item: AutomationOverview) => {
    dialog.show(() => (
      <Dialog>
        <DialogHeader>
          <DialogTitle>{language.t("agents.automations.removeTitle")}</DialogTitle>
        </DialogHeader>
        <DialogBody>{language.t("agents.automations.removeDescription", { name: item.title })}</DialogBody>
        <DialogFooter>
          <Button variant="ghost" onClick={() => dialog.close()}>
            {language.t("common.cancel")}
          </Button>
          <Button
            variant="danger"
            onClick={() => {
              dialog.close()
              void perform(item, async () => {
                await api().automation.remove({ sessionID: item.sessionID, automationID: item.id })
                await cache.invalidateQueries({ queryKey: queryKey() })
              })
            }}
          >
            {language.t("agents.automations.remove")}
          </Button>
        </DialogFooter>
      </Dialog>
    ))
  }
  return (
    <div role="group" aria-label={serverName(props.server)} class="text-13-regular leading-[var(--line-height-base)]">
      <Switch>
        <Match when={!health() || health()?.checking}>
          <p role="status">{language.t("agents.loading")}</p>
        </Match>
        <Match when={!health()?.healthy}>
          <p role="alert">{language.t("agents.automations.unavailable")}</p>
        </Match>
        <Match when={!supported()}>
          <p class="text-ink-muted">{language.t("agents.automations.unsupported")}</p>
        </Match>
        <Match when={ready()}>
          <div class="mb-2 flex justify-end">
            <Button size="small" variant="outline" disabled={query.isFetching} onClick={() => void query.refetch()}>
              {language.t("agents.automations.refresh")}
            </Button>
          </div>
          <Show when={query.isError}>
            <p role="alert">{language.t("agents.automations.unavailable")}</p>
          </Show>
          <Show when={query.isPending}>
            <p role="status">{language.t("agents.loading")}</p>
          </Show>
          <Show when={query.isSuccess && !items().length}>
            <p class="text-ink-muted">{language.t("agents.automations.empty")}</p>
          </Show>
          <Show when={items().length}>
            <ul class="m-0 list-none divide-y divide-v2-border-border-base rounded-md border border-v2-border-border-base p-0">
              <Key each={items()} by={(item) => item.id}>
                {(item) => {
                  const ended = () => item().trigger === "once" && item().nextAt === null
                  return (
                    <li
                      class="flex flex-wrap items-center justify-between gap-x-4 gap-y-2 px-3 py-2"
                      aria-label={item().title}
                    >
                      <div class="min-w-0 flex-1">
                        <div class="flex flex-wrap items-baseline gap-x-2">
                          <span class="text-13-medium">{item().title}</span>
                          <span class="text-caption text-ink-muted">
                            {language.t(
                              ended()
                                ? "agents.automations.status.ended"
                                : item().enabled
                                  ? "agents.automations.status.active"
                                  : "agents.automations.status.paused",
                            )}
                          </span>
                          <Show when={item().archived}>
                            <span class="text-caption text-ink-muted">{language.t("agents.automations.archived")}</span>
                          </Show>
                        </div>
                        <div class="flex flex-wrap items-baseline gap-x-2 text-caption text-ink-muted">
                          <button
                            type="button"
                            class="min-w-0 truncate text-ink underline-offset-2 hover:underline focus-visible:underline"
                            disabled={pending[item().id]}
                            onClick={() => open(item())}
                          >
                            {sessionTitle(item().sessionTitle ?? undefined) || item().sessionID}
                          </button>
                          <span class="min-w-0 truncate" title={item().directory}>
                            {item().directory}
                          </span>
                        </div>
                        <div class="flex flex-wrap gap-x-3 text-caption text-ink-muted">
                          <Show
                            when={item().event}
                            fallback={<span>{language.t(`agents.automations.trigger.${item().trigger}`)}</span>}
                          >
                            {(event) => (
                              <span>
                                {language.t("agents.automations.event", {
                                  event: event().name,
                                  server: event().server,
                                })}
                              </span>
                            )}
                          </Show>
                          <Show when={item().conditional}>
                            <span>{language.t("agents.automations.conditional")}</span>
                          </Show>
                          <Show when={item().enabled && !item().archived && item().nextAt}>
                            {(time) => (
                              <span>
                                {language.t("agents.automations.next", { time: new Date(time()).toLocaleString() })}
                              </span>
                            )}
                          </Show>
                        </div>
                      </div>
                      <div class="flex shrink-0 gap-1">
                        <Show when={!ended() && (item().enabled || !item().archived)}>
                          <Button
                            variant="outline"
                            size="small"
                            disabled={pending[item().id]}
                            onClick={() => control(item())}
                          >
                            {language.t(item().enabled ? "agents.automations.pause" : "agents.automations.resume")}
                          </Button>
                        </Show>
                        <Button
                          variant="ghost"
                          size="small"
                          disabled={pending[item().id]}
                          onClick={() => remove(item())}
                        >
                          {language.t("agents.automations.remove")}
                        </Button>
                      </div>
                    </li>
                  )
                }}
              </Key>
            </ul>
          </Show>
          <Show when={query.hasNextPage}>
            <Button
              class="mt-2"
              variant="outline"
              size="small"
              disabled={query.isFetching}
              onClick={() => void query.fetchNextPage()}
            >
              {language.t("common.loadMore")}
            </Button>
          </Show>
        </Match>
      </Switch>
    </div>
  )
}

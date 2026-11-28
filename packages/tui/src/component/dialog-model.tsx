import { createMemo, createSignal, onCleanup, onMount, Show } from "solid-js"
import { TextAttributes } from "@opentui/core"
import { useLocal } from "../context/local"
import { DialogSelect } from "../ui/dialog-select"
import { useDialog } from "../ui/dialog"
import { DialogIntegration } from "./dialog-integration"
import { DialogVariant } from "./dialog-variant"
import * as fuzzysort from "fuzzysort"
import { useConnected } from "./use-connected"
import { useClient } from "../context/client"
import { useData } from "../context/data"
import { useToast } from "../ui/toast"
import { useLocation } from "../context/location"
import { useTheme } from "../context/theme"
import { ModelPresentation } from "@opencode/schema/model-presentation"
import type { ModelsDev } from "@opencode/schema/models-dev"
import { Router } from "@opencode/schema/router"

// Offer rows carry the flat model they belong to, so a pinned model listed elsewhere (favorites,
// recents) never shares a row value with its offer row.
type Value = { providerID: string; modelID: string; offerOf?: string; pinned?: boolean }

export function DialogModel(props: { providerID?: string }) {
  const local = useLocal()
  const data = useData()
  const dialog = useDialog()
  const client = useClient()
  const toast = useToast()
  const location = useLocation()
  const theme = useTheme().surface("dialog")
  const [query, setQuery] = createSignal("")
  const [refreshing, setRefreshing] = createSignal(false)
  const [catalogBusy, setCatalogBusy] = createSignal(false)
  const [catalog, setCatalog] = createSignal<ModelsDev.CatalogStatus>()
  const lifetime = new AbortController()
  onCleanup(() => lifetime.abort())
  const favoritePriority = createMemo(() => new Set(local.model.favorite().map(ModelPresentation.preferenceKey)))

  const connected = useConnected()
  const providers = createMemo(
    () => new Map((data.location.provider.list(location.ref) ?? []).map((item) => [item.id, item])),
  )
  const models = createMemo(() => data.location.model.list(location.ref) ?? [])
  // Models pinning one offer of a flat model are listed under that model's offers instead.
  const groups = createMemo(() => Router.offerGroups(models()))
  const offerKey = (providerID: string, modelID: string) => `${providerID}/${modelID}`
  const modelByKey = createMemo(() => new Map(models().map((model) => [offerKey(model.providerID, model.id), model])))
  // A pinned current model opens with its flat model's offers expanded, so the choice stays visible.
  const initial = local.model.current()
  const pinnedCurrent = initial
    ? models().find((model) => model.providerID === initial.providerID && model.id === initial.modelID)?.pinOf
    : undefined
  const [expanded, setExpanded] = createSignal<ReadonlySet<string>>(
    new Set(initial && pinnedCurrent ? [offerKey(initial.providerID, pinnedCurrent)] : []),
  )
  const toggleOffers = (value: Value) => {
    const key = offerKey(value.providerID, value.offerOf ?? value.modelID)
    const next = new Set(expanded())
    if (!next.delete(key)) next.add(key)
    setExpanded(next)
  }

  const showExtra = createMemo(() => connected() && !props.providerID)

  const sections = createMemo(() => {
    if (!showExtra()) return { options: [], keys: new Set<string>() }
    const favorites = local.model.favorite()
    const recents = local.model.recent()

    function toOptions(items: typeof favorites, category: string) {
      return items.flatMap((item) => {
        const model = modelByKey().get(offerKey(item.providerID, item.modelID))
        if (!model) return []
        const provider = providers().get(model.providerID)
        return [
          {
            key: item,
            value: { providerID: model.providerID, modelID: model.id },
            title: model.name,
            // Names differ between routed providers, so the id is searchable too.
            searchText: model.id,
            releaseDate: model.time.released,
            description: ModelPresentation.modelDescription(model, provider),
            category,
            footer: ModelPresentation.free(model) ? "Free" : undefined,
            onSelect: () => {
              onSelect(model.providerID, model.id)
            },
          },
        ]
      })
    }

    const favoriteOptions = toOptions(favorites, "Favorites")
    const recentOptions = toOptions(
      recents.filter((item) => !favoritePriority().has(ModelPresentation.preferenceKey(item))),
      "Recent",
    )

    const options = [...favoriteOptions, ...recentOptions]
    return { options, keys: new Set(options.map(({ value }) => offerKey(value.providerID, value.modelID))) }
  })

  const modelOptions = createMemo(() =>
    ModelPresentation.sortModelOptions(
      groups()
        .filter((group) => group.model.status !== "deprecated")
        .filter((group) => (props.providerID ? group.model.providerID === props.providerID : true))
        .map((group) => {
          const model = group.model
          const provider = providers().get(model.providerID)
          const key = ModelPresentation.preferenceKey({ providerID: model.providerID, modelID: model.id })
          const favorite = favoritePriority().has(key)
          const value: Value = { providerID: model.providerID, modelID: model.id }
          return {
            value,
            providerID: model.providerID,
            providerName: provider?.name ?? model.providerID,
            title: model.name,
            searchText: model.id,
            releaseDate: model.time.released,
            description: [
              ModelPresentation.modelDescription(model, provider),
              ...(favorite ? ["Favorite"] : []),
              ...(group.offers.length ? [`${group.offers.length} offers`] : []),
            ].join(" · "),
            category: connected() ? ModelPresentation.modelRoute(model, provider) : undefined,
            footer: ModelPresentation.free(model) ? "Free" : undefined,
            offers: group.offers,
            onSelect() {
              onSelect(model.providerID, model.id)
            },
          }
        }),
      connected(),
    ),
  )

  // An expanded flat model is followed by its offers; selecting a pinnable one selects its pinned model.
  const expandedOptions = createMemo(
    () =>
      new Map(
        modelOptions().flatMap((option) => {
          const key = offerKey(option.value.providerID, option.value.modelID)
          if (!option.offers.length || !expanded().has(key)) return []
          return [
            [
              key,
              [
                option,
                ...option.offers.map((entry): typeof option => {
                  const pinned = entry.model
                  return {
                    ...option,
                    value: {
                      providerID: option.value.providerID,
                      modelID: pinned?.id ?? entry.offer.id,
                      offerOf: option.value.modelID,
                      pinned: Boolean(pinned),
                    },
                    title: `  ↳ ${Router.offerRoute(entry.offer)}`,
                    description: ModelPresentation.offerDetails(entry),
                    footer: undefined,
                    offers: [],
                    onSelect() {
                      if (pinned) onSelect(pinned.providerID, pinned.id)
                    },
                  }
                }),
              ],
            ],
          ] as const
        }),
      ),
  )

  const options = createMemo(() => {
    const needle = query().trim()
    const withOffers = (items: ReturnType<typeof modelOptions>) =>
      items.flatMap((option) => {
        return expandedOptions().get(offerKey(option.value.providerID, option.value.modelID)) ?? [option]
      })

    if (needle) {
      return withOffers(
        ModelPresentation.prioritizeFavorites(
          ModelPresentation.sortModelOptions(
            fuzzysort
              .go(needle, modelOptions(), { keys: ["title", "searchText", "category", "description"] })
              .map((item) => item.obj),
            false,
          ),
          favoritePriority(),
        ),
      )
    }

    if (!connected()) return withOffers(ModelPresentation.prioritizeFavorites(modelOptions(), favoritePriority()))

    const { options, keys } = sections()
    return [
      ...options,
      ...withOffers(modelOptions().filter(({ value }) => !keys.has(offerKey(value.providerID, value.modelID)))),
    ]
  })

  const provider = createMemo(() => (props.providerID ? providers().get(props.providerID) : undefined))

  const title = createMemo(() => {
    const value = provider()
    if (!value) return "Select model"
    return value.name
  })

  function onSelect(providerID: string, modelID: string) {
    local.model.set({ providerID, modelID }, { recent: true })
    const list = local.model.variant.list()
    const cur = local.model.variant.current()
    if (cur && list.includes(cur)) {
      dialog.clear()
      return
    }
    if (list.length > 0) {
      dialog.replace(() => <DialogVariant />)
      return
    }
    dialog.clear()
  }

  // Refresh account inventories without rebuilding every service in the Location.
  const refresh = async () => {
    if (refreshing() || catalogBusy()) return
    setRefreshing(true)
    toast.show({ variant: "info", message: "Refreshing models…", duration: 30000 })
    const catalogs = [...providers().values()].filter(
      (provider) => provider.catalog && (!props.providerID || provider.id === props.providerID),
    )
    await (async () => {
      const results = catalogs.length
        ? await Promise.allSettled(
            catalogs.map((provider) =>
              client.api.provider.refresh({ providerID: provider.id, location: location.ref }),
            ),
          )
        : (await client.api.location.reload(), [])
      await data.location.sync(location.ref)
      const failed = catalogs.filter((_, index) => results[index]?.status === "rejected")
      if (failed.length === 1) {
        const result = results[catalogs.indexOf(failed[0])]
        if (result?.status === "rejected") throw result.reason
      }
      if (failed.length) throw new Error(`Could not refresh: ${failed.map((provider) => provider.name).join(", ")}`)
    })()
      .then(() => toast.show({ variant: "success", message: "Models refreshed" }))
      .catch(toast.error)
      .finally(() => setRefreshing(false))
  }

  const refreshCatalog = async () => {
    if (!catalog()?.refreshEnabled || catalogBusy() || refreshing()) return
    setCatalogBusy(true)
    try {
      const result = await client.api.server.refreshModelCatalog({ signal: lifetime.signal })
      if (lifetime.signal.aborted) return
      setCatalog(result.catalog)
      if (result.outcome === "unavailable")
        throw new Error("No source returned a valid catalog. The server kept its existing list.")
      if (result.outcome === "disabled") throw new Error("Catalog refresh is disabled on this server.")
      await data.location.sync(location.ref)
      if (!lifetime.signal.aborted)
        toast.show({
          variant: "success",
          message: result.outcome === "updated" ? "Server catalog updated" : "Server catalog checked, no changes",
        })
    } catch (error) {
      if (!lifetime.signal.aborted) toast.error(error)
    } finally {
      setCatalogBusy(false)
    }
  }

  onMount(() => {
    dialog.setSize("xlarge")
    dialog.setCentered(true)
    void client.api.server
      .modelCatalog({ signal: lifetime.signal })
      .then((result) => {
        if (!lifetime.signal.aborted) setCatalog(result)
      })
      .catch(() => undefined)
  })

  return (
    <DialogSelect<Value>
      tall
      options={options()}
      actions={[
        {
          command: "model.dialog.provider",
          title: connected() ? "Connect an integration" : "View all integrations",
          selection: "none",
          onTrigger() {
            dialog.replace(() => (
              <DialogIntegration
                onConnected={(providerID) => dialog.replace(() => <DialogModel providerID={providerID} />)}
              />
            ))
          },
        },
        {
          command: "model.dialog.refresh",
          title: refreshing() ? "Refreshing…" : "Refresh",
          disabled: refreshing() || catalogBusy(),
          selection: "none",
          onTrigger: () => void refresh(),
        },
        {
          command: "model.dialog.catalog.refresh",
          title: catalogBusy() ? "Updating catalog…" : "Update catalog",
          hidden: !catalog()?.refreshEnabled,
          disabled: catalogBusy() || refreshing(),
          selection: "none",
          onTrigger: () => void refreshCatalog(),
        },
        {
          command: "model.dialog.favorite",
          title: "Favorite",
          disabled: (option) => option?.value.pinned === false,
          onTrigger: (option) => {
            local.model.toggleFavorite({ providerID: option.value.providerID, modelID: option.value.modelID })
          },
        },
        {
          command: "model.dialog.offers",
          title: "Offers",
          hidden: !groups().some((group) => group.offers.length > 0),
          disabled: (option) =>
            !option ||
            !groups().some(
              (group) =>
                group.offers.length > 0 &&
                group.model.providerID === option.value.providerID &&
                group.model.id === (option.value.offerOf ?? option.value.modelID),
            ),
          onTrigger: (option) => toggleOffers(option.value),
        },
      ]}
      onFilter={setQuery}
      flat={true}
      virtualRows
      skipFilter={true}
      title={title()}
      titleView={
        <box flexDirection="column" flexShrink={1}>
          <text attributes={TextAttributes.BOLD} fg={theme.text.base} wrapMode="word">
            {title()}
          </text>
          <Show when={catalog()}>
            {(value) => {
              const updatedAt = () => value().updatedAt
              return (
                <text fg={theme.text.muted} wrapMode="word">
                  Catalog: {value().origin ?? catalogSource[value().source]}
                  {" · "}
                  <Show when={updatedAt()} fallback="No successful update recorded">
                    {(time) => `Last updated ${new Date(time()).toLocaleString()}`}
                  </Show>
                </text>
              )
            }}
          </Show>
        </box>
      }
      current={local.model.current()}
      focusCurrent={false}
    />
  )
}

const catalogSource = {
  remote: "Remote source",
  file: "Server file",
  cache: "Saved cache",
  bundled: "Bundled snapshot",
  empty: "No catalog loaded",
}

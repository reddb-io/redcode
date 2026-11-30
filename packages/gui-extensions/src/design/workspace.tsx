import { createMemo, createResource, Show, type Accessor } from "solid-js"
import { Button } from "@opencode/ui/button"
import { Icon } from "@opencode/ui/icon"
import { IconButton } from "@opencode/ui/icon-button"
import { Menu } from "@opencode/ui/menu"
import type { DesignCanvasAction } from "@opencode/util/design-review"
import type { Browser } from "../browser/contract"
import { createKeyed, useExtension, type MountedSession } from "../sdk"
import type definition from "./index"
import { designActivity } from "./state"

export default function DesignWorkspace(props: {
  session: MountedSession
  browser: Accessor<Browser["design"]>
  split: Accessor<boolean>
  canSplit: Accessor<boolean>
  onSplit(): void
  onClose(): void
  onExternal(): void
}) {
  const ctx = useExtension<typeof definition>()
  const Embed = ctx.embeds.View
  const info = () => props.session.server.data.session.get(props.session.id)
  const activity = createMemo(() => designActivity(props.session.server.data.session.message.list(props.session.id)))
  const [designs] = createResource(
    () => ({ id: props.session.id, activity: activity() }),
    ({ id }) => props.session.server.client.session.design.list({ sessionID: id }),
  )
  // In sessions with several designs the review owns the current document selection. Its settings show the
  // controls for that selection, while the header adds direct shortcuts for single-document sessions.
  const target = () =>
    (designs.state === "ready" || designs.state === "refreshing") && designs.latest.length === 1
      ? designs.latest[0]?.target
      : undefined
  const tab = createMemo(() => props.browser()?.tab(props.session))
  const hasEmbed = () => !!tab()?.embed && !tab()?.failed
  const ready = () => hasEmbed() && !tab()?.loading
  const action = (command: DesignCanvasAction) => props.browser()?.action(props.session, command)
  createKeyed(
    () => {
      const browser = props.browser()
      const item = tab()
      return browser && item && !item.embed ? item.id : undefined
    },
    (id) => props.browser()?.load(props.session, id),
  )

  return (
    <>
      <header
        class="flex h-12 shrink-0 items-center gap-1.5 border-b border-elevation-base-border bg-elevation-base-surface px-2.5"
        data-slot="design-workspace-header"
      >
        <span class="min-w-0 truncate text-body font-medium" title={info()?.title}>
          {info()?.title}
        </span>
        <Button size="small" variant="ghost" class="shrink-0" onClick={props.onClose}>
          {ctx.t("workspace.conversation")}
        </Button>
        <span aria-current="page" class="shrink-0 rounded-md bg-elevation-surface px-2 py-1 text-body font-medium">
          {ctx.t("tab.title")}
        </span>
        <div class="min-w-0 flex-1" />
        <Show when={tab()?.controls && target() === "app"}>
          <Button size="small" variant="ghost" disabled={!ready()} onClick={() => action("device-ios")}>
            iPhone
          </Button>
          <Button size="small" variant="ghost" disabled={!ready()} onClick={() => action("device-android")}>
            Android
          </Button>
        </Show>
        <Show when={tab()?.controls && target() === "presentation"}>
          <Button size="small" variant="ghost" disabled={!ready()} onClick={() => action("present")}>
            {ctx.t("workspace.present")}
          </Button>
        </Show>
        <Show when={tab()?.controls}>
          <Button size="small" variant="ghost" disabled={!ready()} onClick={() => action("annotate")}>
            {ctx.t("workspace.annotate")}
          </Button>
          <Button size="small" variant="ghost" disabled={!ready()} onClick={() => action("notes")}>
            {ctx.t("workspace.notes")}
          </Button>
        </Show>
        <Menu>
          <Menu.Trigger
            as={IconButton}
            size="small"
            variant="ghost-muted"
            icon={<Icon name="dot-grid" />}
            aria-label={ctx.t("workspace.more")}
          />
          <Menu.Portal>
            <Menu.Content>
              <Show when={props.canSplit()}>
                <Menu.Item onSelect={props.onSplit}>
                  {ctx.t(props.split() ? "workspace.focus" : "workspace.split")}
                </Menu.Item>
              </Show>
              <Show when={tab()?.controls}>
                <Menu.Item disabled={!ready()} onSelect={() => action("settings")}>
                  {ctx.t("workspace.settings")}
                </Menu.Item>
                <Menu.Item disabled={!ready()} onSelect={() => action("jobs")}>
                  {ctx.t("workspace.jobs")}
                </Menu.Item>
                <Show when={target() && target() !== "web"}>
                  <Menu.Item disabled={!ready()} onSelect={() => action("canvas-fit")}>
                    {ctx.t("workspace.fit")}
                  </Menu.Item>
                  <Menu.Item disabled={!ready()} onSelect={() => action("canvas-actual")}>
                    {ctx.t("workspace.actual")}
                  </Menu.Item>
                </Show>
                <Menu.Item disabled={!ready()} onSelect={() => action("approve")}>
                  {ctx.t("approve")}
                </Menu.Item>
              </Show>
              <Menu.Item onSelect={props.onExternal}>{ctx.t("review.external")}</Menu.Item>
            </Menu.Content>
          </Menu.Portal>
        </Menu>
      </header>
      <div class="relative min-h-0 min-w-0 flex-1" data-slot="design-workspace-canvas">
        <Embed class="absolute inset-0" id={tab()?.embed} visible={hasEmbed()} />
        <Show when={!hasEmbed()}>
          <div class="absolute inset-0 grid place-content-center gap-2 text-center text-text-weak" role="status">
            {tab()?.failed ? ctx.t("review.failed") : ctx.t("workspace.loading")}
            <Show when={tab()?.failed}>
              <Button size="small" variant="outline" onClick={props.onExternal}>
                {ctx.t("review.external")}
              </Button>
            </Show>
          </div>
        </Show>
      </div>
    </>
  )
}

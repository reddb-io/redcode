import { Show, createMemo } from "solid-js"
import { createMediaQuery } from "@solid-primitives/media"
import { Keybind } from "@opencode/ui/keybind"
import { Tooltip } from "@opencode/ui/tooltip"
import { useI18n } from "@opencode/ui/context/i18n"
import { ComposerEditor, ComposerEditorSelect } from "./editor/editor"
import { ComposerReasoningControl } from "./reasoning/control"
import { useSettings } from "@/settings/model"
import { ModelSelectorPopover } from "@/providers/models/select-dialog"
import { formatKeybind, useCommand } from "@/shell/commands/command"
import { useLanguage } from "@/runtime/i18n/language"
import type { ComposerModel } from "./model"
import { ComposerVoiceControl } from "./voice"
import { IntegrationConnections } from "@opencode/util/integration-connections"
import { useServerSDK } from "@/runtime/server/client"
import { serverName } from "@/runtime/server/registry"
import { useData } from "@/runtime/server/current"
import { useWorkspaceLocation } from "@/workspaces/location"

export function Composer(props: {
  class?: string
  model: ComposerModel
  borderUnderlay?: boolean
  readOnly?: boolean
  suggestionBoundary?: () => HTMLElement | undefined
}) {
  const command = useCommand()
  const language = useLanguage()

  return (
    <div class="flex flex-col gap-3">
      <ComposerEditor
        controller={props.model}
        borderUnderlay={props.borderUnderlay}
        readOnly={props.readOnly}
        class={props.class}
        modelControlsVisible={!props.model.model.loading}
        attachKeybind={command.keybindParts("file.attach")}
        attachShortcut={command.keybind("file.attach")}
        alternateKeybind={[formatKeybind("alt", language.t), "↵"]}
        exitShellKeybind={[formatKeybind("esc", language.t)]}
        suggestionBoundary={props.suggestionBoundary}
        modelControl={
          <ComposerModelControl
            loading={props.model.model.loading}
            paid={props.model.model.paid}
            title={language.t("command.model.choose")}
            keybind={command.keybindParts("model.choose")}
            model={props.model.model.selection}
            provider={props.model.model.selection.current()?.provider}
            modelName={props.model.model.selection.current()?.name ?? language.t("dialog.model.select.title")}
            onClose={props.model.restoreFocus}
          />
        }
        reasoningControl={
          <Show when={props.model.reasoning}>
            {(reasoning) => (
              <ComposerReasoningControl
                reasoning={reasoning().state}
                onStatus={() => void reasoning().status()}
                onSetup={reasoning().setup}
              />
            )}
          </Show>
        }
        permissionControl={<ComposerPermissionControl />}
        voiceControl={
          <Show when={props.model.voice}>
            {(voice) => <ComposerVoiceControl voice={voice()} disabled={props.readOnly} />}
          </Show>
        }
      />
    </div>
  )
}

function ComposerModelControl(props: {
  loading: boolean
  paid: boolean
  title: string
  keybind: string[]
  model: ComposerModel["model"]["selection"]
  provider?: { id: string; canonical?: string; name: string }
  modelName: string
  onClose: () => void
}) {
  const shouldAnimate = createMemo<boolean>((previous) => previous ?? props.loading)
  const mobile = createMediaQuery("(max-width: 767px)")
  const language = useLanguage()
  const server = useServerSDK()
  const location = useWorkspaceLocation()
  const data = useData()
  const execution = createMemo(() => {
    const selected = props.model.current()
    if (!selected) return
    const integration = data.location.integration.list(location().ref)?.find((item) => item.id === selected.provider.id)
    const account = IntegrationConnections.modelAccountLabel(integration?.connections, selected.connection)
    return [language.t("composer.execution.redcode"), account ?? selected.provider.name, serverName(server.server)]
      .filter(Boolean).join(" · ")
  })

  return (
    <Show when={!props.loading}>
      <Tooltip
        inactive={mobile()}
        placement="top"
        gutter={4}
        value={
          <>
            {props.title}
            <Keybind keys={props.keybind} variant="neutral" />
            <Show when={execution()}>{(label) => <span>{label()}</span>}</Show>
          </>
        }
      >
        <ModelSelectorPopover
          model={props.model}
          unpaid={!props.paid}
          triggerProvider={props.provider}
          triggerLabel={props.modelName}
          triggerClass={`min-w-0 max-w-[220px] justify-start !font-normal group h-7 ${shouldAnimate() ? "animate-in fade-in" : ""}`}
          onClose={props.onClose}
        />
      </Tooltip>
      <Show when={execution()}>
        {(label) => <span data-component="composer-model-execution" class="hidden truncate text-caption text-ink-muted lg:inline" title={label()}>{label()}</span>}
      </Show>
    </Show>
  )
}

/**
 * The permission mode, Codex's footer chip: ask before each permission request, or approve the ones no rule denies.
 * The mode is the app's auto-approve setting, so it holds for every session and server; the server has no
 * per-session mode, and `--yolo` stays a CLI flag.
 */
function ComposerPermissionControl() {
  const i18n = useI18n()
  const settings = useSettings()
  const command = useCommand()
  const current = () => (settings.permissions.autoApprove() ? "auto" : "ask")

  return (
    <ComposerEditorSelect
      capitalize={false}
      title={i18n.t("ui.promptInput.permission.title")}
      keybind={command.keybindParts("permissions.autoaccept")}
      options={[
        { id: "ask", label: i18n.t("ui.promptInput.permission.ask") },
        { id: "auto", label: i18n.t("ui.promptInput.permission.auto") },
      ]}
      current={current()}
      icon="shield"
      // The session's toggle command also confirms the change in a toast; other screens set it directly.
      onSelect={(id) => {
        if (id === current()) return

        if (command.options.some((option) => option.id === "permissions.autoaccept")) {
          void command.trigger("permissions.autoaccept")

          return
        }

        settings.permissions.setAutoApprove(id === "auto")
      }}
    />
  )
}

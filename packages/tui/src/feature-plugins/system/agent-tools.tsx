import { Plugin } from "@opencode/plugin/tui"
import { AgentTools } from "@opencode/schema/agent-tools"
import { Harness } from "@opencode/schema/harness"
import { Schema } from "effect"
import { createSignal, onCleanup, onMount, Show } from "solid-js"
import { createStore } from "solid-js/store"
import { DialogSelect } from "../../ui/dialog-select"
import { errorMessage } from "../../util/error"
import { IntegrationConnections } from "@opencode/util/integration-connections"

export default Plugin.define({
  id: "redcode.agent-tools",
  setup(context) {
    const controller = new AbortController()
    const [state, setState] = createStore<{
      snapshot?: AgentTools.Snapshot
      harness?: Harness.Snapshot
      busy: boolean
      view: "tools" | "capabilities" | "bindings"
    }>({ busy: false, view: "tools" })
    const load = async () => {
      const [snapshot, harness] = await Promise.all([
        context.client.agentTools.list({ signal: controller.signal }),
        context.client.harness.list({ signal: controller.signal }).catch(() => undefined),
      ])
      if (!controller.signal.aborted) {
        setState("snapshot", Schema.decodeUnknownSync(AgentTools.Snapshot)(snapshot))
        if (harness) setState("harness", Schema.decodeUnknownSync(Harness.Snapshot)(harness))
      }
    }
    const run = async (action: () => Promise<unknown>) => {
      if (state.busy) return
      setState("busy", true)
      try {
        await action()
        await load()
      } catch (error) {
        if (!controller.signal.aborted) context.ui.toast.show({ variant: "error", message: errorMessage(error) })
      } finally {
        if (!controller.signal.aborted) setState("busy", false)
      }
    }
    const current = (id: AgentTools.ID) => state.snapshot?.tools.find((tool) => tool.id === id)
    const configure = async (id: AgentTools.ID) => {
      const item = current(id)
      if (!item) return
      const answer = await context.ui.dialog.prompt({
        title: `${id}: custom ${id === "rift" ? "CLI" : "MCP"} command`,
        value: item.settings.command ? JSON.stringify(item.settings.command) : "",
        placeholder: "JSON array; leave blank for managed installation",
      })
      if (answer === undefined) return
      await run(async () => {
        const command = answer.trim()
          ? Schema.decodeUnknownSync(Schema.fromJsonString(AgentTools.Command))(answer)
          : undefined
        return context.client.agentTools.configure({
          id,
          settings: {
            enabled: item.settings.enabled,
            timeout: item.settings.timeout,
            copyAll: item.settings.copyAll,
            ...(command ? { command } : {}),
          },
        })
      })
      show()
    }
    const timeout = async (id: AgentTools.ID) => {
      const item = current(id)
      if (!item) return
      const answer = await context.ui.dialog.prompt({
        title: "Execution timeout in milliseconds",
        value: String(item.settings.timeout ?? 120_000),
      })
      if (answer === undefined) return
      await run(() =>
        context.client.agentTools.configure({ id, settings: { ...item.settings, timeout: Number(answer) } }),
      )
      show()
    }
    const initialize = async () => {
      const answer = await context.ui.dialog.prompt({
        title: "Initialize Rift source on the connected host",
        placeholder: "Absolute source directory; btrfs may convert it to a subvolume",
      })
      if (!answer?.trim()) return
      await run(() => context.client.agentTools.initialize({ directory: answer.trim() }))
      show()
    }
    const show = () => {
      if (controller.signal.aborted) return
      setState("view", "tools")
      context.ui.dialog.show(() => (
        <Show
          when={state.view !== "tools"}
          fallback={
            <DialogSelect
              title={`Agent tools · ${state.snapshot?.host.name ?? "connected host"}`}
              locked={state.busy}
              preserveSelection
              options={(state.snapshot?.tools ?? []).map((tool) => ({
                value: tool.id,
                title: tool.id,
                footer: !tool.supported
                  ? "unsupported"
                  : tool.settings.enabled
                    ? "enabled"
                    : tool.installed
                      ? "installed"
                      : "not installed",
                details: [
                  "Shared by CLI, TUI and Desktop on this host; controls use this host's desktop.",
                  ...(tool.extensionDirectory ? [`Browser extension: ${tool.extensionDirectory}`] : []),
                  ...(tool.diagnosis ? [tool.diagnosis] : []),
                ],
                detailsWrap: true,
              }))}
              onSelect={(option) => {
                const item = current(option.value)
                if (item && (item.settings.enabled || (item.supported && item.installed)))
                  void run(() =>
                    context.client.agentTools.configure({
                      id: item.id,
                      settings: { ...item.settings, enabled: !item.settings.enabled },
                    }),
                  )
              }}
              actions={[
                {
                  command: "agent-tools.capabilities",
                  title: "operational capabilities",
                  bind: "ctrl+y",
                  selection: "none",
                  hidden: !(state.snapshot?.capabilities?.length ?? 0),
                  onTrigger: () => setState("view", "capabilities"),
                },
                {
                  command: "agent-tools.bindings",
                  title: "harness bindings",
                  bind: "ctrl+b",
                  selection: "none",
                  hidden: !state.harness?.runs.some((run) => !!run.computerUse),
                  onTrigger: () => setState("view", "bindings"),
                },
                {
                  command: "agent-tools.install",
                  title: "install",
                  bind: "ctrl+i",
                  disabled: (option) => !option || !current(option.value)?.supported,
                  onTrigger: (option) => void run(() => context.client.agentTools.install({ id: option.value })),
                },
                {
                  command: "agent-tools.probe",
                  title: "diagnose",
                  bind: "ctrl+d",
                  disabled: (option) => !option || !current(option.value)?.installed,
                  onTrigger: (option) => void run(() => context.client.agentTools.probe({ id: option.value })),
                },
                {
                  command: "agent-tools.configure",
                  title: "command",
                  bind: "ctrl+e",
                  onTrigger: (option) => void configure(option.value),
                },
                { command: "agent-tools.timeout", title: "timeout", onTrigger: (option) => void timeout(option.value) },
                {
                  command: "agent-tools.copy-all",
                  title: "toggle Rift caches",
                  hidden: !current("rift")?.settings.enabled,
                  onTrigger: () => {
                    const item = current("rift")
                    if (item)
                      void run(() =>
                        context.client.agentTools.configure({
                          id: "rift",
                          settings: { ...item.settings, copyAll: !item.settings.copyAll },
                        }),
                      )
                  },
                },
                {
                  command: "agent-tools.initialize",
                  title: "initialize Rift",
                  hidden: !current("rift")?.installed || !current("rift")?.supported,
                  onTrigger: () => void initialize(),
                },
                {
                  command: "agent-tools.refresh",
                  title: "refresh",
                  selection: "none",
                  onTrigger: () => void run(load),
                },
              ]}
              footerHints={[{ title: "enter", label: "enable / disable" }]}
            />
          }
        >
          <Show
            when={state.view === "bindings"}
            fallback={
              <DialogSelect
                title={`Operational capabilities · ${state.snapshot?.host.name ?? "connected host"}`}
                preserveSelection
                options={operationalCapabilityOptions(state.snapshot?.capabilities ?? [])}
                onSelect={() => undefined}
                bindings={[
                  {
                    bind: "escape",
                    title: "Back",
                    group: "Dialog",
                    run: () => setState("view", "tools"),
                  },
                ]}
                footerHints={[{ title: "esc", label: "back" }]}
              />
            }
          >
            <DialogSelect
              title="Computer Use harness bindings"
              locked={state.busy}
              preserveSelection
              options={(state.harness?.runs ?? []).flatMap((run) =>
                run.computerUse
                  ? [
                      {
                        value: run.id,
                        title: `${run.driver} · ${run.computerUse.hostID}`,
                        footer: run.state,
                        details: [
                          run.directory,
                          `Capability: ${run.computerUse.capabilityID}`,
                          ...(run.computerUse.server ? [`Server: ${run.computerUse.server}`] : []),
                        ],
                        detailsWrap: true,
                      },
                    ]
                  : [],
              )}
              onSelect={() => undefined}
              actions={[
                {
                  command: "agent-tools.binding.revoke",
                  title: "revoke binding",
                  bind: "ctrl+x",
                  onTrigger: (option) =>
                    void run(() => context.client.harness.revokeComputerUse({ runID: option.value })),
                },
              ]}
              bindings={[
                {
                  bind: "escape",
                  title: "Back",
                  group: "Dialog",
                  run: () => setState("view", "tools"),
                },
              ]}
              footerHints={[{ title: "esc", label: "back" }]}
            />
          </Show>
        </Show>
      ))
    }
    const showExecutors = async () => {
      const result = await context.client.harness.list({ signal: controller.signal })
      if (controller.signal.aborted) return
      context.ui.dialog.show(() => (
        <DialogSelect
          title="Native executors"
          options={result.runs.map((run) => ({
            title: executionTitle(run),
            value: run.id,
            footer: run.state,
            onSelect: () =>
              context.ui.dialog.show(() => {
                const [current, setCurrent] = createSignal(run)
                const [failure, setFailure] = createSignal<string>()
                const polling = new AbortController()
                let timer: ReturnType<typeof setTimeout> | undefined
                const refresh = async () => {
                  try {
                    const detail = await context.client.harness.read({ runID: run.id }, { signal: polling.signal })
                    if (polling.signal.aborted) return
                    setCurrent(detail.run)
                    setFailure(undefined)
                  } catch (error) {
                    if (!polling.signal.aborted) setFailure(errorMessage(error))
                  } finally {
                    if (!polling.signal.aborted) timer = setTimeout(() => void refresh(), 1000)
                  }
                }
                onMount(() => void refresh())
                onCleanup(() => {
                  polling.abort()
                  clearTimeout(timer)
                })
                return (
                  <DialogSelect
                    title={executionTitle(current())}
                    skipFilter
                    options={[
                      {
                        value: "execution",
                        title: current().state,
                        details: nativeExecutionDetails(current(), failure()),
                        detailsWrap: true,
                      },
                    ]}
                  />
                )
              }),
          }))}
        />
      ))
    }
    context.ui.slot({
      append: "app",
      render: () => {
        context.keymap.layer(() => ({
          mode: "global",
          commands: [
            {
              id: "agent-tools.open",
              title: "Agent tools settings",
              group: "System",
              slash: { name: "agent-tools" },
              palette: true,
              run: () =>
                void run(async () => {
                  await load()
                  show()
                }),
            },
            {
              id: "executors.open",
              title: "Native executors",
              group: "System",
              slash: { name: "executors" },
              palette: true,
              run: () =>
                void showExecutors().catch((error) => {
                  if (!controller.signal.aborted)
                    context.ui.toast.show({ variant: "error", message: errorMessage(error) })
                }),
            },
          ],
        }))
        return null
      },
    })
    return () => controller.abort()
  },
})

const waitLabel = {
  startup: "Starting the executor",
  resume: "Resuming the native thread",
  model: "Waiting for the model",
  mcp: "Waiting for MCP startup",
  approval: "Waiting for your response",
  verification: "Waiting for account verification",
}

function executionTitle(run: Pick<Harness.Run, "driver" | "model" | "effectiveModel">) {
  return `${run.driver === "codex" ? "Codex CLI" : "Claude Code CLI"} · ${run.model ?? run.effectiveModel ?? "Default model"}`
}

export function nativeExecutionDetails(
  run: Pick<Harness.Run, "account" | "providerInstanceID" | "host" | "wait" | "modelReroute" | "detail">,
  failure?: string,
  now = Date.now(),
) {
  return [
    IntegrationConnections.executorAccountLabel(run.account) ?? run.providerInstanceID,
    run.host,
    run.wait &&
      [waitLabel[run.wait.kind], run.wait.operation, `${Math.max(0, Math.floor((now - run.wait.since) / 1000))}s`]
        .filter(Boolean)
        .join(" · "),
    run.modelReroute && `Codex used ${run.modelReroute.to}. Selected model: ${run.modelReroute.from}.`,
    run.detail,
    failure,
  ].filter((value): value is string => !!value)
}

export function operationalCapabilityOptions(capabilities: NonNullable<AgentTools.Snapshot["capabilities"]>) {
  return capabilities.map((capability) => ({
    value: capability.id,
    title: capability.name,
    category: capability.kind,
    footer: capability.status,
    details: [
      `${capability.target.type} · ${capability.target.name}`,
      `Source: ${capability.source}`,
      ...(capability.provider?.type === "plugin"
        ? [`Plugin: ${capability.provider.name ?? capability.provider.id}`]
        : []),
      `Operations: ${capability.operations.join(", ")}`,
      ...(capability.detail ? [capability.detail] : []),
    ],
    detailsWrap: true,
  }))
}

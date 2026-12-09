import { createEffect, createMemo } from "solid-js"
import { createStore } from "solid-js/store"
import type { FormInfo, PermissionRequest } from "@opencode/client/promise"
import { Vault } from "@opencode/schema/vault"
import { Option, Schema } from "effect"
import { useParams } from "@solidjs/router"
import { showToast } from "@/shell/notifications/toast"
import { useServerSDK } from "@/runtime/server/client"
import { useLanguage } from "@/runtime/i18n/language"
import { useSettings } from "@/settings/model"
import { useWorkspaceLocation } from "@/workspaces/location"
import { sessionPermissionRequest, sessionFormRequest, sessionTreeIDs } from "@/session/requests/session-request-tree"
import { createWebSearchRequest } from "./websearch"
import { createSessionBackground } from "@/session/requests/background"
import { useData } from "@/runtime/server/current"

export function createSessionRequestModel() {
  const params = useParams()
  const sdk = useWorkspaceLocation()
  const serverSDK = useServerSDK()
  const data = useData()
  const language = useLanguage()
  const settings = useSettings()
  const requestSessions = createMemo(() => sessionTreeIDs(data.session.list(), params.id), undefined, {
    equals: (before, after) => before.length === after.length && before.every((id, index) => id === after[index]),
  })
  createEffect(() => {
    const id = params.id

    if (!id || serverSDK.connection.status() !== "connected") return
    void data.shell.sync({ directory: sdk().directory }).catch(() => undefined)
  })
  createEffect(() => {
    const id = params.id

    if (!id || serverSDK.connection.status() !== "connected") return
    void Promise.all(
      requestSessions().flatMap((sessionID) => [
        data.session.form.sync(sessionID),
        data.session.permission.sync(sessionID),
      ]),
    ).catch(() => undefined)
  })

  const formRequest = createMemo((): FormInfo | undefined => {
    return sessionFormRequest(data.session.list(), data.session.form.list, params.id)
  })

  const websearch = createWebSearchRequest({
    owner: () => params.id,
    connected: () => serverSDK.connection.status() === "connected",
    request: () => {
      const form = formRequest()

      return form?.metadata?.kind === "websearch.provider" ? form : undefined
    },
    providers: async (sessionID) => {
      const session = data.session.get(sessionID) ?? (await serverSDK.api.session.get({ sessionID }))

      const result = await serverSDK.api.websearch.providers({
        location: { directory: session.location.directory },
      })

      return result.data.map((provider) => ({ value: provider.id, label: provider.name }))
    },
    reply: (input) => data.session.form.reply(input),
    events: serverSDK.event,
  })
  // Keyed on the form itself so a re-sync of the same form does not remount the dock and drop what was typed.
  const vaultRequest = createMemo(
    (): SessionVaultRequest | undefined => {
      const form = formRequest()
      if (!form) return
      const secret = decodeVaultRequest(form.metadata)
      if (Option.isNone(secret)) return
      return { form, secret: secret.value }
    },
    undefined,
    { equals: (a, b) => a?.form === b?.form },
  )
  const questionRequest = createMemo(() => {
    if (websearch.request()) return
    if (vaultRequest()) return
    const form = formRequest()

    return form?.metadata?.kind === "question" ? form : undefined
  })
  const checkpointRequest = createMemo(() => {
    const form = formRequest()
    return form?.metadata?.kind === "checkpoint" ? form : undefined
  })
  const mcpRequest = createMemo(() => {
    const form = formRequest()
    return form?.metadata?.kind === "mcp-elicitation" || form?.metadata?.kind === "form" ? form : undefined
  })

  const permissionRequest = createMemo((): PermissionRequest | undefined => {
    const request = sessionPermissionRequest(data.session.list(), data.session.permission.list, params.id)
    // A protected request (RedRouter key management) is always put to the person, even with auto-approve on.
    if (settings.permissions.autoApprove() && request?.metadata?.protected === undefined) return undefined
    return request
  })

  const blocked = createMemo(() => {
    const id = params.id

    if (!id) return false
    return (
      !!permissionRequest() ||
      !!questionRequest() ||
      !!checkpointRequest() ||
      !!mcpRequest() ||
      !!vaultRequest() ||
      !!websearch.request()
    )
  })

  const primary = () => {
    const id = params.id

    return !!id && !data.session.get(id)?.parentID
  }

  // Inside a subagent, running work is the parent's, so the header lists its siblings.
  const owner = createMemo(() => {
    const id = params.id

    if (!id) return

    return data.session.get(id)?.parentID ?? id
  })

  const running = createSessionBackground({
    sessionID: owner,
    messages: data.session.message.list,
    sessions: data.session.list,
    status: data.session.status,
    shells: () => data.shell.list({ directory: sdk().directory }),
  })
  // The header shows siblings in a child session. Its own descendants need their own scope.
  const descendants = createSessionBackground({
    sessionID: () => (primary() ? undefined : params.id),
    messages: data.session.message.list,
    sessions: data.session.list,
    status: data.session.status,
    shells: () => data.shell.list({ directory: sdk().directory }),
  })

  // Moving to the background and the extensions' background list stay with the primary session's own work.
  const blocking = createMemo(() => (primary() ? running.blocking() : []))
  const tasks = createMemo(() => (primary() ? running.tasks() : []))

  const moveToBackground = async () => {
    if (!primary()) return
    const sessionID = params.id

    if (!sessionID) return
    await serverSDK.api.session.background({ sessionID }).catch((error) => {
      showToast({
        title: language.t("common.requestFailed"),
        description: error instanceof Error ? error.message : String(error),
      })
    })
  }

  const [store, setStore] = createStore<{ responding: string | undefined }>({ responding: undefined })

  const permissionResponding = createMemo(() => {
    const perm = permissionRequest()

    if (!perm) return false

    return store.responding === perm.id
  })

  const decide = (response: "once" | "always" | "reject") => {
    const perm = permissionRequest()

    if (!perm) return

    if (store.responding === perm.id) return

    setStore("responding", perm.id)
    serverSDK.api.permission
      .reply({ sessionID: perm.sessionID, requestID: perm.id, decision: response })
      .catch((error) => {
        showToast({
          title: language.t("common.requestFailed"),
          description: error instanceof Error ? error.message : String(error),
        })
      })
      .finally(() => {
        setStore("responding", (id) => (id === perm.id ? undefined : id))
      })
  }

  return {
    blocked,
    questionRequest,
    checkpointRequest,
    mcpRequest,
    vaultRequest,
    websearch,
    permissionRequest,
    permissionResponding,
    background: {
      blocking,
      tasks,
      running: { sessionID: owner, blocking: running.blocking, tasks: running.tasks },
      activity: {
        blocking: () => (primary() ? running.blocking() : descendants.blocking()),
        tasks: () => (primary() ? running.tasks() : descendants.tasks()),
      },
      move: moveToBackground,
    },
    decide,
  }
}

export type SessionRequestModel = ReturnType<typeof createSessionRequestModel>

/** A pending `vault_request` form with its decoded metadata: which secret the agent asks for and why. */
export type SessionVaultRequest = { form: FormInfo; secret: Vault.FormRequest }

const decodeVaultRequest = Schema.decodeUnknownOption(Vault.FormRequest)

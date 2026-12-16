import { Harness } from "@opencode/schema/harness"
import { Schema } from "effect"
import { HttpApiEndpoint, HttpApiGroup, OpenApi } from "effect/unstable/httpapi"
import { InvalidRequestError } from "../errors.js"
import { ConsoleForbiddenError } from "../console.js"

const error = [InvalidRequestError, ConsoleForbiddenError]
const run = { runID: Schema.String }
export const HarnessGroup = HttpApiGroup.make("server.harness")
  .add(
    HttpApiEndpoint.get("harness.toolActivity", "/api/harness/tool-activity", {
      query: { cursor: Schema.optionalKey(Schema.String), runID: Schema.optionalKey(Schema.String) },
      success: Harness.ToolActivity,
      error,
    }).annotateMerge(OpenApi.annotations({ identifier: "harness.toolActivity" })),
  )
  .add(
    HttpApiEndpoint.get("harness.delegationResponse", "/api/harness/sessions/:sessionID/delegations/:requestID/response", {
      params: { sessionID: Schema.String, requestID: Schema.String },
      query: { cursor: Schema.optionalKey(Schema.String) },
      success: Schema.NullOr(Harness.DelegationResponse),
      error,
    }).annotateMerge(OpenApi.annotations({ identifier: "harness.delegationResponse" })),
  )
  .add(
    HttpApiEndpoint.get("harness.delegationActivity", "/api/harness/sessions/:sessionID/activity", {
      params: { sessionID: Schema.String },
      query: { cursor: Schema.optionalKey(Schema.String) },
      success: Harness.DelegationActivity,
      error,
    }).annotateMerge(OpenApi.annotations({ identifier: "harness.delegationActivity" })),
  )
  .add(
    HttpApiEndpoint.post("harness.reconcile", "/api/harness/runs/:runID/reconcile", {
      params: run,
      success: Harness.Run,
      error,
    }).annotateMerge(OpenApi.annotations({ identifier: "harness.reconcile" })),
  )
  .add(
    HttpApiEndpoint.post("harness.install", "/api/harness/:driver/install", {
      params: { driver: Harness.Driver },
      success: Harness.Provider,
      error,
    }).annotateMerge(OpenApi.annotations({ identifier: "harness.install" })),
  )
  .add(
    HttpApiEndpoint.delete("harness.cancelLogin", "/api/harness/:providerInstanceID/login", {
      params: { providerInstanceID: Schema.NonEmptyString },
      success: Schema.Void,
      error,
    }).annotateMerge(OpenApi.annotations({ identifier: "harness.cancelLogin" })),
  )
  .add(
    HttpApiEndpoint.get("harness.list", "/api/harness", { success: Harness.Snapshot, error }).annotateMerge(
      OpenApi.annotations({ identifier: "harness.list" }),
    ),
  )
  .add(
    HttpApiEndpoint.post("harness.configure", "/api/harness/config", {
      payload: Harness.Config,
      success: Harness.Provider,
      error,
    }).annotateMerge(OpenApi.annotations({ identifier: "harness.configure" })),
  )
  .add(
    HttpApiEndpoint.post("harness.probe", "/api/harness/:providerInstanceID/probe", {
      params: { providerInstanceID: Schema.NonEmptyString },
      success: Harness.Provider,
      error,
    }).annotateMerge(OpenApi.annotations({ identifier: "harness.probe" })),
  )
  .add(
    HttpApiEndpoint.post("harness.login", "/api/harness/:providerInstanceID/login", {
      params: { providerInstanceID: Schema.NonEmptyString },
      success: Harness.Login,
      error,
    }).annotateMerge(OpenApi.annotations({ identifier: "harness.login" })),
  )
  .add(
    HttpApiEndpoint.get("harness.loginStatus", "/api/harness/:providerInstanceID/login", {
      params: { providerInstanceID: Schema.NonEmptyString },
      success: Harness.Login,
      error,
    }).annotateMerge(OpenApi.annotations({ identifier: "harness.loginStatus" })),
  )
  .add(
    HttpApiEndpoint.post("harness.open", "/api/harness/runs", {
      payload: Harness.Open,
      success: Harness.Run,
      error,
    }).annotateMerge(OpenApi.annotations({ identifier: "harness.open" })),
  )
  .add(
    HttpApiEndpoint.post("harness.computerUseTicket", "/api/harness/runs/:runID/computer-use/ticket", {
      params: run,
      payload: Schema.Struct({ hostID: Schema.NonEmptyString }),
      success: Harness.ComputerUseTicket,
      error,
    }).annotateMerge(OpenApi.annotations({ identifier: "harness.computerUseTicket" })),
  )
  .add(
    HttpApiEndpoint.post("harness.computerUseMessage", "/api/harness/runs/:runID/computer-use/message", {
      params: run,
      payload: Harness.ComputerUseMessage,
      success: Schema.NullOr(Schema.Json),
      error,
    }).annotateMerge(OpenApi.annotations({ identifier: "harness.computerUseMessage" })),
  )
  .add(
    HttpApiEndpoint.delete("harness.revokeComputerUse", "/api/harness/runs/:runID/computer-use", {
      params: run,
      success: Harness.Run,
      error,
    }).annotateMerge(OpenApi.annotations({ identifier: "harness.revokeComputerUse" })),
  )
  .add(
    HttpApiEndpoint.get("harness.read", "/api/harness/runs/:runID", {
      params: run,
      success: Harness.Detail,
      error,
    }).annotateMerge(OpenApi.annotations({ identifier: "harness.read" })),
  )
  .add(
    HttpApiEndpoint.post("harness.prompt", "/api/harness/runs/:runID/prompt", {
      params: run,
      payload: Harness.Prompt,
      success: Schema.Void,
      error,
    }).annotateMerge(OpenApi.annotations({ identifier: "harness.prompt" })),
  )
  .add(
    HttpApiEndpoint.post("harness.answer", "/api/harness/runs/:runID/answer", {
      params: run,
      payload: Harness.Answer,
      success: Schema.Void,
      error,
    }).annotateMerge(OpenApi.annotations({ identifier: "harness.answer" })),
  )
  .add(
    HttpApiEndpoint.post("harness.interrupt", "/api/harness/runs/:runID/interrupt", {
      params: run,
      success: Schema.Void,
      error,
    }).annotateMerge(OpenApi.annotations({ identifier: "harness.interrupt" })),
  )
  .add(
    HttpApiEndpoint.post("harness.resume", "/api/harness/runs/:runID/resume", {
      params: run,
      success: Harness.Run,
      error,
    }).annotateMerge(OpenApi.annotations({ identifier: "harness.resume" })),
  )
  .add(
    HttpApiEndpoint.post("harness.fork", "/api/harness/runs/:runID/fork", {
      params: run,
      success: Harness.Run,
      error,
    }).annotateMerge(OpenApi.annotations({ identifier: "harness.fork" })),
  )
  .add(
    HttpApiEndpoint.delete("harness.close", "/api/harness/runs/:runID", {
      params: run,
      success: Schema.Void,
      error,
    }).annotateMerge(OpenApi.annotations({ identifier: "harness.close" })),
  )
  .annotateMerge(
    OpenApi.annotations({
      title: "harness",
      description: "Host-owned external coding agents. Requires infrastructure administration.",
    }),
  )

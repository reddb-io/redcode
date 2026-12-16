import { Worker } from "@opencode/schema/worker"
import { Schema } from "effect"
import { HttpApiEndpoint, HttpApiGroup, HttpApiSchema, OpenApi } from "effect/unstable/httpapi"
import { InvalidRequestError, UnauthorizedError } from "../errors.js"
import { ConsoleForbiddenError } from "../console.js"
import { HostResources } from "@opencode/schema/host-resources"
import { Memory } from "@opencode/schema/memory"

export const WORKER_TUNNEL_PATH = "/api/workers/tunnel"
export const WORKER_TUNNEL_INVITATION_HEADER = "x-redcode-worker-invitation"
export const WORKER_TUNNEL_DIRECTORIES_HEADER = "x-redcode-worker-directories"
export const WORKER_TUNNEL_ID_HEADER = "x-redcode-worker-id"
export const WORKER_TUNNEL_TOKEN_HEADER = "x-redcode-worker-token"

/** Public instructions, enrollment redemption, and worker-authenticated reverse tunnel only; every other worker operation requires host authentication. */
export function isWorkerEnrollmentRequest(method: string, url: URL) {
  return (
    (method === "POST" && url.pathname === "/api/workers/enroll") ||
    (method === "GET" && url.pathname === "/auth/worker") ||
    (method === "GET" && url.pathname === WORKER_TUNNEL_PATH)
  )
}

export const WorkersGroup = HttpApiGroup.make("server.workers")
  .add(
    HttpApiEndpoint.post("workers.plan", "/api/workers/plans", {
      payload: Worker.PlanInput,
      success: Worker.Plan,
      error: [InvalidRequestError, ConsoleForbiddenError],
    }).annotateMerge(OpenApi.annotations({ identifier: "workers.plan", summary: "Preview a distributed coding plan" })),
  )
  .add(
    HttpApiEndpoint.get("workers.plans", "/api/workers/plans", {
      success: Schema.Array(Worker.Plan),
      error: [InvalidRequestError, ConsoleForbiddenError],
    }).annotateMerge(
      OpenApi.annotations({ identifier: "workers.plans", summary: "List distributed work without patches" }),
    ),
  )
  .add(
    HttpApiEndpoint.get("workers.reviewPlan", "/api/workers/plans/:id", {
      params: { id: Worker.Name },
      success: Worker.Plan,
      error: [InvalidRequestError, ConsoleForbiddenError],
    }).annotateMerge(
      OpenApi.annotations({ identifier: "workers.reviewPlan", summary: "Review a combined candidate and its checks" }),
    ),
  )
  .add(
    HttpApiEndpoint.post("workers.advancePlan", "/api/workers/plans/:id", {
      params: { id: Worker.Name },
      payload: Worker.PlanAction,
      success: Worker.Plan,
      error: [InvalidRequestError, ConsoleForbiddenError],
    }).annotateMerge(
      OpenApi.annotations({ identifier: "workers.advancePlan", summary: "Advance the reviewed plan revision" }),
    ),
  )
  .add(
    HttpApiEndpoint.post("workers.planWorkspace", "/api/workers/plan-workspace", {
      payload: Worker.PlanWorkspace,
      success: Worker.PlanCheckout,
      error: [InvalidRequestError, ConsoleForbiddenError],
    }).annotateMerge(
      OpenApi.annotations({
        identifier: "workers.planWorkspace",
        summary: "Prepare or collect a private worker checkout",
      }),
    ),
  )
  .add(
    HttpApiEndpoint.get("workers.enrollmentPage", "/auth/worker", {
      success: Schema.String.pipe(HttpApiSchema.asText({ contentType: "text/html" })),
    }).annotateMerge(
      OpenApi.annotations({
        identifier: "workers.enrollmentPage",
        summary: "Show instructions for a worker invitation",
      }),
    ),
  )
  .add(
    HttpApiEndpoint.post("workers.invite", "/api/workers/invitations", {
      payload: Worker.InvitationRequest,
      success: Worker.Invitation,
      error: [InvalidRequestError, ConsoleForbiddenError],
    }).annotateMerge(
      OpenApi.annotations({
        identifier: "workers.invite",
        summary: "Invite a new worker with a short-lived enrollment code",
      }),
    ),
  )
  .add(
    HttpApiEndpoint.delete("workers.revokeInvitation", "/api/workers/invitations/:code", {
      params: { code: Schema.String },
      success: Schema.Void,
      error: [InvalidRequestError, ConsoleForbiddenError],
    }).annotateMerge(
      OpenApi.annotations({ identifier: "workers.revokeInvitation", summary: "Revoke an unused worker invitation" }),
    ),
  )
  .add(
    HttpApiEndpoint.post("workers.enroll", "/api/workers/enroll", {
      payload: Worker.Enrollment,
      success: Worker.Status,
      error: [InvalidRequestError, UnauthorizedError],
    }).annotateMerge(
      OpenApi.annotations({
        identifier: "workers.enroll",
        summary: "Enroll a reachable worker using a single-use invitation",
      }),
    ),
  )
  .add(
    HttpApiEndpoint.get("workers.tunnel", WORKER_TUNNEL_PATH, {
      success: Schema.Boolean,
      error: [InvalidRequestError, UnauthorizedError],
    }).annotateMerge(
      OpenApi.annotations({
        identifier: "workers.tunnel",
        summary: "Connect a NAT or Kubernetes worker over an outbound reverse WebSocket tunnel",
        transform: (operation) => ({
          ...operation,
          "x-websocket": true,
        }),
      }),
    ),
  )
  .add(
    HttpApiEndpoint.post("workers.control", "/api/workers/batches/:id/control", {
      params: { id: Worker.Name },
      payload: Worker.Control,
      success: Schema.Void,
      error: [InvalidRequestError, ConsoleForbiddenError],
    }).annotateMerge(
      OpenApi.annotations({
        identifier: "workers.control",
        summary: "Control the native harness of an assigned worker task",
      }),
    ),
  )
  .add(
    HttpApiEndpoint.get("workers.memory", "/api/workers/:id/memory", {
      params: { id: Worker.Name },
      success: Memory.Snapshot,
      error: [InvalidRequestError, ConsoleForbiddenError],
    }).annotateMerge(
      OpenApi.annotations({ identifier: "workers.memory", summary: "Sample an authorized worker's execution memory" }),
    ),
  )
  .add(
    HttpApiEndpoint.get("workers.memoryCaptures", "/api/workers/:id/memory/captures", {
      params: { id: Worker.Name },
      success: Schema.Array(Memory.Capture),
      error: [InvalidRequestError, ConsoleForbiddenError],
    }).annotateMerge(
      OpenApi.annotations({ identifier: "workers.memoryCaptures", summary: "List a worker's diagnostic captures" }),
    ),
  )
  .add(
    HttpApiEndpoint.post("workers.startMemoryCapture", "/api/workers/:id/memory/captures", {
      params: { id: Worker.Name },
      payload: Memory.CaptureStart,
      success: Memory.Capture,
      error: [InvalidRequestError, ConsoleForbiddenError],
    }).annotateMerge(
      OpenApi.annotations({ identifier: "workers.startMemoryCapture", summary: "Start a worker diagnostic capture" }),
    ),
  )
  .add(
    HttpApiEndpoint.delete("workers.cancelMemoryCapture", "/api/workers/:id/memory/captures/:captureID/run", {
      params: { id: Worker.Name, captureID: Memory.CaptureID },
      success: Memory.Capture,
      error: [InvalidRequestError, ConsoleForbiddenError],
    }).annotateMerge(
      OpenApi.annotations({ identifier: "workers.cancelMemoryCapture", summary: "Cancel a worker diagnostic capture" }),
    ),
  )
  .add(
    HttpApiEndpoint.delete("workers.deleteMemoryCapture", "/api/workers/:id/memory/captures/:captureID", {
      params: { id: Worker.Name, captureID: Memory.CaptureID },
      success: HttpApiSchema.NoContent,
      error: [InvalidRequestError, ConsoleForbiddenError],
    }).annotateMerge(
      OpenApi.annotations({ identifier: "workers.deleteMemoryCapture", summary: "Delete a worker diagnostic capture" }),
    ),
  )
  .add(
    HttpApiEndpoint.get("workers.downloadMemoryCapture", "/api/workers/:id/memory/captures/:captureID/download", {
      params: { id: Worker.Name, captureID: Memory.CaptureID },
      success: Schema.Uint8Array.pipe(HttpApiSchema.asUint8Array()),
      error: [InvalidRequestError, ConsoleForbiddenError],
    }).annotateMerge(
      OpenApi.annotations({
        identifier: "workers.downloadMemoryCapture",
        summary: "Download a worker diagnostic capture",
      }),
    ),
  )
  .add(
    HttpApiEndpoint.get("workers.resources", "/api/workers/:id/resources", {
      params: { id: Worker.Name },
      success: HostResources.Snapshot,
      error: [InvalidRequestError, ConsoleForbiddenError],
    }).annotateMerge(
      OpenApi.annotations({ identifier: "workers.resources", summary: "Sample an authorized worker's host resources" }),
    ),
  )
  .add(
    HttpApiEndpoint.get("workers.attention", "/api/workers/batches/:id/attention", {
      params: { id: Worker.Name },
      success: Worker.Inbox,
      error: [InvalidRequestError, ConsoleForbiddenError],
    }).annotateMerge(
      OpenApi.annotations({
        identifier: "workers.attention",
        summary: "Read pending requests owned by a batch's recorded assignments",
      }),
    ),
  )
  .add(
    HttpApiEndpoint.post("workers.answer", "/api/workers/batches/:id/answer", {
      params: { id: Worker.Name },
      payload: Worker.Answer,
      success: Schema.Void,
      error: [InvalidRequestError, ConsoleForbiddenError],
    }).annotateMerge(
      OpenApi.annotations({
        identifier: "workers.answer",
        summary: "Answer the original assigned worker Session's permission or question",
      }),
    ),
  )
  .add(
    HttpApiEndpoint.get("workers.list", "/api/workers", {
      success: Worker.Snapshot,
      error: [InvalidRequestError, ConsoleForbiddenError],
    }).annotateMerge(
      OpenApi.annotations({ identifier: "workers.list", summary: "Read coordinator workers and batches" }),
    ),
  )
  .add(
    HttpApiEndpoint.post("workers.local.add", "/api/workers/local", {
      payload: Worker.LocalRegistration,
      success: Worker.Status,
      error: [InvalidRequestError, ConsoleForbiddenError],
    }).annotateMerge(
      OpenApi.annotations({
        identifier: "workers.local.add",
        summary: "Enable this server's checkout for native batches",
      }),
    ),
  )
  .add(
    HttpApiEndpoint.post("workers.add", "/api/workers", {
      payload: Worker.Register,
      success: Worker.Status,
      error: [InvalidRequestError, ConsoleForbiddenError],
    }).annotateMerge(OpenApi.annotations({ identifier: "workers.add", summary: "Register an authenticated worker" })),
  )
  .add(
    HttpApiEndpoint.delete("workers.remove", "/api/workers/:id", {
      params: { id: Worker.Name },
      success: Schema.Void,
      error: [InvalidRequestError, ConsoleForbiddenError],
    }).annotateMerge(OpenApi.annotations({ identifier: "workers.remove", summary: "Remove an idle worker" })),
  )
  .add(
    HttpApiEndpoint.post("workers.probe", "/api/workers/:id/probe", {
      params: { id: Worker.Name },
      success: Worker.Status,
      error: [InvalidRequestError, ConsoleForbiddenError],
    }).annotateMerge(
      OpenApi.annotations({ identifier: "workers.probe", summary: "Check the registered worker connection" }),
    ),
  )
  .add(
    HttpApiEndpoint.post("workers.submit", "/api/workers/batches", {
      payload: Worker.Manifest,
      success: Worker.Batch,
      error: [InvalidRequestError, ConsoleForbiddenError],
    }).annotateMerge(OpenApi.annotations({ identifier: "workers.submit", summary: "Submit a persistent batch" })),
  )
  .add(
    HttpApiEndpoint.post("workers.recover", "/api/workers/batches/:id/recover", {
      params: { id: Worker.Name },
      payload: Schema.Struct({ task: Worker.Name }),
      success: Worker.Batch,
      error: [InvalidRequestError, ConsoleForbiddenError],
    }).annotateMerge(
      OpenApi.annotations({ identifier: "workers.recover", summary: "Recover the original worker admission" }),
    ),
  )
  .add(
    HttpApiEndpoint.post("workers.collect", "/api/workers/batches/:id/collect", {
      params: { id: Worker.Name },
      payload: Schema.Struct({ task: Worker.Name }),
      success: Worker.Artifact,
      error: [InvalidRequestError, ConsoleForbiddenError],
    }).annotateMerge(
      OpenApi.annotations({ identifier: "workers.collect", summary: "Collect recorded task changes for review" }),
    ),
  )

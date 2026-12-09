import { createInterface } from "node:readline"

const uri = "ui://inspector/results"
const mimeType = "text/html;profile=mcp-app"
const html = `<main><output></output></main><script>
  const send = (message) => parent.postMessage({jsonrpc: "2.0", ...message}, "*")
  addEventListener("message", ({source, data}) => {
    if (source !== parent) return
    if (data.id === 1 && data.result) send({method: "ui/notifications/initialized"})
    if (data.method === "ui/notifications/tool-result")
      document.querySelector("output").textContent = data.params.structuredContent.count + " matching records"
  })
  send({id: 1, method: "ui/initialize", params: {protocolVersion: "2026-01-26", appCapabilities: {}, appInfo: {name: "Inspector", version: "1"}}})
</script>`

for await (const line of createInterface({ input: process.stdin })) {
  const { id, method, params } = JSON.parse(line)
  if (id == null) continue
  let result
  if (method === "initialize") result = {
    protocolVersion: params.protocolVersion, serverInfo: { name: "Inspector", version: "1" },
    capabilities: { tools: {}, resources: {} },
  }
  if (method === "tools/list") result = { tools: [{
    name: "inspect", description: "Inspect the sample records",
    inputSchema: { type: "object", properties: {} }, _meta: { ui: { resourceUri: uri } },
  }] }
  if (method === "tools/call" && params.name === "inspect")
    result = { content: [{ type: "text", text: "Inspection finished" }], structuredContent: { count: 7 } }
  if (method === "resources/list") result = { resources: [{ name: "Inspector", uri, mimeType }] }
  if (method === "resources/templates/list") result = { resourceTemplates: [] }
  if (method === "resources/read" && params.uri === uri) result = { contents: [{ uri, mimeType, text: html }] }
  if (method === "ping") result = {}
  console.log(JSON.stringify({ jsonrpc: "2.0", id, ...(result ? { result } : { error: { code: -32601, message: "Unsupported method" } }) }))
}

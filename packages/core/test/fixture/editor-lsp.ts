// An isolated stdio language server for editor navigation tests.
import { createMessageConnection, StreamMessageReader, StreamMessageWriter } from "vscode-jsonrpc/node"

const connection = createMessageConnection(
  new StreamMessageReader(process.stdin),
  new StreamMessageWriter(process.stdout),
)
const range = { start: { line: 1, character: 3 }, end: { line: 1, character: 8 } }
let uri = ""
connection.onRequest("initialize", () => ({
  capabilities: { textDocumentSync: 1, documentSymbolProvider: true, workspaceSymbolProvider: true },
}))
connection.onNotification(
  "textDocument/didOpen",
  (event: { textDocument: { uri: string; version: number; text: string } }) => {
    uri = event.textDocument.uri
    const { version, text } = event.textDocument
    if (version > 0) {
      void connection.sendNotification("textDocument/publishDiagnostics", {
        uri,
        version,
        diagnostics: text.includes("broken") ? [{ range, message: "Unknown binding", severity: 1 }] : [],
      })
      void connection.sendNotification("textDocument/publishDiagnostics", {
        uri,
        version: version - 1,
        diagnostics: [{ range, message: "Obsolete diagnostic", severity: 1 }],
      })
      return
    }
    void connection.sendNotification("textDocument/publishDiagnostics", {
      uri,
      version: event.textDocument.version,
      diagnostics: [{ range, message: "Unused entry", severity: 2 }],
    })
  },
)
connection.onRequest("textDocument/documentSymbol", () => [{ name: "entry", kind: 12, range, selectionRange: range }])
connection.onRequest("workspace/symbol", (event: { query: string }) =>
  event.query === "ent" ? [{ name: "entry", kind: 12, location: { uri, range } }] : [],
)
connection.onClose(() => process.exit(0))
connection.listen()

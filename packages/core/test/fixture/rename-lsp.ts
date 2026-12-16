// Stdio-only language server for the two-file desktop fixture.
import { createMessageConnection, StreamMessageReader, StreamMessageWriter } from "vscode-jsonrpc/node"
const connection = createMessageConnection(
  new StreamMessageReader(process.stdin),
  new StreamMessageWriter(process.stdout),
)
connection.onRequest("initialize", () => ({ capabilities: { textDocumentSync: 1, renameProvider: true } }))
connection.onRequest(
  "textDocument/rename",
  (event: { textDocument: { uri: string }; position: { line: number; character: number }; newName: string }) => {
    if (
      !event.textDocument.uri.endsWith("/entry.rctest") ||
      event.position.line !== 0 ||
      event.position.character !== 0
    )
      return null
    const edit = { range: { start: { line: 0, character: 0 }, end: { line: 0, character: 5 } }, newText: event.newName }
    return {
      changes: { [event.textDocument.uri]: [edit], [new URL("second.rctest", event.textDocument.uri).href]: [edit] },
    }
  },
)
connection.onClose(() => process.exit(0))
connection.listen()

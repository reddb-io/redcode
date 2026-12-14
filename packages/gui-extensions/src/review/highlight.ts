import { Compartment } from "@codemirror/state"
import { HighlightStyle, StreamLanguage, syntaxHighlighting } from "@codemirror/language"
import { tags } from "@lezer/highlight"
import type { EditorView } from "@codemirror/view"

const style = syntaxHighlighting(
  HighlightStyle.define([
    { tag: tags.keyword, class: "cm-source-keyword" },
    { tag: tags.comment, color: "var(--syntax-comment)", fontStyle: "italic" },
    { tag: [tags.string, tags.inserted], color: "var(--syntax-string)" },
    { tag: [tags.number, tags.bool, tags.null, tags.constant(tags.name)], color: "var(--syntax-constant)" },
    { tag: [tags.typeName, tags.className, tags.tagName], color: "var(--syntax-type)" },
    { tag: [tags.function(tags.variableName), tags.definition(tags.variableName)], color: "var(--syntax-variable)" },
    { tag: [tags.propertyName, tags.attributeName], color: "var(--syntax-property)" },
    { tag: tags.deleted, color: "var(--syntax-diff-delete)" },
  ]),
)

async function grammar(extension: string) {
  switch (extension) {
    case "ts":
    case "tsx":
    case "mts":
    case "cts":
      return (await import("@codemirror/legacy-modes/mode/javascript")).typescript
    case "js":
    case "jsx":
    case "mjs":
    case "cjs":
      return (await import("@codemirror/legacy-modes/mode/javascript")).javascript
    case "json":
    case "jsonc":
      return (await import("@codemirror/legacy-modes/mode/javascript")).json
    case "rs":
      return (await import("@codemirror/legacy-modes/mode/rust")).rust
    case "py":
      return (await import("@codemirror/legacy-modes/mode/python")).python
    case "go":
      return (await import("@codemirror/legacy-modes/mode/go")).go
    case "html":
    case "htm":
    case "svelte":
      return (await import("@codemirror/legacy-modes/mode/xml")).html
    case "xml":
    case "svg":
      return (await import("@codemirror/legacy-modes/mode/xml")).xml
    case "css":
    case "scss":
      return (await import("@codemirror/legacy-modes/mode/css")).css
    case "toml":
      return (await import("@codemirror/legacy-modes/mode/toml")).toml
    case "yaml":
    case "yml":
      return (await import("@codemirror/legacy-modes/mode/yaml")).yaml
    case "bash":
    case "sh":
    case "zsh":
      return (await import("@codemirror/legacy-modes/mode/shell")).shell
    case "ps1":
      return (await import("@codemirror/legacy-modes/mode/powershell")).powerShell
    case "sql":
      return (await import("@codemirror/legacy-modes/mode/sql")).standardSQL
    case "c":
    case "h":
      return (await import("@codemirror/legacy-modes/mode/clike")).c
    case "cc":
    case "cpp":
    case "cxx":
    case "hpp":
      return (await import("@codemirror/legacy-modes/mode/clike")).cpp
    case "java":
      return (await import("@codemirror/legacy-modes/mode/clike")).java
    case "kt":
      return (await import("@codemirror/legacy-modes/mode/clike")).kotlin
    case "cs":
      return (await import("@codemirror/legacy-modes/mode/clike")).csharp
    case "dart":
      return (await import("@codemirror/legacy-modes/mode/clike")).dart
    case "diff":
    case "patch":
      return (await import("@codemirror/legacy-modes/mode/diff")).diff
  }
}

export function sourceHighlight(path: string) {
  const slot = new Compartment()
  return {
    extension: slot.of([]),
    mount(view: EditorView) {
      let alive = true
      void grammar(path.split(".").at(-1)?.toLowerCase() ?? "")
        .then((parser) => {
          if (alive && parser) view.dispatch({ effects: slot.reconfigure([StreamLanguage.define(parser), style]) })
        })
        .catch(() => {
          // Plain text stays editable if a language chunk cannot be loaded.
        })
      return () => {
        alive = false
      }
    },
  }
}

/** @jsxImportSource react */
import { useEffect, useRef, useState } from "react"
import { createRoot } from "react-dom/client"
import { ExpandableToolbar } from "@reddb-io/design-system/base/ExpandableToolbar"
import { Button } from "@reddb-io/design-system/base/Button"
import { Input } from "@reddb-io/design-system/base/Input"
import { Textarea } from "@reddb-io/design-system/base/Textarea"
import { Prose } from "@reddb-io/design-system/base/Prose"
import { Alert } from "@reddb-io/design-system/base/Alert"
import { contextText, noteCapacity, quoteLimit, sourceLabel } from "./context"

declare global {
  interface Window {
    ipc: { postMessage: (message: string) => void }
    previewEvent: (name: string, value: string) => void
  }
}
function send(command: string, value = "") {
  window.ipc.postMessage(JSON.stringify({ command, value }))
}

const empty = { note: "", quotes: [] as string[], warning: "", message: "Private preview · No agent access" }

function Toolbar() {
  const [address, setAddress] = useState("")
  const [location, setLocation] = useState("")
  const [{ note, quotes, warning, message }, setDraft] = useState(empty)
  const [expanded, setExpanded] = useState(false)
  const main = useRef<HTMLElement>(null)
  const entry = useRef<HTMLTextAreaElement>(null)
  const source = useRef("")
  useEffect(() => {
    const observer = new ResizeObserver(([entry]) => {
      send("height", String(Math.ceil(entry.target.getBoundingClientRect().height)))
    })
    observer.observe(main.current!)
    window.previewEvent = (name, value) => {
      if (name === "location") {
        if (source.current !== value) setDraft(empty)
        source.current = value
        if (value !== "about:blank") setAddress(value)
        setLocation(value)
      }
      if (name === "status") setDraft((current) => ({ ...current, warning: value }))
      if (name === "selection") {
        setDraft((current) => {
          if (!value.trim()) return { ...current, warning: "Select text in the page first." }
          if (value.length > quoteLimit)
            return { ...current, warning: "Select a shorter passage (up to 2,048 characters)." }
          const quotes = [...current.quotes, value]
          if (noteCapacity(quotes) < current.note.length)
            return { ...current, warning: "Not enough room. Shorten the note or remove a quote." }
          return { ...current, quotes, warning: "", message: "Review the selected text before copying." }
        })
        setExpanded(true)
        send("expand")
      }
    }
    send("ready")
    return () => observer.disconnect()
  }, [])
  function toggle() {
    setExpanded(!expanded)
    setDraft((current) => ({ ...current, warning: "", message: empty.message }))
  }
  function copy() {
    const field = entry.current
    if (!field) return
    const value = contextText(location, quotes, note)
    if (!value) return
    const area = document.createElement("textarea")
    area.value = value
    document.body.appendChild(area)
    area.select()
    let success = false
    try {
      success = document.execCommand("copy")
    } catch {
      // Clipboard access can be blocked by the host.
    } finally {
      area.remove()
      field.focus()
    }
    setDraft((current) => ({
      ...current,
      warning: success ? "" : "Copy unavailable. Select the text and copy manually.",
      message: success ? "Context copied. Paste it into the intended conversation." : empty.message,
    }))
  }
  return (
    <main ref={main}>
      <form
        onSubmit={(e) => {
          e.preventDefault()
          send("navigate", address.trim())
        }}
      >
        <ExpandableToolbar
          label="Browse"
          visibleActions={2}
          direction="right"
          mode="push"
          actions={[
            { id: "back", label: "Back", icon: "arrow-left-from-line", run: () => send("back") },
            { id: "forward", label: "Forward", icon: "arrow-right-from-line", run: () => send("forward") },
            { id: "reload", label: "Reload", icon: "refresh", run: () => send("reload") },
            { id: "selection", label: "Quote selection", icon: "copy", run: () => send("selection") },
            { id: "annotate", label: "Page note", icon: "pencil", pressed: expanded, run: toggle },
          ]}
        />
        <Input
          aria-label="Address"
          type="text"
          spellCheck={false}
          placeholder="https://example.com"
          value={address}
          onValueChange={(value) => {
            setAddress(value)
            setDraft((current) => ({ ...current, warning: "", message: empty.message }))
          }}
          onFocus={(e) => e.target.select()}
        />
        <Button type="submit" variant="secondary">
          Go
        </Button>
        <Button type="button" variant="ghost" onClick={toggle}>
          {expanded ? "Close note" : "Note"}
        </Button>
      </form>
      {warning ? (
        <Alert tone="warning">{warning}</Alert>
      ) : (
        <div className="status" role="status">
          {message}
        </div>
      )}
      {expanded && (
        <section>
          {quotes.length > 0 && (
            <div className="quotes" aria-label="Quoted passages">
              <Prose measure="full">
                <strong>Source</strong> {sourceLabel(location) || "Private preview"}
              </Prose>
              {quotes.map((quote, index) => (
                <div className="quote" key={index}>
                  <Prose measure="full">
                    <blockquote>{quote}</blockquote>
                  </Prose>
                  <Button
                    type="button"
                    variant="ghost"
                    aria-label={`Remove quote ${index + 1}`}
                    onClick={() =>
                      setDraft((current) => ({
                        ...current,
                        quotes: current.quotes.filter((_, i) => i !== index),
                        warning: "",
                        message: empty.message,
                      }))
                    }
                  >
                    Remove
                  </Button>
                </div>
              ))}
            </div>
          )}
          <Textarea
            placeholder="Add a page note…"
            aria-label="Page note"
            ref={entry}
            value={note}
            onValueChange={(note) => setDraft((current) => ({ ...current, note, warning: "", message: empty.message }))}
            maxLength={noteCapacity(quotes)}
          />
          <div className="actions">
            <Button type="button" variant="ghost" onClick={() => send("selection")}>
              Quote selection
            </Button>
            <Button
              type="button"
              variant="secondary"
              disabled={!quotes.length && !note.trim() && !sourceLabel(location)}
              onClick={copy}
            >
              Copy context
            </Button>
          </div>
        </section>
      )}
    </main>
  )
}
createRoot(document.querySelector("#preview")!).render(<Toolbar />)

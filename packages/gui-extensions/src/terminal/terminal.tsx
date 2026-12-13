import { withAlpha } from "@opencode/ui/theme/color"
import { useTheme } from "@opencode/ui/theme/context"
import { APPLICATION_THEME_ID } from "@opencode/ui/theme/themes/application"
import { resolveThemeVariant } from "@opencode/ui/theme/resolve"
import { resolveThemeVariantV2 } from "@opencode/ui/theme/v2/resolve"
import type { HexColor, ResolvedV2Theme } from "@opencode/ui/theme/types"
import { showToast } from "@opencode/ui/toast"
import { uuid } from "@opencode/util/uuid"
import { createPersistentPtyClient, createPtyClient, decodePersistentPtyMessage } from "@opencode/client/solid"
import type { FitAddon, Terminal as Term } from "ghostty-web"
import { Option, Predicate, Schema } from "effect"
import { type ComponentProps, createMemo, createSignal, onCleanup, onMount, splitProps } from "solid-js"
import { createKeyed, useExtension, type ServerRef } from "../sdk"
import type { TerminalModel } from "./model"
import type { LocalPTY } from "./state"
import { SerializeAddon } from "./serialize"
import { disposeIfDisposable, getHoveredLinkText, setOptionIfSupported } from "./runtime-adapters"
import { terminalKeyInput } from "./terminal-key-event"
import { terminalWriter } from "./writer"
import { findInTerminal, nextHit, type TerminalHit } from "./search"
import { persistentConnection } from "./persistent-connection"

// Serialization on unmount is a synchronous O(rows x cols) walk on the main thread and the
// result is written to localStorage or desktop state for every terminal in the workspace.
// Persisting the most recent 2k scrollback rows keeps restore fidelity for the history users
// actually scroll back through while capping teardown cost and snapshot size; the live
// terminal keeps its full 10k scrollback while mounted.
const persistedScrollbackRows = 2_000

export interface TerminalProps extends ComponentProps<"div"> {
  pty: LocalPTY
  server: ServerRef
  directory: string
  ghostty: TerminalModel["ghostty"]
  autoFocus?: boolean
  onAutoFocus?: () => void
  onSubmit?: () => void
  onCleanup?: (pty: Partial<LocalPTY> & { id: string }) => void
  onConnect?: () => void
  onConnectError?: (error: Error) => void
}

type TerminalColors = {
  background: string
  foreground: string
  cursor: string
  selectionBackground: string
}

const role = (name: string) => `var(--reddb-color-${name})`

/**
 * The terminal paints on a canvas, which cannot read CSS custom properties, so its palette is the design system's
 * Color Layer roles resolved to literals for the active Color Scheme. Hues are feedback and series roles; the
 * greyscale end of the ANSI range follows the scheme so `black` stays dark ink on light and a raised fill on dark.
 */
const DESIGN_SYSTEM_TERMINAL: Record<"light" | "dark", Record<string, string>> = {
  light: {
    background: role("elevation-sunken-surface"),
    foreground: role("foreground"),
    cursor: role("foreground"),
    selectionBackground: `color-mix(in srgb, ${role("foreground")} 18%, ${role("elevation-sunken-surface")})`,
    black: role("foreground"),
    red: role("feedback-danger-foreground"),
    green: role("feedback-success-foreground"),
    yellow: role("feedback-warning-foreground"),
    blue: role("feedback-info-foreground"),
    magenta: role("series-4"),
    cyan: role("series-3"),
    white: role("control-edge"),
    brightBlack: role("ink-muted"),
    brightRed: role("feedback-danger-foreground"),
    brightGreen: role("feedback-success-foreground"),
    brightYellow: role("feedback-warning-foreground"),
    brightBlue: role("feedback-info-foreground"),
    brightMagenta: role("series-4"),
    brightCyan: role("series-3"),
    brightWhite: role("muted"),
  },
  dark: {
    background: role("elevation-sunken-surface"),
    foreground: role("foreground"),
    cursor: role("foreground"),
    selectionBackground: `color-mix(in srgb, ${role("foreground")} 24%, ${role("elevation-sunken-surface")})`,
    black: role("elevation-raised-surface"),
    red: role("feedback-danger-foreground"),
    green: role("feedback-success-foreground"),
    yellow: role("feedback-warning-foreground"),
    blue: role("feedback-info-foreground"),
    magenta: role("series-4"),
    cyan: role("series-3"),
    white: role("ink-muted"),
    brightBlack: role("control-edge"),
    brightRed: role("feedback-danger-foreground"),
    brightGreen: role("feedback-success-foreground"),
    brightYellow: role("feedback-warning-foreground"),
    brightBlue: role("feedback-info-foreground"),
    brightMagenta: role("series-4"),
    brightCyan: role("series-3"),
    brightWhite: role("foreground"),
  },
}

let sharedColorProbe: HTMLSpanElement | undefined
let sharedColorContext: CanvasRenderingContext2D | null | undefined

/** Resolves a CSS color expression (a role, var() or color-mix()) to the hex literal the terminal canvas paints. */
function literalColor(value: string) {
  if (typeof document === "undefined" || !document.body) return undefined
  if (!sharedColorProbe) {
    sharedColorProbe = document.createElement("span")
    sharedColorProbe.style.display = "none"
  }
  sharedColorProbe.style.color = ""
  sharedColorProbe.style.color = value
  if (!sharedColorProbe.style.color) return undefined
  if (!sharedColorProbe.isConnected) document.body.appendChild(sharedColorProbe)
  const computed = getComputedStyle(sharedColorProbe).color
  if (sharedColorContext === undefined) {
    const canvas = document.createElement("canvas")
    canvas.width = 1
    canvas.height = 1
    sharedColorContext = canvas.getContext("2d")
  }
  if (!sharedColorContext) return undefined
  sharedColorContext.fillStyle = computed
  return sharedColorContext.fillStyle.startsWith("#") ? sharedColorContext.fillStyle : undefined
}

const DEFAULT_TERMINAL_COLORS = {
  light: {
    background: "#fcfcfc",
    foreground: "#211e1e",
    cursor: "#211e1e",
    selectionBackground: withAlpha("#211e1e", 0.2),
  },
  dark: {
    background: "#191515",
    foreground: "#d4d4d4",
    cursor: "#d4d4d4",
    selectionBackground: withAlpha("#d4d4d4", 0.25),
  },
} as const satisfies Record<"light" | "dark", TerminalColors>

// The server's binary control frames carry JSON such as the output cursor.
const ControlFrame = Schema.fromJsonString(Schema.Struct({ cursor: Schema.optional(Schema.Number) }))

const decodeControlFrame = Schema.decodeUnknownOption(ControlFrame)

const isHexColor = (value: string): value is HexColor => value.startsWith("#")

const debugTerminal = (...values: unknown[]) => {
  if (!import.meta.env.DEV) return
  console.debug("[terminal]", ...values)
}

const resolveV2Token = (tokens: ResolvedV2Theme, key: string) => {
  let current = tokens[key]

  for (let i = 0; i < 8 && current; i++) {
    const match = /^var\(--([^)]+)\)$/.exec(current.trim())

    if (!match) {
      const hex = current.trim()

      if (/^#[0-9a-fA-F]{8}$/.test(hex)) return hex.slice(0, 7)

      return hex
    }

    current = tokens[match[1]]
  }
}

const useTerminalUiBindings = (input: {
  container: HTMLDivElement
  term: Term
  cleanups: VoidFunction[]
  handlePointerDown: () => void
  handleLinkClick: (event: MouseEvent) => void
}) => {
  const handleCopy = (event: ClipboardEvent) => {
    const selection = input.term.getSelection()

    if (!selection) return

    const clipboard = event.clipboardData

    if (!clipboard) return

    event.preventDefault()
    clipboard.setData("text/plain", selection)
  }

  const handlePaste = (event: ClipboardEvent) => {
    const clipboard = event.clipboardData
    const text = clipboard?.getData("text/plain") ?? clipboard?.getData("text") ?? ""

    if (!text) return

    event.preventDefault()
    event.stopPropagation()
    input.term.paste(text)
  }

  const handleTextareaFocus = () => {
    input.term.options.cursorBlink = true
  }

  const handleTextareaBlur = () => {
    input.term.options.cursorBlink = false
  }

  input.container.addEventListener("copy", handleCopy, true)
  input.cleanups.push(() => input.container.removeEventListener("copy", handleCopy, true))

  input.container.addEventListener("paste", handlePaste, true)
  input.cleanups.push(() => input.container.removeEventListener("paste", handlePaste, true))

  input.container.addEventListener("pointerdown", input.handlePointerDown)
  input.cleanups.push(() => input.container.removeEventListener("pointerdown", input.handlePointerDown))

  input.container.addEventListener("click", input.handleLinkClick, {
    capture: true,
  })
  input.cleanups.push(() =>
    input.container.removeEventListener("click", input.handleLinkClick, {
      capture: true,
    }),
  )

  input.term.textarea?.addEventListener("focus", handleTextareaFocus)
  input.term.textarea?.addEventListener("blur", handleTextareaBlur)
  input.cleanups.push(() => input.term.textarea?.removeEventListener("focus", handleTextareaFocus))
  input.cleanups.push(() => input.term.textarea?.removeEventListener("blur", handleTextareaBlur))
}

const persistTerminal = (input: {
  term: Term | undefined
  addon: SerializeAddon | undefined
  cursor: number
  id: string
  onCleanup?: (pty: Partial<LocalPTY> & { id: string }) => void
}) => {
  if (!input.addon || !input.onCleanup || !input.term) return

  const buffer = (() => {
    try {
      return input.addon.serialize({ scrollback: persistedScrollbackRows })
    } catch {
      debugTerminal("failed to serialize terminal buffer")

      return ""
    }
  })()

  input.onCleanup({
    id: input.id,
    buffer,
    cursor: input.cursor,
    rows: input.term.rows,
    cols: input.term.cols,
    scrollY: input.term.getViewportY(),
  })
}

export const Terminal = (props: TerminalProps) => {
  const extension = useExtension()
  const appearance = extension.appearance
  const keybinds = extension.keybinds
  const system = extension.system
  const desktop = extension.desktop
  const theme = useTheme()
  let container!: HTMLDivElement

  const [local, others] = splitProps(props, [
    "pty",
    "server",
    "directory",
    "ghostty",
    "class",
    "classList",
    "autoFocus",
    "onAutoFocus",
    "onConnect",
    "onConnectError",
  ])

  // Intentional mount-time capture: the imperative xterm/WebSocket lifecycle needs stable values, and each
  // cached surface belongs to one workspace.
  const server = local.server
  const directory = local.directory
  const id = local.pty.id
  const restore = local.pty.buffer ?? ""
  const stored = { cols: local.pty.cols, rows: local.pty.rows }

  const restoreSize =
    restore &&
    stored.cols !== undefined &&
    Number.isSafeInteger(stored.cols) &&
    stored.cols > 0 &&
    stored.rows !== undefined &&
    Number.isSafeInteger(stored.rows) &&
    stored.rows > 0
      ? { cols: stored.cols, rows: stored.rows }
      : undefined

  const scrollY = local.pty.scrollY
  let ws: WebSocket | undefined
  let term: Term | undefined
  let findField!: HTMLInputElement
  const [finding, setFinding] = createSignal(false)
  const [matches, setMatches] = createSignal<TerminalHit[]>([])
  const [position, setPosition] = createSignal(-1)
  let searchFrame: number | undefined
  function revealMatch(position: number) {
    setPosition(position)
    const hit = matches()[position]
    const t = term
    if (!t) return
    t.clearSelection()
    if (!hit) return
    const buffer = t.buffer.active
    const bottom = Math.max(0, buffer.length - t.rows)
    const top = Math.min(bottom, Math.max(0, hit.row - Math.floor(t.rows / 2)))
    t.scrollToLine(bottom - top)
    const line = buffer.getLine(hit.row)
    let offset = 0
    let column = 0
    let start = 0
    while (line && column < line.length && offset < hit.end) {
      const cell = line.getCell(column)
      if (!cell) break
      if (offset <= hit.start) start = column
      offset += cell.getChars().length || 1
      column += Math.max(1, cell.getWidth())
    }
    if (column > start) t.select(start, hit.row - top, column - start)
  }
  function search() {
    if (searchFrame !== undefined) cancelAnimationFrame(searchFrame)
    searchFrame = requestAnimationFrame(() => {
      searchFrame = undefined
      if (!term || !finding()) return
      const hits = findInTerminal(term.buffer.active, findField.value)
      setMatches(hits)
      revealMatch(hits.length - 1)
    })
  }
  function closeSearch() {
    setFinding(false)
    setMatches([])
    revealMatch(-1)
    term?.focus()
  }
  onCleanup(() => {
    if (searchFrame !== undefined) cancelAnimationFrame(searchFrame)
  })
  let persistent: ReturnType<typeof persistentConnection> | undefined
  const attachmentID = uuid()
  let applyingCanonical = false
  let protocolIncompatible = false
  let offlineOverflow = false
  let serializeAddon: SerializeAddon
  let fitAddon: FitAddon
  let handleResize: () => void
  let fitFrame: number | undefined
  let sizeTimer: ReturnType<typeof setTimeout> | undefined
  let pendingSize: { cols: number; rows: number } | undefined
  let lastSize: { cols: number; rows: number } | undefined
  let disposed = false
  const cleanups: VoidFunction[] = []

  const start = local.pty.cursor !== undefined && Number.isSafeInteger(local.pty.cursor) ? local.pty.cursor : undefined

  let cursor = start ?? 0
  let seek = start !== undefined ? start : restore ? -1 : 0
  let output: ReturnType<typeof terminalWriter> | undefined
  let drop: VoidFunction | undefined
  let reconn: ReturnType<typeof setTimeout> | undefined
  let tries = 0
  let revealed = false

  const reveal = () => {
    if (revealed) return

    if (!serializeAddon.serializeAsText({ trimWhitespace: true })) return
    revealed = true
    container.style.opacity = "1"
  }

  const cleanup = () => {
    if (!cleanups.length) return
    const fns = cleanups.splice(0).reverse()

    for (const fn of fns) {
      try {
        fn()
      } catch (err) {
        debugTerminal("cleanup failed", err)
      }
    }
  }

  const pushSize = async (cols: number, rows: number) => {
    if (local.pty.persistent) {
      persistent?.size({ cols, rows })
      return
    }
    return server.client.pty
      .update({
        ptyID: id,
        location: { directory },
        size: { cols, rows },
      })
      .catch((err) => {
        debugTerminal("failed to sync terminal size", err)
      })
  }

  const getTerminalColors = (): TerminalColors => {
    const mode = theme.mode() === "dark" ? "dark" : "light"
    const fallback = DEFAULT_TERMINAL_COLORS[mode]
    if (theme.themeId() === APPLICATION_THEME_ID) {
      const palette = Object.fromEntries(
        Object.entries(DESIGN_SYSTEM_TERMINAL[mode]).flatMap(([name, value]) => {
          const color = literalColor(value)
          return color ? [[name, color]] : []
        }),
      )
      return { ...fallback, ...palette }
    }
    const currentTheme = theme.themes()[theme.themeId()]

    if (!currentTheme) return fallback
    const variant = mode === "dark" ? currentTheme.dark : currentTheme.light

    if (!variant?.seeds && !variant?.palette) return fallback
    const resolved = resolveThemeVariant(variant, mode === "dark")
    const text = resolved["text-stronger"] ?? fallback.foreground

    const background =
      resolveV2Token(resolveThemeVariantV2(variant, mode === "dark"), "v2-background-bg-base") ?? fallback.background

    const alpha = mode === "dark" ? 0.25 : 0.2
    const base = isHexColor(text) ? text : fallback.foreground
    const selectionBackground = withAlpha(base, alpha)

    return {
      background,
      foreground: text,
      cursor: text,
      selectionBackground,
    }
  }

  // Design system roles flip with the root's Color Scheme attribute, which the theme applies in its own effect;
  // resolve the palette again a frame after a scheme or theme change so the literals match what CSS paints.
  const [painted, setPainted] = createSignal(0)
  createKeyed(
    () => `${theme.mode()}:${theme.themeId()}`,
    () => {
      const frame = requestAnimationFrame(() => setPainted((value) => value + 1))
      onCleanup(() => cancelAnimationFrame(frame))
    },
  )
  const terminalColors = createMemo(() => {
    painted()
    return getTerminalColors()
  })

  const scheduleFit = () => {
    if (disposed) return

    if (!fitAddon) return

    if (fitFrame !== undefined) return

    fitFrame = requestAnimationFrame(() => {
      fitFrame = undefined

      if (disposed) return
      fitAddon.fit()
    })
  }

  const scheduleSize = (cols: number, rows: number) => {
    if (disposed) return

    if (lastSize?.cols === cols && lastSize?.rows === rows) {
      pendingSize = undefined

      if (sizeTimer !== undefined) clearTimeout(sizeTimer)
      sizeTimer = undefined

      return
    }

    pendingSize = { cols, rows }

    if (!lastSize) {
      lastSize = pendingSize
      void pushSize(cols, rows)

      return
    }

    if (sizeTimer !== undefined) return
    sizeTimer = setTimeout(() => {
      sizeTimer = undefined
      const next = pendingSize

      if (!next) return
      pendingSize = undefined

      if (disposed) return

      if (lastSize?.cols === next.cols && lastSize?.rows === next.rows) return
      lastSize = next
      void pushSize(next.cols, next.rows)
    }, 100)
  }

  // The terminal follows the theme and font; it is created with the current ones, so changes before then wait.
  createKeyed(
    () => ({ colors: terminalColors(), mode: theme.mode() === "dark" ? "dark" : "light" }),
    (current) => {
      if (!term) return

      setOptionIfSupported(term, "theme", current.colors)
      setOptionIfSupported(term, "colorScheme", current.mode)
    },
  )

  createKeyed(
    () => appearance.font("mono"),
    (font) => {
      if (!term) return

      setOptionIfSupported(term, "fontFamily", font)
      scheduleFit()
    },
  )

  // A new zoom refits; the first value finds no fit addon yet.
  createKeyed(
    () => desktop?.zoom(),
    () => scheduleFit(),
  )

  const focusTerminal = () => {
    const t = term

    if (!t) return
    const focus = () => (t.textarea ? t.textarea.focus({ preventScroll: true }) : t.focus())
    focus()
    setTimeout(focus, 0)
  }

  const handlePointerDown = () => {
    const activeElement = document.activeElement

    if (activeElement instanceof HTMLElement && activeElement !== container && !container.contains(activeElement)) {
      activeElement.blur()
    }

    focusTerminal()
    persistent?.interact()
  }

  const handleLinkClick = (event: MouseEvent) => {
    if (!event.shiftKey && !event.ctrlKey && !event.metaKey) return

    if (event.altKey) return

    if (event.button !== 0) return

    const t = term

    if (!t) return

    const text = getHoveredLinkText(t)

    if (!text) return

    event.preventDefault()
    event.stopImmediatePropagation()
    system.openExternal(text)
  }

  onMount(() => {
    const run = async () => {
      const loaded = await local.ghostty()

      if (disposed) return

      const mod = loaded.mod
      const g = loaded.ghostty

      const t = new mod.Terminal({
        cursorBlink: true,
        cursorStyle: "bar",
        cols: restoreSize?.cols,
        rows: restoreSize?.rows,
        fontSize: 14,
        fontFamily: appearance.font("mono"),
        allowTransparency: false,
        convertEol: false,
        theme: terminalColors(),
        scrollback: 3_000,
        ghostty: g,
      })

      cleanups.push(() => t.dispose())

      if (disposed) {
        cleanup()

        return
      }

      term = t
      if (local.pty.persistent) {
        persistent = persistentConnection({
          attachmentID,
          write: (bytes, done) =>
            t.write(bytes, () => {
              reveal()
              done()
            }),
          resize: (size) => {
            applyingCanonical = true
            try {
              t.resize(size.cols, size.rows)
            } finally {
              applyingCanonical = false
            }
          },
          send: (frame) => {
            if (ws?.readyState === WebSocket.OPEN) ws.send(frame)
          },
          overflow: () => {
            if (ws?.readyState === WebSocket.OPEN) return ws.close(4008)
            if (offlineOverflow) return
            offlineOverflow = true
            showToast({
              variant: "error",
              title: extension.t("connectionLost.title"),
              description: extension.t("connectionLost.description"),
            })
          },
          incompatible: () => {
            protocolIncompatible = true
            showToast({
              variant: "error",
              title: extension.t("connectionLost.title"),
              description: extension.t("connectionLost.description"),
            })
            ws?.close(1000)
          },
        })
      }
      setOptionIfSupported(t, "colorScheme", theme.mode() === "dark" ? "dark" : "light")
      output = terminalWriter((data, done) =>
        t.write(data, () => {
          done?.()
        }),
      )

      t.attachCustomKeyEventHandler((event) => {
        const key = event.key.toLowerCase()
        if (key === "f" && ((event.ctrlKey && event.shiftKey) || event.metaKey) && !event.altKey) {
          event.preventDefault()
          event.stopPropagation()
          setFinding(true)
          findField.focus()
          findField.select()
          search()
          return true
        }

        const input = terminalKeyInput(event)

        if (input) {
          t.input(input, true)

          return true
        }

        if (event.ctrlKey && event.shiftKey && !event.metaKey && key === "c") {
          document.execCommand("copy")

          return true
        }

        // allow for toggle terminal keybinds in parent
        return keybinds.matches("terminal.toggle", event)
      })

      const fit = new mod.FitAddon()
      const serializer = new SerializeAddon()
      cleanups.push(() => disposeIfDisposable(fit))
      t.loadAddon(serializer)
      t.loadAddon(fit)
      fitAddon = fit
      serializeAddon = serializer

      const active = document.activeElement
      t.open(container)
      useTerminalUiBindings({
        container,
        term: t,
        cleanups,
        handlePointerDown,
        handleLinkClick,
      })

      if (local.autoFocus === true) {
        focusTerminal()
        local.onAutoFocus?.()
      }

      if (local.autoFocus !== true) {
        const restoreFocus = () => {
          const current = document.activeElement

          if (current !== container && !container.contains(current)) return
          t.blur()
          t.textarea?.blur()

          if (active instanceof HTMLElement && active.isConnected) active.focus()
        }

        restoreFocus()
        const timer = setTimeout(restoreFocus, 0)
        cleanups.push(() => clearTimeout(timer))
      }

      if (typeof document !== "undefined" && document.fonts) {
        void document.fonts.ready.then(scheduleFit)
      }

      const onResize = t.onResize((size) => {
        if (applyingCanonical) return
        scheduleSize(size.cols, size.rows)
      })

      cleanups.push(() => disposeIfDisposable(onResize))

      const onData = t.onData((data) => {
        if (persistent) {
          persistent.input(data)
          return
        }
        if (ws?.readyState === WebSocket.OPEN) ws.send(data)
      })

      cleanups.push(() => disposeIfDisposable(onData))

      const onKey = t.onKey((key) => {
        if (key.key == "Enter") {
          props.onSubmit?.()
        }
      })

      cleanups.push(() => disposeIfDisposable(onKey))

      const startResize = () => {
        fit.observeResize()
        handleResize = scheduleFit
        window.addEventListener("resize", handleResize)
        cleanups.push(() => window.removeEventListener("resize", handleResize))
      }

      const write = async (data: string) => {
        // Restoring a saved terminal must obey the same rendering budget as live output.
        for (let offset = 0; offset < data.length; offset += 64 * 1024) {
          if (!output || disposed) return
          const writer = output
          await new Promise<void>((resolve) => {
            writer.push(data.slice(offset, offset + 64 * 1024))
            writer.flush(resolve)
          })
        }
      }

      if (restore && restoreSize) {
        await write(restore)
        reveal()
        fit.fit()
        scheduleSize(t.cols, t.rows)

        if (scrollY !== undefined) t.scrollToLine(scrollY)
        startResize()
      } else {
        fit.fit()
        scheduleSize(t.cols, t.rows)

        if (restore) {
          await write(restore)
          reveal()

          if (scrollY !== undefined) t.scrollToLine(scrollY)
        }

        startResize()
      }

      const once = { value: false }
      const decoder = new TextDecoder()

      if (persistent) {
        const connection = persistent
        let exited = false
        const retryPersistent = () => {
          if (disposed || exited || reconn !== undefined) return
          connection.reconnect()
          const ms = Math.min(250 * 2 ** Math.min(tries++, 4), 4_000)
          reconn = setTimeout(() => {
            reconn = undefined
            void connectPersistent().catch(retryPersistent)
          }, ms)
        }
        const connectPersistent = async () => {
          if (disposed || exited) return
          drop?.()
          const snapshot = await server.client.experimental.persistentPty.snapshot({ ptyID: id })
          if (disposed) return
          offlineOverflow = false
          connection.restore({ size: snapshot.info.size, checkpoint: snapshot.checkpoint })
          if (offlineOverflow) return
          const socket = await createPersistentPtyClient(server.client, { url: server.url }).connect({
            ptyID: id,
            cursor: snapshot.info.output.tail,
            attachmentID,
            takeover: false,
            role: "observer",
          })
          if (disposed) {
            socket.close()
            return
          }
          ws = socket
          const handleOpen = () => {
            local.onConnect?.()
          }
          const handleMessage = (event: MessageEvent) => {
            if (event.data instanceof ArrayBuffer) return connection.output(new Uint8Array(event.data))
            if (typeof event.data !== "string") return
            const decoded = decodePersistentPtyMessage(event.data)
            if (Option.isSome(decoded)) {
              if (decoded.value.type === "exited") exited = true
              if (decoded.value.type === "replay_complete") tries = 0
            }
            connection.message(event.data)
          }
          const stop = () => {
            socket.removeEventListener("open", handleOpen)
            socket.removeEventListener("message", handleMessage)
            socket.removeEventListener("close", handleClose)
            socket.removeEventListener("error", handleError)
            if (ws === socket) ws = undefined
            if (drop === stop) drop = undefined
            if (socket.readyState !== WebSocket.CLOSED && socket.readyState !== WebSocket.CLOSING) socket.close(1000)
          }
          const handleClose = () => {
            stop()
            if (!disposed && !exited && !protocolIncompatible) retryPersistent()
          }
          const handleError = () => socket.close()
          drop = stop
          socket.addEventListener("open", handleOpen)
          socket.addEventListener("message", handleMessage)
          socket.addEventListener("close", handleClose)
          socket.addEventListener("error", handleError)
        }
        void connectPersistent().catch(retryPersistent)
        return
      }

      const fail = (err: Error) => {
        if (disposed) return

        if (once.value) return

        once.value = true
        local.onConnectError?.(err)
      }

      const gone = async () => {
        return server.client.pty
          .get({ ptyID: id, location: { directory } })
          .then((result) => result.data.status === "exited")
          .catch((err) => {
            if (Predicate.isTagged(err, "PtyNotFoundError")) return true

            debugTerminal("failed to inspect terminal session", err)

            return false
          })
      }

      const retry = (err: Error) => {
        if (disposed) return

        if (reconn !== undefined) return

        const ms = Math.min(250 * 2 ** Math.min(tries, 4), 4_000)
        reconn = setTimeout(async () => {
          reconn = undefined

          if (disposed) return

          if (await gone()) {
            if (disposed) return
            fail(err)

            return
          }

          if (disposed) return
          tries += 1
          open()
        }, ms)
      }

      const open = async () => {
        if (disposed) return
        drop?.()

        const socket = await createPtyClient(server.client, { url: server.url })
          .connect({
            ptyID: id,
            location: { directory },
            cursor: seek,
          })
          .catch((err) => {
            // A failed connection does not mean the PTY exited; retry checks its status first.
            retry(err)

            return undefined
          })

        if (!socket || once.value) return

        if (disposed) {
          socket.close(1000)

          return
        }

        ws = socket

        const handleOpen = () => {
          if (disposed) return
          tries = 0
          local.onConnect?.()
          scheduleSize(t.cols, t.rows)

          if (t.getMode(2031)) t.write("\x1b[?996n")
        }

        const handleMessage = (event: MessageEvent) => {
          if (disposed || socket.readyState !== WebSocket.OPEN) return

          if (event.data instanceof ArrayBuffer) {
            const bytes = new Uint8Array(event.data)

            if (bytes[0] !== 0) return
            const meta = decodeControlFrame(decoder.decode(bytes.subarray(1)))

            if (Option.isNone(meta)) {
              debugTerminal("invalid websocket control frame")

              return
            }

            const next = meta.value.cursor

            if (next !== undefined && Number.isSafeInteger(next) && next >= 0) {
              cursor = next
              seek = next
            }

            return
          }

          // The PTY client receives binary frames as ArrayBuffers, handled above; the rest are text.
          const data = String(event.data)

          if (!data) return
          if (output && !output.push(data)) {
            // Browser clients may close only with 1000 or a private code. Reconnect at the last
            // admitted cursor: the frame that did not fit must be replayed, not skipped.
            socket.close(4008)
            return
          }

          if (!revealed) output?.flush(reveal)
          cursor += data.length
          seek = cursor
        }

        const handleError = (error: Event) => {
          if (disposed) return
          debugTerminal("websocket error", error)
        }

        const stop = () => {
          socket.removeEventListener("open", handleOpen)
          socket.removeEventListener("message", handleMessage)
          socket.removeEventListener("error", handleError)
          socket.removeEventListener("close", handleClose)

          if (ws === socket) ws = undefined

          if (drop === stop) drop = undefined

          if (socket.readyState !== WebSocket.CLOSED && socket.readyState !== WebSocket.CLOSING) socket.close(1000)
        }

        const handleClose = (event: CloseEvent) => {
          if (ws === socket) ws = undefined

          if (drop === stop) drop = undefined
          socket.removeEventListener("open", handleOpen)
          socket.removeEventListener("message", handleMessage)
          socket.removeEventListener("error", handleError)
          socket.removeEventListener("close", handleClose)

          if (disposed) return

          if (event.code === 1000) return
          retry(new Error(extension.t("connectionLost.abnormalClose", { code: event.code })))
        }

        drop = stop
        socket.addEventListener("open", handleOpen)
        socket.addEventListener("message", handleMessage)
        socket.addEventListener("error", handleError)
        socket.addEventListener("close", handleClose)
      }

      open()
    }

    void run().catch((err) => {
      if (disposed) return
      showToast({
        variant: "error",
        title: extension.t("connectionLost.title"),
        description: err instanceof Error ? err.message : extension.t("connectionLost.description"),
      })
      // A renderer or asset failure says nothing about the shell's state. Cloning here could start a second process.
    })
  })

  onCleanup(() => {
    disposed = true

    if (fitFrame !== undefined) cancelAnimationFrame(fitFrame)

    if (sizeTimer !== undefined) clearTimeout(sizeTimer)

    if (reconn !== undefined) clearTimeout(reconn)
    persistent?.dispose()
    drop?.()

    if (ws && ws.readyState !== WebSocket.CLOSED && ws.readyState !== WebSocket.CLOSING) ws.close(1000)

    const finalize = () => {
      if (!local.pty.persistent)
        persistTerminal({ term, addon: serializeAddon, cursor, id, onCleanup: props.onCleanup })
      cleanup()
    }

    if (!output) {
      finalize()

      return
    }

    output.flush(finalize)
  })

  return (
    <div class="relative size-full min-w-0 min-h-0">
    <div
      ref={container}
      data-component="terminal"
      dir="ltr"
      data-prevent-autofocus
      tabIndex={-1}
      style={{ "background-color": terminalColors().background, "caret-color": "transparent", opacity: 0 }}
      classList={{
        ...local.classList,
        "select-text": true,
        "size-full px-6 py-3 font-mono relative overflow-hidden": true,
        [local.class ?? ""]: !!local.class,
      }}
      {...others}
    />
    <div hidden={!finding()} class="absolute right-3 top-2 z-20 rounded-md bg-surface-raised-base shadow-md"
      onKeyDown={(event) => {
        event.stopPropagation()
        if (event.key === "Escape") closeSearch()
        if (event.key === "Enter" && event.target === findField && !event.isComposing) {
          event.preventDefault()
          revealMatch(nextHit(matches().length, position(), event.shiftKey ? -1 : 1))
        }
      }}>
      <div class="flex items-center gap-2 px-3 py-2 text-sm text-text-base">
        <input ref={findField} type="search" aria-label="Find in terminal" placeholder="Find in terminal" onInput={search} />
        <span aria-live="polite">{position() + 1} / {matches().length}</span>
        <button aria-label="Previous match" disabled={!matches().length} onClick={() => revealMatch(nextHit(matches().length, position(), -1))}>↑</button>
        <button aria-label="Next match" disabled={!matches().length} onClick={() => revealMatch(nextHit(matches().length, position(), 1))}>↓</button>
        <button aria-label="Close search" onClick={closeSearch}>×</button>
      </div>
    </div>
    </div>
  )
}

import { Contract, type SessionRef } from "../sdk"
import type { DesignCanvasAction } from "@opencode/util/design-review"

export type CanvasTab = {
  readonly id: string
  readonly embed?: string
  readonly loading: boolean
  readonly failed: boolean
  readonly controls: boolean
}

export interface Browser {
  /** The desktop browser pane exists for this session (the session is attached to a pane). */
  attached(session: SessionRef): boolean
  /** A workspace file (relative path) or http(s) URL can open in the pane for this session. */
  canOpen(session: SessionRef, path?: string): boolean
  /** Opens a URL (http(s) or file://) in the session's side panel, reusing a tab already at that URL. */
  open(session: SessionRef, url: string): void
  /** Opens a workspace file (relative path) as a file:// browser tab. Check `canOpen(session, path)` first. */
  openFile(session: SessionRef, path: string): void
  /** A session-owned canvas mounted in the existing browser host, outside its workbench strip. */
  readonly design?: {
    open(session: SessionRef): void
    tab(session: SessionRef): CanvasTab | undefined
    load(session: SessionRef, id: string): void
    action(session: SessionRef, action: DesignCanvasAction): void
  }
}

/** The browser extension provides this on desktop. Inactive on web or while the extension is off. */
export const Browser = Contract.define<Browser, "browser">("browser")

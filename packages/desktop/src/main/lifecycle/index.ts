export * as ApplicationLifecycle from "./index"

import { app, BrowserWindow, dialog, powerMonitor } from "electron"
import type { Event } from "electron"
import { Context, Effect, Layer } from "effect"
import { DeepLinksOpened } from "../../shared/ipc-rpc/events"
import { emitIpcEvent } from "../ipc-events"
import { DesktopLogging, scoped } from "../native/logging"
import { nativeT } from "../native/translations"
import { DesktopStorage } from "../storage"
import { safeWebContentsURL } from "../windows/state"
import {
  getLastFocusedWindow,
  getMainWindows,
  getWindowByID,
  makeMainWindows,
  onMainWindow,
  setAppQuitting,
  setRelaunchHandler,
} from "../windows"
import { marks } from "./marks"
import { initializeFirstLaunchOnboarding } from "./onboarding"
import { Shutdown } from "./shutdown"
import { consoleReturnWindow } from "./deep-link"
import { chooseBackgroundQuit, type Background, type Choice } from "./background-quit"

export interface Interface {
  readonly relaunch: () => void
  readonly quit: (alwaysAsk?: boolean) => void
  readonly watchBackground: (service: Background) => void
  readonly prepareToRestart: Effect.Effect<void>
  readonly consumeInitialDeepLinks: () => string[]
  readonly createWindow: () => BrowserWindow
  readonly restoreWindows: () => BrowserWindow[]
}

export class Service extends Context.Service<Service, Interface>()("opencode/desktop/ApplicationLifecycle") {}

const runtime = Layer.effect(
  Service,
  Effect.gen(function* () {
    const shutdown = yield* Shutdown.Service
    const storage = yield* DesktopStorage.Service
    const runFork = Effect.runForkWith(yield* Effect.context())
    const windows = yield* makeMainWindows()
    const createWindow = windows.create
    const restoreWindows = windows.restore
    const pendingDeepLinks: string[] = []
    let shutdownReady = false
    let quitState: "open" | "asking" | "closing" = "open"
    let systemStopping = false
    let background: Background | undefined
    const local = !process.env.REDCODE_DESKTOP_SERVER_URL
    const seenBackgroundNotice = () => storage.state.get("desktop-lifecycle", "background-notice") === "1"
    const prepareToRestart = shutdown.run.pipe(Effect.ensuring(Effect.sync(() => (shutdownReady = true))))

    const focusWindow = (win: BrowserWindow | null) => {
      if (!win) return

      if (win.isMinimized()) win.restore()
      win.show()
      win.focus()
    }

    const emitDeepLinks = (urls: string[]) => {
      if (!urls.length) return
      pendingDeepLinks.push(...urls)

      const target = urls.flatMap((url) => {
        const id = consoleReturnWindow(url)
        const win = id ? getWindowByID(id) : null

        return win ? [win] : []
      })[0]

      const win = target ?? getLastFocusedWindow()

      if (win) emitIpcEvent(win.webContents, new DeepLinksOpened({ urls }))

      return win
    }

    const relaunch = () => {
      quitState = "closing"
      setAppQuitting()
      runFork(
        prepareToRestart.pipe(
          Effect.ensuring(
            Effect.sync(() => {
              app.relaunch()
              app.quit()
            }),
          ),
        ),
      )
    }

    const quit = (alwaysAsk = false, parent?: BrowserWindow) => {
      if (quitState !== "open" || shutdownReady || systemStopping) return
      quitState = "asking"
      runFork(
        Effect.gen(function* () {
          const interrupted = () => quitState === "closing" || shutdownReady || systemStopping
          const decision = yield* chooseBackgroundQuit({
            local,
            alwaysAsk,
            seen: seenBackgroundNotice(),
            interrupted,
            service: background,
            choose: (owned) =>
              quitDialog(local, owned, parent).pipe(
                Effect.tapError((error) => Effect.logWarning("Desktop quit dialog could not be opened", { error })),
                Effect.orElseSucceed(() => (alwaysAsk ? "cancel" : "quit")),
              ),
            remember: () => storage.state.set("desktop-lifecycle", "background-notice", "1"),
          })
          if (interrupted()) return
          if (decision === "quit") {
            quitState = "closing"
            app.quit()
            return
          }
          quitState = "open"
          if (BrowserWindow.getAllWindows().length === 0) restoreWindows()
          if (decision === "failed")
            dialog.showErrorBox(nativeT("desktop.quit.stopFailedTitle"), nativeT("desktop.quit.stopFailedDetail"))
        }),
      )
    }

    const beforeWindowClose = (event: Event) => {
      if (process.platform === "darwin" || quitState === "closing" || shutdownReady || systemStopping) return
      if (!local || seenBackgroundNotice()) return
      const windows = getMainWindows()
      if (windows.length !== 1) return
      // Keep a native owner for the modal. Cancel keeps the existing window and renderer alive.
      event.preventDefault()
      quit(false, windows[0])
    }

    const secondInstance = (_event: Event, argv: string[]) => {
      const urls = argv.filter((arg) => arg.startsWith("redcode://"))

      if (urls.length) {
        runFork(Effect.logInfo("deep link received via second-instance", { urls }))
        focusWindow(emitDeepLinks(urls) ?? null)
      }

      if (!urls.length) focusWindow(getLastFocusedWindow())
    }

    const openUrl = (event: Event, url: string) => {
      event.preventDefault()
      runFork(Effect.logInfo("deep link received via open-url", { url }))
      focusWindow(emitDeepLinks([url]) ?? null)
    }

    const beforeQuit = (event: Event) => {
      quitState = "closing"
      setAppQuitting()

      if (shutdownReady) return
      event.preventDefault()
      runFork(prepareToRestart.pipe(Effect.ensuring(Effect.sync(() => app.quit()))))
    }

    const willQuit = () => {
      systemStopping = true
      setAppQuitting()
      runFork(shutdown.run)
    }

    const childProcessGone = (_event: Event, details: Electron.Details) => {
      runFork(scoped("utility", Effect.logError("child process gone", { details })))
    }

    const renderProcessGone = (
      _event: Event,
      webContents: Electron.WebContents,
      details: Electron.RenderProcessGoneDetails,
    ) => {
      runFork(
        scoped("window", Effect.logError("app render process gone", { url: safeWebContentsURL(webContents), details })),
      )
    }

    const signal = () => {
      systemStopping = true
      setAppQuitting()
      runFork(prepareToRestart.pipe(Effect.ensuring(Effect.sync(() => app.quit()))))
    }

    const windowAllClosed = () => {
      if (process.platform !== "darwin") app.quit()
    }

    const systemShutdown = () => {
      systemStopping = true
    }
    const wire = (window: BrowserWindow) => {
      window.on("close", beforeWindowClose)
      window.on("session-end", systemShutdown)
    }

    const activate = () => {
      if (BrowserWindow.getAllWindows().length === 0) restoreWindows()
    }

    const resetRelaunchHandler = setRelaunchHandler(relaunch)
    let windowsWired = false

    app.on("second-instance", secondInstance)
    app.on("open-url", openUrl)
    app.on("before-quit", beforeQuit)
    app.on("will-quit", willQuit)
    app.on("child-process-gone", childProcessGone)
    app.on("render-process-gone", renderProcessGone)
    const removeWindowHook = onMainWindow(wire)
    getMainWindows().forEach(wire)
    powerMonitor.on("shutdown", systemShutdown)
    process.on("SIGINT", signal)
    process.on("SIGTERM", signal)
    yield* Effect.addFinalizer(() =>
      Effect.sync(() => {
        app.off("second-instance", secondInstance)
        app.off("open-url", openUrl)
        app.off("before-quit", beforeQuit)
        app.off("will-quit", willQuit)
        app.off("child-process-gone", childProcessGone)
        app.off("render-process-gone", renderProcessGone)
        removeWindowHook()
        getMainWindows().forEach((window) => {
          window.off("close", beforeWindowClose)
          window.off("session-end", systemShutdown)
        })
        powerMonitor.off("shutdown", systemShutdown)
        app.off("window-all-closed", windowAllClosed)
        app.off("activate", activate)
        process.off("SIGINT", signal)
        process.off("SIGTERM", signal)
        resetRelaunchHandler()
      }),
    )

    return Service.of({
      relaunch,
      quit,
      watchBackground: (service) => {
        background = service
      },
      prepareToRestart,
      consumeInitialDeepLinks: () => pendingDeepLinks.splice(0),
      createWindow,
      restoreWindows: () => {
        if (!windowsWired) {
          windowsWired = true
          app.on("window-all-closed", windowAllClosed)
          app.on("activate", activate)
        }

        return restoreWindows()
      },
    })
  }),
)

function quitDialog(local: boolean, owned: boolean, parent?: BrowserWindow) {
  const options = {
    type: "info" as const,
    title: nativeT("desktop.quit.title"),
    message: nativeT(local ? "desktop.quit.local" : "desktop.quit.external"),
    detail: nativeT(owned ? "desktop.quit.ownedDetail" : "desktop.quit.sharedDetail"),
    buttons: [
      nativeT("desktop.recovery.action.quit"),
      ...(owned ? [nativeT("desktop.quit.stop")] : []),
      nativeT("desktop.quit.cancel"),
    ],
    defaultId: 0,
    cancelId: owned ? 2 : 1,
    noLink: true,
  }
  const win = parent ?? getLastFocusedWindow() ?? getMainWindows()[0]
  return Effect.tryPromise(() =>
    win && !win.isDestroyed() ? dialog.showMessageBox(win, options) : dialog.showMessageBox(options),
  ).pipe(Effect.map(({ response }): Choice => (response === 0 ? "quit" : response === 1 && owned ? "stop" : "cancel")))
}

// Storage opens after the entry module has set userData and before the renderer loads, so window
// teardown can clear a window's persisted state and every renderer request finds it ready.
const platform = Layer.mergeAll(
  DesktopLogging.layer,
  Shutdown.layer,
  DesktopStorage.layer.pipe(Layer.provide(DesktopLogging.layer)),
)

export const layer = Layer.unwrap(
  Effect.gen(function* () {
    // Decide first-launch state before the storage layer creates drafts.sqlite, which would
    // otherwise read as evidence of an earlier launch on a fresh install.
    yield* initializeFirstLaunchOnboarding(app.getPath("userData"))
    marks.onboarding = Date.now()

    return runtime.pipe(Layer.provideMerge(platform))
  }),
)

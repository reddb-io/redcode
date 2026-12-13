import { createMemoryHistory, MemoryRouter, type BaseRouterProps } from "@solidjs/router"
import { onCleanup } from "solid-js"
import { getLastActiveUrl, setLastActiveUrl } from "./route-storage"
import { threadRoute } from "../../shared/thread-window"

export function DesktopMemoryRouter(props: BaseRouterProps & { windowID: string }) {
  const history = createMemoryHistory()
  const requested = threadRoute(window.location.hash)
  const initialUrl = requested ?? getLastActiveUrl(props.windowID)
  if (requested) {
    setLastActiveUrl(props.windowID, requested)
    window.history.replaceState(window.history.state, "", window.location.pathname + window.location.search)
  }

  if (initialUrl !== "/") history.set({ value: initialUrl, replace: true, scroll: false })
  onCleanup(history.listen((value) => setLastActiveUrl(props.windowID, value)))

  return <MemoryRouter {...props} history={history} />
}

import type { PowerSaveBlocker, WebContents } from "electron"

// One OS blocker belongs to all live renderers with active work.
export function createKeepAwake(power: Pick<PowerSaveBlocker, "start" | "stop" | "isStarted">) {
  const owners = new Map<WebContents, () => void>()
  let id: number | undefined
  function stop() {
    if (id !== undefined && power.isStarted(id)) power.stop(id)
    id = undefined
  }

  function set(enabled: boolean, owner: WebContents) {
    if (!enabled) return owners.get(owner)?.()
    if (!owners.has(owner)) {
      const release = () => {
        owner.removeListener("destroyed", release)
        owner.removeListener("render-process-gone", release)
        owner.removeListener("did-navigate", release)
        owners.delete(owner)
        if (!owners.size) stop()
      }
      owners.set(owner, release)
      owner.once("destroyed", release)
      owner.once("render-process-gone", release)
      owner.once("did-navigate", release)
    }
    if (id === undefined || !power.isStarted(id)) id = power.start("prevent-app-suspension")
  }

  function releaseAll() {
    for (const release of owners.values()) release()
  }

  return { set, releaseAll }
}

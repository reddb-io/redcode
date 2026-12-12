import { powerSaveBlocker } from "electron"

let activeBlockerId: number | undefined

/**
 * Keeps the host from suspending while coding agents are actively executing turns.
 * Idempotent: calling `setKeepAwake(true)` multiple times holds a single blocker ID.
 */
export function setKeepAwake(enabled: boolean): boolean {
  if (enabled) {
    if (activeBlockerId === undefined || !powerSaveBlocker.isStarted(activeBlockerId)) {
      activeBlockerId = powerSaveBlocker.start("prevent-app-suspension")
    }
    return true
  }
  if (activeBlockerId !== undefined) {
    if (powerSaveBlocker.isStarted(activeBlockerId)) {
      powerSaveBlocker.stop(activeBlockerId)
    }
    activeBlockerId = undefined
  }
  return false
}

export function isKeepAwakeActive(): boolean {
  return activeBlockerId !== undefined && powerSaveBlocker.isStarted(activeBlockerId)
}

export function releaseKeepAwake(): void {
  setKeepAwake(false)
}

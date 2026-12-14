/** Linux includes reclaimable cache in available memory. Other hosts report free memory. */
export function memoryPressure(memory: { total: number; free: number; available?: number }) {
  return memory.total > 0 && (memory.available ?? memory.free) <= memory.total / 10
}

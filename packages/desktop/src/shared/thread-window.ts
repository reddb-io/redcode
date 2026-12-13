/** A new application window accepts only an internal session route. */
export function threadRoute(hash: string) {
  return /^#\/server\/[A-Za-z0-9_-]+\/session\/[A-Za-z0-9_-]+$/.test(hash) ? hash.slice(1) : undefined
}

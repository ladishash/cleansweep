import * as React from "react"

const listeners = new Set<() => void>()

/** A setting that is still there the next time the app starts. */
export function usePref<T extends string>(
  name: string,
  fallback: T,
  allowed: readonly T[]
): [T, (value: T) => void] {
  const key = `cleansweep.${name}`
  const value = React.useSyncExternalStore(
    (changed) => {
      listeners.add(changed)
      return () => void listeners.delete(changed)
    },
    () => {
      const saved = localStorage.getItem(key) as T | null
      return saved !== null && allowed.includes(saved) ? saved : fallback
    },
    () => fallback
  )
  return [
    value,
    (next) => {
      localStorage.setItem(key, next)
      listeners.forEach((l) => l())
    },
  ]
}

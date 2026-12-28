"use client"

import * as React from "react"
import { AppWindowIcon } from "lucide-react"

import { api } from "@/lib/api"

const icons = new Map<string, string | null>()
const listeners = new Map<string, Set<(src: string | null) => void>>()
/** Still to be read. The last one goes first. */
const pending: string[] = []
let reading = false

/** Reads icons one after another, so a long list doesn't flood the Rust side. */
async function read() {
  if (reading) return
  reading = true
  for (let id = pending.pop(); id !== undefined; id = pending.pop()) {
    if (icons.has(id)) continue
    const src = await api.appIcon(id).catch(() => null)
    icons.set(id, src)
    listeners.get(id)?.forEach((tell) => tell(src))
  }
  reading = false
}

/** What is on screen gets its icon before the rest of the list. */
let watcher: IntersectionObserver | undefined
const watched = new WeakMap<Element, string>()
function watch(box: Element, id: string) {
  watcher ??= new IntersectionObserver(
    (entries) => {
      const seen = entries.filter((e) => e.isIntersecting).reverse()
      for (const e of seen) {
        watcher!.unobserve(e.target)
        const id = watched.get(e.target)
        if (id !== undefined && !icons.has(id)) pending.push(id)
      }
      void read()
    },
    // The list scrolls inside the window, so the margin has to count there.
    { scrollMargin: "600px" } as IntersectionObserverInit
  )
  watched.set(box, id)
  watcher.observe(box)
  return () => watcher!.unobserve(box)
}

export function AppIcon({ id }: { id: string }) {
  const box = React.useRef<HTMLSpanElement>(null)
  const [src, setSrc] = React.useState(() => icons.get(id) ?? null)
  React.useEffect(() => {
    if (icons.has(id)) return
    const mine = listeners.get(id) ?? new Set()
    listeners.set(id, mine.add(setSrc))
    const stop = watch(box.current!, id)
    return () => {
      stop()
      mine.delete(setSrc)
      if (!mine.size) listeners.delete(id)
    }
  }, [id])
  return (
    <span ref={box} className="flex size-full items-center justify-center">
      {src ? (
        <img
          src={src}
          alt=""
          decoding="async"
          className="size-full object-contain"
        />
      ) : (
        <AppWindowIcon className="size-3/4 text-muted-foreground" />
      )}
    </span>
  )
}

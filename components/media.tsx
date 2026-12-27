"use client"

import * as React from "react"
import { createPortal } from "react-dom"

import { api } from "@/lib/api"
import { cn } from "@/lib/utils"

const PICTURE =
  /\.(jpe?g|jfif|png|gif|bmp|webp|tiff?|heic|heif|avif|ico|mp4|m4v|mov|mkv|avi|webm|wmv|mpe?g|3gp)$/i
const OTHER = /\.(mp3|wav|flac|m4a|aac|ogg|opus|wma|pdf|txt|md|log|csv|srt)$/i

/** Files that only get shown or played. Programs and scripts are never started from here. */
export const canOpen = (name: string) => PICTURE.test(name) || OTHER.test(name)

const cache = new Map<string, Promise<string | null>>()
let busy = 0
const waiting: (() => void)[] = []

/** A few at a time, because Windows may have to make a thumbnail first. */
function load(token: number, id: number) {
  const key = `${token}:${id}`
  const known = cache.get(key)
  if (known) return known
  const made = (async () => {
    if (busy >= 3) await new Promise<void>((go) => waiting.push(go))
    busy++
    try {
      return await api.mapThumb(token, id).catch(() => null)
    } finally {
      busy--
      waiting.shift()?.()
    }
  })()
  cache.set(key, made)
  if (cache.size > 500) cache.delete(cache.keys().next().value!)
  return made
}

const BIG = 256

/** The icon and name of a file. Pictures and videos get a thumbnail, and a bigger one under the mouse. */
export function Media({
  token,
  id,
  name,
  icon,
  className,
  children,
}: {
  token: number
  id: number
  name: string
  /** Shown while there is no thumbnail. */
  icon: React.ReactNode
  className?: string
  children: React.ReactNode
}) {
  const box = React.useRef<HTMLSpanElement>(null)
  const [src, setSrc] = React.useState<string | null>(null)
  const [at, setAt] = React.useState<{ left: number; top: number } | null>(null)
  const picture = PICTURE.test(name)

  React.useEffect(() => {
    if (!picture) return
    let alive = true
    // Only what is on screen, not all files of a long folder.
    const seen = new IntersectionObserver(([e]) => {
      if (!e.isIntersecting) return
      seen.disconnect()
      void load(token, id).then((s) => alive && setSrc(s))
    })
    seen.observe(box.current!)
    return () => {
      alive = false
      seen.disconnect()
    }
  }, [picture, token, id])

  return (
    <span
      ref={box}
      className={cn("flex min-w-0 items-center", className)}
      onMouseEnter={(e) => {
        const r = e.currentTarget.getBoundingClientRect()
        setAt({
          left: Math.min(r.right + 12, window.innerWidth - BIG - 16),
          top: Math.max(8, Math.min(r.top - 90, window.innerHeight - BIG - 16)),
        })
      }}
      onMouseLeave={() => setAt(null)}
    >
      {src ? (
        <img
          src={src}
          alt=""
          draggable={false}
          className="size-5 shrink-0 rounded-sm object-cover"
        />
      ) : (
        icon
      )}
      {children}
      {src &&
        at &&
        createPortal(
          <img
            src={src}
            alt=""
            style={{ ...at, maxWidth: BIG, maxHeight: BIG }}
            className="pointer-events-none fixed z-50 rounded-xl bg-popover p-1 shadow-lg ring-1 ring-foreground/10"
          />,
          document.body
        )}
    </span>
  )
}

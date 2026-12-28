"use client"

import * as React from "react"

import { cn } from "@/lib/utils"

/** Everything that can be dragged to another size: [normal, smallest, biggest]. Pixels, the chart in percent. */
const SIZES = {
  drives: [96, 80, 260],
  types: [208, 140, 480],
  chart: [44, 12, 78],
  share: [136, 48, 480],
  size: [80, 56, 220],
  files: [72, 48, 200],
  folders: [72, 48, 200],
  name: [320, 96, 900],
  weight: [80, 56, 220],
} as const

export type SizeName = keyof typeof SIZES

const unit = (name: SizeName) => (name === "chart" ? "%" : "px")
const key = (name: SizeName) => `cleansweep.size.${name}`
const fit = (name: SizeName, value: number) =>
  Math.min(SIZES[name][2], Math.max(SIZES[name][1], value))

function saved(name: SizeName) {
  const value = Number(localStorage.getItem(key(name)) ?? NaN)
  return Number.isFinite(value) ? fit(name, value) : SIZES[name][0]
}

// The layout reads the sizes from CSS, so dragging doesn't draw long lists again.
const apply = (name: SizeName, value: number) =>
  document.documentElement.style.setProperty(
    `--size-${name}`,
    value + unit(name)
  )

/** The CSS value of a size, also before the saved ones are read. */
export const sized = (name: SizeName) =>
  `var(--size-${name}, ${SIZES[name][0]}${unit(name)})`

/** Brings back the sizes from last time. */
export function useSavedSizes() {
  React.useLayoutEffect(() => {
    for (const name of Object.keys(SIZES) as SizeName[])
      apply(name, saved(name))
  }, [])
}

/** The edge between two panels or columns. Drag it, use the arrow keys, or double-click to get the normal size back. */
export function Grip({
  name,
  label,
  axis = "x",
  grows = 1,
  line = false,
  className,
}: {
  name: SizeName
  label: string
  axis?: "x" | "y"
  /** 1: dragging right or down makes it bigger. -1: the other way round. */
  grows?: 1 | -1
  /** A thin line, as between columns. Otherwise a short bar. */
  line?: boolean
  className?: string
}) {
  const drag = React.useRef<{ at: number; from: number; per: number } | null>(
    null
  )
  const now = React.useRef(0)
  const set = (value: number, keep: boolean) => {
    now.current = fit(name, value)
    apply(name, now.current)
    if (keep) localStorage.setItem(key(name), String(Math.round(now.current)))
  }
  return (
    <div
      role="separator"
      aria-label={label}
      aria-orientation={axis === "x" ? "vertical" : "horizontal"}
      title="Drag to resize, double-click to reset"
      tabIndex={0}
      onPointerDown={(e) => {
        if (e.button !== 0) return
        e.currentTarget.setPointerCapture(e.pointerId)
        // The chart is measured against the whole area it shares with the list.
        const area = e.currentTarget.closest("main")?.clientHeight ?? 0
        now.current = saved(name)
        drag.current = {
          at: axis === "x" ? e.clientX : e.clientY,
          from: now.current,
          per: name === "chart" && area ? 100 / area : 1,
        }
      }}
      onPointerMove={(e) => {
        const d = drag.current
        if (!d) return
        const moved = (axis === "x" ? e.clientX : e.clientY) - d.at
        set(d.from + moved * d.per * grows, false)
      }}
      onLostPointerCapture={() => {
        if (drag.current) set(now.current, true)
        drag.current = null
      }}
      onDoubleClick={() => set(SIZES[name][0], true)}
      onKeyDown={(e) => {
        const step =
          { ArrowRight: 1, ArrowDown: 1, ArrowLeft: -1, ArrowUp: -1 }[e.key] ??
          0
        if (!step || e.key.endsWith(axis === "x" ? "p" : "t")) return
        if (axis === "x" && e.key === "ArrowDown") return
        e.preventDefault()
        set(saved(name) + step * grows * (name === "chart" ? 2 : 8), true)
      }}
      className={cn(
        "absolute z-10 touch-none outline-none after:absolute after:top-1/2 after:left-1/2 after:-translate-1/2 after:rounded-full after:bg-muted-foreground/40 hover:after:bg-foreground/60 focus-visible:after:bg-foreground/60 active:after:bg-foreground/80",
        axis === "x" ? "cursor-col-resize" : "cursor-row-resize",
        axis === "y"
          ? "after:h-1 after:w-10"
          : line
            ? "after:h-3.5 after:w-px"
            : "after:h-10 after:w-1",
        className
      )}
    />
  )
}

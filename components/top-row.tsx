"use client"

import * as React from "react"
import { createPortal } from "react-dom"

/** The free part of the row with the tabs, and whether this side may use it now. */
export const TopRowPlace = React.createContext<{
  place: HTMLElement | null
  front: boolean
  /** Something short is going on, so nothing can be pressed. */
  inert: boolean
} | null>(null)

/** The title and buttons of a screen. In the main window they share a row with the tabs, elsewhere they stay where they are. */
export function TopRow({ children }: { children: React.ReactNode }) {
  const row = React.useContext(TopRowPlace)
  if (!row) return <div className="px-6 pt-4 pb-3">{children}</div>
  if (!row.place || !row.front) return null
  return createPortal(
    <div className="contents" inert={row.inert}>
      {children}
    </div>,
    row.place
  )
}

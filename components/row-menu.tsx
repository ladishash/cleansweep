"use client"

import * as React from "react"
import {
  ContextMenu,
  ContextMenuContent,
  ContextMenuTrigger,
} from "@/components/ui/context-menu"

/** One right-click menu for a whole list. Its rows carry data-row. */
export function RowMenu({
  onTarget,
  menu,
  children,
}: {
  /** Gets the row under the mouse, or null next to one. Answers whether the menu opens. */
  onTarget: (row: string | null, e: React.MouseEvent) => boolean
  menu: React.ReactNode
  children: React.ReactNode
}) {
  return (
    <ContextMenu>
      <ContextMenuTrigger
        className="contents"
        onContextMenuCapture={(e) => {
          const row = (e.target as HTMLElement).closest<HTMLElement>(
            "[data-row]"
          )
          if (onTarget(row?.dataset.row ?? null, e)) return
          e.preventDefault()
          e.stopPropagation()
        }}
      >
        {children}
      </ContextMenuTrigger>
      <ContextMenuContent className="min-w-52">{menu}</ContextMenuContent>
    </ContextMenu>
  )
}

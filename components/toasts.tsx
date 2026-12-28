"use client"

import * as React from "react"
import { TriangleAlertIcon, XIcon } from "lucide-react"

import { Button } from "@/components/ui/button"
import { Spinner } from "@/components/ui/spinner"
import type { Report } from "@/lib/api"

export type Toast = {
  id: number
  title: string
  text?: string
  /** What could not be removed. Such a note stays until it is closed. */
  failed?: Report["failed"]
  action?: { label: string; run: () => void }
}

/** Long enough to read two lines. The mouse on a note keeps it open. */
const SHOWN_FOR = 8000

/** Small notes in the corner, above the bar with buttons that some screens have at the bottom. */
export function Toasts({
  toasts,
  onClose,
  error,
  onCloseError,
  busy,
}: {
  toasts: Toast[]
  onClose: (id: number) => void
  error: string | null
  onCloseError: () => void
  /** Something short that is going on, while the screen behind it stays. */
  busy: { title: string; text: string; onCancel: () => void } | null
}) {
  return (
    <div className="pointer-events-none fixed right-4 bottom-20 z-40 flex w-88 max-w-[calc(100%-2rem)] flex-col gap-2">
      {/* These two stay in the page, because screen readers only announce changes inside them. */}
      <div role="status" className="flex flex-col gap-2 empty:hidden">
        {toasts.map((t) => (
          <Note key={t.id} toast={t} onClose={onClose} />
        ))}
        {busy && (
          <Card>
            <Spinner className="mt-0.5" />
            <Words title={busy.title} text={busy.text} />
            <Button variant="outline" size="xs" onClick={busy.onCancel}>
              Cancel
            </Button>
          </Card>
        )}
      </div>
      <div role="alert" className="empty:hidden">
        {error && (
          <Card>
            <TriangleAlertIcon className="mt-0.5 size-4 shrink-0 text-destructive" />
            <Words title={error} />
            <Close onClick={onCloseError} />
          </Card>
        )}
      </div>
    </div>
  )
}

function Note({
  toast,
  onClose,
}: {
  toast: Toast
  onClose: (id: number) => void
}) {
  const [held, setHeld] = React.useState(false)
  const failed = toast.failed ?? []
  const stays = failed.length > 0
  const { id } = toast
  const close = React.useRef(onClose)
  React.useEffect(() => {
    close.current = onClose
  })
  React.useEffect(() => {
    if (held || stays) return
    const timer = setTimeout(() => close.current(id), SHOWN_FOR)
    return () => clearTimeout(timer)
  }, [held, stays, id])
  return (
    <Card
      onMouseEnter={() => setHeld(true)}
      onMouseLeave={() => setHeld(false)}
      onFocus={() => setHeld(true)}
      onBlur={() => setHeld(false)}
    >
      <Words title={toast.title} text={toast.text}>
        {stays && (
          <ul className="mt-2 max-h-40 divide-y overflow-y-auto border-t">
            {failed.map((f, i) => (
              <li key={i} className="py-1.5 text-xs">
                <span className="block break-all select-text">{f.path}</span>
                <span className="block text-muted-foreground">{f.error}</span>
              </li>
            ))}
          </ul>
        )}
        {toast.action && (
          <Button
            variant="outline"
            size="xs"
            className="mt-2"
            onClick={toast.action.run}
          >
            {toast.action.label}
          </Button>
        )}
      </Words>
      <Close onClick={() => onClose(id)} />
    </Card>
  )
}

function Card(props: React.ComponentProps<"div">) {
  return (
    <div
      data-slot="toast"
      className="pointer-events-auto flex animate-in items-start gap-3 rounded-2xl border bg-popover p-3.5 text-popover-foreground shadow-lg duration-200 fade-in slide-in-from-bottom-2 motion-reduce:animate-none"
      {...props}
    />
  )
}

function Words({
  title,
  text,
  children,
}: {
  title: string
  text?: string
  children?: React.ReactNode
}) {
  return (
    <div className="min-w-0 flex-1">
      <p className="text-sm font-medium wrap-anywhere select-text">{title}</p>
      {text && (
        <p className="mt-0.5 text-xs wrap-anywhere text-muted-foreground">
          {text}
        </p>
      )}
      {children}
    </div>
  )
}

function Close({ onClick }: { onClick: () => void }) {
  return (
    <Button
      variant="ghost"
      size="icon-xs"
      aria-label="Close this message"
      onClick={onClick}
    >
      <XIcon />
    </Button>
  )
}

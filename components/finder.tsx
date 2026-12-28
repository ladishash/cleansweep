"use client"

import * as React from "react"
import { Dialog } from "@base-ui/react/dialog"
import { FileIcon, FolderIcon, SearchIcon } from "lucide-react"

import { AppIcon } from "@/components/app-icon"
import { api, formatSize, type Anywhere, type App } from "@/lib/api"
import { search } from "@/lib/search"
import { cn } from "@/lib/utils"

type Pick = { key: string } & (
  { app: App; file?: undefined } | { file: Anywhere; app?: undefined }
)

const NONE: App[] = []

/** One search for programs and files together, opened with Ctrl+K. */
export function Finder({
  open,
  onOpenChange,
  apps,
  onApp,
  onFile,
}: {
  open: boolean
  onOpenChange: (open: boolean) => void
  apps: App[] | null
  /** Shows a program in the list. */
  onApp: (app: App) => void
  /** Shows a file or folder on the disk map. */
  onFile: (path: string) => void
}) {
  return (
    <Dialog.Root open={open} onOpenChange={onOpenChange}>
      <Dialog.Portal>
        <Dialog.Backdrop className="fixed inset-0 z-50 bg-black/50 duration-100 data-open:animate-in data-open:fade-in-0" />
        <Dialog.Popup
          data-slot="finder"
          className="fixed top-[12vh] left-1/2 z-50 flex max-h-[70vh] w-[min(40rem,calc(100%-3rem))] -translate-x-1/2 flex-col overflow-hidden rounded-lg border border-input bg-popover text-popover-foreground shadow-xl outline-none"
        >
          <Dialog.Title className="sr-only">Search everything</Dialog.Title>
          <Results
            apps={apps ?? NONE}
            onPick={(p) => {
              onOpenChange(false)
              if (p.app) onApp(p.app)
              else onFile(p.file.path)
            }}
          />
        </Dialog.Popup>
      </Dialog.Portal>
    </Dialog.Root>
  )
}

function Results({
  apps,
  onPick,
}: {
  apps: App[]
  onPick: (pick: Pick) => void
}) {
  const [text, setText] = React.useState("")
  const [at, setAt] = React.useState(0)
  /** Files for the text they were looked up with. */
  const [files, setFiles] = React.useState<{ text: string; hits: Anywhere[] }>({
    text: "",
    hits: [],
  })
  /** No drive was read yet, so there are no files to look through. */
  const [unread, setUnread] = React.useState(false)
  const [round, setRound] = React.useState(0)
  const query = text.trim()

  React.useEffect(() => {
    let alive = true
    const look = () =>
      api.drives().then((d) => {
        if (alive) setUnread(d.every((x) => x.read === null))
      })
    void look()
      .then(() => api.mapAhead())
      .then(look)
      // What was found so far came from before.
      .then(() => alive && setRound((n) => n + 1))
      .catch(() => {})
    return () => {
      alive = false
    }
  }, [])

  React.useEffect(() => {
    if (query.length < 2) return
    let alive = true
    const timer = setTimeout(
      () =>
        api
          .findAnywhere(query)
          .then((hits) => alive && setFiles({ text: query, hits }))
          .catch(() => {}),
      120
    )
    return () => {
      alive = false
      clearTimeout(timer)
    }
  }, [query, round])

  const programs = React.useMemo(() => {
    if (!query) return []
    return search(
      apps,
      query,
      (a) => a.name,
      (a) => a.publisher
    ).found.slice(0, 6)
  }, [apps, query])
  // The last ones stay until the new ones are there, so the list doesn't jump with every letter.
  const hits = query.length < 2 ? [] : files.hits
  const all: Pick[] = [
    ...programs.map((app) => ({ key: `app-${app.id}`, app })),
    ...hits.map((file) => ({ key: `file-${file.path}`, file })),
  ]
  const now = Math.min(at, all.length - 1)
  const list = React.useRef<HTMLDivElement>(null)

  function go(n: number) {
    if (!all.length) return
    const next = (n + all.length) % all.length
    setAt(next)
    list.current
      ?.querySelector(`#find-${next}`)
      ?.scrollIntoView({ block: "nearest" })
  }
  const row = (p: Pick, i: number) => (
    <div
      key={p.key}
      id={`find-${i}`}
      role="option"
      aria-selected={i === now}
      onMouseMove={() => i !== now && setAt(i)}
      onClick={() => onPick(p)}
      className={cn(
        "flex h-11 cursor-default items-center gap-3 rounded-sm px-3",
        i === now && "inverse"
      )}
    >
      <span className="flex size-6 shrink-0 items-center justify-center">
        {p.app ? (
          <AppIcon id={p.app.id} />
        ) : p.file.dir ? (
          <FolderIcon className="size-4" />
        ) : (
          <FileIcon className="size-4 text-muted-foreground" />
        )}
      </span>
      <span className="min-w-0 flex-1">
        <span className="block truncate text-sm leading-5 font-semibold">
          {p.app ? p.app.name : p.file.name}
        </span>
        <span className="block truncate text-xs text-muted-foreground">
          {p.app ? p.app.publisher : p.file.folder}
        </span>
      </span>
      <span className="shrink-0 text-sm font-semibold whitespace-nowrap">
        {formatSize(p.app ? p.app.size : p.file.size)}
      </span>
    </div>
  )

  return (
    <>
      <div className="flex shrink-0 items-center gap-3 border-b px-4">
        <SearchIcon className="size-4 shrink-0 text-muted-foreground" />
        <input
          autoFocus
          role="combobox"
          aria-label="Search everything"
          aria-expanded={all.length > 0}
          aria-controls="find-list"
          aria-activedescendant={all.length ? `find-${now}` : undefined}
          placeholder="Search programs and files"
          value={text}
          onChange={(e) => {
            setText(e.target.value)
            setAt(0)
          }}
          onKeyDown={(e) => {
            if (e.key === "ArrowDown") go(now + 1)
            else if (e.key === "ArrowUp") go(now - 1)
            else if (e.key === "Enter" && all[now]) onPick(all[now])
            else return
            e.preventDefault()
          }}
          className="h-12 min-w-0 flex-1 bg-transparent text-sm outline-none placeholder:text-muted-foreground"
        />
      </div>
      <div
        ref={list}
        id="find-list"
        role="listbox"
        aria-label="Results"
        className="min-h-0 overflow-y-auto p-1.5"
      >
        {programs.length > 0 && (
          <div role="group" aria-label="Programs">
            <p className="px-3 pt-1.5 pb-1 text-xs text-muted-foreground">
              Programs
            </p>
            {programs.map((_, i) => row(all[i], i))}
          </div>
        )}
        {hits.length > 0 && (
          <div role="group" aria-label="Files and folders">
            <p className="px-3 pt-2.5 pb-1 text-xs text-muted-foreground">
              Files and folders
            </p>
            {hits.map((_, i) =>
              row(all[programs.length + i], programs.length + i)
            )}
          </div>
        )}
        {(unread || !all.length) && (
          <p className="px-3 py-2.5 text-sm text-muted-foreground">
            {unread
              ? "To find files here, open Disk map and let it read a drive once."
              : query.length < 2
                ? "Enter shows a program in the list, or a file on the disk map."
                : files.text === query
                  ? `Nothing found for "${query}"`
                  : "Searching"}
          </p>
        )}
      </div>
    </>
  )
}

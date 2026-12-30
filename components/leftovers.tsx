"use client"

import * as React from "react"
import {
  ArrowLeftIcon,
  FolderSearchIcon,
  RefreshCwIcon,
  ChartPieIcon,
  CopyIcon,
  EyeIcon,
  EyeOffIcon,
  Trash2Icon,
  TriangleAlertIcon,
} from "lucide-react"

import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert"
import {
  AlertDialog,
  AlertDialogAction,
  AlertDialogCancel,
  AlertDialogContent,
  AlertDialogDescription,
  AlertDialogFooter,
  AlertDialogHeader,
  AlertDialogTitle,
} from "@/components/ui/alert-dialog"
import { Badge } from "@/components/ui/badge"
import { Button } from "@/components/ui/button"
import { RowMenu } from "@/components/row-menu"
import { ContextMenuItem } from "@/components/ui/context-menu"
import { Checkbox } from "@/components/ui/checkbox"
import {
  Empty,
  EmptyContent,
  EmptyDescription,
  EmptyHeader,
  EmptyTitle,
} from "@/components/ui/empty"
import { Spinner } from "@/components/ui/spinner"
import { useLatest } from "@/hooks/use-latest"
import {
  errorText,
  formatSize,
  plural,
  type App,
  type Item,
  type Scan,
} from "@/lib/api"
import { cn } from "@/lib/utils"

const GROUPS: { title: string; hint?: string; has: (i: Item) => boolean }[] = [
  {
    title: "Files and folders",
    has: (i) => isFile(i) && !i.saves && !i.empty,
  },
  {
    title: "Saves and personal files",
    hint: "Not ticked, so you don't lose progress by accident.",
    has: (i) => isFile(i) && i.saves,
  },
  {
    title: "Empty folders",
    hint: "There isn't a single file in them.",
    has: (i) => !!i.empty,
  },
  {
    title: "Registry",
    has: (i) => i.kind === "regKey" || i.kind === "regValue",
  },
  {
    title: "Firewall, services and tasks",
    has: (i) => ["firewall", "service", "task"].includes(i.kind),
  },
]

/** Recognises an item in a new scan of the same program. */
function itemKey(i: Item) {
  return [i.kind, i.path, i.value].join("|").toLowerCase()
}

/** Stands in for a program on the screen with leftovers of programs that are already gone. */
export const OLD_LEFTOVERS: App = {
  id: "orphans",
  name: "Old leftovers",
  publisher: "",
  version: "",
  dir: null,
  place: "unknown",
  size: 0,
  installed: "",
  used: null,
  kind: "folder",
  hasUninstaller: false,
  programsInside: 0,
}

/** Several files and folders picked in the disk map. */
export const several = (n: number): App => ({
  ...OLD_LEFTOVERS,
  id: "several",
  name: `${n} selected items`,
})

/** Several programs that were uninstalled one after another. */
export const programs = (n: number): App => ({
  ...OLD_LEFTOVERS,
  id: "programs",
  name: plural(n, "program"),
})

/** Longer groups start folded, so a long registry list doesn't bury the rest. */
const FOLD_AT = 12

export type Choices = Map<string, boolean>

export function isFile(i: Item) {
  return i.kind === "folder" || i.kind === "file"
}

function label(i: Item) {
  if (i.label) return i.label
  if (i.kind === "regValue") return `${i.path}\\${i.value || "(Default)"}`
  if (i.kind === "firewall" || i.kind === "service" || i.kind === "task")
    return i.value ?? i.path
  return i.path
}

type Actions = {
  set: (ids: number[], on: boolean) => void
  show: (id: number) => void
}

/** One thing that was found. Drawn again only when something about it changes. */
const Found = React.memo(function Found({
  item: i,
  picked,
  hidden,
  unsure,
  removing,
  act,
}: {
  item: Item
  picked: boolean
  hidden: boolean
  unsure: boolean
  removing: boolean
  act: React.RefObject<Actions>
}) {
  return (
    <li
      data-row={i.id}
      className={cn(
        "flex items-center gap-3 rounded-sm px-3.5 py-2 lazy-row",
        picked ? "inverse" : "bg-card"
      )}
    >
      <Checkbox
        id={`item-${i.id}`}
        disabled={removing}
        checked={picked}
        onCheckedChange={(on) => act.current.set([i.id], on)}
      />
      <label htmlFor={`item-${i.id}`} className="min-w-0 flex-1">
        <span className="block text-sm break-all select-text">{label(i)}</span>
        <span className="block text-[0.8125rem] text-muted-foreground">
          {i.reason}
        </span>
      </label>
      {hidden && <Badge variant="outline">Hidden</Badge>}
      {unsure && <Badge variant="outline">Check first</Badge>}
      <span className="shrink-0 text-sm font-semibold whitespace-nowrap">
        {formatSize(i.size)}
      </span>
      {isFile(i) && (
        <Button
          variant="ghost"
          size="icon-sm"
          className="text-muted-foreground"
          aria-label={`Show ${i.path} in Explorer`}
          title="Show in Explorer"
          onClick={() => act.current.show(i.id)}
        >
          <FolderSearchIcon />
        </Button>
      )}
    </li>
  )
})

export function Leftovers({
  app,
  folder,
  programs,
  scan,
  removing,
  choices,
  onRemove,
  onRescan,
  onShow,
  onLocate,
  onKeep,
  onError,
  onBack,
  back,
}: {
  app: App
  /** A picked folder that goes together with the program. */
  folder: App | null
  /** Several programs at once: the ones `scan.owners` points to. */
  programs: App[]
  scan: Scan
  removing: boolean
  /** What the user ticked or unticked by hand. Survives "Scan again". */
  choices: Choices
  onRemove: (ids: number[]) => void
  onRescan: () => void
  onShow: (id: number) => void
  /** Shows a folder on the disk map. Not for what was found on that map. */
  onLocate?: (path: string) => void
  /** Hides one of the old leftovers from now on, or shows it again. */
  onKeep: (id: number, on: boolean) => Promise<void>
  onError: (e: unknown) => void
  onBack: () => void
  /** Where "back" leads. */
  back: string
}) {
  // While the program is still installed nothing is ticked, because deleting its files then would break it.
  // Without an uninstaller there is no other way to remove it, so then the usual ticks apply.
  const careful = scan.stillInstalled && app.hasUninstaller
  const old = app.id === OLD_LEFTOVERS.id
  const [picked, setPicked] = React.useState(
    () =>
      new Set(
        scan.items
          .filter((i) => choices.get(itemKey(i)) ?? (i.sure && !careful))
          .map((i) => i.id)
      )
  )
  const [kept, setKept] = React.useState(() => new Set(scan.kept))
  const [showKept, setShowKept] = React.useState(false)
  const items = scan.items.filter((i) => showKept || !kept.has(i.id))

  async function keep(id: number, on: boolean) {
    try {
      await onKeep(id, on)
      setKept((old) => {
        const next = new Set(old)
        if (on) next.add(id)
        else next.delete(id)
        return next
      })
      // What is out of sight must not be removed.
      if (on) set([id], false)
    } catch (e) {
      onError(errorText(e))
    }
  }

  const [asking, setAsking] = React.useState(false)
  /** The row of the right-click menu. */
  const [target, setTarget] = React.useState<Item | null>(null)
  const [unfolded, setUnfolded] = React.useState<string[]>([])

  const set = (ids: number[], on: boolean) => {
    const those = new Set(ids)
    for (const i of scan.items) if (those.has(i.id)) choices.set(itemKey(i), on)
    setPicked((old) => {
      const next = new Set(old)
      for (const id of ids) {
        if (on) next.add(id)
        else next.delete(id)
      }
      return next
    })
  }

  const act = useLatest<Actions>({ set, show: onShow })

  const chosen = scan.items.filter((i) => picked.has(i.id))
  const files = chosen.filter(isFile)
  const rest = chosen.length - files.length
  const size = formatSize(files.reduce((n, i) => n + i.size, 0))
  const saves = files.filter((i) => i.saves).length
  const sections: { key: string; program: App | null; items: Item[] }[] =
    programs.length
      ? programs
          .map((program, n) => ({
            key: `${n}:`,
            program,
            items: items.filter((i) => scan.owners[i.id] === n),
          }))
          .filter((s) => s.items.length)
      : [{ key: "", program: null, items }]
  const collection = [app, folder].find(
    (a) => a && a.programsInside > 1 && files.some((i) => i.path === a.dir)
  )

  return (
    <>
      <header className="flex items-start gap-3 page-x pt-4 pb-4">
        <Button
          variant="ghost"
          size="icon"
          aria-label={back}
          title={back}
          disabled={removing}
          onClick={onBack}
        >
          <ArrowLeftIcon />
        </Button>
        <div className="min-w-0 flex-1">
          <h1
            data-screen-title
            tabIndex={-1}
            className="truncate font-heading text-2xl font-bold outline-none"
            title={app.name}
          >
            {old
              ? app.name
              : app.id === "several"
                ? `Remove ${app.name}`
                : `Leftovers of ${app.name}`}
          </h1>
          <p className="text-sm text-muted-foreground">
            {items.length
              ? `${plural(items.length, "item")} found. Only ticked items are removed.`
              : "Nothing found."}
            {kept.size > 0 && (
              <button
                type="button"
                className="ml-2 underline underline-offset-4 outline-none hover:text-foreground focus-visible:text-foreground"
                onClick={() => {
                  // Ticks on hidden items would go unnoticed.
                  if (showKept) set([...kept], false)
                  setShowKept(!showKept)
                }}
              >
                {showKept
                  ? "Hide them again"
                  : `Show ${kept.size} you chose to hide`}
              </button>
            )}
          </p>
        </div>
        <Button variant="outline" disabled={removing} onClick={onRescan}>
          <RefreshCwIcon data-icon="inline-start" />
          Scan again
        </Button>
      </header>
      <main className="flex min-h-0 flex-1 flex-col gap-6 overflow-y-auto page-x pb-6">
        {scan.stillInstalled && (
          <Alert>
            <TriangleAlertIcon />
            <AlertTitle>{app.name} still looks installed</AlertTitle>
            <AlertDescription>
              {careful && app.kind === "store"
                ? "Windows hasn't removed it. Go back and uninstall it first. Nothing is ticked, because removing its data now would break the app."
                : careful
                  ? "If you closed its uninstaller, go back and run it first. Nothing is ticked, because removing these files now would break the program."
                  : "It has no working uninstaller, so removing the ticked items below is how you get rid of it."}
            </AlertDescription>
          </Alert>
        )}
        {old && items.length > 0 && (
          <Alert>
            <TriangleAlertIcon />
            <AlertTitle>These are guesses, so nothing is ticked</AlertTitle>
            <AlertDescription>
              No installed program matches these names, or their file is gone. A
              portable program can still use one of these folders. Tick only
              what you recognise. Right-click something you want to keep to hide
              it from now on.
            </AlertDescription>
          </Alert>
        )}
        {scan.notes.map((n) => (
          <Alert key={n}>
            <TriangleAlertIcon />
            <AlertDescription className="break-words">{n}</AlertDescription>
          </Alert>
        ))}
        {items.length === 0 && (
          <Empty>
            <EmptyHeader>
              <EmptyTitle>
                {app.id === "several"
                  ? "Nothing to remove"
                  : kept.size
                    ? "Nothing new"
                    : "No leftovers"}
              </EmptyTitle>
              <EmptyDescription>
                {kept.size > 0
                  ? "Everything found here is something you chose to hide."
                  : old
                    ? "CleanSweep found no folders or registry entries of programs that are gone."
                    : `CleanSweep found no files or registry entries that belong to ${app.name}.`}
              </EmptyDescription>
            </EmptyHeader>
            <EmptyContent>
              <Button onClick={onBack}>{back}</Button>
            </EmptyContent>
          </Empty>
        )}
        <RowMenu
          onTarget={(row) => {
            const item = scan.items.find((i) => String(i.id) === row)
            if (item) setTarget(item)
            return !!item
          }}
          menu={
            target && (
              <>
                {isFile(target) && (
                  <ContextMenuItem onClick={() => onShow(target.id)}>
                    <FolderSearchIcon />
                    Show in File Explorer
                  </ContextMenuItem>
                )}
                {isFile(target) && onLocate && (
                  <ContextMenuItem onClick={() => onLocate(target.path)}>
                    <ChartPieIcon />
                    Show in disk map
                  </ContextMenuItem>
                )}
                <ContextMenuItem
                  onClick={() =>
                    void navigator.clipboard.writeText(
                      isFile(target) ? target.path : label(target)
                    )
                  }
                >
                  <CopyIcon />
                  {isFile(target) ? "Copy path" : "Copy name"}
                </ContextMenuItem>
                {old && (
                  <ContextMenuItem
                    disabled={removing}
                    onClick={() => void keep(target.id, !kept.has(target.id))}
                  >
                    {kept.has(target.id) ? <EyeIcon /> : <EyeOffIcon />}
                    {kept.has(target.id)
                      ? "Stop hiding this"
                      : "Keep it and hide it from now on"}
                  </ContextMenuItem>
                )}
              </>
            )
          }
        >
          {sections.map((s) => (
            <React.Fragment key={s.key}>
              {s.program && (
                <h2 className="-mb-3 shrink-0 truncate border-t px-3.5 pt-4 font-heading font-medium first:border-t-0 first:pt-0">
                  {s.program.name}
                </h2>
              )}
              {GROUPS.map((g) => {
                const items = s.items.filter(g.has)
                if (!items.length) return null
                const name = s.key + g.title
                const Title = s.program ? "h3" : "h2"
                const on = items.filter((i) => picked.has(i.id)).length
                const folded =
                  items.length > FOLD_AT && !unfolded.includes(name)
                const shown = folded ? items.slice(0, 6) : items
                return (
                  <section key={name} className="flex flex-col gap-2">
                    <label className="flex items-center gap-3 px-3.5">
                      <Checkbox
                        aria-label={`Select all: ${s.program ? `${s.program.name}, ` : ""}${g.title}`}
                        disabled={removing}
                        checked={on === items.length}
                        indeterminate={on > 0 && on < items.length}
                        onCheckedChange={() =>
                          set(
                            items.map((i) => i.id),
                            on !== items.length
                          )
                        }
                      />
                      <Title className="font-heading text-sm font-semibold">
                        {g.title}
                      </Title>
                      <span className="text-sm text-muted-foreground">
                        {g.hint}
                      </span>
                    </label>
                    <ul className="flex flex-col gap-1">
                      {shown.map((i) => (
                        <Found
                          key={i.id}
                          item={i}
                          picked={picked.has(i.id)}
                          hidden={kept.has(i.id)}
                          unsure={!i.sure && !i.saves && !old}
                          removing={removing}
                          act={act}
                        />
                      ))}
                      {folded && (
                        <li className="py-1">
                          <Button
                            variant="ghost"
                            size="sm"
                            onClick={() => {
                              setUnfolded((u) => [...u, name])
                              // The button disappears, so move on to the first row it showed.
                              const next = `item-${items[6].id}`
                              setTimeout(() =>
                                document.getElementById(next)?.focus()
                              )
                            }}
                          >
                            Show all {items.length}
                            {on > 0 && `, ${on} ticked`}
                          </Button>
                        </li>
                      )}
                    </ul>
                  </section>
                )
              })}
            </React.Fragment>
          ))}
        </RowMenu>
      </main>
      {items.length > 0 && (
        <footer className="flex items-center justify-between gap-4 border-t page-x py-3">
          <p className="text-sm">
            {chosen.length
              ? `${plural(chosen.length, "item")} selected${size && `, ${size}`}`
              : "Nothing selected"}
          </p>
          <Button
            variant="destructive"
            size="lg"
            disabled={!chosen.length || removing}
            onClick={() => setAsking(true)}
          >
            {removing ? (
              <Spinner data-icon="inline-start" />
            ) : (
              <Trash2Icon data-icon="inline-start" />
            )}
            {removing ? "Removing" : "Remove selected"}
          </Button>
        </footer>
      )}
      <AlertDialog open={asking} onOpenChange={setAsking}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>
              Remove {plural(chosen.length, "item")}?
            </AlertDialogTitle>
            <AlertDialogDescription>
              {files.length > 0 &&
                `${plural(files.length, "file or folder", "files and folders")} will go to the Recycle Bin. If something doesn't fit there, Windows asks first. `}
              {rest > 0 &&
                `${plural(rest, "Windows entry", "Windows entries")} will be backed up, then deleted. `}
              {saves > 0 && "This includes saves or personal files. "}
              {collection &&
                `This includes all ${collection.programsInside} programs in ${collection.dir}. `}
              {careful && `${app.name} will stop working.`}
            </AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>Cancel</AlertDialogCancel>
            <AlertDialogAction
              variant="destructive"
              onClick={() => {
                setAsking(false)
                onRemove(chosen.map((i) => i.id))
              }}
            >
              Remove
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>
    </>
  )
}

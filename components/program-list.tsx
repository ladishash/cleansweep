"use client"

import * as React from "react"
import {
  ChartPieIcon,
  Columns3Icon,
  CopyIcon,
  DownloadIcon,
  FolderClockIcon,
  FolderOpenIcon,
  FolderXIcon,
  RefreshCwIcon,
  Rows4Icon,
  SearchIcon,
  Trash2Icon,
} from "lucide-react"

import { AppIcon } from "@/components/app-icon"
import { RowMenu } from "@/components/row-menu"
import { TopRow } from "@/components/top-row"
import { Button } from "@/components/ui/button"
import { Checkbox } from "@/components/ui/checkbox"
import {
  ContextMenuItem,
  ContextMenuSeparator,
} from "@/components/ui/context-menu"
import {
  Empty,
  EmptyDescription,
  EmptyHeader,
  EmptyTitle,
} from "@/components/ui/empty"
import {
  InputGroup,
  InputGroupAddon,
  InputGroupInput,
} from "@/components/ui/input-group"
import { Skeleton } from "@/components/ui/skeleton"
import { Toggle } from "@/components/ui/toggle"
import { ToggleGroup, ToggleGroupItem } from "@/components/ui/toggle-group"
import { useLatest } from "@/hooks/use-latest"
import { ago, formatSize, plural, type App } from "@/lib/api"
import { usePref } from "@/lib/prefs"
import { search as find } from "@/lib/search"
import { cn } from "@/lib/utils"

type Sort = "name" | "size" | "newest" | "opened"

const NOTHING: App[] = []

function details(app: App) {
  if (app.place === "gone") return `Its folder is gone: ${app.dir}`
  if (app.place === "away") return `On a drive that isn't connected: ${app.dir}`
  const source =
    app.publisher ||
    ({ steam: "Steam", epic: "Epic Games" } as Record<string, string>)[app.kind]
  const store = app.kind === "store" && "Microsoft Store app"
  return (
    [source, store, app.version && `version ${app.version}`]
      .filter(Boolean)
      .join(", ") || "No details"
  )
}

type Actions = {
  tick: (id: string, on: boolean) => void
  show: (app: App) => void
  pick: (app: App) => void
}

/** One program. Drawn again only when something about it changes, not with every tick elsewhere. */
const ProgramRow = React.memo(function ProgramRow({
  app,
  ticked,
  compact,
  tight,
  opened,
  act,
}: {
  app: App
  ticked: boolean
  compact: boolean
  /** Next to each other, rows have no room for a wide button. */
  tight: boolean
  /** Sorted by when it was last opened, so that gets shown. */
  opened: boolean
  act: React.RefObject<Actions>
}) {
  const about = details(app)
  const size = formatSize(app.size)
  return (
    <div
      role="listitem"
      data-slot="item"
      data-row={app.id}
      className={cn(
        "flex min-w-0 items-center rounded-sm lazy-row",
        compact ? "h-8 gap-2.5 px-2.5" : "h-14 gap-3 px-3",
        ticked ? "inverse" : "bg-card hover:bg-muted"
      )}
    >
      <Checkbox
        aria-label={`Select ${app.name}`}
        checked={ticked}
        onCheckedChange={(on) => act.current.tick(app.id, on)}
      />
      <span className={cn("shrink-0", compact ? "size-6" : "size-8")}>
        <AppIcon id={app.id} />
      </span>
      <div className="min-w-0 flex-1">
        <p
          className="truncate text-sm font-semibold"
          title={[
            app.name,
            about,
            app.used && `Last opened ${ago(app.used)}`,
            app.place === "here" && app.dir,
          ]
            .filter(Boolean)
            .join("\n")}
        >
          {app.name}
        </p>
        {!compact && (
          <p className="truncate text-[0.8125rem] leading-4.5 text-muted-foreground">
            {[
              opened &&
                (app.used
                  ? `Opened ${ago(app.used)}`
                  : "Not known when it was opened"),
              about,
            ]
              .filter(Boolean)
              .join(", ")}
          </p>
        )}
      </div>
      <span className="shrink-0 text-sm font-semibold whitespace-nowrap">
        {size}
      </span>
      <span className="flex shrink-0 items-center gap-0.5 text-muted-foreground">
        {app.dir || app.kind === "store" ? (
          <Button
            variant="ghost"
            size={compact ? "icon-xs" : "icon-sm"}
            aria-label={`Open the folder of ${app.name}`}
            title={
              app.place === "gone"
                ? `Open where it was: ${app.dir}`
                : app.kind === "store"
                  ? "Open its data folder"
                  : `Open ${app.dir}`
            }
            onClick={() => act.current.show(app)}
          >
            <FolderOpenIcon />
          </Button>
        ) : (
          // Keeps the sizes in line.
          <span className={compact ? "w-6" : "w-7"} />
        )}
        <Button
          variant="ghost"
          size={
            tight ? (compact ? "icon-xs" : "icon-sm") : compact ? "xs" : "sm"
          }
          aria-label={`Uninstall ${app.name}`}
          title={tight ? "Uninstall" : undefined}
          onClick={() => act.current.pick(app)}
        >
          {tight ? <Trash2Icon /> : "Uninstall"}
        </Button>
      </span>
    </div>
  )
})

export function ProgramList({
  apps,
  query,
  onQuery,
  onPick,
  onPickMany,
  onFolder,
  onOld,
  onShow,
  onLocate,
  onUpdate,
  update,
  onRefresh,
}: {
  apps: App[] | null
  query: string
  onQuery: (q: string) => void
  onPick: (app: App) => void
  /** Uninstalls several programs one after another. */
  onPickMany: (apps: App[]) => void
  onFolder: () => void
  onOld: () => void
  /** Opens the folder of a program. */
  onShow: (app: App) => void
  /** Shows that folder on the disk map. */
  onLocate: (dir: string) => void
  onUpdate: () => void
  /** Version that can be installed, if there is one. */
  update: string | null
  onRefresh: () => void
}) {
  /** The row of the right-click menu. */
  const [target, setTarget] = React.useState<App | null>(null)
  const [sort, onSort] = usePref<Sort>("sort", "name", [
    "name",
    "size",
    "newest",
    "opened",
  ])
  const [ticked, setTicked] = React.useState<ReadonlySet<string>>(new Set())
  const [columns, setColumns] = usePref("columns", "2", ["1", "2", "3", "4"])
  const [rows, setRows] = usePref("rows", "normal", ["normal", "compact"])
  const compact = rows === "compact"
  const tight = columns !== "1"
  // One column stays readable in the middle, more columns use the whole window.
  const edge = columns === "1" ? "page-x" : "px-6"

  const all = apps ?? NOTHING
  // A program can disappear from the list while it is ticked.
  const chosen = all.filter((a) => ticked.has(a.id))
  const total = formatSize(chosen.reduce((n, a) => n + a.size, 0))
  const room = React.useMemo(
    () => formatSize(all.reduce((n, a) => n + a.size, 0)),
    [all]
  )

  // Typing stays quick, the list follows when there is time.
  const search = React.useDeferredValue(query)
  const { found: shown, nearly } = React.useMemo(() => {
    const list = [...all]
    if (sort === "size") list.sort((a, b) => b.size - a.size)
    if (sort === "newest")
      list.sort((a, b) => b.installed.localeCompare(a.installed))
    // Longest ago first. Where Windows doesn't know, that says nothing, so those come last.
    if (sort === "opened")
      list.sort((a, b) => (a.used ?? Infinity) - (b.used ?? Infinity) || 0)
    // The best matches come first, and among equals the chosen order counts.
    return find(list, search, (a) => a.name, details)
  }, [all, search, sort])

  const act = useLatest<Actions>({
    tick: (id, on) =>
      setTicked((old) => {
        const next = new Set(old)
        if (on) next.add(id)
        else next.delete(id)
        return next
      }),
    show: onShow,
    pick: onPick,
  })

  return (
    <>
      <TopRow>
        <div className="flex min-h-11 flex-wrap items-center justify-between gap-x-4 gap-y-1">
          <h1 className="font-heading text-2xl font-bold">
            {!apps
              ? "Reading the list of programs"
              : room
                ? `${plural(apps.length, "program")} take up ${room}`
                : plural(apps.length, "program")}
          </h1>
          <div className="-mx-2.5 flex items-center">
            <Button
              variant="ghost"
              title="Look for files of programs that are already gone"
              onClick={onOld}
            >
              <FolderClockIcon data-icon="inline-start" />
              Old leftovers
            </Button>
            <Button
              variant="ghost"
              title="Pick a folder and see which program it belongs to"
              onClick={onFolder}
            >
              <FolderXIcon data-icon="inline-start" />
              Remove a folder
            </Button>
            {/* Not a job like the others, so it stands apart. */}
            <span aria-hidden className="mx-2 h-5 w-px bg-input" />
            <Button
              variant={update ? "default" : "ghost"}
              className={cn(update && "mr-2.5")}
              title={
                update
                  ? "A new version is out"
                  : "Check GitHub for a new version"
              }
              onClick={onUpdate}
            >
              <DownloadIcon data-icon="inline-start" />
              {update ? `Update to ${update}` : "Update"}
            </Button>
          </div>
        </div>
      </TopRow>
      <header className={cn("pt-3 pb-3", edge)}>
        <div className="flex flex-wrap items-center gap-3">
          <InputGroup className="min-w-36 flex-1">
            <InputGroupAddon>
              <SearchIcon />
            </InputGroupAddon>
            <InputGroupInput
              autoFocus
              aria-label="Search programs"
              placeholder="Search"
              value={query}
              onChange={(e) => onQuery(e.target.value)}
            />
          </InputGroup>
          <ToggleGroup
            aria-label="Sort by"
            variant="outline"
            spacing={0}
            value={[sort]}
            onValueChange={(v) => v[0] && onSort(v[0] as Sort)}
          >
            <ToggleGroupItem value="name">Name</ToggleGroupItem>
            <ToggleGroupItem value="size">Size</ToggleGroupItem>
            <ToggleGroupItem value="newest">Newest</ToggleGroupItem>
            <ToggleGroupItem
              value="opened"
              title="The ones you haven't opened for the longest time first"
            >
              Last opened
            </ToggleGroupItem>
          </ToggleGroup>
          <ToggleGroup
            aria-label="Columns"
            variant="outline"
            spacing={0}
            value={[columns]}
            onValueChange={(v) => v[0] && setColumns(v[0] as typeof columns)}
          >
            {["1", "2", "3", "4"].map((n) => (
              <ToggleGroupItem
                key={n}
                value={n}
                aria-label={`${n} ${n === "1" ? "column" : "columns"}`}
                title={`${n} ${n === "1" ? "column" : "columns"}`}
              >
                {n === "1" && <Columns3Icon data-icon="inline-start" />}
                {n}
              </ToggleGroupItem>
            ))}
          </ToggleGroup>
          <Toggle
            variant="outline"
            aria-label="Compact rows"
            title="Compact rows"
            pressed={compact}
            onPressedChange={(on) => setRows(on ? "compact" : "normal")}
          >
            <Rows4Icon />
          </Toggle>
          <Button
            variant="outline"
            size="icon"
            className="-ml-1.5"
            aria-label="Refresh the list"
            title="Refresh the list"
            disabled={!apps}
            onClick={onRefresh}
          >
            <RefreshCwIcon />
          </Button>
        </div>
      </header>
      <main
        className={cn(
          "min-h-0 flex-1 overflow-y-auto pb-4", // The scroll bar takes the rest of the edge, so the rows end where the buttons above end.
          columns === "1" ? "page-x" : "[scrollbar-gutter:stable] pr-3.25 pl-6"
        )}
      >
        {!apps && (
          <div className="grid grid-cols-2 gap-1">
            {Array.from({ length: 20 }, (_, i) => (
              <Skeleton key={i} className="h-14 w-full rounded-sm" />
            ))}
          </div>
        )}
        {apps && shown.length === 0 && (
          <Empty>
            <EmptyHeader>
              <EmptyTitle>
                {search.trim() ? (
                  <>No program matches &quot;{search.trim()}&quot;</>
                ) : (
                  "No programs found"
                )}
              </EmptyTitle>
              <EmptyDescription>
                A portable game or program isn&apos;t in this list. Use
                &quot;Remove a folder&quot; for those.
              </EmptyDescription>
            </EmptyHeader>
          </Empty>
        )}
        {nearly && (
          <p className="pb-2 text-sm text-muted-foreground">
            Nothing is called &quot;{search.trim()}&quot;. These come close:
          </p>
        )}
        <RowMenu
          onTarget={(row) => {
            const app = shown.find((a) => a.id === row)
            if (app) setTarget(app)
            return !!app
          }}
          menu={
            target && (
              <>
                <ContextMenuItem
                  disabled={!target.dir && target.kind !== "store"}
                  onClick={() => onShow(target)}
                >
                  <FolderOpenIcon />
                  {target.place === "gone"
                    ? "Open where it was"
                    : "Open in File Explorer"}
                </ContextMenuItem>
                <ContextMenuItem
                  disabled={target.place !== "here"}
                  onClick={() => onLocate(target.dir!)}
                >
                  <ChartPieIcon />
                  Show in disk map
                </ContextMenuItem>
                <ContextMenuItem
                  disabled={!target.dir}
                  onClick={() =>
                    void navigator.clipboard.writeText(target.dir!)
                  }
                >
                  <CopyIcon />
                  Copy path
                </ContextMenuItem>
                <ContextMenuSeparator />
                <ContextMenuItem
                  variant="destructive"
                  onClick={() => onPick(target)}
                >
                  <Trash2Icon />
                  Uninstall
                </ContextMenuItem>
              </>
            )
          }
        >
          <div
            role="list"
            className={cn("grid gap-x-1", compact ? "gap-y-0.5" : "gap-y-1")}
            // As many columns as chosen, but fewer when the window is too narrow for them.
            style={{
              gridTemplateColumns: `repeat(auto-fill, minmax(max(14rem, calc((100% - ${Number(columns) - 1} * 0.25rem) / ${columns})), 1fr))`,
            }}
          >
            {shown.map((app) => (
              <ProgramRow
                key={app.id}
                app={app}
                ticked={ticked.has(app.id)}
                compact={compact}
                tight={tight}
                opened={sort === "opened"}
                act={act}
              />
            ))}
          </div>
        </RowMenu>
      </main>
      {chosen.length > 0 && (
        <footer
          className={cn(
            "inverse flex items-center justify-between gap-4 py-3",
            edge
          )}
        >
          <p className="text-sm font-semibold">
            {plural(chosen.length, "program")} selected{total && `, ${total}`}
          </p>
          <div className="flex gap-2">
            <Button
              variant="ghost"
              size="lg"
              onClick={() => setTicked(new Set())}
            >
              Clear
            </Button>
            <Button
              size="lg"
              onClick={() =>
                chosen.length === 1 ? onPick(chosen[0]) : onPickMany(chosen)
              }
            >
              Uninstall selected
            </Button>
          </div>
        </footer>
      )}
    </>
  )
}

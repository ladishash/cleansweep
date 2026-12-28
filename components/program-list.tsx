"use client"

import * as React from "react"
import {
  AppWindowIcon,
  Columns3Icon,
  Rows4Icon,
  Trash2Icon,
  FolderOpenIcon,
  ChartPieIcon,
  DownloadIcon,
  HistoryIcon,
  RefreshCwIcon,
  CopyIcon,
  SearchIcon,
} from "lucide-react"

import { Button } from "@/components/ui/button"
import { Checkbox } from "@/components/ui/checkbox"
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
import {
  Item,
  ItemActions,
  ItemContent,
  ItemDescription,
  ItemGroup,
  ItemMedia,
  ItemTitle,
} from "@/components/ui/item"
import { Skeleton } from "@/components/ui/skeleton"
import { ToggleGroup, ToggleGroupItem } from "@/components/ui/toggle-group"
import { Toggle } from "@/components/ui/toggle"
import { usePref } from "@/lib/prefs"
import { RowMenu } from "@/components/row-menu"
import {
  ContextMenuItem,
  ContextMenuSeparator,
} from "@/components/ui/context-menu"
import { cn } from "@/lib/utils"
import { ago, api, formatSize, plural, type App } from "@/lib/api"

type Sort = "name" | "size" | "newest" | "opened"

const icons = new Map<string, string | null>()
let queue: Promise<unknown> = Promise.resolve()

/** Reads icons one after another, so a long list doesn't flood the Rust side. */
function loadIcon(id: string) {
  const next = queue.then(async () => {
    if (!icons.has(id)) icons.set(id, await api.appIcon(id).catch(() => null))
    return icons.get(id) ?? null
  })
  queue = next
  return next
}

export function AppIcon({ id }: { id: string }) {
  const [src, setSrc] = React.useState<string | null>(
    () => icons.get(id) ?? null
  )
  React.useEffect(() => {
    let alive = true
    loadIcon(id).then((s) => alive && setSrc(s))
    return () => {
      alive = false
    }
  }, [id])
  return src ? (
    <img src={src} alt="" className="size-8 object-contain" />
  ) : (
    <AppWindowIcon className="size-6 text-muted-foreground" />
  )
}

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
  onMap,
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
  onMap: () => void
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
  // A program can disappear from the list while it is ticked.
  const chosen = (apps ?? []).filter((a) => ticked.has(a.id))
  const total = formatSize(chosen.reduce((n, a) => n + a.size, 0))
  const [columns, setColumns] = usePref("columns", "2", ["1", "2", "3", "4"])
  const [rows, setRows] = usePref("rows", "normal", ["normal", "compact"])
  const compact = rows === "compact"
  // Narrow cards have no room for a wide button and a separate size.
  const tight = Number(columns) > 2
  // One column stays readable in the middle, more columns use the whole window.
  const edge = columns === "1" ? "page-x" : "px-6"
  const shown = React.useMemo(() => {
    const words = query.toLowerCase().split(/\s+/).filter(Boolean)
    const list = (apps ?? []).filter((a) => {
      const text = `${a.name} ${details(a)}`.toLowerCase()
      return words.every((w) => text.includes(w))
    })
    if (sort === "size") list.sort((a, b) => b.size - a.size)
    if (sort === "newest")
      list.sort((a, b) => b.installed.localeCompare(a.installed))
    // Longest ago first. Where Windows doesn't know, that says nothing, so those come last.
    if (sort === "opened")
      list.sort((a, b) => (a.used ?? Infinity) - (b.used ?? Infinity) || 0)
    return list
  }, [apps, query, sort])

  return (
    <>
      <header className={cn("flex flex-col gap-4 pt-6 pb-4", edge)}>
        <div className="flex flex-wrap items-end justify-between gap-4">
          <div>
            <h1 className="font-heading text-xl font-medium">Programs</h1>
            <p className="text-sm text-muted-foreground">
              {apps
                ? `${plural(apps.length, "program")} installed`
                : "Reading the list of programs"}
              {update && (
                <button
                  type="button"
                  onClick={onUpdate}
                  className="ml-3 inline-flex items-center gap-1.5 text-foreground underline-offset-4 outline-none hover:underline focus-visible:underline"
                >
                  <span className="size-1.5 rounded-full bg-emerald-500" />
                  New update: {update} is out
                </button>
              )}
            </p>
          </div>
          <div className="flex gap-2">
            <Button
              variant={update ? "default" : "outline"}
              onClick={onUpdate}
              title="Check GitHub for a new version"
            >
              <DownloadIcon data-icon="inline-start" />
              {update ? `Update to ${update}` : "Update"}
            </Button>
            <Button variant="outline" onClick={onMap}>
              <ChartPieIcon data-icon="inline-start" />
              Disk map
            </Button>
            <Button variant="outline" onClick={onOld}>
              <HistoryIcon data-icon="inline-start" />
              Old leftovers
            </Button>
            <Button variant="outline" onClick={onFolder}>
              <FolderOpenIcon data-icon="inline-start" />
              Remove a folder
            </Button>
            <Button
              variant="outline"
              size="icon"
              aria-label="Refresh the list"
              title="Refresh the list"
              disabled={!apps}
              onClick={onRefresh}
            >
              <RefreshCwIcon />
            </Button>
          </div>
        </div>
        <div className="flex flex-wrap items-center gap-3">
          <InputGroup className="min-w-48 flex-1">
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
        </div>
      </header>
      <main className={cn("min-h-0 flex-1 overflow-y-auto pb-6", edge)}>
        {!apps && (
          <div className="flex flex-col gap-2">
            {Array.from({ length: 8 }, (_, i) => (
              <Skeleton key={i} className="h-16 w-full rounded-2xl" />
            ))}
          </div>
        )}
        {apps && shown.length === 0 && (
          <Empty>
            <EmptyHeader>
              <EmptyTitle>
                {query.trim() ? (
                  <>No program matches &quot;{query.trim()}&quot;</>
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
          <ItemGroup
            className="grid gap-1.5!"
            // As many columns as chosen, but fewer when the window is too narrow for them.
            style={{
              gridTemplateColumns: `repeat(auto-fill, minmax(max(13.5rem, calc((100% - ${Number(columns) - 1} * 0.375rem) / ${columns})), 1fr))`,
            }}
          >
            {shown.map((app) => (
              <Item
                key={app.id}
                data-row={app.id}
                role="listitem"
                variant="outline"
                size={compact ? "xs" : "sm"}
                className={cn(
                  "flex-nowrap",
                  compact && "py-1.5",
                  tight && "gap-2.5"
                )}
              >
                <Checkbox
                  aria-label={`Select ${app.name}`}
                  checked={ticked.has(app.id)}
                  onCheckedChange={(on) =>
                    setTicked((old) => {
                      const next = new Set(old)
                      if (on) next.add(app.id)
                      else next.delete(app.id)
                      return next
                    })
                  }
                />
                <ItemMedia
                  className={cn(
                    "translate-y-0! self-center!",
                    compact ? "size-6 [&_img]:size-6" : "size-8"
                  )}
                >
                  <AppIcon id={app.id} />
                </ItemMedia>
                <ItemContent className="min-w-0">
                  <ItemTitle
                    className="block max-w-full truncate"
                    title={[
                      app.name,
                      details(app),
                      app.used && `Last opened ${ago(app.used)}`,
                      app.place === "here" && app.dir,
                    ]
                      .filter(Boolean)
                      .join("\n")}
                  >
                    {app.name}
                  </ItemTitle>
                  {!compact && (
                    <ItemDescription className="line-clamp-1">
                      {[
                        sort === "opened" &&
                          (app.used
                            ? `Opened ${ago(app.used)}`
                            : "Not known when it was opened"),
                        tight && formatSize(app.size),
                        details(app),
                      ]
                        .filter(Boolean)
                        .join(", ")}
                    </ItemDescription>
                  )}
                </ItemContent>
                <ItemActions className={tight ? "gap-0.5" : "gap-2"}>
                  {(!tight || compact) && (
                    <span className="text-sm whitespace-nowrap text-muted-foreground tabular-nums">
                      {formatSize(app.size)}
                    </span>
                  )}
                  {(app.dir || app.kind === "store") && (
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
                      onClick={() => onShow(app)}
                    >
                      <FolderOpenIcon />
                    </Button>
                  )}
                  {tight ? (
                    <Button
                      variant="ghost"
                      size="icon-sm"
                      aria-label={`Uninstall ${app.name}`}
                      title="Uninstall"
                      onClick={() => onPick(app)}
                    >
                      <Trash2Icon />
                    </Button>
                  ) : (
                    <Button
                      variant="secondary"
                      size={compact ? "xs" : "sm"}
                      aria-label={`Uninstall ${app.name}`}
                      onClick={() => onPick(app)}
                    >
                      Uninstall
                    </Button>
                  )}
                </ItemActions>
              </Item>
            ))}
          </ItemGroup>
        </RowMenu>
      </main>
      {chosen.length > 0 && (
        <footer
          className={cn(
            "flex items-center justify-between gap-4 border-t py-4",
            edge
          )}
        >
          <p className="text-sm text-muted-foreground">
            {plural(chosen.length, "program")} selected{total && `, ${total}`}
          </p>
          <div className="flex gap-2">
            <Button
              variant="outline"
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
              <Trash2Icon data-icon="inline-start" />
              Uninstall selected
            </Button>
          </div>
        </footer>
      )}
    </>
  )
}

export type { Sort }

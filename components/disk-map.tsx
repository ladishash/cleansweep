"use client"

import * as React from "react"
import {
  ArrowLeftIcon,
  ChevronRightIcon,
  FileIcon,
  FolderIcon,
  FolderSearchIcon,
  HardDriveIcon,
  RefreshCwIcon,
  Trash2Icon,
} from "lucide-react"

import { Button } from "@/components/ui/button"
import { ToggleGroup, ToggleGroupItem } from "@/components/ui/toggle-group"
import {
  api,
  formatSize,
  plural,
  type Drive,
  type MapChart,
  type MapPart,
  type MapView,
} from "@/lib/api"
import { cn } from "@/lib/utils"

const size = (n: number) => formatSize(n) || "0 B"
const count = (n: number) => n.toLocaleString("en")
const percent = (part: number, all: number) => {
  const p = all ? (part / all) * 100 : 0
  return p > 0 && p < 0.1 ? "<0.1%" : `${p.toFixed(1)}%`
}

function ago(seconds: number) {
  if (seconds < 90) return "read just now"
  const minutes = Math.round(seconds / 60)
  return minutes < 90
    ? `read ${minutes} minutes ago`
    : `read ${plural(Math.round(minutes / 60), "hour")} ago`
}

/** Nothing is read until a drive is chosen. */
export function DrivePicker({
  drives,
  onPick,
}: {
  drives: Drive[]
  onPick: (path: string) => void
}) {
  return (
    <>
      <header className="flex items-start gap-3 page-x pt-6 pb-4">
        <div>
          <h1
            data-screen-title
            tabIndex={-1}
            className="font-heading text-xl font-medium outline-none"
          >
            Which drive?
          </h1>
          <p className="text-sm text-muted-foreground">
            A drive you already looked at opens right away.
          </p>
        </div>
      </header>
      <main className="flex min-h-0 flex-1 flex-col gap-2 overflow-y-auto page-x pb-6">
        {drives.map((d) => {
          const used = d.total - d.free
          return (
            <button
              key={d.path}
              type="button"
              onClick={() => onPick(d.path)}
              className="flex items-center gap-4 rounded-2xl border px-4 py-3.5 text-left text-sm outline-none hover:bg-muted/60 focus-visible:ring-3 focus-visible:ring-ring/30"
            >
              <HardDriveIcon className="size-6 shrink-0 text-muted-foreground" />
              <span className="min-w-0 flex-1">
                <span className="flex justify-between gap-4">
                  <span className="truncate font-medium">
                    {d.path.slice(0, 2)} {d.label}
                  </span>
                  <span className="shrink-0 text-muted-foreground">
                    {size(used)} used, {size(d.free)} free
                  </span>
                </span>
                <span className="mt-2 block h-1.5 overflow-hidden rounded-full bg-muted">
                  <span
                    className="block h-full rounded-full bg-foreground/70"
                    style={{ width: `${(used / d.total) * 100}%` }}
                  />
                </span>
                {d.read !== null && (
                  <span className="mt-1.5 block text-xs text-muted-foreground">
                    Opens instantly, {ago(d.read)}
                  </span>
                )}
              </span>
            </button>
          )
        })}
      </main>
    </>
  )
}

const COLOURS = [
  "#4f8fe6",
  "#e0823d",
  "#4fb477",
  "#c65fb0",
  "#d9b23a",
  "#46b3c4",
  "#d9595c",
  "#8b78dc",
  "#8fb23f",
  "#e07fa3",
  "#5fa08f",
  "#b08a5a",
]
const PLAIN = "#7a7a7a"

/** Every file as a coloured block, the way WinDirStat shows them. */
function Blocks({
  chart,
  picked,
  onSize,
  onHover,
  onPick,
}: {
  chart: MapChart | null
  picked: number | null
  onSize: (w: number, h: number) => void
  onHover: (id: number | null) => void
  onPick: (id: number) => void
}) {
  const box = React.useRef<HTMLDivElement>(null)
  const canvas = React.useRef<HTMLCanvasElement>(null)
  const tell = React.useRef(onSize)
  React.useEffect(() => {
    tell.current = onSize
  })
  React.useEffect(() => {
    let timer: ReturnType<typeof setTimeout>
    const o = new ResizeObserver(([e]) => {
      clearTimeout(timer)
      timer = setTimeout(
        () =>
          tell.current(
            Math.floor(e.contentRect.width),
            Math.floor(e.contentRect.height)
          ),
        80
      )
    })
    o.observe(box.current!)
    return () => {
      clearTimeout(timer)
      o.disconnect()
    }
  }, [])

  React.useEffect(() => {
    const c = canvas.current
    const g = c?.getContext("2d")
    if (!c || !g || !chart) return
    const scale = window.devicePixelRatio || 1
    c.width = chart.width * scale
    c.height = chart.height * scale
    g.scale(scale, scale)
    for (const [, x, y, w, h, type] of chart.files) {
      g.fillStyle = COLOURS[type] ?? PLAIN
      g.fillRect(x, y, w, h)
      if (w > 5 && h > 5) {
        const shade = g.createLinearGradient(x, y, x + w, y + h)
        shade.addColorStop(0, "rgba(255,255,255,.28)")
        shade.addColorStop(1, "rgba(0,0,0,.38)")
        g.fillStyle = shade
        g.fillRect(x, y, w, h)
      }
    }
    g.strokeStyle = "rgba(0,0,0,.75)"
    for (const [, x, y, w, h] of chart.folders)
      if (w > 24 && h > 24) g.strokeRect(x + 0.5, y + 0.5, w - 1, h - 1)
  }, [chart])

  const at = (e: React.MouseEvent) => {
    const r = canvas.current!.getBoundingClientRect()
    const [px, py] = [e.clientX - r.left, e.clientY - r.top]
    return (
      chart?.files.find(
        ([, x, y, w, h]) => px >= x && px < x + w && py >= y && py < y + h
      )?.[0] ?? null
    )
  }
  const mark =
    chart &&
    picked !== null &&
    (chart.folders.find((f) => f[0] === picked) ??
      chart.files.find((f) => f[0] === picked))
  return (
    <div
      ref={box}
      className="relative h-full overflow-hidden rounded-xl bg-muted"
    >
      <canvas
        ref={canvas}
        role="img"
        aria-label="All files as blocks. The list above shows the same."
        style={chart ? { width: chart.width, height: chart.height } : undefined}
        onMouseMove={(e) => onHover(at(e))}
        onMouseLeave={() => onHover(null)}
        onClick={(e) => {
          const id = at(e)
          if (id !== null) onPick(id)
        }}
      />
      {mark && (
        <div
          className="pointer-events-none absolute border-2 border-white shadow-[0_0_0_1px_black]"
          style={{
            left: mark[1],
            top: mark[2],
            width: Math.max(mark[3], 5),
            height: Math.max(mark[4], 5),
          }}
        />
      )}
    </div>
  )
}

function Pie({
  view,
  picked,
  onPick,
}: {
  view: MapView
  picked: number | null
  onPick: (id: number) => void
}) {
  const big = view.parts.filter((p) => p.size > view.size * 0.012).slice(0, 12)
  const starts = big.map(
    (_, i) => big.slice(0, i).reduce((n, p) => n + p.size, 0) / view.size
  )
  const other = 1 - big.reduce((n, p) => n + p.size, 0) / view.size
  const slice = (from: number, share: number) => {
    // A full circle can't be drawn as one arc.
    const to = from + Math.min(share, 0.9999)
    const at = (t: number, r: number) =>
      `${50 + r * Math.sin(t * 2 * Math.PI)} ${50 - r * Math.cos(t * 2 * Math.PI)}`
    const large = to - from > 0.5 ? 1 : 0
    return `M ${at(from, 48)} A 48 48 0 ${large} 1 ${at(to, 48)} L ${at(to, 26)} A 26 26 0 ${large} 0 ${at(from, 26)} Z`
  }
  return (
    <div className="flex h-full items-center justify-center gap-8">
      <svg
        viewBox="0 0 100 100"
        className="h-full max-w-[50%]"
        role="img"
        aria-label={`Shares of ${view.path}`}
      >
        {big.map((p, i) => (
          <path
            key={p.id}
            d={slice(starts[i], p.size / view.size)}
            fill={COLOURS[i]}
            stroke={picked === p.id ? "var(--foreground)" : "var(--background)"}
            strokeWidth={picked === p.id ? 1.4 : 0.6}
            className="cursor-pointer hover:opacity-80"
            onClick={() => onPick(p.id)}
          >
            <title>{`${p.name}, ${size(p.size)}`}</title>
          </path>
        ))}
        {other > 0.002 && (
          <path
            d={slice(1 - other, other)}
            fill="var(--muted)"
            stroke="var(--background)"
            strokeWidth={0.6}
          />
        )}
      </svg>
      <ul className="max-h-full min-w-0 overflow-y-auto text-sm">
        {big.map((p, i) => (
          <li key={p.id} className="flex items-center gap-2 py-0.5">
            <span
              className="size-2.5 shrink-0 rounded-sm"
              style={{ background: COLOURS[i] }}
            />
            <span className="max-w-56 truncate">{p.name}</span>
            <span className="text-muted-foreground tabular-nums">
              {percent(p.size, view.size)}
            </span>
          </li>
        ))}
      </ul>
    </div>
  )
}

/** What was unfolded and selected. Lives outside, so it survives a visit to another screen. */
export type MapMemory = { open: number[]; picked: number | null; zoom: number }

type Row = { part: MapPart; level: number; of: number; parent: number }

const COLUMNS =
  "grid grid-cols-[minmax(0,1fr)_8.5rem_5rem_4.5rem_4.5rem] items-center gap-3"

export function DiskMap({
  token,
  drive,
  memory,
  newer,
  onNewer,
  onRemove,
  onRefresh,
  onBack,
  onError,
}: {
  token: number
  drive: string
  memory: MapMemory
  /** The saved map is open, and the drive has been read again meanwhile. */
  newer: boolean
  onNewer: () => void
  onRemove: (id: number, path: string) => void
  onRefresh: () => void
  onBack: () => void
  onError: (e: unknown) => void
}) {
  const [views, setViews] = React.useState<Map<number, MapView>>(new Map())
  const [open, setOpen] = React.useState(() => new Set(memory.open))
  const [picked, setPicked] = React.useState(memory.picked)
  const [zoom, setZoom] = React.useState(memory.zoom)
  const [mode, setMode] = React.useState("blocks")
  const [area, setArea] = React.useState<[number, number]>([0, 0])
  const [chart, setChart] = React.useState<MapChart | null>(null)
  const [hover, setHover] = React.useState<{
    id: number
    path: string
    size: number
  } | null>(null)
  const tree = React.useRef<HTMLDivElement>(null)
  const over = React.useRef<number | null>(null)

  React.useEffect(() => {
    Object.assign(memory, { open: [...open], picked, zoom })
  }, [memory, open, picked, zoom])

  const load = React.useCallback(
    async (ids: number[]) => {
      // A folder that was removed meanwhile has no view any more.
      const got = await Promise.all(
        ids.map((id) => api.mapView(token, id).catch(() => null))
      )
      setViews((old) => {
        const next = new Map(old)
        for (const v of got) if (v) next.set(v.id, v)
        return next
      })
      return got
    },
    [token]
  )

  React.useEffect(() => {
    // eslint-disable-next-line react-hooks/set-state-in-effect
    void load([0, ...memory.open, memory.zoom]).then(([top]) => {
      if (!top) onError("This map is out of date. Read the drive again.")
    })
    // Only when the screen opens.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [load])

  React.useEffect(() => {
    const [w, h] = area
    if (!w || !h) return
    let alive = true
    api
      .mapChart(token, zoom, w, h)
      .then((c) => alive && setChart({ ...c, width: w, height: h }))
      .catch(() => {})
    return () => {
      alive = false
    }
  }, [token, zoom, area])

  const rows: Row[] = []
  const add = (id: number, level: number) => {
    const v = views.get(id)
    for (const part of v?.parts ?? []) {
      rows.push({ part, level, of: v!.size, parent: id })
      if (open.has(part.id)) add(part.id, level + 1)
    }
  }
  add(0, 1)

  const top = views.get(0)
  const zoomed = views.get(zoom)
  const row = rows.find((r) => r.part.id === picked) ?? null
  const chosen = row?.part ?? null
  const chosenPath =
    row && `${views.get(row.parent)!.path.replace(/\\$/, "")}\\${row.part.name}`

  const show = (id: number) =>
    requestAnimationFrame(() =>
      tree.current
        ?.querySelector(`[data-id="${id}"]`)
        ?.scrollIntoView({ block: "nearest" })
    )

  async function toggle(p: MapPart, on = !open.has(p.id)) {
    if (!p.dir) return
    if (on && !views.has(p.id)) await load([p.id])
    setOpen((o) => {
      const next = new Set(o)
      if (on) next.add(p.id)
      else next.delete(p.id)
      return next
    })
  }

  /** From the chart: unfold the list down to that file. */
  async function reveal(id: number) {
    const v = await api.mapView(token, id).catch(() => null)
    if (!v) return
    const above = v.way.slice(0, -1)
    const got = await load(above)
    const parent = got.at(-1)
    // Long folders only list their biggest entries, so a small one is added by hand.
    if (parent && !parent.parts.some((p) => p.id === id)) {
      const name = v.path.split("\\").pop() ?? v.path
      const extra = {
        id,
        name,
        size: v.size,
        files: v.files,
        folders: v.folders,
        dir: v.folders > 0 || v.parts.length > 0,
      }
      setViews((old) =>
        new Map(old).set(parent.id, {
          ...parent,
          parts: [...parent.parts, extra],
        })
      )
    }
    setOpen((o) => new Set([...o, ...above]))
    setPicked(id)
    show(id)
  }

  function onHover(id: number | null) {
    if (over.current === id) return
    over.current = id
    if (id === null) return setHover(null)
    api
      .mapView(token, id)
      .then(
        (v) =>
          over.current === id && setHover({ id, path: v.path, size: v.size })
      )
      .catch(() => {})
  }

  function onKey(e: React.KeyboardEvent) {
    const i = rows.findIndex((r) => r.part.id === picked)
    const go = (n: number) => {
      const next = rows[Math.max(0, Math.min(rows.length - 1, n))]
      if (!next) return
      setPicked(next.part.id)
      show(next.part.id)
    }
    if (e.key === "ArrowDown") go(i + 1)
    else if (e.key === "ArrowUp") go(i - 1)
    else if (e.key === "ArrowRight" && chosen) void toggle(chosen, true)
    else if (e.key === "ArrowLeft" && row) {
      if (open.has(row.part.id)) void toggle(row.part, false)
      else if (row.parent) go(rows.findIndex((r) => r.part.id === row.parent))
    } else if (e.key === "Enter" && chosen) void toggle(chosen)
    else return
    e.preventDefault()
  }

  return (
    <>
      <header className="flex items-center gap-3 px-6 pt-5 pb-3">
        <Button
          variant="ghost"
          size="icon"
          aria-label="Back to drives"
          title="Back to drives"
          onClick={onBack}
        >
          <ArrowLeftIcon />
        </Button>
        <div className="min-w-0 flex-1">
          <h1
            data-screen-title
            tabIndex={-1}
            className="font-heading text-xl font-medium outline-none"
          >
            {drive.slice(0, 2)}
          </h1>
          <p className="text-sm text-muted-foreground">
            {top
              ? `${size(top.size)} in ${plural(top.files, "file")} and ${plural(top.folders, "folder")}`
              : "Opening"}
          </p>
        </div>
        {newer && <Button onClick={onNewer}>Show the latest</Button>}
        <Button variant="outline" onClick={onRefresh}>
          <RefreshCwIcon data-icon="inline-start" />
          Read again
        </Button>
      </header>
      <main className="flex min-h-0 flex-1 flex-col gap-3 px-6 pb-3">
        <div className="flex min-h-0 flex-[1.15] gap-3">
          <div className="flex min-w-0 flex-1 flex-col overflow-hidden rounded-xl border">
            <div
              className={cn(
                COLUMNS,
                "border-b px-3 py-1.5 text-xs text-muted-foreground"
              )}
            >
              <span>Name</span>
              <span>Share of its folder</span>
              <span className="text-right">Size</span>
              <span className="text-right">Files</span>
              <span className="text-right">Folders</span>
            </div>
            <div
              ref={tree}
              role="tree"
              aria-label={`Folders on ${drive}`}
              tabIndex={0}
              onKeyDown={onKey}
              className="min-h-0 flex-1 overflow-y-auto outline-none focus-visible:ring-2 focus-visible:ring-ring/50 focus-visible:ring-inset"
            >
              {rows.map(({ part: p, level, of }) => (
                <div
                  key={p.id}
                  data-id={p.id}
                  role="treeitem"
                  aria-level={level}
                  aria-label={p.name}
                  aria-selected={picked === p.id}
                  aria-expanded={p.dir ? open.has(p.id) : undefined}
                  onClick={() => setPicked(p.id)}
                  onDoubleClick={() => void toggle(p)}
                  className={cn(
                    COLUMNS,
                    "cursor-default px-3 py-1 text-sm hover:bg-muted/50",
                    picked === p.id && "bg-muted hover:bg-muted"
                  )}
                >
                  <span
                    className="flex min-w-0 items-center gap-1.5"
                    style={{ paddingLeft: (level - 1) * 16 }}
                  >
                    {p.dir && p.files + p.folders > 0 ? (
                      <button
                        type="button"
                        tabIndex={-1}
                        aria-label={`${open.has(p.id) ? "Fold" : "Unfold"} ${p.name}`}
                        className="rounded p-0.5 hover:bg-foreground/10"
                        onClick={(e) => {
                          e.stopPropagation()
                          void toggle(p)
                        }}
                        onDoubleClick={(e) => e.stopPropagation()}
                      >
                        <ChevronRightIcon
                          className={cn(
                            "size-3.5",
                            open.has(p.id) && "rotate-90"
                          )}
                        />
                      </button>
                    ) : (
                      <span className="w-[18px] shrink-0" />
                    )}
                    {p.dir ? (
                      <FolderIcon className="size-4 shrink-0" />
                    ) : (
                      <FileIcon className="size-4 shrink-0 text-muted-foreground" />
                    )}
                    <span className="truncate" title={p.name}>
                      {p.name}
                    </span>
                  </span>
                  <span className="flex items-center gap-2">
                    <span className="h-1.5 flex-1 overflow-hidden rounded-full bg-muted-foreground/20">
                      <span
                        className="block h-full rounded-full bg-foreground/70"
                        style={{ width: `${of ? (p.size / of) * 100 : 0}%` }}
                      />
                    </span>
                    <span className="w-12 text-right text-xs text-muted-foreground tabular-nums">
                      {percent(p.size, of)}
                    </span>
                  </span>
                  <span className="text-right tabular-nums">
                    {size(p.size)}
                  </span>
                  <span className="text-right text-muted-foreground tabular-nums">
                    {p.dir ? count(p.files) : ""}
                  </span>
                  <span className="text-right text-muted-foreground tabular-nums">
                    {p.dir ? count(p.folders) : ""}
                  </span>
                </div>
              ))}
            </div>
          </div>
          {chart && mode === "blocks" && (
            <div className="hidden w-52 flex-col overflow-hidden rounded-xl border min-[900px]:flex">
              <p className="border-b px-3 py-1.5 text-xs text-muted-foreground">
                File types on {drive.slice(0, 2)}
              </p>
              <ul className="min-h-0 flex-1 overflow-y-auto px-3 py-1.5 text-sm">
                {chart.types.map((t, i) => (
                  <li
                    key={t.name}
                    className="flex items-center gap-2 py-0.5"
                    title={plural(t.files, "file")}
                  >
                    <span
                      className="size-3 shrink-0 rounded-sm"
                      style={{ background: COLOURS[i] }}
                    />
                    <span className="min-w-0 flex-1 truncate">.{t.name}</span>
                    <span className="text-muted-foreground tabular-nums">
                      {size(t.size)}
                    </span>
                  </li>
                ))}
                <li className="flex items-center gap-2 py-0.5">
                  <span
                    className="size-3 shrink-0 rounded-sm"
                    style={{ background: PLAIN }}
                  />
                  Everything else
                </li>
              </ul>
            </div>
          )}
        </div>
        <div className="flex items-center gap-2">
          <p className="min-w-0 flex-1 truncate text-sm text-muted-foreground">
            {hover
              ? `${hover.path}, ${size(hover.size)}`
              : zoomed
                ? `Showing ${zoomed.path}`
                : ""}
          </p>
          {zoom !== 0 && (
            <Button variant="outline" size="sm" onClick={() => setZoom(0)}>
              Whole drive
            </Button>
          )}
          <Button
            variant="outline"
            size="sm"
            disabled={!chosen?.dir || chosen.id === zoom}
            onClick={() => {
              if (!views.has(chosen!.id)) void load([chosen!.id])
              setZoom(chosen!.id)
            }}
          >
            Zoom in
          </Button>
          <ToggleGroup
            aria-label="Chart"
            variant="outline"
            size="sm"
            spacing={0}
            value={[mode]}
            onValueChange={(v) => v[0] && setMode(v[0])}
          >
            <ToggleGroupItem value="blocks">Blocks</ToggleGroupItem>
            <ToggleGroupItem value="pie">Pie</ToggleGroupItem>
          </ToggleGroup>
        </div>
        <div className="min-h-0 flex-1">
          {mode === "blocks" ? (
            <Blocks
              chart={chart}
              picked={picked}
              onSize={(w, h) => setArea([w, h])}
              onHover={onHover}
              onPick={(id) => void reveal(id)}
            />
          ) : (
            zoomed && (
              <Pie
                view={zoomed}
                picked={picked}
                onPick={(id) => void reveal(id)}
              />
            )
          )}
        </div>
      </main>
      <footer className="flex items-center justify-between gap-4 border-t px-6 py-3">
        <p
          className="min-w-0 truncate text-sm text-muted-foreground"
          title={chosenPath ?? undefined}
        >
          {chosenPath ?? "Click a folder or a block to select it."}
        </p>
        <div className="flex shrink-0 gap-2">
          <Button
            variant="outline"
            size="lg"
            disabled={!chosen}
            onClick={() =>
              chosen && api.mapShow(token, chosen.id).catch(onError)
            }
          >
            <FolderSearchIcon data-icon="inline-start" />
            Show
          </Button>
          <Button
            variant="destructive"
            size="lg"
            disabled={!chosen}
            onClick={() => chosen && onRemove(chosen.id, chosenPath!)}
          >
            <Trash2Icon data-icon="inline-start" />
            Remove
          </Button>
        </div>
      </footer>
    </>
  )
}

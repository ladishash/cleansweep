"use client"

import * as React from "react"
import { useTheme } from "next-themes"
import {
  ChevronRightIcon,
  FileIcon,
  FolderIcon,
  FolderSearchIcon,
  CopyIcon,
  ExternalLinkIcon,
  FolderTreeIcon,
  SearchIcon,
  XIcon,
  RefreshCwIcon,
  Trash2Icon,
} from "lucide-react"

import { TopRow } from "@/components/top-row"
import { Button } from "@/components/ui/button"
import { ToggleGroup, ToggleGroupItem } from "@/components/ui/toggle-group"
import {
  api,
  formatSize,
  plural,
  type Drive,
  type MapChart,
  type MapFound,
  type MapPart,
  type MapView,
} from "@/lib/api"
import { Checkbox } from "@/components/ui/checkbox"
import {
  InputGroup,
  InputGroupAddon,
  InputGroupInput,
} from "@/components/ui/input-group"
import { useLatest } from "@/hooks/use-latest"
import { Grip, sized } from "@/components/grip"
import { Media, canOpen } from "@/components/media"
import { RowMenu } from "@/components/row-menu"
import {
  ContextMenuItem,
  ContextMenuSeparator,
} from "@/components/ui/context-menu"
import { usePref } from "@/lib/prefs"
import { readFilter, type FileFilter } from "@/lib/search"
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
      <header className="flex items-start gap-3 page-x pt-4 pb-4">
        <div>
          <h1
            data-screen-title
            tabIndex={-1}
            className="font-heading text-2xl font-bold outline-none"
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
              className="flex items-center gap-5 rounded-sm bg-card px-4 py-3.5 text-left text-sm outline-none hover:bg-muted focus-visible:ring-3 focus-visible:ring-ring/30"
            >
              <span className="w-9 shrink-0 font-heading text-2xl font-bold">
                {d.path.slice(0, 2)}
              </span>
              <span className="min-w-0 flex-1">
                <span className="flex justify-between gap-4">
                  <span className="truncate font-medium">
                    {d.label || "Drive"}
                  </span>
                  <span className="shrink-0 text-muted-foreground">
                    {size(used)} used, {size(d.free)} free
                  </span>
                </span>
                <span className="mt-2 block h-2 overflow-hidden rounded-sm bg-piece">
                  <span
                    className="block h-full bg-measure"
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

/** Always there on the left, so another drive is one click away. */
export function DriveBar({
  drives,
  drive,
  onPick,
  update,
  onUpdate,
}: {
  drives: Drive[]
  drive: string
  onPick: (path: string) => void
  /** The new version, when there is one. */
  update: string | null
  onUpdate: () => void
}) {
  return (
    <div className="relative shrink-0" style={{ width: sized("drives") }}>
      <nav
        aria-label="Drives"
        className="flex h-full flex-col gap-1 overflow-y-auto border-r px-2 py-3"
      >
        {drives.map((d) => {
          const used = ((d.total - d.free) / d.total) * 100
          const here = d.path === drive
          return (
            <button
              key={d.path}
              type="button"
              aria-current={here ? "page" : undefined}
              aria-label={`Drive ${d.path.slice(0, 2)}`}
              title={`${d.label || "Drive"} (${d.path.slice(0, 2)})\n${size(d.free)} free of ${size(d.total)}`}
              onClick={() => !here && onPick(d.path)}
              className={cn(
                "flex flex-col gap-1.5 rounded-sm px-2 py-2 text-left outline-none focus-visible:ring-3 focus-visible:ring-ring/30",
                here ? "inverse" : "hover:bg-card"
              )}
            >
              <span className="font-heading text-xl leading-none font-bold">
                {d.path.slice(0, 2)}
              </span>
              <span className="block h-1.5 w-full overflow-hidden rounded-sm bg-piece">
                <span
                  className="block h-full bg-measure"
                  style={{ width: `${used}%` }}
                />
              </span>
              <span className="text-xs whitespace-nowrap text-muted-foreground">
                {size(d.free)} free
              </span>
            </button>
          )
        })}
        {update && (
          <button
            type="button"
            title={`CleanSweep ${update} is out. Click to update.`}
            onClick={onUpdate}
            className="mt-auto flex flex-col gap-0.5 rounded-lg px-2 py-2 text-left text-xs outline-none hover:bg-muted/60 focus-visible:ring-3 focus-visible:ring-ring/30"
          >
            <span className="font-medium whitespace-nowrap">New update</span>
            <span className="text-muted-foreground">{update}</span>
          </button>
        )}
      </nav>
      <Grip
        name="drives"
        label="Width of the drive bar"
        className="inset-y-0 -right-1 w-2"
      />
    </div>
  )
}

/** The grey of a file type, or of everything else. The values are in globals.css, for both themes. */
const TONES = 12
const tone = (type: number) =>
  `var(--tone-${type >= 0 && type < TONES ? type : "rest"})`

/** A name and size on the map. */
type Label = { id: number; name: string; size: string }

/** Every file as a block in the grey of its type, the way WinDirStat shows them in colour. */
const Blocks = React.memo(function Blocks({
  chart,
  only,
  names,
  picked,
  onSize,
  act,
}: {
  chart: MapChart | null
  /** What gets a label when its block is big enough. */
  names: Label[]
  /** Only this file type stands out, the rest goes to the background. */
  only: number | null
  picked: number | null
  onSize: (w: number, h: number) => void
  act: React.RefObject<{
    hover: (id: number | null) => void
    pick: (id: number, more: boolean) => void
  }>
}) {
  const box = React.useRef<HTMLDivElement>(null)
  const canvas = React.useRef<HTMLCanvasElement>(null)
  const tell = React.useRef(onSize)
  // The canvas doesn't follow the theme by itself.
  const { resolvedTheme } = useTheme()
  React.useEffect(() => {
    tell.current = onSize
  })
  React.useEffect(() => {
    let timer: ReturnType<typeof setTimeout>
    const o = new ResizeObserver(([e]) => {
      // Behind the other tab it has no size, and the drawing stays good.
      if (!e.contentRect.width) return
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
    const style = getComputedStyle(c)
    const value = (name: string) => style.getPropertyValue(name)
    const tones = Array.from({ length: TONES }, (_, i) => value(`--tone-${i}`))
    const rest = value("--tone-rest")
    const chosen = value("--tone-picked")
    for (const [, x, y, w, h, type] of chart.files) {
      g.fillStyle =
        only === null ? (tones[type] ?? rest) : only === type ? chosen : rest
      // A thin gap keeps neighbours of the same type apart.
      g.fillRect(x, y, w > 3 ? w - 1 : w, h > 3 ? h - 1 : h)
    }
    g.strokeStyle = value("--background")
    g.lineWidth = 2
    for (const [, x, y, w, h] of chart.folders)
      if (w > 24 && h > 24) g.strokeRect(x, y, w, h)
  }, [chart, only, resolvedTheme])

  /** The block that was under the mouse last. Mostly it still is, which saves looking through all of them. */
  const last = React.useRef<MapChart["files"][number] | null>(null)
  React.useEffect(() => {
    last.current = null
  }, [chart])
  const at = (e: React.MouseEvent) => {
    const r = canvas.current!.getBoundingClientRect()
    const [px, py] = [e.clientX - r.left, e.clientY - r.top]
    const hit = ([, x, y, w, h]: MapChart["files"][number]) =>
      px >= x && px < x + w && py >= y && py < y + h
    if (!last.current || !hit(last.current))
      last.current = chart?.files.find(hit) ?? null
    return last.current?.[0] ?? null
  }
  const labels = React.useMemo(() => {
    if (!chart) return []
    const named = new Map(names.map((n) => [n.id, n]))
    // Small files of a folder share one block that carries the number of the folder, so folders come first.
    const found = new Map<number, Label & { at: MapChart["folders"][number] }>()
    for (const [id, x, y, w, h] of [...chart.folders, ...chart.files]) {
      const label = w > 84 && h > 64 && !found.has(id) && named.get(id)
      if (label) found.set(id, { ...label, at: [id, x, y, w, h] })
    }
    return [...found.values()]
  }, [chart, names])
  const mark =
    chart &&
    picked !== null &&
    (chart.folders.find((f) => f[0] === picked) ??
      chart.files.find((f) => f[0] === picked))
  return (
    <div ref={box} className="relative h-full overflow-hidden rounded-sm">
      <canvas
        ref={canvas}
        role="img"
        aria-label="All files as blocks. The list above shows the same."
        style={chart ? { width: chart.width, height: chart.height } : undefined}
        onMouseMove={(e) => act.current.hover(at(e))}
        onMouseLeave={() => act.current.hover(null)}
        onClick={(e) => {
          const id = at(e)
          if (id !== null) act.current.pick(id, e.ctrlKey || e.metaKey)
        }}
      />
      {labels.map(({ id, name, size, at }) => (
        <div
          key={id}
          aria-hidden
          className="pointer-events-none absolute rounded-sm bg-background px-2 pt-1 pb-1.5"
          style={{ left: at[1] + 6, top: at[2] + 6, maxWidth: at[3] - 13 }}
        >
          <p className="truncate text-xs leading-4">{name}</p>
          <p className="truncate text-sm leading-5 font-semibold">{size}</p>
        </div>
      ))}
      {mark && (
        <div
          className="pointer-events-none absolute border-3 border-foreground shadow-[0_0_0_1px_var(--background),inset_0_0_0_1px_var(--background)]"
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
})

/** What is under the mouse on the chart. Keeps that to itself, so moving over the blocks doesn't draw the list again. */
type Hover = { id: number; path: string; size: number }
function Under({
  ref,
  otherwise,
}: {
  /** Gets the function that changes the line. */
  ref: React.Ref<(hover: Hover | null) => void>
  otherwise: string
}) {
  const [hover, setHover] = React.useState<Hover | null>(null)
  React.useImperativeHandle(ref, () => setHover, [])
  return (
    <p className="min-w-0 flex-1 truncate text-sm text-muted-foreground">
      {hover ? `${hover.path}, ${size(hover.size)}` : otherwise}
    </p>
  )
}

function Pie({
  view,
  disk,
  picked,
  onPick,
}: {
  view: MapView
  disk: boolean
  picked: number | null
  onPick: (id: number, more: boolean) => void
}) {
  const heft = (p: MapPart) => (disk ? p.disk : p.size)
  const whole = disk ? view.disk : view.size
  const big = view.parts.filter((p) => heft(p) > whole * 0.012).slice(0, 12)
  const starts = big.map(
    (_, i) => big.slice(0, i).reduce((n, p) => n + heft(p), 0) / whole
  )
  const other = 1 - big.reduce((n, p) => n + heft(p), 0) / whole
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
            d={slice(starts[i], heft(p) / whole)}
            fill={picked === p.id ? "var(--tone-picked)" : tone(i)}
            stroke="var(--background)"
            strokeWidth={0.6}
            className="cursor-pointer hover:opacity-80"
            onClick={(e) => onPick(p.id, e.ctrlKey || e.metaKey)}
          >
            <title>{`${p.name}, ${size(heft(p))}`}</title>
          </path>
        ))}
        {other > 0.002 && (
          <path
            d={slice(1 - other, other)}
            fill={tone(-1)}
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
              style={{ background: tone(i) }}
            />
            <span className="max-w-56 truncate">{p.name}</span>
            <span className="text-muted-foreground">
              {percent(heft(p), whole)}
            </span>
          </li>
        ))}
      </ul>
    </div>
  )
}

/** What was unfolded and selected. Lives outside, so it survives a visit to another screen. */
export type MapMemory = {
  open: number[]
  picked: number | null
  zoom: number
  marks?: Mark[]
  tab?: string
  text?: string
  only?: number | null
  least?: string
  age?: string
  within?: { id: number; name: string } | null
  /** What Windows counted as used beyond this map, when it was opened first. */
  unseen?: number | null
}

/** One selected file or folder. */
type Mark = {
  id: number
  path: string
  size: number
  disk: number
  /** The drive's own tables: nothing to remove. */
  fixed: boolean
}

const inside = (path: string, folder: string) =>
  path.startsWith(folder.replace(/\\$/, "") + "\\")

type Keys = { ctrlKey?: boolean; metaKey?: boolean; shiftKey?: boolean }

const MB = 1024 ** 2
const SIZES: [string, string][] = [
  ["", "Any size"],
  [String(100 * MB), "Over 100 MB"],
  [String(1024 * MB), "Over 1 GB"],
  [String(10240 * MB), "Over 10 GB"],
]
const AGES: [string, string][] = [
  ["", "Any age"],
  ["180", "Over 6 months old"],
  ["365", "Over 1 year old"],
  ["1095", "Over 3 years old"],
]

function Choice({
  label,
  value,
  onChange,
  options,
}: {
  label: string
  value: string
  onChange: (value: string) => void
  options: [value: string, name: string][]
}) {
  return (
    <select
      aria-label={label}
      title={label}
      value={value}
      onChange={(e) => onChange(e.target.value)}
      className={cn(
        "h-7 w-32 rounded-2xl border border-input px-1 text-sm font-semibold outline-none focus-visible:ring-3 focus-visible:ring-ring/30",
        value ? "inverse" : "bg-card"
      )}
    >
      {options.map(([v, name]) => (
        <option key={v} value={v}>
          {name}
        </option>
      ))}
    </select>
  )
}

/** The tick box of a row. Out of sight until it is of use. */
function Pick({
  name,
  on,
  show,
  off,
  onFlip,
}: {
  name: string
  on: boolean
  show: boolean
  off?: boolean
  onFlip: (keys: Keys) => void
}) {
  return (
    <span
      className={cn(
        "flex shrink-0 opacity-0 group-hover:opacity-100",
        (show || on) && "opacity-100",
        off && "invisible"
      )}
      onClickCapture={(e) => {
        e.preventDefault()
        e.stopPropagation()
        onFlip({ ctrlKey: true, shiftKey: e.shiftKey })
      }}
      onDoubleClick={(e) => e.stopPropagation()}
    >
      <Checkbox tabIndex={-1} aria-label={`Select ${name}`} checked={on} />
    </span>
  )
}

/** `held`: a folder around it is selected, so it goes too. */
type Row = {
  part: MapPart
  level: number
  of: number
  parent: number
  held: boolean
}

// Wide columns give way when the window is small, so the name always has room.
const COLUMNS =
  "grid items-center gap-3 [grid-template-columns:var(--cols)] max-[900px]:[grid-template-columns:var(--cols-small)] max-[900px]:[&>*:nth-child(n+4)]:hidden"
const NAME = "minmax(8rem,1fr)"
const col = (name: "share" | "size" | "files" | "folders" | "weight") =>
  `minmax(3rem,${sized(name)})`
const TREE_COLUMNS = {
  "--cols": [
    NAME,
    ...(["share", "size", "files", "folders"] as const).map(col),
  ].join(" "),
  "--cols-small": [NAME, col("share"), col("size")].join(" "),
} as React.CSSProperties
const FILE_COLUMNS = {
  gridTemplateColumns: `minmax(6rem,${sized("name")}) minmax(4rem,1fr) ${col("weight")}`,
}

type Actions = {
  choose: (keys: Keys, id: number) => void
  toggle: (part: MapPart) => void
  openFile: (id: number) => void
}

/** One line of the tree. Drawn again only when something about it changes. */
const TreeRow = React.memo(function TreeRow({
  part: p,
  level,
  of,
  on,
  open,
  current,
  show,
  disk,
  token,
  act,
}: {
  part: MapPart
  level: number
  /** Size of the folder around it. */
  of: number
  /** Selected, or in a selected folder. */
  on: boolean
  open: boolean
  /** Where the keyboard is, when that isn't the selection. */
  current: boolean
  /** Tick boxes stay in sight while several are selected. */
  show: boolean
  disk: boolean
  token: number
  act: React.RefObject<Actions>
}) {
  const heft = disk ? p.disk : p.size
  return (
    <div
      id={`row-${p.id}`}
      data-id={p.id}
      data-row={p.id}
      role="treeitem"
      aria-level={level}
      aria-label={p.name}
      aria-selected={on}
      aria-expanded={p.dir ? open : undefined}
      onClick={(e) => act.current.choose(e, p.id)}
      onDoubleClick={() =>
        p.dir
          ? act.current.toggle(p)
          : canOpen(p.name) && act.current.openFile(p.id)
      }
      className={cn(
        COLUMNS,
        "group h-7.5 cursor-default px-3 text-sm lazy-row [contain-intrinsic-size:auto_1.875rem]",
        on ? "inverse" : "hover:bg-muted",
        current && "ring-1 ring-foreground/25 ring-inset"
      )}
    >
      <span
        className="flex min-w-0 items-center gap-1.5"
        style={{ paddingLeft: (level - 1) * 16 }}
      >
        <Pick
          name={p.name}
          on={on}
          show={show}
          off={p.note === 2}
          onFlip={(keys) => act.current.choose(keys, p.id)}
        />
        {p.dir && p.files + p.folders > 0 ? (
          <button
            type="button"
            tabIndex={-1}
            aria-label={`${open ? "Fold" : "Unfold"} ${p.name}`}
            className="rounded p-0.5 hover:bg-foreground/10"
            onClick={(e) => {
              e.stopPropagation()
              act.current.toggle(p)
            }}
            onDoubleClick={(e) => e.stopPropagation()}
          >
            <ChevronRightIcon className={cn("size-3.5", open && "rotate-90")} />
          </button>
        ) : (
          <span className="w-[18px] shrink-0" />
        )}
        <Media
          token={token}
          id={p.id}
          name={p.dir ? "" : p.name}
          className="gap-1.5"
          icon={
            p.dir ? (
              <FolderIcon className="size-4 shrink-0" />
            ) : (
              <FileIcon className="size-4 shrink-0 text-muted-foreground" />
            )
          }
        >
          <span className="truncate" title={p.name}>
            {p.name}
          </span>
        </Media>
      </span>
      <span className="flex items-center gap-2">
        <span className="h-1.5 flex-1 overflow-hidden rounded-sm bg-piece">
          <span
            className="block h-full bg-measure"
            style={{
              width: `${of ? (heft / of) * 100 : 0}%`,
            }}
          />
        </span>
        <span className="w-12 text-right text-xs text-muted-foreground">
          {percent(heft, of)}
        </span>
      </span>
      <span
        className="text-right font-semibold whitespace-nowrap"
        title={
          p.note === 1
            ? "The same file under another name. It is already counted there."
            : `${size(p.size)}, ${size(p.disk)} on disk`
        }
      >
        {p.note === 1 ? "counted" : size(heft)}
      </span>
      <span className="text-right text-muted-foreground">
        {p.dir ? count(p.files) : ""}
      </span>
      <span className="text-right text-muted-foreground">
        {p.dir ? count(p.folders) : ""}
      </span>
    </div>
  )
})

/** One line of the file search. Same idea. */
const FileRow = React.memo(function FileRow({
  file: f,
  marked,
  on,
  show,
  disk,
  token,
  act,
}: {
  file: MapFound["hits"][number]
  marked: boolean
  on: boolean
  show: boolean
  disk: boolean
  token: number
  act: React.RefObject<Actions>
}) {
  return (
    <li
      data-row={f.id}
      className={cn(
        "group flex h-7.5 items-center gap-1.5 pl-3 lazy-row [contain-intrinsic-size:auto_1.875rem]",
        on ? "inverse" : "hover:bg-muted"
      )}
    >
      <Pick
        name={f.name}
        on={on}
        show={show}
        onFlip={(keys) => act.current.choose(keys, f.id)}
      />
      <button
        type="button"
        aria-pressed={marked}
        onClick={(e) => act.current.choose(e, f.id)}
        onDoubleClick={() =>
          !f.dir && canOpen(f.name) && act.current.openFile(f.id)
        }
        style={FILE_COLUMNS}
        className="grid min-w-0 flex-1 items-center gap-3 py-1 pr-3 text-left text-sm outline-none focus-visible:underline"
      >
        <Media
          token={token}
          id={f.id}
          name={f.dir ? "" : f.name}
          className="gap-2"
          icon={
            f.dir ? (
              <FolderIcon className="size-4 shrink-0" />
            ) : (
              <span
                className="size-3 shrink-0 rounded-sm"
                style={{
                  background: tone(f.kind),
                }}
              />
            )
          }
        >
          <span className="truncate" title={f.name}>
            {f.name}
          </span>
        </Media>
        <span
          className="truncate text-xs text-muted-foreground"
          title={f.folder}
        >
          {f.folder}
        </span>
        <span className="text-right font-semibold">
          {size(disk ? f.disk : f.size)}
        </span>
      </button>
    </li>
  )
})

export function DiskMap({
  token,
  drive,
  drives,
  memory,
  newer,
  onNewer,
  onRemove,
  onRefresh,
  onOwnWindow,
  onError,
  goto,
  onWent,
}: {
  token: number
  drive: string
  drives: Drive[]
  memory: MapMemory
  /** The saved map is open, and the drive has been read again meanwhile. */
  newer: boolean
  onNewer: () => void
  onRemove: (ids: number[], path: string) => void
  onRefresh: () => void
  /** Opens the map in a window of its own. Not there when it already has one. */
  onOwnWindow?: () => void
  onError: (e: unknown) => void
  /** An entry to unfold the list to, asked for by the main window. */
  goto: number | null
  onWent: () => void
}) {
  const [views, setViews] = React.useState<Map<number, MapView>>(new Map())
  /** Long folders only list their biggest entries. These were asked for as well. */
  const [extra, setExtra] = React.useState<
    Map<number, { parent: number; part: MapPart }>
  >(new Map())
  const [open, setOpen] = React.useState(() => new Set(memory.open))
  const [picked, setPicked] = React.useState(memory.picked)
  const [marks, setMarks] = React.useState(
    () => new Map((memory.marks ?? []).map((m) => [m.id, m]))
  )
  /** Where a Shift+click range starts. */
  const anchor = React.useRef(memory.picked)
  /** Counts up when a new selection starts, so a late answer can't bring back an older one. */
  const fresh = React.useRef(0)
  const [zoom, setZoom] = React.useState(memory.zoom)
  const [mode, setMode] = React.useState("blocks")
  const [measure, setMeasure] = usePref("measure", "disk", ["disk", "size"])
  const disk = measure === "disk"
  const heft = (p: { size: number; disk: number }) => (disk ? p.disk : p.size)
  const [tab, setTab] = React.useState(memory.tab ?? "folders")
  const [text, setText] = React.useState(memory.text ?? "")
  const [only, setOnly] = React.useState(memory.only ?? null)
  const [least, setLeast] = React.useState(memory.least ?? "")
  const [age, setAge] = React.useState(memory.age ?? "")
  /** The search only looks in this folder. */
  const [within, setWithin] = React.useState(memory.within ?? null)
  const [unseen, setUnseen] = React.useState(memory.unseen ?? null)
  const [found, setFound] = React.useState<MapFound | null>(null)
  const search = React.useRef<HTMLInputElement>(null)
  const title = React.useRef<HTMLHeadingElement>(null)
  const [area, setArea] = React.useState<[number, number]>([0, 0])
  const [chart, setChart] = React.useState<MapChart | null>(null)
  const setHover = React.useRef<(hover: Hover | null) => void>(null)
  const tree = React.useRef<HTMLDivElement>(null)
  const over = React.useRef<number | null>(null)

  React.useEffect(() => {
    Object.assign(memory, {
      open: [...open],
      picked,
      zoom,
      marks: [...marks.values()],
      tab,
      text,
      only,
      least,
      age,
      within,
      unseen,
    })
  }, [
    memory,
    open,
    picked,
    zoom,
    marks,
    tab,
    text,
    only,
    least,
    age,
    within,
    unseen,
  ])

  // What was removed meanwhile can't stay selected.
  React.useEffect(() => {
    const before = memory.marks ?? []
    void Promise.all(
      before.map((m) => api.mapView(token, m.id, disk).catch(() => null))
    ).then((got) => {
      if (before.length)
        setMarks((old) => {
          const next = new Map(old)
          before.forEach((m, i) => {
            const v = got[i]
            if (!v) next.delete(m.id)
            else if (next.has(m.id))
              next.set(m.id, { ...m, size: v.size, disk: v.disk })
          })
          return next
        })
      if (tab === "folders")
        before.slice(0, 50).forEach((m, i) => got[i] && void unfoldTo(m.id))
    })
    // Only when the screen opens.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [token])

  const measured = React.useRef(disk)
  React.useEffect(() => {
    measured.current = disk
  }, [disk])

  const load = React.useCallback(
    async (ids: number[]) => {
      // A folder that was removed meanwhile has no view any more.
      const got = await Promise.all(
        ids.map((id) => api.mapView(token, id, disk).catch(() => null))
      )
      // Measured the other way meanwhile.
      if (measured.current !== disk) return got
      setViews((old) => {
        const next = new Map(old)
        for (const v of got) if (v) next.set(v.id, v)
        return next
      })
      return got
    },
    [token, disk]
  )

  React.useEffect(() => {
    void load([0, ...open, zoom]).then((got) => {
      if (!got[0]) onError("This map is out of date. Read the drive again.")
      // The folder in the chart was removed.
      else if (!got.at(-1)) setZoom(0)
    })
    // Only when the screen opens or sizes are measured differently.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [load])

  React.useEffect(() => {
    const [w, h] = area
    if (!w || !h) return
    let alive = true
    api
      .mapChart(token, zoom, w, h, disk)
      .then((c) => alive && setChart({ ...c, width: w, height: h }))
      .catch(() => {})
    return () => {
      alive = false
    }
  }, [token, zoom, area, disk])

  React.useEffect(() => {
    if (tab !== "files") return
    let alive = true
    const timer = setTimeout(() => {
      const typed = readFilter(text)
      // What is typed counts more than what is chosen beside it.
      const filter: FileFilter = {
        kind: only,
        folder: within?.id,
        ...(least && { min: Number(least) }),
        ...(age && { older: Number(age) }),
        ...typed.filter,
      }
      api
        .mapFind(token, typed.text, filter, disk)
        .then((f) => alive && setFound(f))
        .catch((e) => alive && onError(e))
    }, 150)
    return () => {
      alive = false
      clearTimeout(timer)
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [tab, token, text, only, least, age, within, disk])

  React.useEffect(() => {
    const onFind = (e: KeyboardEvent) => {
      if (!(e.ctrlKey || e.metaKey) || e.key.toLowerCase() !== "f") return
      // The program list is in front.
      if (!title.current?.offsetParent) return
      e.preventDefault()
      setTab("files")
      setTimeout(() => search.current?.select())
    }
    window.addEventListener("keydown", onFind)
    return () => window.removeEventListener("keydown", onFind)
  }, [])

  const rows: Row[] = []
  const add = (id: number, level: number, held: boolean) => {
    const v = views.get(id)
    if (!v) return
    const more = [...extra.values()]
      .filter(
        (x) => x.parent === id && !v.parts.some((p) => p.id === x.part.id)
      )
      .map((x) => x.part)
    for (const part of [...v.parts, ...more]) {
      rows.push({ part, level, of: heft(v), parent: id, held })
      if (open.has(part.id)) add(part.id, level + 1, held || marks.has(part.id))
    }
  }
  add(0, 1, false)

  const top = views.get(0)
  const zoomed = views.get(zoom)
  const names = React.useMemo<Label[]>(
    () =>
      (zoomed?.parts ?? []).map((p) => ({
        id: p.id,
        name: p.name,
        size: size(disk ? p.disk : p.size),
      })),
    [zoomed, disk]
  )
  const row = rows.find((r) => r.part.id === picked) ?? null
  const chosen = row?.part ?? null
  const here = drives.find((d) => d.path === drive)
  // What Windows counts as used, but shows to nobody. Kept from the first look: deleting only moves files to the Recycle Bin.
  React.useEffect(() => {
    if (unseen === null && here && top)
      // eslint-disable-next-line react-hooks/set-state-in-effect
      setUnseen(here.total - here.free - top.disk)
  }, [unseen, here, top])
  const entries: Mark[] = rows.map(({ part: p, parent }) => ({
    id: p.id,
    path: `${views.get(parent)!.path.replace(/\\$/, "")}\\${p.name}`,
    size: p.size,
    disk: p.disk,
    fixed: p.note === 2,
  }))
  const hits: Mark[] = (found?.hits ?? []).map((f) => ({
    id: f.id,
    path: `${f.folder.replace(/\\$/, "")}\\${f.name}`,
    size: f.size,
    disk: f.disk,
    fixed: false,
  }))
  // What lies in a selected folder goes with it, so it counts only once.
  const paths = new Set([...marks.values()].map((m) => m.path))
  const isHeld = (path: string) => {
    for (
      let i = path.lastIndexOf("\\");
      i > 2;
      i = path.lastIndexOf("\\", i - 1)
    )
      if (paths.has(path.slice(0, i))) return true
    return false
  }
  const tops = [...marks.values()].filter((m) => !isHeld(m.path))
  const canRemove = tops.length > 0 && !tops.some((m) => m.fixed)
  const removeMarked = () =>
    canRemove &&
    onRemove(
      tops.map((m) => m.id),
      tops[0].path
    )

  /** Click selects one, Ctrl adds or takes away, Shift takes everything up to there. */
  function choose(keys: Keys, i: number, list: Mark[]) {
    const to = list[i]
    const more = keys.ctrlKey || keys.metaKey
    const from = list.findIndex((m) => m.id === anchor.current)
    if (!more) fresh.current++
    if (keys.shiftKey && from >= 0) {
      const range = list
        .slice(Math.min(from, i), Math.max(from, i) + 1)
        .filter((m) => !m.fixed)
      setMarks(
        (old) =>
          new Map([
            ...(more ? old : []),
            ...range.map((m) => [m.id, m] as const),
          ])
      )
    } else {
      anchor.current = to.id
      if (more) flip(to)
      else setMarks(new Map([[to.id, to]]))
    }
    setPicked(to.id)
  }

  function flip(m: Mark) {
    setMarks((old) => {
      // The drive's own tables can be looked at, but not selected along with others.
      const next = new Map([...old].filter(([, o]) => !o.fixed))
      // Taking something out of a selected folder means that folder can't go as a whole.
      const around = [...next.values()].filter((o) => inside(m.path, o.path))
      if (next.delete(m.id) || around.length)
        for (const o of around) next.delete(o.id)
      else if (!m.fixed) next.set(m.id, m)
      return next
    })
  }

  const act = useLatest<Actions>({
    choose: (keys, id) => {
      const list = tab === "files" ? hits : entries
      const i = list.findIndex((m) => m.id === id)
      if (i >= 0) choose(keys, i, list)
    },
    toggle: (part) => void toggle(part),
    openFile: (id) => openFile(id),
  })

  function clear() {
    fresh.current++
    setMarks(new Map())
  }

  const show = (id: number) =>
    requestAnimationFrame(() =>
      tree.current
        ?.querySelector(`[data-id="${id}"]`)
        ?.scrollIntoView({ block: "nearest" })
    )

  async function toggle(p: MapPart, on = !open.has(p.id)) {
    if (!p.dir) return
    if (on) await load([p.id])
    setOpen((o) => {
      const next = new Set(o)
      if (on) next.add(p.id)
      else next.delete(p.id)
      return next
    })
  }

  /** Unfolds the list down to this entry. */
  async function unfoldTo(id: number) {
    const v = await api.mapView(token, id, disk).catch(() => null)
    if (!v) return null
    const above = v.way.slice(0, -1)
    await load(above)
    if (above.length) {
      const part: MapPart = {
        id,
        name: v.path.split("\\").pop() ?? v.path,
        size: v.size,
        disk: v.disk,
        note: v.note,
        files: v.files,
        folders: v.folders,
        dir: v.folders > 0 || v.parts.length > 0,
      }
      setExtra((old) => new Map(old).set(id, { parent: above.at(-1)!, part }))
      setOpen((o) => new Set([...o, ...above]))
    }
    return v
  }

  /** From the chart: selects the entry and shows it in the list. */
  async function reveal(id: number, more = false) {
    if (!more) clear()
    const mine = fresh.current
    const v = await unfoldTo(id)
    if (!v || mine !== fresh.current) return
    const mark = {
      id,
      path: v.path,
      size: v.size,
      disk: v.disk,
      // Number 0 is the whole drive.
      fixed: v.note === 2 || id === 0,
    }
    anchor.current = id
    if (more) flip(mark)
    else setMarks((old) => new Map(old).set(id, mark))
    setPicked(id)
    show(id)
  }

  const went = React.useRef<() => void>(() => {})
  React.useEffect(() => {
    went.current = () => {
      if (goto === null) return
      onWent()
      setTab("folders")
      setZoom(0)
      void reveal(goto)
    }
  })
  React.useEffect(() => went.current(), [goto])

  /** A right-click selects the row under it, unless that is selected already. */
  function onTarget(row: string | null, e: React.MouseEvent) {
    const id =
      row !== null
        ? Number(row)
        : e.target instanceof HTMLCanvasElement
          ? over.current
          : null
    // The menu key of the keyboard goes to the list itself.
    if (id === null) return e.target === tree.current && marks.size > 0
    if (marks.has(id)) return true
    const list = tab === "files" ? hits : entries
    const i = row === null ? -1 : list.findIndex((m) => m.id === id)
    if (i >= 0) choose({}, i, list)
    else void reveal(id)
    return true
  }

  const copy = () =>
    navigator.clipboard
      .writeText(tops.map((m) => m.path).join("\r\n"))
      .catch(onError)
  const single = tops.length === 1 && !tops[0].fixed ? tops[0] : null
  /** The one selected folder, which a search can be narrowed to. */
  const folder =
    single &&
    (tab === "files"
      ? found?.hits.find((h) => h.id === single.id)?.dir
      : rows.find((r) => r.part.id === single.id)?.part.dir)
      ? single
      : null
  const openFile = (id: number) => void api.mapOpen(token, id).catch(onError)
  const explorer = () =>
    single && void api.mapShow(token, single.id).catch(onError)

  function onHover(id: number | null) {
    if (over.current === id) return
    over.current = id
    if (id === null) return setHover.current?.(null)
    api
      .mapView(token, id, disk)
      .then(
        (v) =>
          over.current === id &&
          setHover.current?.({ id, path: v.path, size: heft(v) })
      )
      .catch(() => {})
  }

  const blocks = useLatest({
    hover: onHover,
    pick: (id: number, more: boolean) => void reveal(id, more),
  })
  const onSize = React.useCallback(
    (w: number, h: number) =>
      setArea((old) => (old[0] === w && old[1] === h ? old : [w, h])),
    []
  )

  function onFilesKey(e: React.KeyboardEvent) {
    if (e.key === "Escape" && marks.size) clear()
    else if (e.key === "Delete" && canRemove) removeMarked()
    else return
    e.preventDefault()
  }

  function onKey(e: React.KeyboardEvent) {
    // A tick box that was clicked keeps the focus and answers to Space itself.
    if (e.key === " " && (e.target as HTMLElement).closest("[role=checkbox]"))
      return
    const i = rows.findIndex((r) => r.part.id === picked)
    const go = (n: number) => {
      const next = rows[Math.max(0, Math.min(rows.length - 1, n))]
      if (!next) return
      if (e.ctrlKey) setPicked(next.part.id)
      else choose({ shiftKey: e.shiftKey }, rows.indexOf(next), entries)
      show(next.part.id)
    }
    if (e.key === "ArrowDown") go(i + 1)
    else if (e.key === "ArrowUp") go(i - 1)
    else if (e.key === "ArrowRight" && chosen) void toggle(chosen, true)
    else if (e.key === "ArrowLeft" && row) {
      if (open.has(row.part.id)) void toggle(row.part, false)
      else if (row.parent) go(rows.findIndex((r) => r.part.id === row.parent))
    } else if (e.key === "Enter" && chosen) {
      if (chosen.dir) void toggle(chosen)
      else if (canOpen(chosen.name)) openFile(chosen.id)
    } else if (e.key === " " && i >= 0) choose({ ctrlKey: true }, i, entries)
    else return onFilesKey(e)
    e.preventDefault()
  }

  return (
    <>
      <TopRow>
        <header className="flex min-h-11 flex-wrap items-center gap-x-3 gap-y-2">
          <div className="min-w-0 flex-[1_1_20rem]">
            <h1
              ref={title}
              data-screen-title
              tabIndex={-1}
              className="font-heading text-2xl leading-6 font-bold outline-none"
            >
              {drive.slice(0, 2)} {here?.label}
            </h1>
            <p className="text-sm text-muted-foreground">
              {top
                ? `${size(heft(top))} in ${plural(top.files, "file")}`
                : "Opening"}
              {top && (
                <span className="max-[900px]:hidden">{` and ${plural(top.folders, "folder")}`}</span>
              )}
              {here && `. ${size(here.free)} free of ${size(here.total)}`}
              {disk &&
                here &&
                unseen !== null &&
                unseen > (here.total - here.free) * 0.02 && (
                  <span className="max-[900px]:hidden">
                    {`. Windows uses ${size(unseen)} more that can't be shown`}
                  </span>
                )}
            </p>
          </div>
          <div className="flex items-center gap-3">
            <ToggleGroup
              aria-label="Measure"
              variant="outline"
              spacing={0}
              value={[measure]}
              onValueChange={(v) => v[0] && setMeasure(v[0] as typeof measure)}
            >
              <ToggleGroupItem
                value="disk"
                title="Room taken on the drive. Adds up to what Windows shows as used."
              >
                On disk
              </ToggleGroupItem>
              <ToggleGroupItem
                value="size"
                title="Size of the files themselves"
              >
                File size
              </ToggleGroupItem>
            </ToggleGroup>
            {newer && <Button onClick={onNewer}>Show the latest</Button>}
            <Button variant="outline" onClick={onRefresh}>
              <RefreshCwIcon data-icon="inline-start" />
              Read again
            </Button>
            {onOwnWindow && (
              <Button
                variant="outline"
                size="icon"
                aria-label="Open in its own window"
                title="Open in its own window, next to the programs"
                onClick={onOwnWindow}
              >
                <ExternalLinkIcon />
              </Button>
            )}
          </div>
        </header>
      </TopRow>
      <RowMenu
        onTarget={onTarget}
        menu={
          <>
            {single && canOpen(single.path) && (
              <ContextMenuItem onClick={() => openFile(single.id)}>
                <ExternalLinkIcon />
                Open
              </ContextMenuItem>
            )}
            <ContextMenuItem disabled={!single} onClick={explorer}>
              <FolderSearchIcon />
              Show in File Explorer
            </ContextMenuItem>
            {tab === "files" && (
              <ContextMenuItem
                disabled={!single}
                onClick={() => {
                  setTab("folders")
                  if (single) void reveal(single.id)
                }}
              >
                <FolderTreeIcon />
                Show in folders
              </ContextMenuItem>
            )}
            {folder && (
              <ContextMenuItem
                onClick={() => {
                  setWithin({
                    id: folder.id,
                    name: folder.path.split("\\").pop() ?? folder.path,
                  })
                  setTab("files")
                  setTimeout(() => search.current?.focus())
                }}
              >
                <SearchIcon />
                Search in this folder
              </ContextMenuItem>
            )}
            <ContextMenuItem disabled={!tops.length} onClick={copy}>
              <CopyIcon />
              {tops.length > 1
                ? `Copy ${count(tops.length)} paths`
                : "Copy path"}
            </ContextMenuItem>
            <ContextMenuSeparator />
            <ContextMenuItem
              variant="destructive"
              disabled={!canRemove}
              onClick={removeMarked}
            >
              <Trash2Icon />
              {tops.length > 1
                ? `Remove ${count(tops.length)} items`
                : "Remove"}
            </ContextMenuItem>
          </>
        }
      >
        <main
          className={cn(
            "flex min-h-0 flex-1 flex-col gap-3 px-6 pb-3",
            onOwnWindow && "pt-3"
          )}
        >
          <div className="flex min-h-28 flex-1 gap-3">
            <div className="flex min-w-0 flex-1 flex-col overflow-hidden rounded-lg bg-card">
              <div className="flex flex-wrap items-center gap-2 border-b p-1.5">
                <ToggleGroup
                  aria-label="List"
                  size="sm"
                  spacing={0}
                  value={[tab]}
                  onValueChange={(v) => {
                    if (!v[0]) return
                    setTab(v[0])
                    if (v[0] === "folders")
                      for (const id of [...marks.keys()].slice(0, 50))
                        void unfoldTo(id)
                  }}
                >
                  <ToggleGroupItem value="folders">Folders</ToggleGroupItem>
                  <ToggleGroupItem value="files">Files</ToggleGroupItem>
                </ToggleGroup>
                {tab === "files" && (
                  <InputGroup className="h-7 min-w-40 flex-1">
                    <InputGroupAddon>
                      <SearchIcon />
                    </InputGroupAddon>
                    <InputGroupInput
                      ref={search}
                      autoFocus
                      aria-label="Find files"
                      placeholder="Part of a name, *.mp4 or >1GB"
                      value={text}
                      onChange={(e) => setText(e.target.value)}
                    />
                  </InputGroup>
                )}
                {tab === "files" && (
                  <>
                    <Choice
                      label="Size"
                      value={least}
                      onChange={setLeast}
                      options={SIZES}
                    />
                    <Choice
                      label="Last changed"
                      value={age}
                      onChange={setAge}
                      options={AGES}
                    />
                  </>
                )}
                {tab === "files" && within && (
                  <Button
                    variant="secondary"
                    size="sm"
                    title="Search the whole drive again"
                    className="max-w-48"
                    onClick={() => setWithin(null)}
                  >
                    <span className="truncate">In {within.name}</span>
                    <XIcon data-icon="inline-end" />
                  </Button>
                )}
                {only !== null && chart && (
                  <Button
                    variant="secondary"
                    size="sm"
                    onClick={() => setOnly(null)}
                  >
                    Only .{chart.types[only]?.name}
                    <XIcon data-icon="inline-end" />
                  </Button>
                )}
                {tab === "files" && found && (
                  <span className="ml-auto pr-1.5 text-xs whitespace-nowrap text-muted-foreground max-[900px]:hidden">
                    {found.count > found.hits.length
                      ? `${count(found.hits.length)} biggest of ${count(found.count)}`
                      : plural(found.count, "match", "matches")}
                    , {size(heft(found))}
                  </span>
                )}
              </div>
              {tab === "files" ? (
                <>
                  <div
                    style={FILE_COLUMNS}
                    className="grid [scrollbar-gutter:stable] gap-3 overflow-hidden border-b py-1.5 pr-3 pl-[34px] text-xs text-muted-foreground"
                  >
                    <span>Name</span>
                    <span className="relative">
                      <Grip
                        line
                        name="name"
                        label="Width of the names"
                        className="inset-y-0 -left-3 w-3"
                      />
                      Folder
                    </span>
                    <span className="relative text-right">
                      <Grip
                        line
                        grows={-1}
                        name="weight"
                        label="Width of the sizes"
                        className="inset-y-0 -left-3 w-3"
                      />
                      Size
                    </span>
                  </div>
                  <ul
                    aria-label="Files"
                    onKeyDown={onFilesKey}
                    className="min-h-0 flex-1 [scrollbar-gutter:stable] overflow-y-auto py-1"
                  >
                    {found?.hits.map((f, i) => (
                      <FileRow
                        key={f.id}
                        file={f}
                        marked={marks.has(f.id)}
                        on={marks.has(f.id) || isHeld(hits[i].path)}
                        show={marks.size > 1}
                        disk={disk}
                        token={token}
                        act={act}
                      />
                    ))}
                    {found?.count === 0 && (
                      <li className="px-3 py-2 text-sm text-muted-foreground">
                        Nothing found on {drive.slice(0, 2)}
                      </li>
                    )}
                  </ul>
                </>
              ) : (
                <>
                  <div
                    style={TREE_COLUMNS}
                    className={cn(
                      COLUMNS,
                      "[scrollbar-gutter:stable] overflow-hidden border-b px-3 py-1.5 text-xs text-muted-foreground"
                    )}
                  >
                    <span>Name</span>
                    <span className="relative truncate overflow-visible">
                      <Grip
                        line
                        grows={-1}
                        name="share"
                        label="Width of the shares"
                        className="inset-y-0 -left-3 w-3"
                      />
                      <span className="block truncate">
                        Share of its folder
                      </span>
                    </span>
                    <span className="relative text-right">
                      <Grip
                        line
                        grows={-1}
                        name="size"
                        label="Width of the sizes"
                        className="inset-y-0 -left-3 w-3"
                      />
                      Size
                    </span>
                    <span className="relative text-right">
                      <Grip
                        line
                        grows={-1}
                        name="files"
                        label="Width of the file counts"
                        className="inset-y-0 -left-3 w-3"
                      />
                      Files
                    </span>
                    <span className="relative text-right">
                      <Grip
                        line
                        grows={-1}
                        name="folders"
                        label="Width of the folder counts"
                        className="inset-y-0 -left-3 w-3"
                      />
                      Folders
                    </span>
                  </div>
                  <div
                    ref={tree}
                    role="tree"
                    aria-multiselectable
                    aria-activedescendant={row ? `row-${picked}` : undefined}
                    aria-label={`Folders on ${drive}`}
                    tabIndex={0}
                    onKeyDown={onKey}
                    style={TREE_COLUMNS}
                    className="min-h-0 flex-1 [scrollbar-gutter:stable] overflow-y-auto outline-none focus-visible:ring-2 focus-visible:ring-ring/50 focus-visible:ring-inset"
                  >
                    {rows.map(({ part: p, level, of, held }) => (
                      <TreeRow
                        key={p.id}
                        part={p}
                        level={level}
                        of={of}
                        on={held || marks.has(p.id)}
                        open={open.has(p.id)}
                        current={
                          picked === p.id &&
                          !(marks.size === 1 && marks.has(p.id))
                        }
                        show={marks.size > 1}
                        disk={disk}
                        token={token}
                        act={act}
                      />
                    ))}
                  </div>
                </>
              )}
            </div>
            {chart && mode === "blocks" && (
              <div
                className="relative hidden max-w-[50%] shrink-0 min-[900px]:block"
                style={{ width: sized("types") }}
              >
                <Grip
                  grows={-1}
                  name="types"
                  label="Width of the file types"
                  className="inset-y-0 -left-3 w-3"
                />
                <div className="flex h-full flex-col overflow-hidden rounded-lg bg-card">
                  <p className="border-b px-3 py-1.5 text-xs text-muted-foreground">
                    File types on {drive.slice(0, 2)}
                  </p>
                  <ul className="min-h-0 flex-1 overflow-y-auto px-1.5 py-1.5 text-sm">
                    {chart.types.map((t, i) => (
                      <li key={t.name}>
                        <button
                          type="button"
                          aria-pressed={only === i}
                          title={`${plural(t.files, "file")}. Click to show only these.`}
                          onClick={() => setOnly((o) => (o === i ? null : i))}
                          className={cn(
                            "flex w-full items-center gap-2 rounded-sm px-1.5 py-0.5 text-left outline-none focus-visible:ring-2 focus-visible:ring-ring/50",
                            only === i ? "inverse" : "hover:bg-muted"
                          )}
                        >
                          <span
                            className="size-3 shrink-0 rounded-sm"
                            style={{
                              background: only === i ? "currentColor" : tone(i),
                            }}
                          />
                          <span className="min-w-0 flex-1 truncate">
                            .{t.name}
                          </span>
                          <span className="text-muted-foreground">
                            {size(heft(t))}
                          </span>
                        </button>
                      </li>
                    ))}
                    <li className="flex items-center gap-2 px-1.5 py-0.5">
                      <span
                        className="size-3 shrink-0 rounded-sm"
                        style={{ background: tone(-1) }}
                      />
                      Everything else
                    </li>
                  </ul>
                </div>
              </div>
            )}
          </div>
          <div className="relative flex items-center gap-2">
            <Grip
              axis="y"
              grows={-1}
              name="chart"
              label="Height of the chart"
              className="inset-x-0 -top-3 h-3"
            />
            <Under
              ref={setHover}
              otherwise={zoomed ? `Showing ${zoomed.path}` : ""}
            />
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
                void load([chosen!.id])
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
          <div
            className="min-h-12 shrink"
            style={{ flexBasis: sized("chart") }}
          >
            {mode === "blocks" ? (
              <Blocks
                chart={chart}
                only={only}
                names={names}
                picked={picked}
                onSize={onSize}
                act={blocks}
              />
            ) : (
              zoomed && (
                <Pie
                  disk={disk}
                  view={zoomed}
                  picked={picked}
                  onPick={(id, more) => void reveal(id, more)}
                />
              )
            )}
          </div>
        </main>
      </RowMenu>
      <footer className="flex items-center justify-between gap-4 border-t px-6 py-3">
        <p
          className="flex min-w-0 text-sm whitespace-pre text-muted-foreground"
          title={tops.map((m) => m.path).join("\n") || undefined}
        >
          {tops.length === 1 ? (
            // The name matters most, so a long path loses its middle.
            <>
              <span className="min-w-0 shrink-[1000] truncate">
                {tops[0].path.slice(0, tops[0].path.lastIndexOf("\\") + 1)}
              </span>
              <span className="min-w-0 truncate">
                {tops[0].path.slice(tops[0].path.lastIndexOf("\\") + 1)}
              </span>
            </>
          ) : (
            <span className="truncate">
              {tops.length
                ? `${count(tops.length)} selected, ${size(tops.reduce((n, m) => n + heft(m), 0))}`
                : "Click a folder or a block to select it. Ctrl+click selects more."}
            </span>
          )}
        </p>
        <div className="flex shrink-0 gap-2">
          {marks.size > 1 && (
            <Button variant="ghost" size="lg" onClick={clear}>
              Clear
            </Button>
          )}
          <Button
            variant="outline"
            size="lg"
            disabled={!single}
            onClick={explorer}
          >
            <FolderSearchIcon data-icon="inline-start" />
            Show in Explorer
          </Button>
          <Button
            variant="destructive"
            size="lg"
            disabled={!canRemove}
            onClick={removeMarked}
          >
            <Trash2Icon data-icon="inline-start" />
            Remove
          </Button>
        </div>
      </footer>
    </>
  )
}

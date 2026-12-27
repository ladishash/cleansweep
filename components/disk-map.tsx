"use client"

import * as React from "react"
import {
  ChevronRightIcon,
  FileIcon,
  FolderIcon,
  FolderSearchIcon,
  HardDriveIcon,
  CopyIcon,
  ExternalLinkIcon,
  FolderTreeIcon,
  SearchIcon,
  XIcon,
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
import { Grip, sized } from "@/components/grip"
import { Media, canOpen } from "@/components/media"
import { RowMenu } from "@/components/row-menu"
import {
  ContextMenuItem,
  ContextMenuSeparator,
} from "@/components/ui/context-menu"
import { usePref } from "@/lib/prefs"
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
        className="flex h-full flex-col gap-2 overflow-y-auto border-r px-2 py-4"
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
                "flex flex-col items-center gap-1.5 rounded-xl px-1 py-2.5 text-sm outline-none hover:bg-muted/60 focus-visible:ring-3 focus-visible:ring-ring/30",
                here
                  ? "bg-muted font-medium hover:bg-muted"
                  : "text-muted-foreground"
              )}
            >
              <HardDriveIcon className="size-5" />
              {d.path.slice(0, 2)}
              <span className="block h-1 w-10 overflow-hidden rounded-full bg-muted-foreground/25">
                <span
                  className="block h-full rounded-full bg-foreground/70"
                  style={{ width: `${used}%` }}
                />
              </span>
              <span className="text-[11px] font-normal whitespace-nowrap text-muted-foreground tabular-nums">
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
            className="mt-auto flex flex-col items-center gap-0.5 rounded-xl px-1 py-2 text-[11px] outline-none hover:bg-muted/60 focus-visible:ring-3 focus-visible:ring-ring/30"
          >
            <span className="flex items-center gap-1.5 font-medium whitespace-nowrap">
              <span className="size-1.5 rounded-full bg-emerald-500" />
              New update
            </span>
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
  only,
  picked,
  onSize,
  onHover,
  onPick,
}: {
  chart: MapChart | null
  /** Only this file type in colour, the rest dimmed. */
  only: number | null
  picked: number | null
  onSize: (w: number, h: number) => void
  onHover: (id: number | null) => void
  onPick: (id: number, more: boolean) => void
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
      g.globalAlpha = only === null || only === type ? 1 : 0.18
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
    g.globalAlpha = 1
    g.strokeStyle = "rgba(0,0,0,.75)"
    for (const [, x, y, w, h] of chart.folders)
      if (w > 24 && h > 24) g.strokeRect(x + 0.5, y + 0.5, w - 1, h - 1)
  }, [chart, only])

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
          if (id !== null) onPick(id, e.ctrlKey || e.metaKey)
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
            fill={COLOURS[i]}
            stroke={picked === p.id ? "var(--foreground)" : "var(--background)"}
            strokeWidth={picked === p.id ? 1.4 : 0.6}
            className="cursor-pointer hover:opacity-80"
            onClick={(e) => onPick(p.id, e.ctrlKey || e.metaKey)}
          >
            <title>{`${p.name}, ${size(heft(p))}`}</title>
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

export function DiskMap({
  token,
  drive,
  drives,
  memory,
  newer,
  onNewer,
  onRemove,
  onRefresh,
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
  const [unseen, setUnseen] = React.useState(memory.unseen ?? null)
  const [found, setFound] = React.useState<MapFound | null>(null)
  const search = React.useRef<HTMLInputElement>(null)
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
    Object.assign(memory, {
      open: [...open],
      picked,
      zoom,
      marks: [...marks.values()],
      tab,
      text,
      only,
      unseen,
    })
  }, [memory, open, picked, zoom, marks, tab, text, only, unseen])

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
      api
        .mapFind(token, text, only, disk)
        .then((f) => alive && setFound(f))
        .catch((e) => alive && onError(e))
    }, 150)
    return () => {
      alive = false
      clearTimeout(timer)
    }
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [tab, token, text, only, disk])

  React.useEffect(() => {
    const onFind = (e: KeyboardEvent) => {
      if (!(e.ctrlKey || e.metaKey) || e.key.toLowerCase() !== "f") return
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
  const openFile = (id: number) => void api.mapOpen(token, id).catch(onError)
  const explorer = () =>
    single && void api.mapShow(token, single.id).catch(onError)

  function onHover(id: number | null) {
    if (over.current === id) return
    over.current = id
    if (id === null) return setHover(null)
    api
      .mapView(token, id, disk)
      .then(
        (v) =>
          over.current === id && setHover({ id, path: v.path, size: heft(v) })
      )
      .catch(() => {})
  }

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
      <header className="flex items-center gap-3 px-6 pt-5 pb-3">
        <div className="min-w-0 flex-1">
          <h1
            data-screen-title
            tabIndex={-1}
            className="font-heading text-xl font-medium outline-none"
          >
            {drive.slice(0, 2)} {here?.label}
          </h1>
          <p className="text-sm text-muted-foreground">
            {top
              ? `${size(heft(top))} in ${plural(top.files, "file")} and ${plural(top.folders, "folder")}`
              : "Opening"}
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
          <ToggleGroupItem value="size" title="Size of the files themselves">
            File size
          </ToggleGroupItem>
        </ToggleGroup>
        {newer && <Button onClick={onNewer}>Show the latest</Button>}
        <Button variant="outline" onClick={onRefresh}>
          <RefreshCwIcon data-icon="inline-start" />
          Read again
        </Button>
      </header>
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
        <main className="flex min-h-0 flex-1 flex-col gap-3 px-6 pb-3">
          <div className="flex min-h-28 flex-1 gap-3">
            <div className="flex min-w-0 flex-1 flex-col overflow-hidden rounded-xl border">
              <div className="flex items-center gap-2 border-b p-1.5">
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
                  <InputGroup className="h-7 flex-1">
                    <InputGroupAddon>
                      <SearchIcon />
                    </InputGroupAddon>
                    <InputGroupInput
                      ref={search}
                      autoFocus
                      aria-label="Find files"
                      placeholder="Part of a name, or *.mp4"
                      value={text}
                      onChange={(e) => setText(e.target.value)}
                    />
                  </InputGroup>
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
                  <span className="ml-auto pr-1.5 text-xs whitespace-nowrap text-muted-foreground">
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
                      <li
                        key={f.id}
                        data-row={f.id}
                        className={cn(
                          "group flex items-center gap-1.5 pl-3 hover:bg-muted/50",
                          (marks.has(f.id) || isHeld(hits[i].path)) &&
                            "bg-muted hover:bg-muted"
                        )}
                      >
                        <Pick
                          name={f.name}
                          on={marks.has(f.id) || isHeld(hits[i].path)}
                          show={marks.size > 1}
                          onFlip={(keys) => choose(keys, i, hits)}
                        />
                        <button
                          type="button"
                          aria-pressed={marks.has(f.id)}
                          onClick={(e) => choose(e, i, hits)}
                          onDoubleClick={() =>
                            !f.dir && canOpen(f.name) && openFile(f.id)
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
                                    background: COLOURS[f.kind] ?? PLAIN,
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
                          <span className="text-right tabular-nums">
                            {size(heft(f))}
                          </span>
                        </button>
                      </li>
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
                    {rows.map(({ part: p, level, of, held }, i) => (
                      <div
                        key={p.id}
                        id={`row-${p.id}`}
                        data-id={p.id}
                        data-row={p.id}
                        role="treeitem"
                        aria-level={level}
                        aria-label={p.name}
                        aria-selected={held || marks.has(p.id)}
                        aria-expanded={p.dir ? open.has(p.id) : undefined}
                        onClick={(e) => choose(e, i, entries)}
                        onDoubleClick={() =>
                          p.dir
                            ? void toggle(p)
                            : canOpen(p.name) && openFile(p.id)
                        }
                        className={cn(
                          COLUMNS,
                          "group cursor-default px-3 py-1 text-sm hover:bg-muted/50",
                          (held || marks.has(p.id)) &&
                            "bg-muted hover:bg-muted",
                          // Where the keyboard is, when that isn't the selection.
                          picked === p.id &&
                            !(marks.size === 1 && marks.has(p.id)) &&
                            "ring-1 ring-foreground/25 ring-inset"
                        )}
                      >
                        <span
                          className="flex min-w-0 items-center gap-1.5"
                          style={{ paddingLeft: (level - 1) * 16 }}
                        >
                          <Pick
                            name={p.name}
                            on={held || marks.has(p.id)}
                            show={marks.size > 1}
                            off={p.note === 2}
                            onFlip={(keys) => choose(keys, i, entries)}
                          />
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
                          <span className="h-1.5 flex-1 overflow-hidden rounded-full bg-muted-foreground/20">
                            <span
                              className="block h-full rounded-full bg-foreground/70"
                              style={{
                                width: `${of ? (heft(p) / of) * 100 : 0}%`,
                              }}
                            />
                          </span>
                          <span className="w-12 text-right text-xs text-muted-foreground tabular-nums">
                            {percent(heft(p), of)}
                          </span>
                        </span>
                        <span
                          className="text-right tabular-nums"
                          title={
                            p.note === 1
                              ? "The same file under another name. It is already counted there."
                              : `${size(p.size)}, ${size(p.disk)} on disk`
                          }
                        >
                          {p.note === 1 ? "counted" : size(heft(p))}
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
                <div className="flex h-full flex-col overflow-hidden rounded-xl border">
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
                          className="flex w-full items-center gap-2 rounded-md px-1.5 py-0.5 text-left outline-none hover:bg-muted/60 focus-visible:ring-2 focus-visible:ring-ring/50 aria-pressed:bg-muted"
                        >
                          <span
                            className="size-3 shrink-0 rounded-sm"
                            style={{ background: COLOURS[i] }}
                          />
                          <span className="min-w-0 flex-1 truncate">
                            .{t.name}
                          </span>
                          <span className="text-muted-foreground tabular-nums">
                            {size(heft(t))}
                          </span>
                        </button>
                      </li>
                    ))}
                    <li className="flex items-center gap-2 px-1.5 py-0.5">
                      <span
                        className="size-3 shrink-0 rounded-sm"
                        style={{ background: PLAIN }}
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
                picked={picked}
                onSize={(w, h) => setArea([w, h])}
                onHover={onHover}
                onPick={(id, more) => void reveal(id, more)}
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

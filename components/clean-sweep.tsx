"use client"

import { useSavedSizes } from "@/components/grip"

import * as React from "react"

import { Connected } from "@/components/connected"
import {
  DiskMap,
  DriveBar,
  DrivePicker,
  type MapMemory,
} from "@/components/disk-map"
import {
  Leftovers,
  OLD_LEFTOVERS,
  programs,
  several,
  type Choices,
} from "@/components/leftovers"
import { ProgramList } from "@/components/program-list"
import { Toasts, type Toast } from "@/components/toasts"
import { TopRowPlace } from "@/components/top-row"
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
import { Button } from "@/components/ui/button"
import {
  Empty,
  EmptyContent,
  EmptyDescription,
  EmptyHeader,
  EmptyMedia,
  EmptyTitle,
} from "@/components/ui/empty"
import { Spinner } from "@/components/ui/spinner"
import {
  api,
  errorText,
  formatSize,
  plural,
  type App,
  type Drive,
  type Report,
  type Scan,
  type Trace,
  type Update,
} from "@/lib/api"
import { cn } from "@/lib/utils"

type Screen =
  | { at: "list" }
  | { at: "mapping"; drive: string }
  | { at: "drives"; drives: Drive[] }
  | { at: "map" }
  // `under`: what stays on screen while a small note says that something is going on.
  | { at: "tracing"; path: string; under: Screen }
  | { at: "connected"; trace: Trace }
  // `folder`: a picked folder that goes together with the program.
  | {
      at: "uninstalling"
      app: App
      folder: App | null
      started: boolean
      /** Set when several programs go one after another. */
      batch: { apps: App[]; at: number } | null
    }
  | { at: "scanning"; app: App; under: Screen }
  | {
      at: "leftovers"
      app: App
      folder: App | null
      /** The programs `scan.owners` points to. */
      programs: App[]
      scan: Scan
      choices: Choices
      removing: boolean
    }

/** What a side of the main window hears from the other one. The disk map's own window has none of this. */
type Tab = {
  /** This is the side that is on screen. */
  front: boolean
  /** Where its title and buttons go, next to the tabs. */
  place: HTMLElement | null
  /** Shows a folder on the disk map. */
  onLocate?: (path: string) => void
  /** Something was removed, so the map is out of date. */
  onRemoved?: () => void
  /** For the list: gets the programs, for the search over everything. */
  onApps?: (apps: App[] | null) => void
  /** For the list: a program to show, counting up with every new wish. */
  find?: { text: string; n: number }
  /** For the map: a folder to show, counting up with every new wish. */
  goto?: { path: string; n: number }
  /** For the map: counts what the other side removed. */
  changed?: number
  /** For the map: it was opened in a window of its own. */
  onOwnWindow?: () => void
}

/** `disk`: the disk map instead of the program list. The list also takes care of updates. */
export function CleanSweep({
  disk = false,
  tab,
}: {
  disk?: boolean
  tab?: Tab
}) {
  /** Each side has its own scan, so one can't make the other's list out of date. */
  const side = disk ? "map" : "list"
  const front = tab?.front ?? true
  const root = React.useRef<HTMLDivElement>(null)
  const titles = React.useRef<HTMLElement | null>(null)
  React.useEffect(() => {
    titles.current = front ? (tab?.place ?? null) : null
  })
  const [apps, setApps] = React.useState<App[] | null>(null)
  const [query, setQuery] = React.useState("")
  const back = disk ? "Back to the map" : "Back to programs"
  const [screen, setScreen] = React.useState<Screen>(
    disk ? { at: "drives", drives: [] } : { at: "list" }
  )
  // The program stays set while the dialog fades out, so its text doesn't change on the way.
  const [asked, setAsked] = React.useState<App | null>(null)
  const [askedMany, setAskedMany] = React.useState<App[]>([])
  const [askingMany, setAskingMany] = React.useState(false)
  const [askedFolder, setAskedFolder] = React.useState<App | null>(null)
  const [asking, setAsking] = React.useState(false)
  const [error, setError] = React.useState<string | null>(null)
  const [toasts, setToasts] = React.useState<Toast[]>([])
  const lastToast = React.useRef(0)
  const tell = React.useCallback((toast: Omit<Toast, "id">) => {
    const id = ++lastToast.current
    // More than three would cover too much of the screen.
    setToasts((old) => [...old.slice(-2), { ...toast, id }])
  }, [])
  const [update, setUpdate] = React.useState<Update | null>(null)
  const [updating, setUpdating] = React.useState<"no" | "asking" | "busy">("no")
  // Set while the user works from the disk map. "Back" then leads there.
  const [map, setMap] = React.useState<{
    token: number
    drive: string
    memory: MapMemory
    /** An entry the main window wants to see. */
    goto?: number | null
  } | null>(null)
  // Answers that arrive after the user moved on are dropped.
  const turn = React.useRef(0)
  const working = React.useRef(false)
  const changedAt = React.useRef(0)

  /** What the folders of the programs really take, as far as that is known. */
  const [sizes, setSizes] = React.useState<Record<string, number>>({})
  const measured = React.useRef(new Set<string>())
  const sized = React.useMemo(
    () =>
      apps?.map((a) =>
        a.id in sizes && (a.place === "here" || a.kind === "store")
          ? { ...a, size: sizes[a.id] }
          : a
      ) ?? null,
    [apps, sizes]
  )

  const refresh = React.useCallback(async () => {
    if (disk) return
    try {
      const list = await api.listApps()
      // The window gets focus often. Without a change there is nothing to draw again.
      setApps((old) =>
        old && JSON.stringify(old) === JSON.stringify(list) ? old : list
      )
      // Measuring takes a while, so each program only gets it once.
      const key = (a: App) => `${a.id}|${a.version}`
      const todo = list.filter((a) => !measured.current.has(key(a)))
      for (const a of todo) measured.current.add(key(a))
      if (todo.length)
        api
          .appSizes(todo.map((a) => a.id))
          .then((found) => setSizes((old) => ({ ...old, ...found })))
          .catch(() => {})
    } catch (e) {
      setApps((old) => old ?? [])
      setError(errorText(e))
    }
  }, [disk])

  React.useEffect(() => {
    // eslint-disable-next-line react-hooks/set-state-in-effect
    void refresh()
  }, [refresh])

  // Coming back from an uninstaller or another window: the list may have changed.
  const atList = screen.at === "list"
  React.useEffect(() => {
    if (!atList || !front) return
    const onFocus = () => void refresh()
    window.addEventListener("focus", onFocus)
    return () => window.removeEventListener("focus", onFocus)
  }, [atList, front, refresh])
  // Back from the map, where something may have been removed.
  const wasFront = React.useRef(front)
  React.useEffect(() => {
    if (front && !wasFront.current && atList) void refresh()
    wasFront.current = front
  }, [atList, front, refresh])

  // This is an app, not a web page: reloading would lose track of what is going on.
  React.useEffect(() => {
    if (process.env.NODE_ENV === "development") return
    const onKey = (e: KeyboardEvent) => {
      if (
        e.key === "F5" ||
        ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === "r")
      )
        e.preventDefault()
    }
    const onMenu = (e: MouseEvent) => {
      if (!(e.target instanceof HTMLInputElement)) e.preventDefault()
    }
    window.addEventListener("keydown", onKey)
    window.addEventListener("contextmenu", onMenu)
    return () => {
      window.removeEventListener("keydown", onKey)
      window.removeEventListener("contextmenu", onMenu)
    }
  }, [])

  useSavedSizes()

  // Moves keyboard and screen reader focus along with the screen.
  React.useEffect(() => {
    changedAt.current = Date.now()
    ;(
      root.current?.querySelector<HTMLElement>("[data-screen-title]") ??
      // Only there while this side is in front.
      titles.current?.querySelector<HTMLElement>("[data-screen-title]")
    )?.focus()
  }, [screen.at])

  /** Where "back" leads: the disk map when the user came from there. */
  const fromMap = React.useRef(false)
  const base = React.useCallback(
    (): Screen =>
      !disk
        ? { at: "list" }
        : fromMap.current
          ? { at: "map" }
          : { at: "drives", drives: [] },
    [disk]
  )

  const go = React.useCallback((next: Screen) => {
    setError(null)
    setScreen(next)
    return ++turn.current
  }, [])

  /** For what only takes a moment: the screen stays, and a note in the corner says what is going on. */
  const wait = React.useCallback(
    (next: { at: "tracing"; path: string } | { at: "scanning"; app: App }) => {
      const otherwise = base()
      setError(null)
      setScreen((now) => ({
        ...next,
        under:
          now.at === "scanning" || now.at === "tracing"
            ? now.under
            : ["list", "map", "leftovers", "connected"].includes(now.at)
              ? now
              : otherwise,
      }))
      return ++turn.current
    },
    [base]
  )

  function home() {
    go(base())
    void refresh()
    if (disk)
      api
        .drives()
        .then(setDrives)
        .catch(() => {})
  }

  // For the bar on the left, and what was unfolded on each drive.
  const [drives, setDrives] = React.useState<Drive[]>([])
  const memories = React.useRef(new Map<number, MapMemory>())
  const shownMap = React.useRef(map)
  React.useEffect(() => {
    shownMap.current = map
  }, [map])
  /** A fresher reading of a drive than the one that may be on screen. */
  const [newer, setNewer] = React.useState({ drive: "", token: 0 })

  /** Reads the drives in the background and tells when the open map is out of date. */
  async function ahead() {
    await api.mapAhead()
    // Someone may already be looking at the saved map of a drive.
    const open = shownMap.current
    const newest = open && (await api.mapScan(open.drive, false))
    if (newest && newest.token !== open.token)
      setNewer({ drive: open.drive, token: newest.token })
    const now = await api.drives()
    setDrives(now)
    return now
  }

  /** Opens the map on a drive that is ready. `pick`: shows the list of drives instead. */
  async function chooseDrive(pick = false) {
    fromMap.current = false
    // The one from last time if it is ready, otherwise the one that was read last.
    const ready = (all: Drive[]) => {
      const read = all.filter((d) => d.read !== null)
      const last = localStorage.getItem("cleansweep.drive")
      return pick
        ? undefined
        : (read.find((d) => d.path === last) ??
            read.sort((a, b) => a.read! - b.read!)[0])
    }
    const mine = go({ at: "drives", drives: [] })
    try {
      const drives = await api.drives()
      setDrives(drives)
      const first = ready(drives)
      if (mine === turn.current) {
        if (first) await openMap(first.path)
        else setScreen({ at: "drives", drives })
      }
      const now = await ahead()
      if (mine !== turn.current) return
      const next = ready(now)
      if (next) await openMap(next.path)
      else setScreen({ at: "drives", drives: now })
    } catch (e) {
      setError(errorText(e))
    }
  }

  /** The program list asked for a folder. */
  async function openAt(path: string) {
    // What is being removed right now has to finish first.
    if (working.current || screen.at === "uninstalling")
      return setError("Finish what is open here first.")
    const drive = path.slice(0, 3).toUpperCase()
    const token = await openMap(drive)
    if (token === undefined) return
    const id = await api.mapLocate(token, path).catch(() => null)
    if (id) setMap((m) => m && (m.token === token ? { ...m, goto: id } : m))
    else
      setError(
        `${path} isn't on this map yet. Click Read again to look for it.`
      )
  }

  const wish = tab?.goto?.n ?? 0
  const started = React.useRef(false)
  const start = React.useRef(async (first: boolean) => {
    void first
  })
  React.useEffect(() => {
    start.current = async (first) => {
      const path = tab?.goto?.path
      if (!path) return first ? void chooseDrive() : undefined
      await openAt(path)
      if (first) await ahead().catch(showError)
    }
  })
  React.useEffect(() => {
    if (!disk) return
    void start.current(!started.current)
    started.current = true
  }, [disk, wish])

  async function openMap(drive: string, again = false) {
    const mine = go({ at: "mapping", drive })
    try {
      const info = await api.mapScan(drive, again)
      if (!info) return
      if (mine !== turn.current) {
        // Meanwhile the older map of this drive was opened again.
        const open = shownMap.current
        if (open?.drive === drive && info.token > open.token)
          setNewer({ drive, token: info.token })
        return
      }
      // The same map as before opens the way it was left.
      const memory = memories.current.get(info.token) ?? {
        open: [],
        picked: null,
        zoom: 0,
      }
      memories.current.set(info.token, memory)
      localStorage.setItem("cleansweep.drive", drive)
      setMap({ token: info.token, drive, memory })
      // Deleting and reading change how much is free.
      api
        .drives()
        .then(setDrives)
        .catch(() => {})
      fromMap.current = true
      setScreen({ at: "map" })
      return info.token
    } catch (e) {
      if (mine !== turn.current) return
      // Not straight to a drive again, it could be the one that just failed.
      void chooseDrive(true)
      setError(errorText(e))
    }
  }

  const onApps = tab?.onApps
  React.useEffect(() => onApps?.(sized), [onApps, sized])

  /** Found with the search over everything: the list shows only this one. */
  const reveal = React.useRef(() => {})
  React.useEffect(() => {
    reveal.current = () => {
      if (!tab?.find) return
      setQuery(tab.find.text)
      // What is being uninstalled or removed right now has to finish first.
      if (
        screen.at !== "list" &&
        screen.at !== "uninstalling" &&
        !working.current
      )
        home()
    }
  })
  const looked = tab?.find?.n ?? 0
  React.useEffect(() => {
    if (looked) reveal.current()
  }, [looked])

  // A quiet look at start and every few hours. The button does the same and also reports when there is nothing new.
  const quiet = disk && !!tab
  React.useEffect(() => {
    // In one window, the program list already does this.
    if (quiet) return
    const look = () =>
      void api
        .checkUpdate()
        .then(setUpdate)
        .catch(() => {})
    look()
    const timer = setInterval(look, 3 * 60 * 60 * 1000)
    return () => clearInterval(timer)
  }, [quiet])

  async function checkUpdate() {
    setError(null)
    if (update) return setUpdating("asking")
    try {
      const found = await api.checkUpdate()
      setUpdate(found)
      if (found) setUpdating("asking")
      else tell({ title: "You have the newest version" })
    } catch (e) {
      setError(errorText(e))
    }
  }

  async function installUpdate() {
    setUpdating("busy")
    try {
      await api.installUpdate()
    } catch (e) {
      setUpdating("no")
      setError(errorText(e))
    }
  }

  /** What was selected in the disk map, for a second scan. */
  const selected = React.useRef({ token: 0, ids: [] as number[] })
  /** The programs that were uninstalled together, for the same reason. */
  const together = React.useRef<App[]>([])

  const scan = React.useCallback(
    async (
      app: App,
      folder: App | null = null,
      choices: Choices = new Map()
    ) => {
      const mine = wait({ at: "scanning", app })
      try {
        const result =
          app.id === OLD_LEFTOVERS.id
            ? await api.scanOrphans(side)
            : app.id === "several"
              ? await api.scanPicked(
                  side,
                  selected.current.token,
                  selected.current.ids
                )
              : app.id === "programs"
                ? await api.scanPrograms(
                    side,
                    together.current.map((a) => a.id)
                  )
                : await api.scan(side, app.id, folder?.id)
        if (mine !== turn.current) return
        const many = app.id === "programs"
        if (
          !result.items.length &&
          !result.stillInstalled &&
          (many || !result.notes.length)
        ) {
          setScreen(base())
          void refresh()
          tell({
            title:
              app.id === "several" ? "Nothing to remove" : "No leftovers found",
            text:
              result.notes.join(" ") ||
              (app.id === OLD_LEFTOVERS.id
                ? "No folders or registry entries of programs that are gone."
                : `${app.name} left no files or registry entries behind.`),
          })
        } else
          setScreen({
            at: "leftovers",
            app,
            folder,
            programs: many ? together.current : [],
            scan: result,
            choices,
            removing: false,
          })
      } catch (e) {
        if (mine !== turn.current) return
        setScreen(base())
        void refresh()
        setError(errorText(e))
      }
    },
    [base, refresh, side, tell, wait]
  )

  async function uninstall(app: App, folder: App | null) {
    const next = { at: "uninstalling", app, folder, batch: null } as const
    const mine = go({ ...next, started: false })
    try {
      await api.startUninstall(app.id)
      if (mine === turn.current) setScreen({ ...next, started: true })
    } catch (e) {
      if (mine !== turn.current) return
      setScreen(base())
      setError(errorText(e))
    }
  }

  /** Runs the uninstallers one after another, starting with the one at `from`. */
  async function uninstallMany(apps: App[], from = 0): Promise<void> {
    // Without an uninstaller there is nothing to wait for, only things to find afterwards.
    const at = apps.findIndex((a, i) => i >= from && a.hasUninstaller)
    if (at < 0) return leftoversOf(apps)
    const app = apps[at]
    const next = {
      at: "uninstalling",
      app,
      folder: null,
      batch: { apps, at },
    } as const
    const mine = go({ ...next, started: false })
    try {
      await api.startUninstall(app.id)
      if (mine === turn.current) setScreen({ ...next, started: true })
    } catch (e) {
      if (mine !== turn.current) return
      tell({ title: `Skipped ${app.name}`, text: errorText(e) })
      return uninstallMany(apps, at + 1)
    }
  }

  function leftoversOf(apps: App[]) {
    together.current = apps
    void scan(programs(apps.length))
  }

  function ask(app: App, folder: App | null = null) {
    setAsked(app)
    setAskedFolder(folder)
    setAsking(true)
  }

  function answer(then: (app: App) => void) {
    // A second click can still land while the dialog closes.
    if (!asking || !asked) return
    setAsking(false)
    then(asked)
  }

  /** Reads a folder and shows what it belongs to. Without an id: the folder that was just picked. */
  async function look(
    path: string,
    id?: string,
    read = () => api.traceFolder(id)
  ) {
    const mine = wait({ at: "tracing", path })
    try {
      const trace = await read()
      if (mine !== turn.current) return
      const { app, links, programs, blocked } = trace
      if (
        app &&
        (app.kind !== "folder" || (app.hasUninstaller && !links.length))
      ) {
        go(base())
        ask(app)
      } else if (blocked && !links.length) {
        go(base())
        setError(`CleanSweep won't remove ${trace.path} because ${blocked}.`)
      } else if (app && !links.length && !programs.length) void scan(app)
      else go({ at: "connected", trace })
    } catch (e) {
      if (mine !== turn.current) return
      setScreen(base())
      setError(errorText(e))
    }
  }

  async function pickFolder() {
    if (working.current) return
    working.current = true
    setError(null)
    const before = turn.current
    try {
      const path = await api.pickFolder()
      if (path && before === turn.current) void look(path)
    } catch (e) {
      setError(errorText(e))
    } finally {
      working.current = false
    }
  }

  async function remove(ids: number[]) {
    if (screen.at !== "leftovers" || working.current) return
    working.current = true
    const { app, scan } = screen
    setError(null)
    setScreen({ ...screen, removing: true })
    try {
      const report = await api.remove(scan.token, ids)
      tab?.onRemoved?.()
      home()
      tell(
        outcome(app, scan, report, () => api.openBackup(side).catch(showError))
      )
    } catch (e) {
      setScreen({ ...screen, removing: false })
      setError(errorText(e))
    } finally {
      working.current = false
    }
  }

  const showError = (e: unknown) => setError(errorText(e))

  const waiting = screen.at === "scanning" || screen.at === "tracing"
  const shown = waiting ? screen.under : screen
  const place = tab?.place
  const topRow = React.useMemo(
    () => (place === undefined ? null : { place, front, inert: waiting }),
    [place, front, waiting]
  )
  const busy = waiting && {
    title:
      screen.at === "tracing"
        ? "Looking at the folder"
        : screen.app.id === OLD_LEFTOVERS.id
          ? "Looking for old leftovers"
          : screen.app.id === "several"
            ? `Looking at ${screen.app.name}`
            : `Looking for leftovers of ${screen.app.name}`,
    text:
      screen.at === "tracing"
        ? screen.path
        : screen.app.id === OLD_LEFTOVERS.id
          ? "Comparing folders and registry entries with what is installed."
          : "Checking folders, AppData and the registry.",
    onCancel: () => {
      go(screen.under)
      void refresh()
    },
  }

  return (
    <div
      ref={root}
      className={cn(
        "flex h-full flex-col select-none",
        waiting && "cursor-progress"
      )}
      // The second half of a double-click must not press a button on the next screen. Keyboard clicks have detail 0.
      onClickCapture={(e) => {
        // The drive bar stays where it is, so nothing there can be hit by accident.
        const bar = (e.target as HTMLElement).closest("nav")
        if (!bar && e.detail > 0 && Date.now() - changedAt.current < 350) {
          e.preventDefault()
          e.stopPropagation()
        }
      }}
    >
      {/* Nothing behind the note can be pressed, so the next screen never comes up under a click. */}
      <TopRowPlace value={topRow}>
        <div className="contents" inert={waiting}>
          {shown.at === "drives" && (
            <DrivePicker
              drives={shown.drives}
              onPick={(d) => void openMap(d)}
            />
          )}
          {(shown.at === "mapping" || (shown.at === "map" && map)) && (
            <div className="flex min-h-0 flex-1">
              <DriveBar
                drives={drives}
                drive={shown.at === "mapping" ? shown.drive : map!.drive}
                onPick={(d) => void openMap(d)}
                update={update?.version ?? null}
                onUpdate={() => void checkUpdate()}
              />
              <div className="flex min-w-0 flex-1 flex-col">
                {shown.at === "mapping" ? (
                  <Mapping
                    drive={shown.drive}
                    onCancel={() => {
                      void api.mapCancel()
                      void chooseDrive()
                    }}
                  />
                ) : (
                  <DiskMap
                    // What the program list removed is gone from the map too, so it starts over with fresh sizes.
                    key={`${map!.token}-${tab?.changed ?? 0}`}
                    token={map!.token}
                    drive={map!.drive}
                    drives={drives}
                    newer={
                      newer.drive === map!.drive && newer.token > map!.token
                    }
                    onNewer={() => void openMap(map!.drive)}
                    memory={map!.memory}
                    onRefresh={() => void openMap(map!.drive, true)}
                    onRemove={(ids, path) => {
                      if (ids.length === 1)
                        return void look(path, undefined, () =>
                          api.mapTrace(map!.token, ids[0])
                        )
                      selected.current = { token: map!.token, ids }
                      void scan(several(ids.length))
                    }}
                    onOwnWindow={
                      tab?.onOwnWindow &&
                      (() =>
                        api.openDisk().then(tab.onOwnWindow).catch(showError))
                    }
                    onError={showError}
                    goto={map!.goto ?? null}
                    onWent={() => setMap((m) => m && { ...m, goto: null })}
                  />
                )}
              </div>
            </div>
          )}
          {shown.at === "list" && (
            <ProgramList
              apps={sized}
              query={query}
              onQuery={setQuery}
              onPick={(app) => ask(app)}
              onPickMany={(picked) => {
                setAskedMany(picked)
                setAskingMany(true)
              }}
              onFolder={pickFolder}
              onOld={() => void scan(OLD_LEFTOVERS)}
              onShow={(app) =>
                (app.kind === "store"
                  ? api.showStoreData(app.id)
                  : api.showApp(app.id)
                ).catch(showError)
              }
              onLocate={(dir) => tab?.onLocate?.(dir)}
              onUpdate={() => void checkUpdate()}
              update={update?.version ?? null}
              onRefresh={() => {
                setError(null)
                measured.current.clear()
                setApps(null)
                void refresh()
              }}
            />
          )}
          {shown.at === "connected" && (
            <Connected
              trace={shown.trace}
              back={back}
              onBack={home}
              onFolder={(folder) =>
                folder.hasUninstaller ? ask(folder) : void scan(folder)
              }
              onMain={(folder) =>
                void look(folder.dir ?? folder.name, folder.id)
              }
              onProgram={(app, folder) => ask(app, folder)}
            />
          )}
          {screen.at === "uninstalling" && (
            <Uninstalling
              // Each program of a series starts with a fresh count.
              key={screen.app.id}
              app={screen.app}
              started={screen.started}
              batch={screen.batch}
              onScan={() =>
                screen.batch
                  ? void uninstallMany(screen.batch.apps, screen.batch.at + 1)
                  : void scan(screen.app, screen.folder)
              }
              onFail={(e) => {
                if (screen.batch) {
                  tell({ title: `Skipped ${screen.app.name}`, text: e })
                  return void uninstallMany(
                    screen.batch.apps,
                    screen.batch.at + 1
                  )
                }
                home()
                setError(e)
              }}
              onCancel={() =>
                screen.batch
                  ? leftoversOf(screen.batch.apps.slice(0, screen.batch.at + 1))
                  : home()
              }
            />
          )}
          {shown.at === "leftovers" && (
            <Leftovers
              // A new scan starts with its own ticks.
              key={shown.scan.token}
              app={shown.app}
              folder={shown.folder}
              programs={shown.programs}
              scan={shown.scan}
              choices={shown.choices}
              removing={shown.removing}
              onKeep={(id, on) => api.keepItem(shown.scan.token, id, on)}
              onError={showError}
              onRemove={remove}
              onRescan={() => scan(shown.app, shown.folder, shown.choices)}
              onBack={home}
              back={back}
              onShow={(id) =>
                api.showItem(shown.scan.token, id).catch(showError)
              }
              onLocate={tab?.onLocate}
            />
          )}
        </div>
      </TopRowPlace>

      <AlertDialog
        open={updating !== "no"}
        onOpenChange={(open) =>
          !open && updating !== "busy" && setUpdating("no")
        }
      >
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>Update to {update?.version}?</AlertDialogTitle>
            <AlertDialogDescription>
              CleanSweep downloads it from GitHub
              {update ? ` (${formatSize(update.size)})` : ""}, checks it and
              restarts.
            </AlertDialogDescription>
          </AlertDialogHeader>
          {update?.notes && (
            <p className="max-h-40 overflow-y-auto text-sm wrap-anywhere whitespace-pre-wrap">
              {update.notes}
            </p>
          )}
          <AlertDialogFooter>
            <AlertDialogCancel disabled={updating === "busy"}>
              Later
            </AlertDialogCancel>
            <AlertDialogAction
              disabled={updating === "busy"}
              onClick={() => void installUpdate()}
            >
              {updating === "busy" && <Spinner data-icon="inline-start" />}
              {updating === "busy" ? "Updating" : "Update"}
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>

      <AlertDialog open={asking} onOpenChange={setAsking}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>Uninstall {asked?.name}?</AlertDialogTitle>
            <AlertDialogDescription>
              {asked?.kind === "store" ? (
                <StoreWarning key={asked.id} app={asked} folder={askedFolder} />
              ) : asked?.place === "gone" && !asked.hasUninstaller ? (
                `Its folder ${asked.dir} no longer exists, so it was probably deleted by hand. CleanSweep looks for what is left of it, such as its entry in this list.`
              ) : asked?.kind === "epic" && asked.hasUninstaller ? (
                `The Epic Games Launcher opens first, and you uninstall it in the Library there. After that, CleanSweep shows what was left behind${askedFolder ? `, together with ${askedFolder.dir}` : ""}, and you choose what to remove.`
              ) : asked?.hasUninstaller ? (
                `Its own uninstaller opens first. After that, CleanSweep shows what was left behind${askedFolder ? `, together with ${askedFolder.dir}` : ""}, and you choose what to remove.`
              ) : (
                `It has no working uninstaller, so CleanSweep looks for its files and registry entries instead${askedFolder ? `, together with ${askedFolder.dir}` : ""}. You choose what to remove.`
              )}
              {asked?.place === "here" && asked.dir && (
                <span className="mt-2 block break-all select-text">
                  It is in {asked.dir}
                </span>
              )}
            </AlertDialogDescription>
          </AlertDialogHeader>
          <AlertDialogFooter>
            <AlertDialogCancel>Cancel</AlertDialogCancel>
            {asked?.kind !== "store" && (
              <AlertDialogAction
                variant={asked?.hasUninstaller ? "outline" : "default"}
                onClick={() => answer((app) => void scan(app, askedFolder))}
              >
                {asked?.hasUninstaller
                  ? "Only find leftovers"
                  : asked?.place === "gone"
                    ? "Find what's left"
                    : "Find its files"}
              </AlertDialogAction>
            )}
            {asked?.hasUninstaller && (
              <AlertDialogAction
                onClick={() =>
                  answer((app) => void uninstall(app, askedFolder))
                }
              >
                Uninstall
              </AlertDialogAction>
            )}
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>

      <AlertDialog open={askingMany} onOpenChange={setAskingMany}>
        <AlertDialogContent>
          <AlertDialogHeader>
            <AlertDialogTitle>
              Uninstall {plural(askedMany.length, "program")}?
            </AlertDialogTitle>
            <AlertDialogDescription>
              Their uninstallers open one after another. After the last one,
              CleanSweep shows what they left behind, and you choose what to
              remove.
            </AlertDialogDescription>
          </AlertDialogHeader>
          <ul className="max-h-52 divide-y overflow-y-auto rounded-2xl border text-sm">
            {askedMany.map((a) => (
              <li key={a.id} className="px-3.5 py-2">
                <span className="block wrap-anywhere">{a.name}</span>
                {a.kind === "store" && (
                  <span className="block text-xs text-destructive">
                    Windows removes it right away, with its settings and saves.
                    Those don&apos;t go to the Recycle Bin.
                  </span>
                )}
                {!a.hasUninstaller && (
                  <span className="block text-xs text-muted-foreground">
                    It has no working uninstaller, so CleanSweep only looks for
                    its files.
                  </span>
                )}
              </li>
            ))}
          </ul>
          <AlertDialogFooter>
            <AlertDialogCancel>Cancel</AlertDialogCancel>
            <AlertDialogAction
              onClick={() => {
                // A second click can still land while the dialog closes.
                if (!askingMany) return
                setAskingMany(false)
                void uninstallMany(askedMany)
              }}
            >
              Uninstall all
            </AlertDialogAction>
          </AlertDialogFooter>
        </AlertDialogContent>
      </AlertDialog>

      <Toasts
        toasts={toasts}
        onClose={(id) => setToasts((old) => old.filter((t) => t.id !== id))}
        error={error}
        onCloseError={() => setError(null)}
        busy={busy || null}
      />
    </div>
  )
}

function Mapping({ drive, onCancel }: { drive: string; onCancel: () => void }) {
  const [done, setDone] = React.useState<[number, number]>([0, 0])
  React.useEffect(() => {
    const t = setInterval(
      () =>
        api
          .mapProgress()
          .then(setDone)
          .catch(() => {}),
      250
    )
    return () => clearInterval(t)
  }, [])
  return (
    <Message
      busy
      title={`Reading ${drive.slice(0, 2)}`}
      text={
        done[0]
          ? `${done[0].toLocaleString("en")} files, ${formatSize(done[1])}`
          : "This takes a few seconds"
      }
    >
      <Button variant="outline" onClick={onCancel}>
        Cancel
      </Button>
    </Message>
  )
}

function Message({
  title,
  text,
  busy,
  children,
}: {
  title: string
  text: string
  busy?: boolean
  children?: React.ReactNode
}) {
  return (
    <main className="flex flex-1 flex-col overflow-y-auto">
      <Empty>
        <EmptyHeader>
          {busy && (
            <EmptyMedia variant="icon">
              <Spinner />
            </EmptyMedia>
          )}
          <EmptyTitle
            data-screen-title
            role="heading"
            aria-level={1}
            tabIndex={-1}
            className="outline-none"
          >
            {title}
          </EmptyTitle>
          <EmptyDescription>{text}</EmptyDescription>
        </EmptyHeader>
        <EmptyContent className="flex-row justify-center gap-2">
          {children}
        </EmptyContent>
      </Empty>
    </main>
  )
}

/** Store apps go at once, with their data. There is no uninstaller window that would warn about it. */
function StoreWarning({ app, folder }: { app: App; folder: App | null }) {
  const [problem, setProblem] = React.useState<string | null>(null)
  const [size, setSize] = React.useState<number | null>(null)
  React.useEffect(() => {
    let alive = true
    api
      .storeData(app.id)
      .then((d) => alive && setSize(d.size))
      .catch(() => {})
    return () => {
      alive = false
    }
  }, [app.id])
  return (
    <>
      Windows removes it right away, together with its settings and saves
      {size ? ` (${formatSize(size)})` : ""}. Those don&apos;t go to the Recycle
      Bin.
      {folder && ` After that, you choose whether ${folder.dir} goes too.`}
      {size ? (
        <>
          {" "}
          Copy out what you want to keep first:{" "}
          <Button
            variant="link"
            className="h-auto p-0"
            onClick={() =>
              api.showStoreData(app.id).catch((e) => setProblem(errorText(e)))
            }
          >
            show its data
          </Button>
          {problem && <span className="block text-destructive">{problem}</span>}
        </>
      ) : null}
    </>
  )
}

/** Waits for the program's own uninstaller, then moves on by itself. */
function Uninstalling({
  app,
  started,
  batch,
  onScan,
  onCancel,
  onFail,
}: {
  app: App
  /** False while the uninstaller is still being opened. */
  started: boolean
  batch: { apps: App[]; at: number } | null
  /** Moves on: to the leftovers, or to the next program of a series. */
  onScan: () => void
  onCancel: () => void
  onFail: (error: string) => void
}) {
  const [state, setState] = React.useState<"open" | "closed" | "lost">("open")
  const scanRef = React.useRef(onScan)
  const failRef = React.useRef(onFail)
  React.useEffect(() => {
    scanRef.current = onScan
    failRef.current = onFail
  })

  React.useEffect(() => {
    if (!started) return
    let gone = 0
    let failed = 0
    let alive = true
    let timer: ReturnType<typeof setTimeout>
    async function check() {
      const s = await api.uninstallStatus(app.id).catch(() => null)
      if (!alive) return
      if (s?.error) return failRef.current(s.error)
      if (s) {
        failed = 0
        setState(
          !s.running &&
            s.installed &&
            app.kind !== "steam" &&
            app.kind !== "epic" &&
            app.kind !== "store"
            ? "closed"
            : "open"
        )
        // Uninstallers often finish the last files in the background, so wait for a few quiet checks in a row.
        // A picked folder has no entry to watch, so there the user says when it's done.
        gone =
          !s.installed && !s.running && app.kind !== "folder" ? gone + 1 : 0
        if (gone >= 3) return scanRef.current()
      } else if (++failed >= 3) {
        setState("lost")
      }
      timer = setTimeout(check, 1500)
    }
    timer = setTimeout(check, 1500)
    return () => {
      alive = false
      clearTimeout(timer)
    }
  }, [app.id, app.kind, started])

  const then = batch
    ? batch.at + 1 < batch.apps.length
      ? "The next one starts by itself when it is done."
      : "The search for leftovers starts by itself when it is done."
    : "The search for leftovers starts by itself when it is done."
  const text = !started
    ? "First a look at everything that belongs to it, while all of it is still there."
    : {
        open:
          app.kind === "store"
            ? `Windows is removing it. ${then}`
            : app.kind === "epic"
              ? `In the Epic Games Launcher, open Library, click the three dots next to the game and choose Uninstall. ${then}`
              : app.kind === "folder"
                ? "Follow the steps in its uninstaller. When it is done, look for leftovers."
                : `Follow the steps in its uninstaller. ${then}`,
        closed: `The uninstaller closed, but the program is still installed. If another window is still working, wait for it. If you cancelled it, ${batch ? "skip it" : "go back"}.`,
        lost: `CleanSweep can't tell whether the uninstaller is done. When it is, ${batch ? "go on to the next one" : "look for leftovers yourself"}.`,
      }[state]

  return (
    <Message
      busy
      title={`Uninstalling ${app.name}${batch ? ` (${batch.at + 1} of ${batch.apps.length})` : ""}`}
      text={text}
    >
      <Button variant="outline" onClick={onCancel}>
        {batch ? "Stop here" : "Back"}
      </Button>
      {(app.kind !== "store" || state === "lost") && (
        <Button onClick={onScan}>
          {batch ? "Skip this one" : "Find leftovers now"}
        </Button>
      )}
    </Message>
  )
}

/** What the note in the corner says after a cleanup. */
function outcome(
  app: App,
  scan: Scan,
  report: Report,
  onBackup: () => void
): Omit<Toast, "id"> {
  const { failed } = report
  const removed = scan.items.filter((i) => report.removed.includes(i.id))
  // These have no single name that could be "cleaned up".
  const many = ["several", "programs", OLD_LEFTOVERS.id].includes(app.id)
  const title = !removed.length
    ? "Nothing was removed"
    : many
      ? `Removed ${plural(removed.length, "item")}`
      : failed.length
        ? `${app.name} is partly cleaned up`
        : `${app.name} is cleaned up`
  const text = [
    !many && removed.length > 0 && `Removed ${plural(removed.length, "item")}.`,
    report.recycledBytes > 0 &&
      `${formatSize(report.recycledBytes)} is in the Recycle Bin, and comes free when you empty it.`,
    report.deletedBytes > 0 &&
      `${formatSize(report.deletedBytes)} did not fit there and was deleted for good.`,
    failed.length > 0 &&
      `${plural(failed.length, "item")} could not be removed:`,
  ].filter(Boolean)
  return {
    title,
    text: text.join(" "),
    failed,
    action:
      report.backup && removed.length
        ? { label: "Open the backup", run: onBackup }
        : undefined,
  }
}

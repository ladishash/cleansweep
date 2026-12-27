"use client"

import { useSavedSizes } from "@/components/grip"

import * as React from "react"
import { TriangleAlertIcon, XIcon } from "lucide-react"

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
  several,
  type Choices,
} from "@/components/leftovers"
import { ProgramList } from "@/components/program-list"
import { Alert, AlertAction, AlertDescription } from "@/components/ui/alert"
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
  type Item,
  type Report,
  type Scan,
  type Trace,
  type Update,
} from "@/lib/api"

type Screen =
  | { at: "list" }
  | { at: "mapping"; drive: string }
  | { at: "drives"; drives: Drive[] }
  | { at: "map" }
  | { at: "tracing"; path: string }
  | { at: "connected"; trace: Trace }
  // `folder`: a picked folder that goes together with the program.
  | { at: "uninstalling"; app: App; folder: App | null; started: boolean }
  | { at: "scanning"; app: App }
  | {
      at: "leftovers"
      app: App
      folder: App | null
      scan: Scan
      choices: Choices
      removing: boolean
    }
  | { at: "done"; app: App; removed: Item[]; report: Report }

/** `disk`: the window of the disk map. The program list and the updates live in the main window. */
export function CleanSweep({ disk = false }: { disk?: boolean }) {
  const [apps, setApps] = React.useState<App[] | null>(null)
  const [query, setQuery] = React.useState("")
  const back = disk ? "Back to the map" : "Back to programs"
  const [screen, setScreen] = React.useState<Screen>(
    disk ? { at: "drives", drives: [] } : { at: "list" }
  )
  // The program stays set while the dialog fades out, so its text doesn't change on the way.
  const [asked, setAsked] = React.useState<App | null>(null)
  const [askedFolder, setAskedFolder] = React.useState<App | null>(null)
  const [asking, setAsking] = React.useState(false)
  const [error, setError] = React.useState<string | null>(null)
  const [notice, setNotice] = React.useState<string | null>(null)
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

  const refresh = React.useCallback(async () => {
    if (disk) return
    try {
      setApps(await api.listApps())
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
    if (!atList) return
    const onFocus = () => void refresh()
    window.addEventListener("focus", onFocus)
    return () => window.removeEventListener("focus", onFocus)
  }, [atList, refresh])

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
    document.querySelector<HTMLElement>("[data-screen-title]")?.focus()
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

  /** The main window asked for a folder. */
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

  const start = React.useRef(async (first: boolean) => {
    void first
  })
  React.useEffect(() => {
    start.current = async (first) => {
      const path = await api.takeGoto().catch(() => null)
      if (!path) return first ? void chooseDrive() : undefined
      await openAt(path)
      if (first) await ahead().catch(showError)
    }
  })
  React.useEffect(() => {
    if (!disk) return
    void start.current(true)
    const off = api.onGoto(() => void start.current(false))
    return () => void off.then((f) => f())
  }, [disk])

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

  // A quiet look at start and every few hours. The button does the same and also reports when there is nothing new.
  React.useEffect(() => {
    const look = () =>
      void api
        .checkUpdate()
        .then(setUpdate)
        .catch(() => {})
    look()
    const timer = setInterval(look, 3 * 60 * 60 * 1000)
    return () => clearInterval(timer)
  }, [])

  async function checkUpdate() {
    setError(null)
    setNotice(null)
    if (update) return setUpdating("asking")
    try {
      const found = await api.checkUpdate()
      setUpdate(found)
      if (found) setUpdating("asking")
      else setNotice("You have the newest version.")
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

  const scan = React.useCallback(
    async (
      app: App,
      folder: App | null = null,
      choices: Choices = new Map()
    ) => {
      const mine = go({ at: "scanning", app })
      try {
        const result =
          app.id === OLD_LEFTOVERS.id
            ? await api.scanOrphans()
            : app.id === "several"
              ? await api.scanPicked(
                  selected.current.token,
                  selected.current.ids
                )
              : await api.scan(app.id, folder?.id)
        if (mine === turn.current)
          setScreen({
            at: "leftovers",
            app,
            folder,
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
    [base, go, refresh]
  )

  async function uninstall(app: App, folder: App | null) {
    const mine = go({ at: "uninstalling", app, folder, started: false })
    try {
      await api.startUninstall(app.id)
      if (mine === turn.current)
        setScreen({ at: "uninstalling", app, folder, started: true })
    } catch (e) {
      if (mine !== turn.current) return
      setScreen(base())
      setError(errorText(e))
    }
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
    const mine = go({ at: "tracing", path })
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
      go({
        at: "done",
        app,
        removed: scan.items.filter((i) => report.removed.includes(i.id)),
        report,
      })
    } catch (e) {
      setScreen({ ...screen, removing: false })
      setError(errorText(e))
    } finally {
      working.current = false
    }
  }

  const showError = (e: unknown) => setError(errorText(e))

  return (
    <div
      className="flex h-svh flex-col select-none"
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
      {error && (
        <div className="page-x pt-4">
          <Alert variant="destructive">
            <TriangleAlertIcon />
            <AlertDescription>{error}</AlertDescription>
            <AlertAction>
              <Button
                variant="ghost"
                size="icon-xs"
                aria-label="Close this message"
                onClick={() => setError(null)}
              >
                <XIcon />
              </Button>
            </AlertAction>
          </Alert>
        </div>
      )}
      {notice && screen.at === "list" && (
        <div className="page-x pt-4">
          <Alert>
            <AlertDescription>{notice}</AlertDescription>
            <AlertAction>
              <Button
                variant="ghost"
                size="icon-xs"
                aria-label="Close this message"
                onClick={() => setNotice(null)}
              >
                <XIcon />
              </Button>
            </AlertAction>
          </Alert>
        </div>
      )}
      {screen.at === "drives" && (
        <DrivePicker drives={screen.drives} onPick={(d) => void openMap(d)} />
      )}
      {(screen.at === "mapping" || (screen.at === "map" && map)) && (
        <div className="flex min-h-0 flex-1">
          <DriveBar
            drives={drives}
            drive={screen.at === "mapping" ? screen.drive : map!.drive}
            onPick={(d) => void openMap(d)}
            update={update?.version ?? null}
            onUpdate={() => void checkUpdate()}
          />
          <div className="flex min-w-0 flex-1 flex-col">
            {screen.at === "mapping" ? (
              <Mapping
                drive={screen.drive}
                onCancel={() => {
                  void api.mapCancel()
                  void chooseDrive()
                }}
              />
            ) : (
              <DiskMap
                key={map!.token}
                token={map!.token}
                drive={map!.drive}
                drives={drives}
                newer={newer.drive === map!.drive && newer.token > map!.token}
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
                onError={showError}
                goto={map!.goto ?? null}
                onWent={() => setMap((m) => m && { ...m, goto: null })}
              />
            )}
          </div>
        </div>
      )}
      {screen.at === "list" && (
        <ProgramList
          apps={apps}
          query={query}
          onQuery={setQuery}
          onPick={(app) => ask(app)}
          onFolder={pickFolder}
          onOld={() => void scan(OLD_LEFTOVERS)}
          onShow={(app) =>
            (app.kind === "store"
              ? api.showStoreData(app.id)
              : api.showApp(app.id)
            ).catch(showError)
          }
          onLocate={(dir) => api.showInMap(dir).catch(showError)}
          onMap={() => api.openDisk().catch(showError)}
          onUpdate={() => void checkUpdate()}
          update={update?.version ?? null}
          onRefresh={() => {
            setError(null)
            setApps(null)
            void refresh()
          }}
        />
      )}
      {screen.at === "tracing" && (
        <Message title="Looking at the folder" text={screen.path} busy>
          <Button variant="outline" onClick={home}>
            Cancel
          </Button>
        </Message>
      )}
      {screen.at === "connected" && (
        <Connected
          trace={screen.trace}
          back={back}
          onBack={home}
          onFolder={(folder) =>
            folder.hasUninstaller ? ask(folder) : void scan(folder)
          }
          onMain={(folder) => void look(folder.dir ?? folder.name, folder.id)}
          onProgram={(app, folder) => ask(app, folder)}
        />
      )}
      {screen.at === "uninstalling" && (
        <Uninstalling
          app={screen.app}
          started={screen.started}
          onScan={() => scan(screen.app, screen.folder)}
          onFail={(e) => {
            home()
            setError(e)
          }}
          onCancel={home}
        />
      )}
      {screen.at === "scanning" && (
        <Message
          title={
            screen.app.id === OLD_LEFTOVERS.id
              ? "Looking for old leftovers"
              : screen.app.id === "several"
                ? `Looking at ${screen.app.name}`
                : `Looking for leftovers of ${screen.app.name}`
          }
          text={
            screen.app.id === OLD_LEFTOVERS.id
              ? "Comparing folders and registry entries with what is installed."
              : "Checking its folders, AppData and the registry."
          }
          busy
        >
          <Button variant="outline" onClick={home}>
            Cancel
          </Button>
        </Message>
      )}
      {screen.at === "leftovers" && (
        <Leftovers
          app={screen.app}
          folder={screen.folder}
          scan={screen.scan}
          choices={screen.choices}
          removing={screen.removing}
          onRemove={remove}
          onRescan={() => scan(screen.app, screen.folder, screen.choices)}
          onBack={home}
          back={back}
          onShow={(id) => api.showItem(screen.scan.token, id).catch(showError)}
          onLocate={disk ? undefined : (p) => api.showInMap(p).catch(showError)}
        />
      )}
      {screen.at === "done" && (
        <Done
          app={screen.app}
          removed={screen.removed}
          report={screen.report}
          back={back}
          onBack={home}
          onBackup={() => api.openBackup().catch(showError)}
        />
      )}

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
  onScan,
  onCancel,
  onFail,
}: {
  app: App
  /** False while the uninstaller is still being opened. */
  started: boolean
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

  const text = {
    open:
      app.kind === "store"
        ? "Windows is removing it. The search for leftovers starts by itself when it is done."
        : app.kind === "folder"
          ? "Follow the steps in its uninstaller. When it is done, look for leftovers."
          : "Follow the steps in its uninstaller. The search for leftovers starts by itself when it is done.",
    closed:
      "The uninstaller closed, but the program is still installed. If another window is still working, wait for it. If you cancelled it, go back.",
    lost: "CleanSweep can't tell whether the uninstaller is done. When it is, look for leftovers yourself.",
  }[state]

  return (
    <Message busy title={`Uninstalling ${app.name}`} text={text}>
      <Button variant="outline" onClick={onCancel}>
        Back
      </Button>
      {(app.kind !== "store" || state === "lost") && (
        <Button onClick={onScan}>Find leftovers now</Button>
      )}
    </Message>
  )
}

function Done({
  app,
  back,
  removed,
  report,
  onBack,
  onBackup,
}: {
  app: App
  back: string
  removed: Item[]
  report: Report
  onBack: () => void
  onBackup: () => void
}) {
  const failed = report.failed.length
  // Neither has one name that could be "cleaned up".
  const old = app.id === OLD_LEFTOVERS.id || app.id === "several"
  const title =
    old && removed.length
      ? `Removed ${plural(removed.length, "item")}`
      : !removed.length
        ? "Nothing was removed"
        : failed
          ? `${app.name} is partly cleaned up`
          : `${app.name} is cleaned up`
  const text = [
    !old && removed.length > 0 && `Removed ${plural(removed.length, "item")}.`,
    report.recycledBytes > 0 &&
      `${formatSize(report.recycledBytes)} is in the Recycle Bin, and comes free when you empty it.`,
    report.deletedBytes > 0 &&
      `${formatSize(report.deletedBytes)} did not fit there and was deleted for good.`,
    report.backup &&
      removed.some((i) =>
        ["regKey", "regValue", "firewall", "service"].includes(i.kind)
      ) &&
      "Registry entries were backed up first. Double-click a .reg file in the backup to restore one.",
  ].filter(Boolean)
  return (
    <main className="flex min-h-0 flex-1 flex-col gap-6 overflow-y-auto page-x py-6">
      <Empty className="flex-none">
        <EmptyHeader>
          <EmptyTitle
            data-screen-title
            role="heading"
            aria-level={1}
            tabIndex={-1}
            className="outline-none"
          >
            {title}
          </EmptyTitle>
          <EmptyDescription>{text.join(" ")}</EmptyDescription>
        </EmptyHeader>
        <EmptyContent className="flex-row justify-center gap-2">
          {report.backup && removed.length > 0 && (
            <Button variant="outline" onClick={onBackup}>
              Open the backup
            </Button>
          )}
          <Button onClick={onBack}>{back}</Button>
        </EmptyContent>
      </Empty>
      {failed > 0 && (
        <section className="flex flex-col gap-2">
          <h2 className="text-sm font-medium">
            {plural(failed, "item")} could not be removed
          </h2>
          <ul className="divide-y rounded-2xl border">
            {report.failed.map((f, i) => (
              <li key={i} className="px-3.5 py-2.5">
                <span className="block text-sm break-all select-text">
                  {f.path}
                </span>
                <span className="block text-xs text-muted-foreground">
                  {f.error}
                </span>
              </li>
            ))}
          </ul>
        </section>
      )}
    </main>
  )
}

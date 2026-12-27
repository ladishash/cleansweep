import { invoke, isTauri } from "@tauri-apps/api/core"

export type App = {
  id: string
  name: string
  publisher: string
  version: string
  dir: string | null
  size: number
  installed: string
  kind: "desktop" | "steam" | "store" | "folder"
  hasUninstaller: boolean
  /** Only for a picked folder: how many programs lie in it, when it is a collection. */
  programsInside: number
}

/** What a picked folder is connected to. */
export type Trace = {
  /** The folder itself, or null when it has to stay. */
  app: App | null
  blocked: string | null
  path: string
  links: {
    app: App
    why: string
    relation: "here" | "part" | "main" | "inside" | "made" | "opens"
  }[]
  /** Names of the folders inside that each hold a program of their own. */
  programs: string[]
}

export type Item = {
  id: number
  kind:
    "folder" | "file" | "regKey" | "regValue" | "firewall" | "service" | "task"
  path: string
  value: string | null
  /** Readable form of a name that Windows stores encoded. */
  label: string | null
  reason: string
  size: number
  sure: boolean
  saves: boolean
}

export type Scan = {
  /** Number of the scan. Sent back when removing, so a list can never be mixed up with another one. */
  token: number
  items: Item[]
  notes: string[]
  stillInstalled: boolean
}

export type Report = {
  removed: number[]
  failed: { path: string; error: string }[]
  recycledBytes: number
  deletedBytes: number
  backup: string | null
}

export type Drive = {
  path: string
  label: string
  total: number
  free: number
  /** Seconds since it was read, or null when it wasn't yet. */
  read: number | null
}

export type MapPart = {
  id: number
  name: string
  size: number
  files: number
  folders: number
  dir: boolean
}

export type MapView = {
  id: number
  path: string
  size: number
  files: number
  folders: number
  /** Folders from the drive down to this entry, itself included. */
  way: number[]
  /** Biggest first. `hidden` tells how many smaller ones are left out. */
  parts: MapPart[]
  hidden: number
}

export type MapChart = {
  files: [
    id: number,
    x: number,
    y: number,
    w: number,
    h: number,
    type: number,
  ][]
  folders: [id: number, x: number, y: number, w: number, h: number][]
  types: { name: string; size: number; files: number }[]
  width: number
  height: number
}

export type Update = { version: string; notes: string; size: number }

async function call<T>(
  command: string,
  args?: Record<string, unknown>
): Promise<T> {
  // `npm run dev` in a normal browser shows made-up data, so the screens can be worked on without the Rust side.
  if (process.env.NODE_ENV === "development" && !isTauri()) {
    const { mock } = await import("./mock")
    return mock(command, args) as Promise<T>
  }
  return invoke<T>(command, args)
}

export const api = {
  listApps: () => call<App[]>("list_apps"),
  appIcon: (id: string) => call<string | null>("app_icon", { id }),
  pickFolder: () => call<string | null>("pick_folder"),
  /** Without an id: the folder that was just picked. */
  traceFolder: (id?: string) => call<Trace>("trace_folder", { id: id ?? null }),
  storeData: (id: string) => call<{ size: number }>("store_data", { id }),
  showStoreData: (id: string) => call<void>("show_store_data", { id }),
  scanOrphans: () => call<Scan>("scan_orphans"),
  startUninstall: (id: string) => call<void>("start_uninstall", { id }),
  uninstallStatus: (id: string) =>
    call<{ installed: boolean; running: boolean; error: string | null }>(
      "uninstall_status",
      { id }
    ),
  /** `folder`: a picked folder that goes together with the program. */
  scan: (id: string, folder?: string) =>
    call<Scan>("scan_leftovers", { id, folder: folder ?? null }),
  remove: (scan: number, ids: number[]) =>
    call<Report>("remove_items", { scan, ids }),
  showItem: (scan: number, id: number) => call<void>("show_item", { scan, id }),
  /** Opens the disk map in its own window. */
  openDisk: () => call<void>("open_disk"),
  drives: () => call<Drive[]>("drives"),
  /** Reads every drive in the background, when that is quick. */
  mapAhead: () => call<void>("map_ahead"),
  /** Null when cancelled. */
  mapScan: (drive: string, again: boolean) =>
    call<{ token: number; unreadable: number } | null>("map_scan", {
      drive,
      again,
    }),
  mapProgress: () => call<[files: number, bytes: number]>("map_progress"),
  mapCancel: () => call<void>("map_cancel"),
  mapView: (token: number, id: number) =>
    call<MapView>("map_view", { token, id }),
  mapChart: (token: number, id: number, width: number, height: number) =>
    call<MapChart>("map_chart", { token, id, width, height }),
  mapTrace: (token: number, id: number) =>
    call<Trace>("map_trace", { token, id }),
  mapShow: (token: number, id: number) => call<void>("map_show", { token, id }),
  checkUpdate: () => call<Update | null>("check_update"),
  /** Closes and restarts the app when it works. */
  installUpdate: () => call<void>("install_update"),
  openBackup: () => call<void>("open_backup"),
}

export function formatSize(bytes: number) {
  if (bytes <= 0) return ""
  const units = ["B", "KB", "MB", "GB", "TB"]
  const i = Math.min(
    Math.floor(Math.log(bytes) / Math.log(1024)),
    units.length - 1
  )
  const n = bytes / 1024 ** i
  return `${n >= 100 || i === 0 ? Math.round(n) : n.toFixed(1)} ${units[i]}`
}

export function plural(n: number, one: string, many = `${one}s`) {
  return `${n.toLocaleString("en")} ${n === 1 ? one : many}`
}

export function errorText(e: unknown) {
  return typeof e === "string"
    ? e
    : e instanceof Error
      ? e.message
      : "Something went wrong."
}

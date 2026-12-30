import type {
  App,
  Item,
  MapChart,
  MapFound,
  MapPart,
  MapView,
  Report,
  Scan,
  Trace,
} from "./api"

const app = (
  name: string,
  publisher: string,
  version: string,
  mb: number,
  installed: string,
  kind: App["kind"] = "desktop"
): App => ({
  id: name,
  name,
  publisher,
  version,
  dir: `C:\\Program Files\\${name}`,
  size: mb * 1024 ** 2,
  installed,
  // Some are left unknown, as on a real PC.
  used:
    name.length % 4 === 0
      ? null
      : Math.floor(Date.now() / 1000) - ((name.length * 37) % 400) * 86400,
  kind,
  hasUninstaller: name !== "Old Tool",
  place: name === "Moss Kingdom" ? "gone" : "here",
  programsInside: 0,
})

// Nothing here exists. It is also what the pictures in the README show.
const MADE_UP: [
  name: string,
  publisher: string,
  mb: number,
  kind?: App["kind"],
][] = [
  ["Amber Notes", "Fernwood Software", 84],
  ["Basalt Player", "Quiet Harbor", 142],
  ["Cinder Paint", "Studio Lantern", 910],
  ["Copper Mail", "Fernwood Software", 228],
  ["Deep Orchard", "", 18400, "steam"],
  ["Dune Racer 2", "", 46300, "steam"],
  ["Ember Isles", "", 21400, "epic"],
  ["Echo Recorder", "Quiet Harbor", 96],
  ["Fjord Browser", "Northlight", 612],
  ["Glasswing CAD", "Meridian Tools", 3420],
  ["Harvest Calendar", "Microsoft Store", 0, "store"],
  ["Inkwell Writer", "Studio Lantern", 310],
  ["Juniper Sync", "Fernwood Software", 175],
  ["Kestrel Terminal", "Northlight", 58],
  ["Lagoon Photos", "Microsoft Store", 0, "store"],
  ["Marble Archive", "Meridian Tools", 22],
  ["Moss Kingdom", "", 9800, "steam"],
  ["Nimbus Backup", "Fernwood Software", 264],
  ["Opal Studio", "Studio Lantern", 5230],
  ["Pebble Chat", "Quiet Harbor", 388],
  ["Quartz Monitor", "Meridian Tools", 41],
  ["Raven Audio Tools", "Quiet Harbor", 730],
  ["Saffron Recipes", "Microsoft Store", 0, "store"],
  ["Tundra Video Editor", "Studio Lantern", 2870],
  ["Violet Launcher", "Northlight", 119],
]

const apps: App[] = [
  app("Basil Modeler", "Meridian Tools", "4.5.0", 1180, "20260820"),
  app("Old Tool", "", "1.0", 0, ""),
  app(
    "Zephyr, a program with a really long name that keeps going: Anniversary Edition",
    "A Very Long Publisher Name GmbH & Co. KG",
    "2026.12.1.33891",
    88000,
    "20261220"
  ),
  app("Photo Viewer", "Microsoft Corporation", "2026.1.0.0", 0, "", "store"),
  app("STAR SAILOR 3: LAST LIGHT", "", "", 124754, "", "steam"),
  ...MADE_UP.map(([name, publisher, mb, kind], i) =>
    app(
      name,
      publisher,
      kind === "steam" || kind === "epic"
        ? ""
        : `${1 + (i % 5)}.${(i * 7) % 10}.${(i * 3) % 6}`,
      mb,
      `2026${String((i % 11) + 1).padStart(2, "0")}14`,
      kind
    )
  ),
].sort((a, b) => a.name.localeCompare(b.name))

/** For timing the screens with a long list: open the page with #many. */
const many = () => location.hash.includes("many")
const lots: App[] = Array.from({ length: 400 }, (_, i) => {
  const a = apps[i % apps.length]
  return i < apps.length
    ? a
    : { ...a, id: `${a.id} ${i}`, name: `${a.name} ${i}`, size: a.size / i }
})

const item = (
  id: number,
  kind: Item["kind"],
  path: string,
  reason: string,
  size = 0,
  extra: Partial<Item> = {}
): Item => ({
  id,
  kind,
  path,
  value: null,
  label: null,
  reason,
  size,
  sure: true,
  saves: false,
  empty: false,
  ...extra,
})

const items: Item[] = [
  item(
    0,
    "folder",
    "F:\\Steam\\steamapps\\common\\STAR SAILOR 3",
    "The program's own folder",
    588081029
  ),
  item(
    1,
    "folder",
    "C:\\Users\\me\\AppData\\Local\\Sailor Entertainment\\STAR SAILOR 3\\Saved\\Config",
    "Named after the program",
    41156
  ),
  item(
    2,
    "file",
    "C:\\Users\\me\\AppData\\Local\\Sailor Entertainment\\STAR SAILOR 3\\Saved\\D3DDriverByteCodeBlob_V4318_D7956_S1357911384_R161.ushaderprecache",
    "Named after the program",
    313524224
  ),
  item(
    3,
    "folder",
    "C:\\Users\\me\\AppData\\Roaming\\StarSailor3Tools",
    "Similar name, check it first",
    9000,
    { sure: false }
  ),
  item(
    4,
    "folder",
    "C:\\Users\\me\\AppData\\Local\\Sailor Entertainment\\STAR SAILOR 3\\Saved\\SaveGames",
    "Looks like save games",
    228844955,
    { sure: false, saves: true }
  ),
  item(
    5,
    "regKey",
    "HKCU\\Software\\Valve\\Steam\\Apps\\10",
    "Steam entry for this game"
  ),
  item(
    6,
    "regValue",
    "HKCU\\Software\\Microsoft\\Windows\\CurrentVersion\\Run",
    "Starts with Windows",
    0,
    { value: "StarSailor" }
  ),
  item(
    7,
    "firewall",
    "HKLM\\...\\FirewallRules",
    "Firewall rule for this program",
    0,
    { value: "TCP Query User{0EBE60CE}F:\\steam\\starsailor3.exe" }
  ),
]

let polls = 0
const wait = (ms: number) => new Promise((r) => setTimeout(r, ms))

export async function mock(
  command: string,
  args?: Record<string, unknown>
): Promise<unknown> {
  await wait(250)
  switch (command) {
    case "list_apps":
      return many() ? lots : apps
    case "app_icon": {
      const name = String(args?.id)
      const hue = [...name].reduce(
        (n, c) => (n * 31 + c.charCodeAt(0)) % 360,
        7
      )
      const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 48 48"><rect width="48" height="48" rx="11" fill="hsl(${hue} 55% 46%)"/><text x="24" y="33" font-family="Segoe UI" font-weight="600" font-size="25" fill="white" text-anchor="middle">${name[0]}</text></svg>`
      return `data:image/svg+xml;base64,${btoa(svg)}`
    }
    case "pick_folder":
      return "D:\\starsailormods"
    case "trace_folder":
      await wait(900)
      return {
        app: {
          ...app("starsailormods", "", "", 0, "", "folder"),
          dir: "D:\\starsailormods",
          hasUninstaller: false,
        },
        blocked: null,
        path: "D:\\starsailormods",
        links: [
          {
            app: apps.find((a) => a.name.startsWith("STAR SAILOR"))!,
            why: "Its .starsailor_mod files belong to it. The folder is named after it",
            relation: "made",
          },
          {
            app: apps.find((a) => a.name === "Basil Modeler")!,
            why: "Opens its .basil files",
            relation: "opens",
          },
        ],
        programs: [],
      } satisfies Trace
    case "map_thumb":
      return `data:image/svg+xml,${encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" width="256" height="144"><linearGradient id="g" x2="0" y2="1"><stop stop-color="#f4a259"/><stop offset="1" stop-color="#5b8e7d"/></linearGradient><rect width="256" height="144" fill="url(#g)"/><circle cx="190" cy="48" r="20" fill="#fff3c4"/><path d="M0 144 70 70l50 50 40-30 96 54z" fill="#2d4a43"/></svg>')}`
    case "map_locate":
      return 11
    case "open_disk":
      window.open("/disk")
      return
    case "map_trace":
      return mock("trace_folder")
    case "drives":
      return [
        {
          path: "C:\\",
          label: "Windows",
          total: 5e11,
          free: 2.79e11,
          read: null,
        },
        {
          path: "D:\\",
          label: "Data",
          total: 2.55e11,
          free: 1.3e11,
          read: null,
        },
        {
          path: "F:\\",
          label: "Games",
          total: 5.1e11,
          free: 368000000000,
          read: 240,
        },
      ]
    case "map_scan":
      await wait(700)
      return { token: 7, unreadable: 0 }
    case "map_progress":
      return [48210, 61e9]
    case "map_view": {
      const gb = 1024 ** 3
      const part = (
        id: number,
        name: string,
        size: number,
        files = 0,
        folders = 0
      ): MapPart => ({
        id,
        name,
        size: size * gb,
        disk: size * gb * 0.97,
        note: 0,
        files: files || 1,
        folders,
        dir: files > 0,
      })
      const game = [
        part(11, "Dune Racer 2", 38.8, 20110, 812),
        part(12, "Deep Orchard", 16.8, 3, 1),
        part(13, "Moss Kingdom", 7.7, 9490, 300),
      ]
      const top = [
        part(1, "Games", 63.3, 29603, 1113),
        part(2, "Steam", 52.4, 24034, 2950),
        part(3, "pagefile.sys", 16),
        part(4, "Videos", 2, 12861, 930),
        part(5, "Glasswing CAD", 0.14, 757, 60),
        ...Array.from({ length: many() ? 400 : 0 }, (_, i) =>
          part(1000 + i, `Folder ${i}`, 0.1 / (i + 1), 12, 3)
        ),
      ]
      const base = {
        disk: 131 * gb,
        note: 0,
        files: 67870,
        folders: 5053,
        hidden: 0,
      }
      if (args?.id === 1)
        return {
          ...base,
          id: 1,
          path: "F:\\Games",
          size: 63.3 * gb,
          way: [0, 1],
          parts: game,
        } satisfies MapView
      if (Number(args?.id) > 10)
        return {
          ...base,
          id: Number(args?.id),
          path: `F:\\Games\\${game.find((g) => g.id === args?.id)?.name}`,
          size: 38.8 * gb,
          way: [0, 1, Number(args?.id)],
          parts: [],
        } satisfies MapView
      return {
        ...base,
        id: 0,
        path: "F:\\",
        size: 135 * gb,
        way: [0],
        parts: top,
      } satisfies MapView
    }
    case "map_chart": {
      const [w, h] = [Number(args?.width), Number(args?.height)]
      const files: MapChart["files"] = []
      const folders: MapChart["folders"] = []
      let seed = 11
      const random = () => (seed = (seed * 16807) % 2147483647) / 2147483647
      // Cuts the longer side again and again, unevenly, until the pieces are small.
      const cut = (
        x: number,
        y: number,
        bw: number,
        bh: number,
        depth: number,
        type: number
      ) => {
        if (
          depth === 0 ||
          bw * bh < 90 ||
          random() < 0.09 * (5 - Math.min(depth, 5))
        )
          return void files.push([11 + (files.length % 3), x, y, bw, bh, type])
        if (depth === 6) folders.push([100 + folders.length, x, y, bw, bh])
        const at = 0.28 + random() * 0.5
        const other = random() < 0.35 ? Math.floor(random() * 14) : type
        if (bw > bh) {
          cut(x, y, bw * at, bh, depth - 1, type)
          cut(x + bw * at, y, bw * (1 - at), bh, depth - 1, other)
        } else {
          cut(x, y, bw, bh * at, depth - 1, type)
          cut(x, y + bh * at, bw, bh * (1 - at), depth - 1, other)
        }
      }
      // The same folders and shares as in the list above it.
      const games = w * 0.47
      const steam = h * 0.74
      const videos = (w - games) * 0.88
      cut(0, 0, games, h, 10, 0)
      cut(games, 0, w - games, steam, 10, 3)
      files.push([3, games, steam, videos, h - steam, 99])
      cut(games + videos, steam, w - games - videos, h - steam, 5, 2)
      folders.push([1, 0, 0, games, h], [2, games, 0, w - games, steam])
      folders.push([4, games + videos, steam, w - games - videos, h - steam])
      return {
        files,
        folders,
        types: [
          "pak",
          "bin",
          "mp4",
          "dll",
          "iso",
          "exe",
          "png",
          "zip",
          "wav",
          "psd",
        ].map((name, i) => ({
          name,
          size: 4.4e10 / (i + 1) ** 1.4,
          disk: 4.3e10 / (i + 1) ** 1.4,
          files: 900 * i + 3,
        })),
        width: w,
        height: h,
      } satisfies MapChart
    }
    case "find_anywhere":
    case "map_find": {
      const all = [
        "dune-world.pak",
        "dune-cars.pak",
        "orchard.bin",
        "holiday.mp4",
        "moss-audio.wav",
        "backup-2025.zip",
        "setup.iso",
        "renders.psd",
      ]
      const text = String(args?.text ?? "")
        .replace("*", "")
        .toLowerCase()
      const { min = 0 } = (args?.filter ?? {}) as { min?: number }
      const hits = all
        .map((name, i) => ({
          id: 100 + i,
          name,
          folder: "F:\\Games\\Dune Racer 2",
          size: 9e9 / (i + 1),
          disk: 9e9 / (i + 1),
          dir: false,
          kind: i,
        }))
        .filter((f) => f.name.includes(text) && f.size >= min)
      if (command === "find_anywhere")
        return hits.map((f) => ({ ...f, path: `${f.folder}\\${f.name}` }))
      return {
        hits,
        count: hits.length,
        size: 2e10,
        disk: 2e10,
      } satisfies MapFound
    }
    case "check_update":
      if (!location.hash.includes("update")) return null
      return {
        version: "1.4.0",
        notes: "Faster scanning and a few fixes.",
        size: 11726336,
      }
    case "install_update":
      await wait(1500)
      throw "This is only a preview, so nothing was installed."
    case "store_data":
      return { size: 126 * 1024 ** 2 }
    case "scan_orphans":
      await wait(700)
      return {
        token: 2,
        items: [
          item(
            0,
            "folder",
            "C:\\Users\\me\\AppData\\Local\\Vanished Studio",
            "No installed program matches this name, last changed 7 months ago",
            895483904,
            { sure: false }
          ),
          item(
            1,
            "folder",
            "C:\\Users\\me\\AppData\\Roaming\\Vanished Saves",
            "No installed program matches this name, last changed 2 years ago",
            4096,
            { sure: false, saves: true }
          ),
          item(
            42,
            "folder",
            "C:\\Users\\me\\Documents\\VanishedTune",
            "Empty, and no installed program is called VanishedTune, last changed 26 days ago",
            0,
            { sure: false, empty: true }
          ),
          ...Array.from({ length: 40 }, (_, i) =>
            item(
              i + 2,
              "regValue",
              "HKCU\\Software\\Classes\\MuiCache",
              "Its file no longer exists",
              0,
              { sure: false, value: `E:\\Old\\game${i}.exe` }
            )
          ),
        ],
        notes: [],
        stillInstalled: false,
        owners: [],
        kept: [],
      } satisfies Scan
    case "start_uninstall":
      polls = 0
      if (args?.id === "Old Tool")
        throw "This program has no uninstaller. You can still clean up its files."
      return
    case "uninstall_status":
      polls++
      return { installed: polls < 4, running: polls < 3, error: null }
    case "scan_picked":
      await wait(700)
      return {
        token: 1,
        items: items.slice(0, 4),
        notes: ["Left F:\\Steam alone because it also holds Dune Racer 2."],
        stillInstalled: false,
        owners: [],
        kept: [],
      } satisfies Scan
    case "scan_programs": {
      await wait(700)
      const ids = args?.ids as string[]
      const owners = items.map((i) => i.id % Math.min(ids.length, 2))
      return {
        token: 3,
        items,
        notes: [],
        stillInstalled: false,
        owners,
        kept: [],
      } satisfies Scan
    }
    case "app_sizes":
      await wait(1200)
      return { "Harvest Calendar": 71e6, "Lagoon Photos": 412e6 }
    case "keep_item":
      return
    case "scan_leftovers":
      await wait(700)
      return {
        token: 1,
        items: args?.id === "Basil Modeler" ? [] : items,
        notes: [],
        stillInstalled: args?.id === "Old Tool",
        owners: [],
        kept: [],
      } satisfies Scan
    case "remove_items": {
      await wait(900)
      const ids = args?.ids as number[]
      return {
        removed: ids.filter((i) => i !== 3),
        failed: ids.includes(3)
          ? [
              {
                path: items[3].path,
                error: "Not deleted: it is in use or you chose to keep it",
              },
            ]
          : [],
        deletedBytes: 0,
        recycledBytes: items
          .filter((i) => ids.includes(i.id))
          .reduce((n, i) => n + i.size, 0),
        backup: "C:\\backup",
      } satisfies Report
    }
  }
}

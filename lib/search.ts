// How the search boxes understand what someone types. Tested in search.test.mjs.

/** Small letters without accents. */
const plain = (s: string) =>
  s.normalize("NFD").replace(/\p{M}/gu, "").toLowerCase()

const SMALL = new Set(["of", "the", "and", "a", "an", "in", "to", "for"])

type Known = {
  name: string
  words: string[]
  /** The name without spaces: "vscode" is in "VS Code". */
  joined: string
  /** First letters, with and without small words: "gta", "cod". Numbers stay whole: "rdr2". */
  short: string[]
  about: string
}

function read(name: string, about: string): Known {
  const words = plain(name.replace(/(\p{Ll})(\p{Lu})/gu, "$1 $2"))
    .split(/[^\p{L}\p{N}]+/u)
    .filter(Boolean)
  const letters = (list: string[]) =>
    list.map((w) => (/^\d/.test(w) ? w : w[0])).join("")
  return {
    name: plain(name),
    words,
    joined: words.join(""),
    short: [letters(words), letters(words.filter((w) => !SMALL.has(w)))],
    about: plain(about),
  }
}

/** How many letters have to change, or more than `most`. Two swapped letters count as one. */
function typos(a: string, b: string, most: number) {
  if (Math.abs(a.length - b.length) > most) return most + 1
  let before: number[] = []
  let last = Array.from({ length: b.length + 1 }, (_, i) => i)
  for (let i = 1; i <= a.length; i++) {
    const row = [i]
    for (let j = 1; j <= b.length; j++) {
      const same = a[i - 1] === b[j - 1]
      row[j] = Math.min(
        last[j] + 1,
        row[j - 1] + 1,
        last[j - 1] + (same ? 0 : 1)
      )
      if (i > 1 && j > 1 && a[i - 1] === b[j - 2] && a[i - 2] === b[j - 1])
        row[j] = Math.min(row[j], before[j - 2] + 1)
    }
    if (Math.min(...row) > most) return most + 1
    before = last
    last = row
  }
  return last[b.length]
}

/** How well one word fits, 0 is not at all. */
function fit(w: string, k: Known) {
  if (k.name.startsWith(w) || k.joined.startsWith(w)) return 6
  if (k.words.some((x) => x.startsWith(w))) return 5
  if (w.length > 1 && k.short.some((s) => s.length > 1 && s.startsWith(w)))
    return 4
  if (k.name.includes(w) || k.joined.includes(w)) return 3
  return k.about.includes(w) ? 1 : 0
}

function nearly(w: string, k: Known) {
  const most = w.length < 4 ? 0 : w.length < 8 ? 1 : 2
  if (!most) return fit(w, k)
  const close = k.words.some(
    (x) =>
      typos(w, x, most) <= most ||
      // Not typed to the end yet.
      (x.length > w.length && typos(w, x.slice(0, w.length), most) <= most)
  )
  return fit(w, k) || (close ? 1 : 0)
}

const known = new WeakMap<object, Known>()

/**
 * What fits, best first, with ties in the order of the list. When nothing does, `nearly` is on and
 * the list has what differs by a letter or two.
 */
export function search<T extends object>(
  list: T[],
  query: string,
  name: (item: T) => string,
  about: (item: T) => string
): { found: T[]; nearly: boolean } {
  const words = plain(query).split(/\s+/).filter(Boolean)
  if (!words.length) return { found: list, nearly: false }
  const pick = (how: typeof fit) =>
    list
      .map((item) => {
        let k = known.get(item)
        if (!k) known.set(item, (k = read(name(item), about(item))))
        // The weakest word decides, so every word has to fit.
        return { item, score: Math.min(...words.map((w) => how(w, k))) }
      })
      .filter((x) => x.score > 0)
      .sort((a, b) => b.score - a.score)
      .map((x) => x.item)
  const found = pick(fit)
  if (found.length) return { found, nearly: false }
  const close = pick(nearly)
  return { found: close, nearly: close.length > 0 }
}

/** What a search for files is narrowed to. Sizes in bytes, ages in days. */
export type FileFilter = {
  kind?: number | null
  min?: number
  max?: number | null
  older?: number | null
  newer?: number | null
  folder?: number | null
}

const UNITS: Record<string, number> = {
  b: 1,
  kb: 1024,
  mb: 1024 ** 2,
  gb: 1024 ** 3,
  tb: 1024 ** 4,
}
const DAYS: Record<string, number> = { d: 1, w: 7, m: 30, y: 365 }

/** "*.mp4 >1GB older than 1 year": takes the size and age out of the text. */
export function readFilter(typed: string): {
  text: string
  filter: FileFilter
} {
  const filter: FileFilter = {}
  const text = typed
    .replace(
      /([<>])\s*(\d+(?:[.,]\d+)?)\s*([kmgt]?b)(?=\s|$)/gi,
      (_, sign: string, n: string, unit: string) => {
        const size = Math.round(
          Number(n.replace(",", ".")) * UNITS[unit.toLowerCase()]
        )
        if (sign === ">") filter.min = size
        else filter.max = size
        return " "
      }
    )
    .replace(
      /(^|\s)(older|newer)(?:\s+than|:)?\s*(\d+)\s*(d|w|m|y)(?:ays?|eeks?|onths?|ears?)?(?=\s|$)/gi,
      (_, _before: string, which: string, n: string, unit: string) => {
        filter[which.toLowerCase() as "older" | "newer"] =
          Number(n) * DAYS[unit.toLowerCase()]
        return " "
      }
    )
  return { text: text.replace(/\s+/g, " ").trim(), filter }
}

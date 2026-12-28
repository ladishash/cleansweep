// Run with: npm test
import assert from "node:assert/strict"
import { test } from "node:test"
import { readFilter, search } from "./search.ts"

const NAMES = [
  "Grand Theft Auto V",
  "Call of Duty: Black Ops",
  "Red Dead Redemption 2",
  "Visual Studio Code",
  "Discord",
  "OBS Studio",
  "Studio One",
  "Pokémon Online",
  "ZorbexStudio",
]
const all = NAMES.map((name) => ({
  name,
  maker: name === "Discord" ? "Discord Inc." : "Someone",
}))
const find = (q) => {
  const r = search(
    all,
    q,
    (a) => a.name,
    (a) => a.maker
  )
  return [...r.found.map((a) => a.name), ...(r.nearly ? ["(nearly)"] : [])]
}

test("short forms", () => {
  assert.equal(find("gta")[0], "Grand Theft Auto V")
  assert.equal(
    find("cod")[0],
    "Visual Studio Code",
    "the start of a word beats first letters"
  )
  assert.ok(find("cod").includes("Call of Duty: Black Ops"))
  assert.deepEqual(find("rdr2"), ["Red Dead Redemption 2"])
})
test("best match first, then the order of the list", () => {
  assert.deepEqual(find("studio"), [
    "Studio One",
    "Visual Studio Code",
    "OBS Studio",
    "ZorbexStudio",
  ])
  assert.deepEqual(find("someone obs"), ["OBS Studio"])
  assert.deepEqual(find("pokemon"), ["Pokémon Online"])
  assert.deepEqual(find(""), NAMES)
})
test("typos only count when nothing else fits", () => {
  assert.deepEqual(find("dicsord"), ["Discord", "(nearly)"])
  assert.deepEqual(find("redemtpion"), ["Red Dead Redemption 2", "(nearly)"])
  assert.deepEqual(find("discrd"), ["Discord", "(nearly)"])
  assert.deepEqual(find("xqz"), [])
  assert.deepEqual(find("something else entirely"), [])
})
test("sizes and ages are taken out of the text", () => {
  assert.deepEqual(readFilter("*.mp4 >1GB older than 1 year"), {
    text: "*.mp4",
    filter: { min: 1024 ** 3, older: 365 },
  })
  assert.deepEqual(readFilter("holiday < 1,5 mb newer:30d"), {
    text: "holiday",
    filter: { max: 1572864, newer: 30 },
  })
  assert.deepEqual(readFilter("older brother 2 movies"), {
    text: "older brother 2 movies",
    filter: {},
  })
  assert.deepEqual(readFilter("a > b"), { text: "a > b", filter: {} })
})

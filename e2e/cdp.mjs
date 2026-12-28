// Drives the real app by way of WebView2's debugging port. The app has to be started with it open.
const PORT = process.env.CDP_PORT ?? "9333"
export const sleep = (ms) => new Promise((r) => setTimeout(r, ms))
let ws
let id = 0
const waiting = new Map()
const problems = []
export const send = (method, params = {}) => new Promise((r) => { waiting.set(++id, r); ws.send(JSON.stringify({ id, method, params })) })

/** Talks to the window with this address from now on: "disk" for the disk map, "" for the main window. */
export const use = async (which) => {
  let page
  for (let i = 0; i < 80 && !page; i++) {
    page = await fetch(`http://127.0.0.1:${PORT}/json`).then((r) => r.json()).then((l) => l.find((t) => t.type === "page" && t.url.includes("disk") === (which === "disk"))).catch(() => null)
    if (!page) await sleep(500)
  }
  if (!page) throw new Error(`the ${which || "main"} window never appeared`)
  ws?.close()
  ws = new WebSocket(page.webSocketDebuggerUrl)
  await new Promise((r) => (ws.onopen = r))
  ws.onmessage = (m) => {
    const d = JSON.parse(m.data)
    if (d.id) waiting.get(d.id)?.(d)
    if (d.method === "Runtime.exceptionThrown") problems.push(d.params.exceptionDetails.exception?.description ?? "exception")
    if (d.method === "Log.entryAdded" && d.params.entry.level === "error") problems.push(d.params.entry.text)
  }
  await send("Runtime.enable"); await send("Log.enable"); await send("Page.enable")
}
// The main window keeps the tab that is behind in the page. Here "document" only finds what is in front, as a person would.
const FRONT = `new Proxy(window.document, { get(d, k) {
  const ahead = (e) => !e.closest("[data-behind]")
  if (k === "querySelectorAll") return (s) => [...d.querySelectorAll(s)].filter(ahead)
  if (k === "querySelector") return (s) => [...d.querySelectorAll(s)].find(ahead) ?? null
  return typeof d[k] === "function" ? d[k].bind(d) : d[k]
} })`
export const js = async (code) => {
  const expression = `((document) => (${code}))(${FRONT})`
  const r = (await send("Runtime.evaluate", { expression, awaitPromise: true, returnByValue: true })).result
  if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? "script failed")
  return r.result.value
}
export const until = async (what, expr, ms = 20000) => {
  for (const end = Date.now() + ms; Date.now() < end; await sleep(150)) if (await js(expr)) return
  throw new Error(`timed out: ${what}\n${await js("document.body.innerText")}`)
}
export const click = (text, scope = "document") => js(`(() => { const b = [...${scope}.querySelectorAll("button")].find(b => b.innerText.trim() === ${JSON.stringify(text)} || b.getAttribute("aria-label") === ${JSON.stringify(text)}); if (!b) throw new Error("no button ${text}"); b.click() })()`)
// A real mouse double-click, which also presses whatever appears under the pointer in between.
export const doubleClick = async (text, gap) => {
  const p = await js(`(() => { const r = [...document.querySelectorAll("button")].find(b => b.innerText.trim() === ${JSON.stringify(text)}).getBoundingClientRect(); return { x: r.x + r.width / 2, y: r.y + r.height / 2 } })()`)
  for (const n of [1, 2]) {
    for (const type of ["mousePressed", "mouseReleased"]) await send("Input.dispatchMouseEvent", { type, ...p, button: "left", clickCount: n })
    if (n === 1) await sleep(gap)
  }
}
export const shot = async (name) => {
  const { writeFileSync, mkdirSync } = await import("node:fs")
  mkdirSync(new URL("shots/", import.meta.url), { recursive: true })
  writeFileSync(new URL(`shots/${name}.png`, import.meta.url), Buffer.from((await send("Page.captureScreenshot")).result.data, "base64"))
}
export const check = (ok, what) => { console.log(`${ok ? "ok  " : "FAIL"} ${what}`); if (!ok) process.exitCode = 1 }

export const problems_ = () => problems
export const close = () => ws.close()
export const rows = `[...document.querySelectorAll("main ul li")].filter(l => l.querySelector("[role=checkbox]")).map(l => ({ text: l.innerText, on: l.querySelector("[role=checkbox]").getAttribute("aria-checked") === "true" }))`
/** Long groups start folded. */
export const unfold = () => js(`[...document.querySelectorAll("main button")].filter(b => b.innerText.startsWith("Show all")).forEach(b => b.click())`)
export const row = (all, s) => all.find((r) => r.text.includes(s))
export const dialog = `document.querySelector("[data-slot=alert-dialog-content]")`
await use("")

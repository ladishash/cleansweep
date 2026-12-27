// Presses the Update button of an older version, see e2e/update.ps1.
import { js, until, click, check, sleep, close } from "./cdp.mjs"

await until("program list", `document.querySelectorAll("[data-slot=item]").length > 3`, 30000)
if (process.argv[2] === "click") {
  const button = `[...document.querySelectorAll("button")].find(b => /^Update to /.test(b.innerText.trim()))`
  await until("the button to name the new version", `!!${button}`)
  const name = await js(`${button}.innerText.trim()`)
  check(true, `the button says "${name}"`)
  await js(`${button}.click()`)
  await until("question", `!!document.querySelector("[data-slot=alert-dialog-content]")`); await sleep(400)
  await click("Update", `document.querySelector("[data-slot=alert-dialog-content]")`)
  // From here on the window closes by itself.
  await sleep(500)
} else {
  await click("Check GitHub for a new version").catch(() => click("Update"))
  await until("answer", `document.body.innerText.includes("You have the newest version")`)
  check(true, "the new version works and knows it is the newest")
}
close()
process.exit(process.exitCode ?? 0)

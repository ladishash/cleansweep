"use client"

import * as React from "react"
import { Tabs } from "@base-ui/react/tabs"
import { ChartPieIcon, LayoutGridIcon, SearchIcon } from "lucide-react"

import { CleanSweep } from "@/components/clean-sweep"
import { Finder } from "@/components/finder"
import { Button } from "@/components/ui/button"
import type { App } from "@/lib/api"
import { cn } from "@/lib/utils"

const TABS = [
  { value: "list", name: "Programs", Icon: LayoutGridIcon },
  { value: "map", name: "Disk map", Icon: ChartPieIcon },
]

/** The main window: the programs and the disk map next to each other as tabs. Both stay the way they were left. */
export function MainWindow() {
  const [front, setFront] = React.useState("list")
  // Opening the map reads the drives, so that waits until someone wants to see it.
  const [mapped, setMapped] = React.useState(false)
  const [goto, setGoto] = React.useState({ path: "", n: 0 })
  const [changed, setChanged] = React.useState(0)
  /** Next to the tabs, for the title and buttons of what is in front. */
  const [place, setPlace] = React.useState<HTMLElement | null>(null)

  const [apps, setApps] = React.useState<App[] | null>(null)
  const [find, setFind] = React.useState({ text: "", n: 0 })
  const [finding, setFinding] = React.useState(false)
  React.useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!(e.ctrlKey || e.metaKey) || e.key.toLowerCase() !== "k") return
      e.preventDefault()
      // A question on screen has to be answered first.
      if (!document.querySelector("[data-slot=alert-dialog-content]"))
        setFinding((on) => !on)
    }
    window.addEventListener("keydown", onKey)
    return () => window.removeEventListener("keydown", onKey)
  }, [])

  const show = (tab: string) => {
    if (tab === "map") setMapped(true)
    setFront(tab)
  }
  const locate = (path: string) => {
    setGoto((old) => ({ path, n: old.n + 1 }))
    show("map")
  }
  const side = (tab: string) => ({
    // Tests only look at the side without this mark.
    "data-behind": front === tab ? undefined : "",
    className: cn("min-h-0 flex-1 outline-none", front !== tab && "hidden"),
  })
  return (
    <Tabs.Root
      value={front}
      onValueChange={(v) => show(String(v))}
      className="flex h-svh flex-col select-none"
    >
      {/* The tabs stay in the corner, also when the rest needs two lines. */}
      <div className="flex shrink-0 items-start gap-4 border-b px-6 py-2.5">
        <div ref={setPlace} className="min-h-11 min-w-0 flex-1" />
        <div className="flex h-11 shrink-0 items-center gap-1 border-l pl-3">
          <Button
            variant="ghost"
            size="icon"
            aria-label="Search everything"
            title="Search programs and files (Ctrl+K)"
            onClick={() => setFinding(true)}
          >
            <SearchIcon />
          </Button>
          <Tabs.List
            aria-label="CleanSweep"
            className="flex items-center gap-1"
          >
            {TABS.map(({ value, name, Icon }) => (
              <Tabs.Tab
                key={value}
                value={value}
                className={cn(
                  "flex h-8 items-center gap-1.5 rounded-2xl px-3 text-sm font-semibold outline-none focus-visible:ring-3 focus-visible:ring-ring/50 [&_svg]:size-4",
                  front === value ? "inverse" : "hover:bg-muted"
                )}
              >
                <Icon />
                {name}
              </Tabs.Tab>
            ))}
          </Tabs.List>
        </div>
      </div>
      <Finder
        open={finding}
        onOpenChange={setFinding}
        apps={apps}
        onApp={(app) => {
          setFind((old) => ({ text: app.name, n: old.n + 1 }))
          show("list")
        }}
        onFile={locate}
      />
      <Tabs.Panel value="list" keepMounted tabIndex={-1} {...side("list")}>
        <CleanSweep
          tab={{
            front: front === "list",
            place,
            onLocate: locate,
            onApps: setApps,
            find,
            onRemoved: () => setChanged((n) => n + 1),
          }}
        />
      </Tabs.Panel>
      <Tabs.Panel value="map" keepMounted tabIndex={-1} {...side("map")}>
        {mapped && (
          <CleanSweep
            disk
            tab={{
              front: front === "map",
              place,
              goto,
              changed,
              // The list takes its place, so both can be seen next to each other.
              onOwnWindow: () => show("list"),
            }}
          />
        )}
      </Tabs.Panel>
    </Tabs.Root>
  )
}

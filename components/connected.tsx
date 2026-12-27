"use client"

import { ArrowLeftIcon, FolderIcon, TriangleAlertIcon } from "lucide-react"

import { AppIcon } from "@/components/program-list"
import { Alert, AlertDescription, AlertTitle } from "@/components/ui/alert"
import { Button } from "@/components/ui/button"
import {
  Item,
  ItemActions,
  ItemContent,
  ItemDescription,
  ItemGroup,
  ItemMedia,
  ItemTitle,
} from "@/components/ui/item"
import type { App, Trace } from "@/lib/api"

/** Shows which programs a picked folder belongs to, and lets the user remove those too. */
export function Connected({
  trace,
  onBack,
  back,
  onFolder,
  onMain,
  onProgram,
}: {
  trace: Trace
  onBack: () => void
  back: string
  /** Look for everything that belongs to one folder. */
  onFolder: (folder: App) => void
  /** Look at the bigger folder around this one instead. */
  onMain: (folder: App) => void
  /** Uninstall a program, together with the picked folder when that may go. */
  onProgram: (app: App, folder: App | null) => void
}) {
  const by = (...r: string[]) =>
    trace.links.filter((l) => r.includes(l.relation))
  const groups = [
    { title: "It belongs to", links: by("here", "part", "main", "made") },
    { title: "Programs inside this folder", links: by("inside") },
    { title: "These only open its files", links: by("opens") },
  ].filter((g) => g.links.length)
  // Uninstalling these also gets rid of the folder. The ones inside it are only a part.
  const instead = by("here", "part")
  const several = trace.programs.length > 1

  return (
    <>
      <header className="flex items-start gap-3 page-x pt-6 pb-4">
        <Button
          variant="ghost"
          size="icon"
          aria-label={back}
          title={back}
          onClick={onBack}
        >
          <ArrowLeftIcon />
        </Button>
        <div className="min-w-0 flex-1">
          <h1
            data-screen-title
            tabIndex={-1}
            className="font-heading text-xl font-medium break-all outline-none"
          >
            {trace.path}
          </h1>
          <p className="text-sm text-muted-foreground">
            {!trace.app
              ? "CleanSweep leaves this folder alone."
              : trace.links.length
                ? "Remove only the folder, or its program too."
                : "No installed program is connected to this folder."}
          </p>
        </div>
      </header>
      <main className="flex min-h-0 flex-1 flex-col gap-6 overflow-y-auto page-x pb-6">
        {trace.blocked && (
          <Alert>
            <TriangleAlertIcon />
            <AlertTitle>This folder can&apos;t go on its own</AlertTitle>
            <AlertDescription>
              CleanSweep keeps it because {trace.blocked}.
              {instead.length > 0 &&
                ` Uninstall ${instead.map((l) => l.app.name).join(" or ")} instead.`}
            </AlertDescription>
          </Alert>
        )}
        {trace.programs.length > 0 && (
          <Alert>
            <TriangleAlertIcon />
            <AlertTitle>
              This folder holds {trace.programs.length} programs or games
            </AlertTitle>
            <AlertDescription>
              {trace.programs.slice(0, 8).join(", ")}
              {trace.programs.length > 8 &&
                ` and ${trace.programs.length - 8} more`}
              . To remove just one, go back and pick its own folder.
            </AlertDescription>
          </Alert>
        )}
        {groups.map((g) => (
          <section key={g.title} className="flex flex-col gap-2">
            <h2 className="text-sm font-medium">{g.title}</h2>
            <ItemGroup className="gap-1.5">
              {g.links.map(({ app, why }) => (
                <Item
                  key={app.id}
                  role="listitem"
                  variant="outline"
                  size="sm"
                  className="flex-nowrap"
                >
                  <ItemMedia className="size-8 translate-y-0! self-center!">
                    {app.kind === "folder" ? (
                      <FolderIcon className="size-6 text-muted-foreground" />
                    ) : (
                      <AppIcon id={app.id} />
                    )}
                  </ItemMedia>
                  <ItemContent className="min-w-0">
                    <ItemTitle
                      className="block max-w-full truncate"
                      title={app.name}
                    >
                      {app.name}
                    </ItemTitle>
                    <ItemDescription className="wrap-anywhere">
                      {app.kind === "folder" ? `${why}: ${app.dir}` : why}
                    </ItemDescription>
                  </ItemContent>
                  <ItemActions>
                    {app.kind === "folder" ? (
                      <Button
                        variant="secondary"
                        size="sm"
                        onClick={() => onMain(app)}
                      >
                        Use that folder
                      </Button>
                    ) : (
                      <Button
                        variant="secondary"
                        size="sm"
                        aria-label={`Uninstall ${app.name}`}
                        onClick={() => onProgram(app, trace.app)}
                      >
                        {trace.app ? "Uninstall too" : "Uninstall"}
                      </Button>
                    )}
                  </ItemActions>
                </Item>
              ))}
            </ItemGroup>
          </section>
        ))}
      </main>
      <footer className="flex items-center justify-end gap-2 border-t page-x py-4">
        <Button variant="outline" size="lg" onClick={onBack}>
          Cancel
        </Button>
        {trace.app && (
          <Button size="lg" onClick={() => onFolder(trace.app!)}>
            {several
              ? `Remove this folder and all ${trace.programs.length} programs`
              : "Remove only this folder"}
          </Button>
        )}
      </footer>
    </>
  )
}

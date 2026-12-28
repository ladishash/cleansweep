# Product

<!-- impeccable:product-schema 1 -->

## Platform

web

The app is a Windows desktop window (Tauri with WebView2) around a static Next.js export. It is not a website, and it only runs on Windows 10 and 11, 64-bit.

## Users

Anyone on Windows, including people who find it on GitHub and may not know what a registry entry is. They want a program gone completely, or they want space back on a drive.

## Product Purpose

CleanSweep removes programs together with what they leave behind, and shows what fills the drives. Both jobs matter equally. It works when the user gets rid of exactly what they meant to, and nothing they wanted to keep.

## Positioning

It runs the program's own uninstaller first, then lists the leftovers for the user to choose from. It can also start from a folder and trace it back to the program it belongs to. The disk map and the uninstaller work together, so a folder found on the map can be removed the same careful way.

## Operating Context

- One window (1120 x 780 by default, 720 x 520 at the smallest) with two tabs: Programs and Disk map. Both stay the way they were left. The map can also open in its own window.
- Screens: program list, leftovers, a folder and its connected programs, waiting for an uninstaller, choosing a drive, disk map with a folder tree, file search and chart.
- The app asks for admin rights every time it starts.
- Real lists are long: more than 130 programs on the author's PC, and drives with up to a million files.
- `npm run dev` shows every screen in a browser with made-up data. `#many` in the address gives a 400-program list, `#update` shows the update state.

## Capabilities and Constraints

- Lists programs from Windows, Steam, Epic Games and the Microsoft Store.
- Clues for leftovers, strongest first: the program's own folder and what points to it, a scan from before uninstalling, Windows Installer's list, names. A name found elsewhere on a drive never starts ticked, and a signature can only untick.
- Ctrl+K searches programs and files. Maps catch up from Windows' change log instead of reading the drive again.
- Files go to the Recycle Bin. Registry entries are backed up before they are deleted.
- Saves, personal files and anything with only a similar name start unticked. Old leftovers are guesses, so nothing is ticked there.
- Store apps are removed at once together with their data, so the user is warned first.
- Lists must stay quick when they are long: only the rows that change are drawn again.
- The end-to-end tests in `e2e` find buttons by their visible text or label, and rows by `data-slot="item"`, `data-row` and their roles. These have to keep working.
- Fonts and assets ship with the app. The only thing it uses the internet for is updates.
- The app follows the Windows light or dark setting, so every screen has both (decided 2026-12-28).
- No size strip above the program list. The arrangement of the screens can stay close to what it is (decided 2026-12-28).

## Brand Commitments

- Name: CleanSweep.
- Icon: `src-tauri/icons/icon.svg`.
- Voice: plain words and short sentences that say what happens. No jargon without an explanation.

## Evidence on Hand

- Made-up programs and drives in `lib/mock.ts`. Public pictures only ever use this data, never a real PC.
- Pictures of the version before this redesign in `docs`.
- There are no testimonials, user numbers or press. Don't invent any.

## Product Principles

- Nothing is deleted that the user didn't see and choose.
- Keep a lot on screen: many programs visible at once, with the choice of 1 to 4 columns and compact rows.
- Stay out of the way: short results and waits go in small notes in the corner, not in full-window screens.
- Say it so that someone who has never opened the registry understands it.

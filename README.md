# CleanSweep

A Windows uninstaller that also removes what programs leave behind, and shows you what fills up your drives.

![The list of installed programs in three columns](docs/programs.png)

The programs, games and folders in these pictures are made up.

## Install

You need Windows 10 or 11, 64-bit.

1. Download `CleanSweep.exe` from the [latest release](https://github.com/ladishash/cleansweep/releases/latest).
2. Open it. There's nothing to install.

Windows may show a blue "Windows protected your PC" window, because the file isn't signed. Click More info, then Run
anyway. CleanSweep asks for admin rights every time, since it can't clean `Program Files` or the machine-wide registry
without them.

## Uninstall a program

Pick a program and click Uninstall. CleanSweep first notes what belongs to it, then its own uninstaller runs. When that's done, CleanSweep looks for what it left
behind and shows you the list: folders in AppData and Program Files, registry entries, shortcuts, right-click menu
entries, firewall rules, services and scheduled tasks. You decide what goes.

It also reads Windows' own list of what a program installed, when there is one, and looks for folders with the program's
name on every drive you have opened in Disk map. A folder found only by its name starts unticked, and so does one whose
files were signed by someone else. Empty folders named after the program go too, also in Documents. Old leftovers lists
the empty folders of programs you no longer have.

![Leftovers of a game, with its saves listed separately](docs/leftovers.png)

Don't recognise a program? The folder button next to it opens the folder it's in. Right-click it to see that folder on
the disk map or copy its path. If you already deleted the folder by hand, the list says so and shows where it was.
CleanSweep can then clear the rest, including the dead entry in the list.

Steam games and Microsoft Store apps are in the list too. Windows deletes a Store app's data along with the app, and
you can't get that data back. CleanSweep warns you before you confirm.

To remove several programs, tick their boxes and click Uninstall selected. Their uninstallers open one after another, and
at the end you get one list of what they left behind, sorted by program. A program you skip or cancel is left alone.

The sizes are those of the folders where CleanSweep can tell, because many installers write down a wrong size or none.
Last opened puts the programs you haven't opened for the longest time first. Windows doesn't know this for every program,
so those come last.

Games from the Epic Games Launcher are listed too. CleanSweep opens the launcher, you uninstall the game in its Library,
and the search for leftovers starts when it's gone. I haven't tried this with a real Epic game.

The search box finds "gta" for Grand Theft Auto and puts the best match first. When nothing fits, it shows names that
differ by a letter or two. Ctrl+K searches programs and files together.

## Start from a folder

If you have a folder and don't know what it belongs to, click Remove a folder. CleanSweep looks at the names and file
types in it and tells you which program it came from. You can remove only the folder, or uninstall the program with it.

![A folder and the programs it is connected to](docs/folder.png)

## See what takes up space

Disk map is a tab in the top right corner. Both tabs stay the way you left them, and the button next to Read again opens the map in its own
window next to your programs. It starts on the drive you looked at
last. Unfold folders to see the size and the
number of files and folders in each one. Every block below the list is a file. Click one to find it in the
list, and click a drive on the left to switch to it. The free space is shown under each drive.

![The disk map of a drive](docs/disk-map.png)

The Files tab starts with the biggest files on the drive. Type part of a name to search, or `*.mp4` for one file type.
Clicking a file type on the right shows only its blocks and files. Two lists beside the search leave out small or recent
files. You can type that too: `*.mp4 >1GB older than 1 year`. Right-click a folder to search only in there.

To remove several things at once, tick their boxes, or use Ctrl+click and Shift+click. CleanSweep checks each one the
same way as a single folder. It leaves out folders of installed programs and tells you why. Right-click anything to show
it in File Explorer, copy its path or remove it.

Pictures and videos have a small thumbnail, and a bigger one when you point at them. Double-click a picture, video,
sound file or document to open it.

Drag the edges of the panels and columns to make them bigger or smaller. CleanSweep remembers the sizes, and a
double-click on an edge brings the normal size back.

Sizes show the room a file takes on the disk, as Windows counts it. A file with several names counts once, and a
OneDrive file that's only online takes no space. File size shows the other number.

The first look at a drive with a million files took 6 to 8 seconds on the PC I built this on. After that, the drive opens
right away, and CleanSweep reads it again in the background.

## Find old leftovers

Old leftovers searches for folders and registry entries of programs you removed long ago. It guesses from the names, so
it can be wrong, and nothing is ticked for you. Right-click something you want to keep to hide it from later searches.

## Before you delete something

Read the list before you click Remove selected. CleanSweep can't recognise every file that matters to you.

- Files go to the Recycle Bin. If something is too big for it, Windows asks before deleting it for good.
- Registry entries are saved first, in `%LOCALAPPDATA%\CleanSweep\Backups`. Double-click a `.reg` file there to put
  its entries back.
- Saves, projects and browser profiles are listed separately and start unticked. So does anything that only has a
  similar name.
- CleanSweep refuses to delete Windows folders and the folders of other installed programs.

I tested it with made-up programs that leave traces in 19 places, next to a second program whose entries had to stay. I
haven't tried removing a real Store app.

## Updates

CleanSweep asks GitHub for a new version when it starts, every three hours while it's open, and when you click Update.
A small note shows up when there is one. It checks the download against
GitHub's SHA-256 checksum before it replaces itself. It doesn't use the internet for anything else.

## Build it yourself

You need Node.js, Rust with the MSVC toolchain, and WebView2, which Windows 11 already has.

```powershell
npm install
.\release.ps1
```

| Command                                                             | What it does                                                                    |
| ------------------------------------------------------------------- | ------------------------------------------------------------------------------- |
| `npm run dev`                                                       | Shows the screens in a browser with made-up data                                |
| `npm test`                                                          | Tests how the search understands what you type                                  |
| `cargo test --lib` in `src-tauri`, with `CLEANSWEEP_NO_ADMIN=1` set | Runs the tests against a fake PC in a temp folder                               |
| `e2e\build.ps1`, then `e2e\run.ps1`                                 | Clicks through the real app with a made-up program                              |
| `e2e\admin.ps1`                                                     | Does the same with admin rights, a service, a scheduled task and firewall rules |
| `e2e\update.ps1`, with an older release in `e2e\update-test`        | Presses Update and checks that the new version starts                           |

The Rust code is in `src-tauri\src`. The window is Next.js with shadcn/ui, in `app` and `components`.

To release an update, raise `version` in `src-tauri\Cargo.toml`, `src-tauri\tauri.conf.json` and `package.json`, run
`release.ps1`, and create a GitHub release with a tag like `v1.1.0` and the file `CleanSweep.exe`.

## Credits

The disk map uses code from [rustyfiles](https://github.com/gelenmedya/rustyfiles) by Özer Güzel (MIT, see
[THIRD_PARTY.md](THIRD_PARTY.md)). [Bulk Crap Uninstaller](https://github.com/BCUninstaller/Bulk-Crap-Uninstaller) showed
me which places in Windows are worth searching. I copied no code from it.

CleanSweep is under the [MIT license](LICENSE).

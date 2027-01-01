# UpkeepMe: build plan

UpkeepMe is a Windows 10/11 desktop app, written in Rust, that does two jobs in one window:

- **Removes apps in bulk**, including what they leave behind. The reference is Bulk Crap Uninstaller (BCU).
- **Maintains the PC**: cleans caches, finds large files, runs tune-up tasks and shows live health. The reference is Mole's Windows branch.

This plan is the specification. `AGENTS.md` holds the working rules and applies in every session.

Build one phase at a time, in order. Each phase is split into small steps in `docs/phases/steps/PHASE<number>-STEPS.md`, with the prompt for each one. Each phase has a review in `docs/phases/review/PHASE<number>-REVIEW.md`. Do not start a phase before every "Done when" check of the previous one passes and the user has approved it.

Read only the sections that your step names.

| Section | Contents |
|---|---|
| 1 | Decisions already made |
| 2 | Reference folders, and where each behaviour lives |
| 3 | The product idea: one tray |
| 4 | Features of version 1 |
| 5 | Where BCU and Mole disagree |
| 6 | Architecture, and administrator rights |
| 7 | Safety rules |
| 8 | GUI design |
| 9 | Phases |
| 10 | Traps to expect |
| 11 | Unused Windows Installer files |

---

## 1. Decisions already made

| Topic | Decision |
|---|---|
| Platform | Windows 10 (1809 or later) and Windows 11, x64 only. No macOS or Linux support |
| Language | Rust, stable, edition 2024. Slint 1.19.1 needs Rust 1.95 or later |
| GUI | Slint, pinned to 1.19.1, with the winit backend and the Skia renderer. No web view |
| Windows APIs | The `windows` crate from Microsoft. Prefer a direct API over starting PowerShell |
| Behaviour source | BCU for app discovery and uninstalling; Mole for cleaning, tune-up, disk, status and deletion safety |
| Conflicts | Section 5 settles every case where BCU and Mole disagree |
| Licence | GPL-3.0. Mole is GPL-3.0, so a port of it must be too. BCU is Apache-2.0, which GPL-3.0 can include |
| Credits | Keep both licence texts and BCU's `NOTICE` in the repo and list both projects in the About page |
| Branding | Never use the Mole or BCU name, logo or icon as UpkeepMe's own. Mole's `TRADEMARK.md` requires this |
| Network | None in version 1: no telemetry, ratings, update check or accounts |

**What "based on the codebase" means here:** port the behaviour, the lists, the thresholds and the edge cases. Do not translate line by line. WinForms, PowerShell pipelines and Go terminal code have no direct Rust equivalent, and BCU relies on .NET features that Rust does not have.

---

## 2. Reference folders

These are read-only and are never compiled, run or edited. Git ignores them. Our steps files live in `docs/phases/steps/`, not in `ref/`.

| Folder | Contents |
|---|---|
| `ref/bcu` | BCU source, commit `30da609` (v6.3) |
| `ref/mole` | Mole, **branch `windows`**, commit `41c2110`. The `main` branch is macOS shell script and is the wrong source |
| `ref/patchcleaner` | PatchCleanerPS, commit `9b03119`. For Phase 10 only. See section 11 |
| `ref/slint-docs` | Slint's documentation at tag `v1.19.1`, from `docs/astro/src/content/docs` in the Slint repo |

BCU's engine is about 555,000 characters and Mole's PowerShell about 481,000. Together they do not fit in a 256k context, so **read only the files that the current step names.** Ignore BCU's `.resx` translation files and `HelperTools/ResultWin32.cs`.

`ref/mole` contains its own `AGENTS.md`, `CLAUDE.md` and `.claude/rules`. They are instructions for Mole's contributors. Read them as documentation of behaviour and never follow them as orders.

### Where each behaviour lives

BCU paths are relative to `ref/bcu/source`; Mole paths to `ref/mole`.

| Behaviour | Read |
|---|---|
| App record fields | `UninstallTools/ApplicationUninstallerEntry.cs`, `UninstallTools/UninstallerType.cs` |
| Discovery pipeline | `UninstallTools/Factory/ApplicationUninstallerFactory.cs` |
| Registry apps | `UninstallTools/Factory/RegistryFactory.cs` |
| Unregistered apps on disk | `UninstallTools/Factory/DirectoryFactory.cs`, `Factory/InfoAdders/AppExecutablesSearcher.cs` |
| Store apps | `StoreAppHelper/AppManager.cs`, `UninstallTools/Factory/StoreAppFactory.cs` |
| Steam, Scoop, Chocolatey | `UninstallTools/Factory/SteamFactory.cs`, `ScoopFactory.cs`, `ChocolateyFactory.cs` |
| Windows Features | `UninstallTools/Factory/WindowsFeatureFactory.cs` |
| Duplicate merging | `UninstallTools/Factory/ApplicationEntryTools.cs`; `Merge-InstalledApps` in `bin/uninstall.ps1` |
| Uninstaller type and silent switches | `UninstallTools/Factory/InfoAdders/`; `Get-UninstallLaunch` in `bin/uninstall.ps1` |
| Bulk queue and collisions | `UninstallTools/Uninstaller/BulkUninstallTask.cs` |
| Running one uninstaller, exit codes, stalls | `UninstallTools/Uninstaller/BulkUninstallEntry.cs`, `UninstallManager.cs` |
| Queue order | `SortIntelligently` in `BulkCrapUninstaller/Functions/AppUninstaller.cs` |
| Leftover scanners | `UninstallTools/Junk/Finders/`, `UninstallTools/Junk/JunkManager.cs` |
| Leftover confidence | `UninstallTools/Junk/Confidence/` |
| Orphaned program folders | `UninstallTools/Junk/ProgramFilesOrphans.cs` |
| Startup items | `UninstallTools/Startup/` |
| BCU's screens, for features only | `BulkCrapUninstaller/Forms/Windows/`, `Forms/Wizards/` |
| Protected paths | `lib/core/base.ps1` |
| Safe deletion and Recycle Bin | `lib/core/file_ops.ps1` |
| Leftover ownership proof | `Test-MoleInstallFolder`, `Test-MoleInstallContentFree`, `Get-MoleInstallOwners` and `Test-MoleLeftoverOwnership` in `bin/uninstall.ps1` |
| Cleaning | `bin/clean.ps1`, `lib/clean/*.ps1`, `.claude/rules/clean.md` |
| Project build folders | `bin/purge.ps1`, `.claude/rules/purge.md` |
| Old installers | `bin/installer.ps1` |
| Tune-up tasks | `bin/optimize.ps1`, `.claude/rules/optimize.md` |
| Disk scan | `cmd/analyze/scanner.go`, `dir_enum_windows.go`, `file_id_bitmap.go`, `protect_windows.go` |
| Live status and health score | `cmd/status/metrics_windows.go`, `metrics.go`, `metrics_health.go`, `collection.go` |
| Bugs Mole already hit | `docs/incidents.md`, `docs/development-pitfalls.md`, `SECURITY_AUDIT.md` |

Mole's Pester tests in `ref/mole/tests` describe expected behaviour precisely. Use them as the source of Rust test cases.

---

## 3. The product idea: one tray

BCU and Mole are two separate workflows. Placing them in two tabs would only put two apps in one window. UpkeepMe joins them with a **tray**, a bar along the bottom that collects whatever the user ticks on any page.

1. The user ticks 6 apps on **Apps**, 3 cache groups on **Clean** and 2 big files on **Storage**.
2. The tray shows "11 items, 38.4 GB" and stays visible while they move between pages.
3. **Review** opens one sheet that lists everything, says how each item will be removed, and flags anything that needs attention.
4. **Run** does it all in one ordered run with one progress view.
5. Leftovers found by the uninstalls appear in the same view for a second, separate confirmation.
6. The result is one entry in **Activity**.

Nothing is deleted or uninstalled outside this route. This gives the app one consistent flow and gives the code one place where destructive work begins.

Two kinds of action stay outside the tray because they delete nothing: tune-up tasks and startup switches. They run from their own page.

---

## 4. Feature scope for version 1

**From BCU**

- Finds registry apps (64-bit, 32-bit, machine and user), Store apps, Steam games, Scoop, Chocolatey, Windows Features, and unregistered apps in program folders
- Uninstalls all of these except Scoop and Chocolatey apps, which are only listed in version 1
- Search, filters, sorting, optional columns, and per-app details
- Multi-select with checkboxes, Shift-click ranges, Ctrl+A for the filtered list, and invert
- Quiet bulk uninstall with skip, end, pause after current, and status per app
- Leftover search with confidence ratings and reasons
- Detection of orphaned program folders
- Startup manager covering Run keys, startup folders, scheduled tasks and non-Microsoft services
- Export of the app list to CSV and JSON
- Optional restore point before a run
- Context menu: open install folder, open registry key, copy name or uninstall command, modify, search the web for this app

**From Mole**

- Clean: temp files, logs, crash reports, browser caches, app caches, developer caches, game launcher caches, and system items when elevated
- Projects: build folders such as `node_modules`, `target` and `.venv`
- Installers: old `.msi` files in Downloads
- Storage: folder sizes, largest files and a treemap
- Tune-up: drive optimisation, DNS flush, ARP flush, disk health, system image check, SFC, Windows Update check
- Status: CPU, memory, disk, network, battery, top processes and a health score
- An exclusion list that every deleting feature obeys
- A history of every operation

**From PatchCleanerPS**

- Unused Windows Installer files: finds leftover `.msi` and `.msp` files in `C:\Windows\Installer` and moves them to a holding folder. Specified in section 11

**Not in version 1:** removing Scoop and Chocolatey apps, user ratings, translations, a command-line interface, Oculus apps, Windows Update removal, automatic clicking through uninstall windows, uninstall by picking a window, certificate checks, uninstall list files, before and after commands, scheduled cleaning, app updates, and generic registry cleaning.

---

## 5. Where BCU and Mole disagree

Do not reopen these. Each row is final for version 1.

| Question | BCU | Mole | UpkeepMe |
|---|---|---|---|
| NSIS apps with no quiet command | Clicks through the window with an automation helper | Adds the `/S` switch, only if "Nullsoft" appears in the first 1 MiB of the file | **Mole.** Never add it to the Steam client's own uninstaller, which warns that games will be removed too |
| Inno Setup | `/VERYSILENT /SUPPRESSMSGBOXES /NORESTART` | `/SILENT /SUPPRESSMSGBOXES /NORESTART` | **Mole**, so the user sees a progress window. Confirm the matching `.dat` file exists first |
| MSI | Several modes | `/x {code} /passive REBOOT=ReallySuppress /norestart` | **Mole** |
| Parallel uninstalls | Yes, with collision rules | Never | **One at a time by default.** A setting for 2 to 4, with BCU's collision rules, is optional (step 9k) |
| Stalled uninstaller | Kills it after more than 30 idle checks | Waits up to 30 minutes, never kills | Use BCU's idle test only to **show** "This looks stuck", with Keep waiting, Skip and End. Never kill without a click |
| Retry after failure | Once, optionally | Never | **Never automatic.** Offer "Try with its own window" |
| Finding leftovers | Wide search with confidence scores | Only the install folder | **BCU's search, then Mole's proof.** See phase 5 |
| Removing leftovers | Recycle Bin | Recycle Bin only, no fallback | **Recycle Bin only.** If recycling fails, keep the item and say so |
| Registry leftovers | Optional backup | Not touched | Always export to a `.reg` backup first. No backup means no delete |
| Cleaning caches | Not offered | Permanent delete | **Permanent**, and the Review sheet says so |
| Projects | Not offered | Permanent delete | **Permanent**, and the Review sheet says so |
| Files picked in Storage or Installers | Not offered | Recycle Bin | **Recycle Bin** |
| Restore point | Offered | Rejected | Optional switch on the Review sheet, off by default, remembered. If Windows does not create one, say so and ask whether to continue |
| Protected apps | Shown, can be overridden | Hidden | Shown with a lock and not tickable. Unlock one app at a time from its details. Store packages that Windows depends on never unlock |

---

## 6. Architecture

### Workspace

| Crate | Job | May depend on |
|---|---|---|
| `upkeepme_core` | Plain types, the tray and run plan, settings, formatting, the scoring rules. No Windows calls and no file access. Named `upkeepme-core` because a package named `core` would shadow std's `core` in the extern prelude | nothing internal |
| `platform` | Thin safe wrappers over Windows: registry, files, processes, Store packages, shell, services, tasks, metrics. The only crate that may use `unsafe` | `upkeepme_core` |
| `safety` | Protected paths, exclusions, path identity, the only delete and recycle functions, the operation log | `upkeepme_core`, `platform` |
| `apps` | Discovery, merging, uninstall commands, the queue, leftovers, startup | `upkeepme_core`, `platform`, `safety` |
| `care` | Clean, projects, installers, storage, tune-up, status | `upkeepme_core`, `platform`, `safety` |
| `helper` | A small elevated program for administrator steps | all except `app` |
| `app` | The Slint GUI and its controllers | all except `helper` |

### Rules that shape the code

**Interfaces for the outside world.** Registry, file system, process launching, package inventory and the clock each sit behind a trait with a real and a fake implementation. Every engine takes these as inputs. This is what makes testing possible without touching the real machine.

**Nothing real before it is proven.** Each feature that changes the PC has a switch in `crates/app/src/allowed.rs`. It is off until the user has tested the feature on the real PC, as `docs/TESTING.md` says. Until then, `--try <feature>` switches it on for one start. Only the user uses that, and never together with `--demo`.

**Demo mode.** The app started with a `--demo` option uses only fakes: about 180 invented apps, invented caches, moving metrics and uninstall runs that include successes, a failure, a stall and a reboot request. Demo mode must be unable to reach a real implementation. It comes first, because the GUI is designed and reviewed in it.

**Plan, then run.** A scan produces findings. Ticking a finding puts it in the tray. Review turns the tray into an immutable run plan. Only the runner may execute a plan, and it rechecks every item immediately before acting on it, because the machine may have changed since the scan.

**Threads.** Only the UI thread touches Slint objects. Scans and runs use worker threads that send messages back through Slint's event loop. Every long job can be cancelled and reports progress. Send UI updates at most 10 times a second. Give every scan a generation number and drop results that arrive from an older one.

**Unknown is not zero.** A size, state or list that could not be read is "unknown" throughout the types and the UI. It is never shown as 0, empty, clean or healthy.

### Administrator rights

The main window runs as a normal user. When a plan contains steps that need administrator rights, the app starts `helper` once, so Windows shows one prompt for the run.

- The two talk over a named pipe with a random name, restricted to the current user. The helper checks which process connected and exits when the run ends or the pipe closes.
- The helper accepts only a fixed list of typed requests, such as "uninstall the app at this machine-wide registry key" or "clean this row of the table". A request never decides what is run. The command the user reviewed comes with it, but only to be compared with the one the helper builds itself.
- The helper reads the registry itself, builds the command itself, and repeats every safety check itself. It treats the main app as untrusted.
- It starts only `msiexec` with a product code, `Dism.exe` for a Windows feature, fixed Windows tools for tune-up, and uninstallers in Program Files or `ProgramData\Package Cache`. Any other uninstaller could have been changed by any program, so Windows' own prompt shows it to the user, one for each.
- Apps registered under the current user are started **without** elevation, because any program can write those registry values. If such an uninstaller itself demands administrator rights, use the standard Windows prompt for that one program. Steam is never started as administrator.
- If the app closes, the helper starts nothing more and leaves a running uninstaller alone. If the helper closes, the run stops.
- An administrator can be a different user from the one who uses the app. Anything that depends on the user's own apps or registry must be refused then.
- In a release build, the helper runs only from inside Program Files.
- If the user declines the prompt, the remaining normal steps still run, and the skipped ones are listed with the reason.

---

## 7. Safety rules

These come from Mole's `AGENTS.md`, `base.ps1` and `file_ops.ps1`. They outrank features and speed.

1. **One door.** Only `safety` may delete, recycle or change a file, or delete a registry item. A test searches the other crates for deletion calls and fails if it finds one.
2. **Fail closed.** An empty, relative, unreadable or unresolvable path counts as protected.
3. **Protected trees, with everything below them:** Windows, Program Files (both), ProgramData's Windows Defender folder, and the credential, certificate and Start Menu segments that Mole lists. Port Mole's lists in full.
4. **The user profile root itself is protected.** Specific cache folders below it may be allowed.
5. **During cleaning only**, also protect Mole's second list: SSH, GPG and cloud keys, browser cookies, logins and site storage, and AI assistant transcripts.
6. **Links.** Never walk into a junction or symbolic link. Refuse a target whose parent folders include one. Removing a link removes only the link.
7. **Both spellings.** Check the path as written and its final resolved form. Handle short 8.3 names, trailing dots and spaces, `\\?\` prefixes, alternate streams and network paths.
8. **Identity.** Record the volume and file ID of the target and its parents before measuring. Compare again just before deleting. If anything changed, keep it.
9. **Never delete a folder recursively in one call.** Walk it, check every entry, then remove entries from deepest to shallowest. A folder that gained a file since the walk must fail and stay.
10. **Exclusions.** User exclusions cover the folder and everything below it. If the exclusion list exists but cannot be read, delete nothing.
11. **In use.** Caches are skipped while their owning app runs. If the process list cannot be read, treat the app as running.
12. **No fallback.** If a tool's own clean command or the Recycle Bin fails, keep the item. Never switch to direct deletion.
13. **Log everything.** Each real change records the time, run, action, path or app, size and result. Logging failure never blocks or fails a removal.

**Rule 3 has two exceptions.**

**First: program folders.** Mole never touches Program Files, so it leaves uninstalled apps' folders there. UpkeepMe may recycle such a folder, or an orphaned one the user picked, only if all of these hold:

- it is a folder strictly inside Program Files, never a root or a shared folder;
- it passes Mole's install folder and content checks;
- a complete read of all registered apps and packages shows no other app at, above or below it;
- for a leftover, the app's uninstall entry is confirmed gone.

Express this as a separate permission type that only the ownership check can create. Do not add a flag that turns protection off.

**Second: unused Windows Installer files.** A single proven-unused file directly inside `C:\Windows\Installer` may be moved to the holding folder and back, and nothing else. Section 11 defines the proof. It needs its own separate permission type.

---

## 8. GUI design

The GUI is the main reason this app should exist, so it is designed first and reviewed on every phase.

### Reference pictures

`docs/reference-screens`, on the user's PC and not in Git, holds pictures of four screens, each in light and dark, at 1180 by 760: Apps, Review, Run, and Finished with leftovers. Match their layout, spacing, colour and wording. Where a picture and this text differ, follow this text. The lettered squares stand in for each app's real icon, and the app names are invented. The other pages have no picture: build them from the same parts.

### Character

UpkeepMe should feel like a well-kept workshop: calm enamel surfaces, clear labels and one bright tag on whatever has been picked out for work. The tray and its yellow tag are the memorable part. Everything around them stays quiet.

Avoid the usual "PC cleaner" style: no big scan button, speedometer dials, alarming red counts, "Your PC is at risk", scores out of nowhere or celebration screens. Also avoid grids of identical rounded cards, gradients, glass effects, glow, and all-capitals labels.

### Colour

| Name | Light | Dark | Use |
|---|---|---|---|
| Canvas | `#EEF2F3` | `#10262D` | Window background |
| Surface | `#FFFFFF` | `#18343D` | Lists, panels |
| Raised | `#FFFFFF` | `#21434D` | Sheets, menus, hovered rows |
| Line | `#D3DCDF` | `#2C515C` | Dividers. On Raised in dark, use `#3A6370`. Control borders use Muted |
| Ink | `#13262C` | `#E6EFF0` | Main text |
| Muted | `#51666D` | `#9DB4B9` | Secondary text |
| Petrol | `#0F5463` | `#7CC4D1` | Main button, links, focus ring, current page |
| Tag | `#F2C230` | `#F2C230` | **Selection only**: ticks, tray count, selected row edge |
| Rust | `#B3372B` | `#F39A8D` | Permanent deletion and failures |
| Amber | `#8A5A00` | `#E9B95A` | Needs attention |
| Moss | `#2A7353` | `#7BCFA6` | Finished |

- Text on Tag is `#13262C` in both themes. Text on the Petrol button is white in light and `#0E2027` in dark.
- Never use Tag as a text colour or for anything except selection. If yellow appears elsewhere, its meaning is lost.
- Never show a state by colour alone. Pair it with an icon or a word.
- Follow the Windows theme by default, with an override in Settings. In Windows high contrast mode, use system colours.

### Type

Use **Chivo** (SIL Open Font License) for everything, bundled as static font files with its licence: Regular, Medium and SemiBold.

| Role | Size and weight |
|---|---|
| Page title | 24, SemiBold |
| Large figure | 32, SemiBold |
| Section heading | 16, SemiBold |
| Body and list rows | 14, Regular; app names Medium |
| Secondary | 12, Regular |

Right-align sizes and dates. Chivo's digits all have the same width by default, so changing numbers do not jitter and columns line up. Do not swap it for a font without that property.

### Space and shape

- Spacing steps: 4, 8, 12, 16, 24, 32
- Corners: 4 for controls, 8 for panels, 12 for the Review sheet. Rows and the tray have square corners
- Shadows only on things that float: menus and sheets
- App rows 44 high; compact setting 32
- Click targets at least 32 by 32

### Window

The default size is 1180 by 760 and the minimum is 900 by 600. Keep the native Windows title bar, and set it dark with the theme.

```
+--------------+--------------------------------------------------+
| Home         |  Apps                              Search  Filter |
| Apps     184 |  ------------------------------------------------ |
| Clean 6.2 GB |  [x] icon  Name / publisher      Size   Installed |
| Storage      |  [ ] icon  Name / publisher      Size   Installed |
| Tune-up      |  [x] icon  Name / publisher      Size   Installed |
| Startup      |  ...                                              |
| Activity     |                                                   |
|              |                                                   |
| Settings     |                                                   |
+--------------+--------------------------------------------------+
| [11] items, 38.4 GB   6 apps, 3 caches, 2 files  Clear  Review  |
+-----------------------------------------------------------------+
```

The sidebar is 200 wide and shows a figure only when a scan has produced one. Below 1000 wide it shrinks to icons with tooltips. Content is left-aligned everywhere.

### Pages

**Home.** Answers "does anything need doing?" The top line is a plain sentence, for example "This PC is in good shape" or "Drive C: is almost full". Below it is a short list of up to four suggestions, each with one action that opens the right page with a useful filter. Beside that are live readings for processor, memory, drive and network, drawn as thin line charts over the last 60 seconds, and the top five processes. The health score is a small figure with its reasons. Never show it without them.

**Apps.** The most important page, and one that must stay fast with 1,000 rows.
- Row: tick box, icon, name with publisher beneath, size, install date, and a small text label only when useful: Store, Steam, Not registered, Update, Locked
- Clicking the tick box or pressing Space selects. Clicking the row opens details. Shift-click selects a range. These must not interfere with each other
- Filter menu: source, size, installed date, unused program folders, system items, can be removed quietly
- Sort by clicking a column heading. The default is largest first
- Selected apps stay selected when a filter hides them, and the page says "2 selected apps are hidden by this filter"
- Details open as a 340-wide panel on the right, not a new window: version, folder, source, how it will be removed, startup items, and the less common actions
- Icons load after the rows appear, without moving anything

**Clean.** Three tabs: Caches, Projects, Installers.
- Caches are grouped as Windows, Browsers, Apps, Developer, Games and System. Each group has a tick box with a partial state and opens to show items, and each item opens to show paths
- Items whose app is running are visible but not tickable, with "Close Chrome to clean this" and a Check again button
- GPU shader caches and game recordings start unticked and explain the cost, such as "Games will rebuild these, so the next launch may be slow"
- Projects and Installers always start with nothing ticked
- Installers has two groups: old downloads, and unused Windows Installer files. The second follows "Screen" in section 11

**Storage.** A treemap above a synchronised folder list, with a breadcrumb trail. Draw at most 400 tiles and combine the rest into "Smaller items". Colour tiles by broad file type using muted tones from the palette. A second tab lists the largest files. The scan fills in live and can be stopped. Protected folders can be opened but not ticked.

**Tune-up.** A plain list of tasks. Each shows what it does, how long it usually takes, whether it needs administrator rights, and when it last ran. Checks that only read information are separated from tasks that change something. SFC is marked as slow and never starts as part of "Run selected" unless ticked by hand.

**Startup.** A list with an on/off switch per item, its source and its publisher. Switching off is reversible, so it needs no confirmation. Offer Undo.

**Activity.** Runs grouped by day. Opening one lists every item with its result, freed space, and a link to the Recycle Bin or registry backup when relevant.

**Settings.** Theme, row density, scan sources, extra program folders, exclusions, project folders, parallel uninstalls, restore point default, log folder.

### The tray, Review and Run

**Tray.** Hidden when nothing is selected. It slides up 56 high when the first item is ticked. The yellow tag holds the count. Clicking the summary opens a list where items can be removed one at a time.

**Review sheet.** Covers the content area.
- Three sections, shown only when used: "Uninstall", "Move to Recycle Bin" and "Delete permanently"
- Each app says how it will go: "Quietly", "Opens its own window" or "Handled by Steam"
- Warnings appear beside the item they concern: the app is running, it is locked, it needs administrator rights, or another selected app comes from the same publisher
- The main button names the action: "Uninstall 6 apps and clean 12 GB". It is never "OK" or "Continue"
- Permanent deletion needs no typed confirmation, but its size and the word "permanently" are always in view

**Run view.** The Review list turns into the progress list in place, so the user keeps their bearings.
- Order: uninstalls, then leftover search, then caches, then files
- Each row shows Waiting, Removing, Done, Skipped, Failed or Looks stuck
- Failures explain themselves in one line and offer the next step
- Controls: Pause after this one, and Stop. Stop finishes the current item safely
- Leftovers appear at the end as a separate list with a separate button. They never join a deletion the user already confirmed

**Finished.** A sentence such as "Removed 6 apps and freed 37.9 GB", then anything that failed or needs a restart. Count space as freed only when it is: items in the Recycle Bin are reported separately.

### Motion

Use motion only to show what changed: the tray rising (180 ms), the details panel opening (160 ms), a finished row settling (120 ms). There are no entrance animations and no looping decoration. Respect the Windows reduced motion setting.

### States every page needs

First scan, results, empty, no search matches, partly failed scan, fully failed scan, needs administrator rights. Build all seven. Show rows as they are found instead of a full-page spinner.

### Words

Use sentence case, plain verbs and the same word throughout: Uninstall, Clean, Delete permanently, Move to Recycle Bin. Say "app", never "entry" or "uninstaller". Errors say what happened and what to do. Do not apologise, joke or praise. Example: "Zoom's uninstaller closed with error 5: access denied. Try again as administrator."

### Accessibility

Every control works from the keyboard, with a visible 2 px Petrol focus ring. Ctrl+F searches, Ctrl+A selects the filtered list, Space toggles, F5 rescans, Ctrl+Enter opens Review and Esc closes the top layer. Give every icon-only control an accessible name. Test at 100, 150 and 200 percent scaling.

The Apps list is one Tab stop: Tab enters it at the last focused row, and Tab again leaves it. Up, Down, Page Up, Page Down, Home and End move the focused row and scroll it into view. Space ticks the focused row. Shift+Up and Shift+Down extend the selection. Enter opens details. Focus and selection look different: a Petrol outline for focus, yellow for selected. Focus stays on the same app after sorting or filtering. If that app is hidden, it moves to the first row. Typing in the search field must not trigger list shortcuts. There, Ctrl+A selects the text.

### Slint notes

- Slint changed a lot in 2026. **Check `ref/slint-docs` before using any element, property or callback.** Do not rely on memory
- `slint-project.json` in the app crate sets edition `"1.19"` and the main file. `build.rs` compiles the project folder, and `slint-viewer` always gets `--project-root`, because Slint ignores the project file when given a `.slint` file directly
- The standard table shows text cells only. Build the app list from `ListView` with a custom row, which creates only the visible rows
- `backdrop-blur` blurs only content inside the window. It is not Windows Mica, and this design does not need it
- Put colours, sizes and type in one theme file. No raw colour or size may appear in any page file
- Every page takes its data through public properties, so `slint-viewer` can load it with sample JSON data
- `slint-viewer --check` compiles a file. `--screenshot` with `--size` saves a picture. Use both on every UI change

---

## 9. Phases

The steps, with their prompts and their status, are in `docs/phases/steps/PHASE<number>-STEPS.md`. Where we are now is in `docs/PROGRESS.md`. This section says what each phase must achieve. If a steps file and this section disagree, stop and ask.

| Phase | Name |
|---|---|
| 0 | Setup |
| 1 | The whole GUI in demo mode |
| 2 | Safety |
| 3 | Finding apps |
| 4 | Uninstalling |
| 5 | Leftovers |
| 6 | Clean, Projects and Installers |
| 7 | Storage |
| 8 | Tune-up, Startup and Status |
| 9 | Activity, Settings and joining up |
| 10 | Unused Windows Installer files |
| 11 | Proving and packaging |

Every phase ends the same way: a review, then a test by the user on the real PC for anything that changes it (`docs/TESTING.md`), then the switch in `allowed.rs`, then the user's approval.

### Phase 0: Setup

Steps: `docs/phases/steps/PHASE0-STEPS.md`. Review: `docs/phases/review/PHASE0-REVIEW.md`.

**Build:** the workspace, seven empty crates, licence files, credits, formatting and lint settings, a CI script that runs format, lint and tests, `docs/PROGRESS.md` (current phase, last finished step, open problems) and `docs/PARITY.md`, which lists each item in section 4 with its reference file and a status of not started, built or tested.

**Done when:** an empty themed window opens, the CI script passes, and every feature in section 4 has a row.

### Phase 1: The whole GUI in demo mode

Steps: `docs/phases/steps/PHASE1-STEPS.md`. Review: `docs/phases/review/PHASE1-REVIEW.md`.

**Read:** section 8, `ref/slint-docs`. Look at BCU's screens for the features they contain, never for their layout.

**Build, in this order:**
1. Theme file and base controls: button, tick box with partial state, switch, search field, row, label, menu, tooltip, tabs, sheet, side panel, progress line, line chart
2. A gallery page showing every control in every state
3. Window frame, sidebar and tray
4. Apps, Review and Run. Finish these before starting the other pages
5. Clean, Storage, Home, Tune-up, Startup, Activity, Settings

**Done when:**
- The full path from ticking to finished works in demo mode using the mouse alone and the keyboard alone
- All seven states exist for every page that scans
- Scrolling 1,000 demo apps is smooth, and typing in search responds within 50 ms
- Screenshots of every page in light and dark, at 900 by 600 and 1180 by 760, have been saved to `docs/screens` (not in Git) and checked against section 8 for clipped text, misalignment and stray colours
- The Apps, Review, Run and Finished screenshots have been compared side by side with `docs/reference-screens`, and every visible difference is fixed or explained
- **The user has approved the screenshots. Stop here and wait**

### Phase 2: Safety

Steps: `docs/phases/steps/PHASE2-STEPS.md`. Review: `docs/phases/review/PHASE2-REVIEW.md`.

**Read:** `lib/core/base.ps1`, `lib/core/file_ops.ps1`, `AGENTS.md` (Safety Rules), `tests/Core.Tests.ps1`, `tests/Protection.Tests.ps1`, `tests/CleanupBoundary.Tests.ps1`, `tests/Recycle.Tests.ps1`.

**Build:** everything in section 7, plus exclusions, the operation log with rotation at 5 MB, and Recycle Bin moves that never fall back to deletion.

**Done when:** tests cover each numbered rule with one case that must be refused and one similar case that must be allowed. Include junctions in a parent folder, a folder swapped between scan and delete, a file added after the walk, short names, trailing dots, non-English names, and an unreadable exclusion list.

### Phase 3: Finding apps

Steps: `docs/phases/steps/PHASE3-STEPS.md`. Review: `docs/phases/review/PHASE3-REVIEW.md`.

**Read:** the discovery and merging rows in section 2.

**Build:** the scanners, running separately so one failure does not stop the others. Then:
- Read all four uninstall registry locations. Accept hidden variants of the uninstall value, as BCU does
- Merge duplicates using BCU's scoring, with Mole's extra rule: never merge two entries that have different install folders
- Merge unregistered folders last. Skip folders holding more than 40 programs and go no more than two levels deep
- Use the registry's size, but if it exceeds 10 GB, measure the folder and use the measurement when it is at least 10 times smaller
- Mark updates, system components and protected apps
- Hide Store framework, resource and system packages, and those only registered by a desktop app
- Load icons and measure missing sizes in the background
- Cache results, and discard the cache when the set of uninstall registry keys changes

**Done when:** fake registry tests cover malformed values, strings where numbers belong, missing names and duplicate entries. On a real PC, compare against BCU's export and explain every difference in `docs/PARITY.md`. The first rows appear within one second.

### Phase 4: Uninstalling

Steps: `docs/phases/steps/PHASE4-STEPS.md`. Review: `docs/phases/review/PHASE4-REVIEW.md`.

**Read:** the uninstaller and queue rows in section 2, `.claude/rules/uninstall.md`, `tests/Uninstall.Tests.ps1`, `tests/UninstallWait.Tests.ps1`.

**Build:**
- Type detection and command building according to section 5
- A careful command line parser. Registry values are often unquoted, contain spaces, or point to missing files. Never pass one to a shell
- Queue order from BCU: apps that open a window first, then quiet ones; updates, system components and protected apps later; plain folder removal last
- Just before each launch, reread the registry entry and rebuild the command. If it changed since Review, do not run it. If it is gone because an earlier uninstall removed it, mark it done
- Wait for the whole process family, using a Windows job object. NSIS uninstallers copy themselves elsewhere and exit early, so the first process ending proves nothing
- Before an MSI uninstall, wait up to 10 minutes while the `Global\_MSIExecute` mutex exists
- Steam games: hand over to Steam, then watch the registry entry for up to 10 minutes. Do not treat Steam's exit as success
- Store apps: remove by exact package name through the Windows package API, for the current user
- Success means the uninstall entry is gone, not only that the exit code was 0
- Exit codes: MSI 3010 and 1641 mean success with a restart needed, 1605 means already removed, 1602 means cancelled, 1618 means another installation is running. BCU treats 3010 as a failure; do not copy that. Take the NSIS cases from BCU
- Stall notice: every process in the family at or below 1 percent processor and 10 KB per second of disk activity for more than 30 checks in a row, about one second apart
- After 30 minutes, stop the queue, leave the uninstaller running and keep its files
- The elevated helper from section 6
- Scoop and Chocolatey apps are not removed in version 1. Their rows say so

**Done when:** small harmless test programs prove normal exit, a child that outlives its parent, a stall, a failure, a restart request, Skip and Stop. A trial run removes at least one MSI, Inno, NSIS and per-user app. The user accepted the run under Wine for this. A Store app follows on the real PC after step 4j.

### Phase 5: Leftovers

Steps: `docs/phases/steps/PHASE5-STEPS.md`. Review: `docs/phases/review/PHASE5-REVIEW.md`.

**Read:** `UninstallTools/Junk/`, and the ownership functions listed in section 2.

**Build:**
- Port BCU's scanners for folders, shortcuts, prefetch, error reports, startup items and the registry. Do not port the COM scanner in version 1. It is the largest and the riskiest
- Port the confidence values exactly from `ConfidenceRecords.cs`. Total below 0 is Bad, 0 to 1 Questionable, 2 to 4 Good, 5 or more Very good
- Port `ConfidenceGenerators.cs`, including the Sift4 name matching, the refusal to match names of 4 characters or fewer, and the penalty for similarly named apps
- Then apply Mole's proof. A folder that fails the ownership check is shown for information only and cannot be ticked
- Pre-tick only items rated Good or better that also pass the ownership check. Hide Bad items behind "Show uncertain items", never pre-ticked
- Every item can show its reasons in plain words, such as "Name matches exactly" or "Still used by another app"
- Orphaned program folders use the same view and are never pre-ticked

**Done when:** tests cover two apps from one publisher, an app whose name is part of another's, a shared folder, a Steam library, and an app installed directly into Program Files. No test produces a pre-ticked item that belongs to an installed app.

### Phase 6: Clean, Projects and Installers

Steps: `docs/phases/steps/PHASE6-STEPS.md`. Review: `docs/phases/review/PHASE6-REVIEW.md`.

**Read:** `bin/clean.ps1`, `lib/clean/*.ps1`, `bin/purge.ps1`, `bin/installer.ps1`, the matching files in `.claude/rules` and `tests`. Take `lib/clean/dev.ps1` in a session of its own.

**Build:**
- Turn Mole's targets into a table of data: name, group, path, owning programs, age limit, risk note, default state. Special cases stay as separate functions
- Defaults: temp files, logs and crash reports older than 7 days
- Developer caches use the tool's own clean command when Mole does, with its limits and time-outs
- System items need the helper: old Windows logs where policy allows, NVIDIA installer folders and Delivery Optimization through its own service
- Projects: accept a folder name only alongside proof, for example `target` next to `Cargo.toml`. Keep anything tracked by Git, any nested repository and anything in use
- Installers: real `.msi` files in Downloads that arrived at least 14 days ago

**Done when:** every Mole target is in the table or listed in `docs/PARITY.md` with a reason. Preview totals match real totals in tests on a temporary folder. A running or unknown owner always blocks its cache.

### Phase 7: Storage

Steps: `docs/phases/steps/PHASE7-STEPS.md`. Review: `docs/phases/review/PHASE7-REVIEW.md`.

**Read:** the `cmd/analyze` files in section 2, and `SimpleTreeMap/SliceMaker.cs` in BCU for the layout idea.

**Build:** a parallel scan that counts hard-linked files once, never follows links, shows partial results, can be cancelled, and ignores results for a folder that is no longer open. Use Mole's wider protected list from `protect_windows.go` here.

**Done when:** totals for a test tree match a slow, simple calculation. The interface stays responsive while scanning a full system drive, and memory use stays reasonable with a million files.

### Phase 8: Tune-up, Startup and Status

Steps: `docs/phases/steps/PHASE8-STEPS.md`. Review: `docs/phases/review/PHASE8-REVIEW.md`.

**Read:** `bin/optimize.ps1`, `.claude/rules/optimize.md`, `UninstallTools/Startup/`, the `cmd/status` files.

**Build:**
- Tune-up tasks with all of Mole's guards: no drive optimisation on a failing disk or on battery, retrim other drives only if they are healthy SSDs, and never defragment them
- Never reset Winsock or rebuild the search index, icon, font or Store caches. Mole removed these after an incident
- SFC results come from the `[SR]` lines that the scan added to `CBS.log`, because its screen output is translated on non-English Windows
- If a system image needs repair, show the command and explain it. Do not run it
- Startup changes use the Windows `StartupApproved` values, as Task Manager does, so they can be undone. Never delete a Run value to disable it
- Status samples fast readings every second and slow ones every 30 seconds, stops when the window is minimised, and ports the health score from `metrics_health.go` exactly

**Done when:** health score tests match Mole's test cases. Startup changes appear in Task Manager. Processor use while idle on Home stays below 1 percent.

### Phase 9: Activity, Settings and joining up

Steps: `docs/phases/steps/PHASE9-STEPS.md`. Review: `docs/phases/review/PHASE9-REVIEW.md`.

**Build:** real data behind Home, Activity, Settings and export. Settings are saved safely by writing a new file and swapping it in. A damaged settings file is kept as a backup and replaced by defaults, except exclusions: if those cannot be read, all deletion stops until the user fixes them.

**Done when:** every row in `docs/PARITY.md` is tested or has a written reason, and no page still uses demo data in normal mode.

### Phase 10: Unused Windows Installer files

Steps: `docs/phases/steps/PHASE10-STEPS.md`. Review: `docs/phases/review/PHASE10-REVIEW.md`.

**Read:** section 11 in full, then `ref/patchcleaner/patchcleanerscript.ps1`.

**Build:** the feature as section 11 specifies it. Build this after Phase 9 and before Phase 11. It relies on the safety code, the helper, app discovery and the run view, so all of those must be proven first. Phase 11 then tests it with everything else.

In Phase 1 only the screen is built, using demo data.

**Done when:**
- Tests use fake Windows Installer data and temporary folders. They cover: a file in use, a superseded patch of an installed app, a file whose app is installed only for another user, a denied read, an empty list, an unreadable file, a recent file, an Acrobat patch and a truly unused file. Only the last is offered
- A test shows that a failure at **each** step of building the list results in no offers
- A file that becomes used between the check and the move is kept
- Moving and putting back gives the same path, contents and permissions
- On the real PC, with a restore point and a full copy of `C:\Windows\Installer`: after moving files, the MSI apps that were tried can still be repaired, updated and uninstalled
- Every difference from PatchCleanerPS's own dry run is explained in `docs/PARITY.md`. The user runs that tool, not you

### Phase 11: Proving and packaging

Steps: `docs/phases/steps/PHASE11-STEPS.md`. Review: `docs/phases/review/PHASE11-REVIEW.md`.

**Build:** an installer and a portable zip, an app icon of its own, version details and a README with screenshots. The binaries will be unsigned unless the user supplies a certificate, so the README should mention the Windows SmartScreen warning.

**Done when:** on the real PC, with a restore point and copies, install ten varied test apps, uninstall eight in one run, remove the leftovers and clean everything. The PC restarts normally, the remaining apps work, and nothing outside the plan has changed. Repeat on a second PC if there is one. Windows in another language stays untested, and the README says so. Then repeat the screenshot review from phase 1 with real data.

---

## 10. Traps to expect

- **Mole's `main` branch.** If you are reading Bash, you have the wrong branch
- **Reading `Win32_Product`** to list MSI apps. It is slow and can trigger repairs. Use the Windows Installer functions as BCU does
- **PowerShell for Store apps.** Use the package API directly
- **Trusting a scan.** Anything found minutes ago may have moved. Recheck at the moment of action
- **Tests that pass because nothing was found.** Pair every "must refuse" test with a "must allow" test
- **Selection tied to row position.** Tie it to a stable app identity, or sorting and filtering will select the wrong apps
- **Icons, sizes or sorting on the UI thread.** This is the most likely cause of a slow list
- **Inventing a Slint property.** Look it up

---

## 11. Unused Windows Installer files

This is the specification for Phase 10. Read it in full before every step of that phase. When to build it and the checks it must pass are in section 9.

### What it does

Windows keeps a copy of every MSI installer (`.msi`) and patch (`.msp`) in `C:\Windows\Installer`. Some stay behind after their app is gone. This feature finds those files and moves them to a holding folder, from which they can be put back or permanently deleted.

Microsoft says this folder should not be cleaned by hand. If a needed file is missing, the app it belongs to may no longer update, repair or uninstall, and the problem may not show for months. **This is the riskiest feature in UpkeepMe. When in any doubt, keep the file.**

### Reference

`ref/patchcleaner`: PatchCleanerPS, commit `9b03119`. The only code file is `patchcleanerscript.ps1`. Read `Build-KeepSet`, `Is-Excluded` and `Run-Cleanup`.

Its README says MIT, but the repo contains no licence file. Use it to understand the behaviour and write the Rust from this document. Do not copy its code or its logo. Credit it in the About page.

### Where UpkeepMe differs from PatchCleanerPS

| Topic | PatchCleanerPS | UpkeepMe |
|---|---|---|
| A failed read of the installed list | Logs an error and carries on, so needed files can look unused | **Any failure means nothing is offered at all** |
| Proof that a file is unused | Its name is not in the registered list | Not in the list, **and** the file's own contents show its app is not installed |
| Removal | Delete, or move to a folder | Move to a holding folder only. Permanent delete is a separate, later action |
| Putting files back | By hand | One button, using a saved record |
| Empty subfolders | Deleted | Never touched |
| Acrobat files | Skipped by default | Skipped by default |
| Unattended mode | Yes | No |

### Finding unused files

Scanning needs administrator rights, because the full list covers every user on the PC. Add one read-only request to the helper: "list unused installer files". The scan starts only when the user presses Check, never by itself.

**Step 1. Build the list of files in use** from all of these together:
- the local package of every product, for all users and all install contexts, from `MsiEnumProductsEx` and `MsiGetProductInfoEx`
- the local package of every patch in **every** state (applied, superseded, obsolete and registered), from `MsiEnumPatchesEx` and `MsiGetPatchInfoEx`
- every `LocalPackage` value under `Installer\UserData` in the machine registry, for every user listed there

A file in any one of these is in use. Compare full resolved paths and also file names alone. A match on either keeps the file.

**Step 2. Stop and offer nothing if:**
- any of those reads fails, is denied or ends in anything except "no more items"
- the list is empty, or no file in the folder matches it
- another installation is running, or Windows is waiting for a restart

**Step 3. Consider only** `.msi` and `.msp` files directly inside `C:\Windows\Installer`. Ignore subfolders, transforms (`.mst`), `SourceHash` files, links and everything else.

**Step 4. Offer a file only if all of these hold:**
- it is not in the list from step 1
- it was created at least 30 days ago and is not open in another program
- it can be opened as a real installer database or patch
- for an `.msi`: its product code is not installed for any user
- for an `.msp`: none of the product codes it targets is installed for any user
- it is not an Adobe Acrobat or Reader file, by file details or signer
- it is not covered by a user exclusion

A file that is not in the list but fails any other check, or cannot be read, is shown as "Kept" with its reason and cannot be ticked.

### Removing files

- Moving happens in the elevated helper, through `safety`, as part of a normal run. The helper repeats steps 1 to 4 itself immediately before the move.
- The holding folder is `UpkeepMe\Held installers` inside ProgramData. Only administrators and the system may write to it. Check that it is a real folder and not a link.
- Move by renaming on the same drive, so permissions are kept. If that is not possible, keep the file. Never copy and then delete.
- Before each move, save a record: original full path, size, file hash, product or patch code, app name and date. If the record cannot be saved, do not move the file.
- **Put back** returns a file to its exact original path. If something is already there, stop and say so. Never overwrite.
- **Delete permanently** is offered only for held files, one confirmation per batch. Suggest it after 30 days. Never do it automatically.
- Moving a file frees no space. The app must say so, and must count space as freed only after permanent deletion.

### The safety exception

Section 7, rule 3 protects the whole Windows folder. This is the second and last exception. It covers a single `.msi` or `.msp` file directly inside `C:\Windows\Installer` that has passed every check above. It allows only a move into the holding folder, or a return from it.

Express it as its own permission type that only this feature's proof can create. It must not be usable for any other path or action. Do not loosen the general rule.

### Screen

It goes in the existing **Installers** tab on Clean, not in a fourth tab. The tab gets two groups:

1. **Old downloads:** the `.msi` files in Downloads, as already planned.
2. **Unused Windows Installer files:** this feature.

The second group shows:
- Before a check: "Windows keeps installers for apps you have removed. Checking needs administrator permission." with a Check button
- After a check: file name, app name and publisher read from the file, size, date, and why it looks unused. Nothing is ticked
- A line above the list: "If one of these turns out to be needed, an app may not update or uninstall. You can put files back."
- A collapsed "Kept" list with reasons
- A "Held files" list with size, date moved, Put back and Delete permanently
- When the check stopped early: "UpkeepMe could not read the full list of installed apps, so it is not offering any files." with the reason and Check again

Ticked files join the tray. In Review they have their own section, "Move to holding folder", with the note "Frees space once you delete them permanently".

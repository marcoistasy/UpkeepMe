# Parity: PLAN section 4 against the reference

Status values: `not started`, `built`, `tested`. One row per feature in
section 4 of `docs/PLAN.md`. "Screen built in demo" means the page and its
states exist with invented data; no reference behaviour is ported yet. Reference files are relative to `ref/bcu/source`
or `ref/mole` as noted. The first phase that builds each item is noted.

## From BCU

| Feature | Reference file | Phase | Status |
|---|---|---|---|
| Registry apps: 64-bit, 32-bit, machine and user | `UninstallTools/Factory/RegistryFactory.cs` | 3 | built (step 3b: all four roots, hidden values, flags as numbers or text, negative-size wrap, updates, 12 protected names and registry-only type detection; real scan tested; duplicate merging built and tested in step 3c. Outside-review fixes: protected means only `NoRemove` or a protected name, one bad value is a problem while the app stays, `REG_EXPAND_SZ` values are expanded, `EstimatedSize` 0 is unknown, HKCU 32-bit reads the literal `WOW6432Node` path with the 64-bit flag, and `App::rating_id` is scored before the registry key name) |
| Store apps | `StoreAppHelper/AppManager.cs`, `UninstallTools/Factory/StoreAppFactory.cs` | 3 | tested (step 3d, fixed in the outside-review pass: `PackageManager` for the current user, `AppxManifest.xml` and `resources.pri` names stopping at the first NUL, unresolved names falling back to `package.DisplayName()` then the package name, publishers never showing `ms-resource:` text, hiding by reason, `AllowExternalContent` with cannot-tell kept, six protected names with a never-unlock mark, `icon_source` passed through to the app; real scan 92 packages: 46 listed, 46 hidden, 3 protected) |
| Steam games | `UninstallTools/Factory/SteamFactory.cs` | 3 | built (step 3e, fixed in the outside-review pass: registry `InstallPath` then shell-open fallback opened as a subpath under the hive, an `InstallPath` whose folder is missing is a problem, both `libraryfolders.vdf` spellings, `appmanifest_*.acf` with name/size/installdir fallback and `installdir` refused unless it is a single folder name, `Steam App <id>` rating; files read instead of running `SteamHelper`; missing vdf-listed library is a problem while other libraries list, client fixed 700 MiB estimate never measured; real PC has no Steam: empty, no problem) |
| Scoop and Chocolatey | `UninstallTools/Factory/ScoopFactory.cs`, `UninstallTools/Factory/ChocolateyFactory.cs` | 3 | built (step 3e, fixed in the outside-review pass). Scoop: `SCOOP`/`SCOOP_GLOBAL`, shim (tried `scoop.ps1` when `scoop.cmd` is missing) and both `config.json` places, `apps\<name>\current\manifest.json` with UTF-8 BOMs accepted; files read instead of running PowerShell/`scoop export`, version/homepage from the manifest, no JSON dependency — a small hand-rolled parser in `platform::json`; an app folder named `scoop` is skipped as `scoop export` does, bad manifest is a problem, app still lists; real PC has no Scoop: empty, no problem. Chocolatey: `.nuspec` files in `lib` read directly (BCU runs `choco --version` then `choco list --detail` and parses console output — recorded here: BCU runs `choco`, UpkeepMe does not), `Choco <id>` rating, deduplicated by id keeping the higher version, `lib\chocolatey\chocolatey.nuspec` merged into Chocolatey itself, Chocolatey itself listed from the install root; damaged `.nuspec` is a problem; real PC has no Chocolatey: empty, no problem |
| Windows Features | `UninstallTools/Factory/WindowsFeatureFactory.cs` | 3 | tested (step 3e, fixed in the outside-review pass: WMI `Win32_OptionalFeature` in `ROOT\CIMV2` through the windows crate's `WbemLocator` CLSID, `CoSetProxyBlanket` with impersonation on the services object, `InstallState` 1 enabled / 2 disabled, enabled only, Dism disable commands; query on a worker thread with BCU's 40-second limit, timed out or failed query is one problem and never holds up other lists. Live query lists 90 features, 12 enabled, matching independent `Get-CimInstance` counts: 91 total, 12 enabled, one `InstallState` 3 row skipped) |
| Unregistered apps in program folders | `UninstallTools/Factory/DirectoryFactory.cs`, `Factory/InfoAdders/AppExecutablesSearcher.cs` | 3 | built (step 3f, fixed in the outside-review pass: both Program Files folders plus the three `Programs` folders, shared-parent and fixed-drive good-name extra roots, whole-segment skip comparisons — BCU's `Contains` bug not copied, so `C:\Games\Foo` does not skip `C:\Games\Foobar` — and BCU's `GetDirectoriesToSkip` guard, so a scan root or its ancestor is never skipped; icon paths with spaces, trailing `,index` and variables are parsed whole; 40-program limit, two levels deep, `bin`-style names matched by beginning (a listed name followed by a separator or digit), language and short-name rules, `7z.exe` removed, junctions and links never entered in `scan_directory` either, publisher only from a non-root parent, cancellable, marked "Not registered" and merged last; stricter than BCU since step 3i: a whole drive, a Windows or shared folder and the inside of a registered app are never searched, and folders holding an installed MSI's files are not listed; safety's shared/system name lists reused, no second copy; `IsKnownFolder` recursion approximated by those lists and `Windows...` names; real scan finds 20 apps) |
| Search, filters, sorting, optional columns, per-app details | `UninstallTools/ApplicationUninstallerEntry.cs`, `UninstallTools/UninstallerType.cs` | 1, 3 | built |
| Review sheet: sections by removal kind, per-app method and warnings, remove items, restore point switch | `UninstallTools/Uninstaller/BulkUninstallTask.cs` | 1 | built (step 4g, part 1: real sheet in `crates/app/src/real_review.rs` checks ticked live apps on a worker thread via `Approved::review`, shows `put_in_order` order, `how()` wording and administrator warning, keeps unapproved apps with plain reasons, approved-only totals with unknown sizes never counted as zero; restore point hidden and Run disabled with "Uninstalling is not switched on yet" — nothing is uninstalled yet. Step 4g, part 2: when a run factory is supplied the sheet's Run button names the approved count and starts the real Run view; production still passes no run factory, so it stays disabled there) |
| Multi-select: checkboxes, Shift ranges, Ctrl+A, invert | `BulkCrapUninstaller/Functions/AppUninstaller.cs` | 1 | tested (header tick box deselects on a second click: its state counts visible tickable rows only, so locked and saved rows do not keep it on partial) |
| Keyboard: single Tab stop for the Apps list, arrows/Page/Home/End move and scroll, Space ticks, Shift+arrows extend, Enter opens details, focus stays on the same app after sorting or filtering, search-field Ctrl+A selects text | `docs/PLAN.md` section 8, Accessibility | 1 | built |
| Quiet bulk uninstall with skip, end, pause after current, status per app | `UninstallTools/Uninstaller/BulkUninstallTask.cs`, `UninstallTools/Uninstaller/BulkUninstallEntry.cs` | 4 | built (step 4g, part 2: `crates/app/src/real_run.rs` runs the reviewed `Approved` list on one new thread through `queue::run` with one `Outside` from the run factory, sends every `Event` back in order with a generation number, and shares `Controls` with the thread — Pause, Stop, Keep waiting, Skip and End only call `Controls`, only an `Event` changes a row; `crates/app/src/outcome_words.rs` gives every `Outcome` its row state, word and detail with no catch-all; Skip/End hide by `can_be_skipped()`/`can_be_ended()`, "Try with its own window" was replaced in step 4g, part 3 by the Finished-screen offer, which re-reviews one app with `Style::OwnWindow` on the Review sheet; a panicked thread marks the last app Unknown and says the run stopped. Tested with a pretend `Outside` only; production passes no run factory, so nothing is uninstalled yet) |
| Run view: progress list in place, Waiting/Removing/Done/Skipped/Failed/Looks stuck, Pause after this one and Stop | `UninstallTools/Uninstaller/BulkUninstallTask.cs` | 1 | built (step 4g, part 2: the real Run view fills the same `RunItem`/`RunStatus` from `queue::Event` — Started, Paused, WaitingForInstaller, LooksStuck, CouldNotEnd and Finished with every `Outcome`; `RunItem` gained `can-skip`, `can-end`, `can-try-window` and `word`, details also show on skipped and done rows, and the demo keeps what it showed; during a run Rescan, ticking and a second Run do nothing, and closing the window is kept open once with a warning before a second close closes the app. Light and dark `slint-viewer` screenshots of the Run view were checked in a temp folder, not committed) |
| Finished screen: freed total with Recycle Bin reported separately, failures and leftovers with confidence ratings | `UninstallTools/Junk/Finders/`, `UninstallTools/Junk/Confidence/` | 1 | built (step 4g, part 3: the real Finished screen in `crates/app/src/real_run.rs` counts only `is_removed()`, lists every other app with its `outcome_words`, says why each `QueueEnd` ended the run, gives only an "about" freed amount over removed apps with a known size and counts unknown sizes, shows no leftovers and no "Remove" button, and offers "Try with its own window" only for `Failed`/`StillInstalled` quiet non-Store/Feature/Steam apps, via the Review sheet. Leftovers and confidence ratings are Phase 5) |
| Leftover search with confidence ratings and reasons | `UninstallTools/Junk/Finders/`, `UninstallTools/Junk/Confidence/` | 5 | not started |
| Detection of orphaned program folders | `UninstallTools/Junk/ProgramFilesOrphans.cs` | 5 | not started |
| Startup manager: Run keys, startup folders, scheduled tasks, non-Microsoft services | `UninstallTools/Startup/` | 1, 8 | screen built in demo, real work not started |
| Export of the app list to CSV and JSON | `BulkCrapUninstaller/Forms/Wizards/` | 3 | built (step 3h part 3). Pure `upkeepme_core::export` (`to_csv`/`to_json`: name, publisher, version, size in bytes, size source, install date, source, install folder, uninstall command, registry keys, package names; unknown empty in CSV / `null` in JSON, never 0; CSV formula-leading values prefixed with `'`, commas/quotes/line breaks quoted, UTF-8 BOM). One writer in `safety::write_export_file` (temporary file beside the target, synced, swapped in; refuses links, folders and network paths), `IFileSaveDialog` in `platform` with CSV/JSON filters and `FOS_OVERWRITEPROMPT`. Exports only the visible live rows, disabled until the scan finishes, incomplete wording on a failed source or a stopped scan; demo says export is not available. Screenshots in `docs/screens/apps-export-*` from invented data only |
| Optional restore point before a run | `UninstallTools/Uninstaller/BulkUninstallTask.cs` | 1, 9 | screen built in demo, real work not started |
| Context menu: install folder, registry key, copy name or command, modify, search the web | `BulkCrapUninstaller/Forms/Windows/` | 9 | not started |
| Scan order, sizes, icons and saved list | `UninstallTools/Factory/ApplicationUninstallerFactory.cs`, `Factory/InfoAdders/` | 3 | built (step 3g, tested with fakes; real times recorded in `docs/PROGRESS.md`; connected to the Apps page in step 3h part 1: shared search/sort/filter/selection model, generation-checked `invoke_from_event_loop` delivery, saved rows shown but untickable until live, in-place model updates keeping scroll/focus/ticks, protected and hidden-by-default rows, Uninstall refused until Phase 4, other pages "not ready yet" without `--demo`) |

The app record (`ApplicationUninstallerEntry.cs`,
`UninstallerType.cs`) is built and tested in step 3a,
commit 2: `upkeepme_core::app::App` with stable IDs from
registry keys or package names, `KnownOrUnknown` fields
with reasons, size source (registry or measured), all
registry keys and package names kept, and the 14
`UninstallerType` values in order. `apps` defines
per-entry traits for registry, Store packages, Windows
Features, files and the clock, each with a test-only
fake, and `scan_registry` returning apps plus problems.
Step 3b added the real registry read:
`platform::read_raw_uninstall_entry` (hidden values,
flags as numbers or text, update/protected derivation,
registry-only uninstaller type) behind
`apps::PlatformRegistrySource`, with a read-only `real_`
test printing counts per location (55/107/14/14 on this
PC). Step 3c added duplicate merging in
`upkeepme-core` (`merge_registry_entries` with Mole's
rules, `merge_into_base` with BCU's scoring, Sift4 and
version stripping), tested with 1,000 entries, plus a
randomised test over 2,000 generated lists in the
outside-review pass. Merging now keeps command sets
together (uninstall, quiet and modify commands and
the uninstaller type move as one set, only when the
kept entry has no uninstall command), keeps a visible
entry over a system component or update, and marks a
merged entry a system component or update only if
both entries were. Difference from BCU, fixed in the
outside-review pass: BCU's `ApplicationEntryTools`
compares folders with substring
`Contains`/`StartsWith`, so `C:\Games\Foo` matches
`C:\Games\Foobar\un.exe`; here every folder
`contains`/`starts with` check in `related_score`
compares whole path segments, and `uninstaller_directory`
returns the full directory (including unquoted paths
with spaces) instead of only the last folder's name.
Demo
data is still unchanged, and the merge is not wired
into a scan until the other scanners land. The
3c merging fixes then made an unregistered folder
never replace the registered entry it merges into
(keeping its ID, source and system/update flags)
and made both-hidden merges keep both flags; the
randomised test checks both rules with unregistered
folders in the second list. The outside-review pass
added OR merging for `protected_never_unlock` and
`external_content_unknown` (both checked in the
randomised test) and a table in `merge.rs` listing
every `App` field and how merging treats it.

Step 3d built Store apps only (Steam, Scoop,
Chocolatey and Windows Features are step 3e).
`platform::store_packages` enumerates the current
user's main packages through `PackageManager` on an
STA thread (`FindPackagesByUserSecurityIdWithPackageTypes`
is synchronous in windows 0.62, so no async wait),
reads `AppxManifest.xml` by local name, resolves
`ms-resource:` names through `resources.pri` in
BCU's candidate order, and leaves
`read_store_packages` (the `safety` inventory)
unchanged. `apps::scan_store` hides framework,
resource, bundle, System-signature,
`Microsoft.Windows.`, Windows-folder and
external-content packages by reason. Differences
from the references, by design: Mole hides a package
whose manifest cannot be read and hides its six
protected package names, while UpkeepMe keeps the
first marked `external_content_unknown` and lists
the six as protected with `protected_never_unlock`
(like registry protected apps, which are kept and
locked); BCU marks System-signature packages as
system components, while step 3d hides them;
BCU runs a helper process and Mole reads the
manifest through `Get-AppxPackageManifest`, while
UpkeepMe reads the file BCU reads; and sizes stay
unknown until step 3g measures them. A name that
cannot be resolved falls back to the package name,
never to `ms-resource:` text.

Step 3g added the scan engine in `apps::engine`.
Differences from BCU, by design: sources run at the
same time, each with a time limit; Windows Features
are listed but never merged with an app; the folder
scan is skipped when the registry list is incomplete;
a folder shared by several apps, a Steam library and
system folders are never measured; a registry size
above 10 GB gives way only to a measurement at least
ten times smaller; network paths are never opened;
and the saved list holds display details only and is
dropped after 24 hours or when the installed apps
differ.

Step 3h part 1 connected the engine to the Apps page
(`crates/app/src/real_apps.rs`, shared model in
`apps_model.rs`). Part 2 (missing results and unknown
values, in the same file, no engine change) names every
failed source in plain words under the "Some apps may be
missing" state, keeps a cancelled scan's rows and says the
list is incomplete, leaves unknown sizes out of the
selected and tray totals ("Size unknown" when all are
unknown, "(total incomplete)" when some are), and holds
the previous scan's rows by ID until a rescan finishes.
Export and screenshots are still not done.

Compared with BCU on a real PC (counts in
`docs/PROGRESS.md`). Different by design: packages in the
Windows folder are hidden; BCU's Windows tweaks are not
apps and are not listed; a Store app's version is the
package's, not its program's; a folder's name is shown
instead of a program's description; a folder that holds
an installed app is not "Not registered"; an app whose
folder is shared has no measured size, where BCU gives a
web app its browser's whole size; BCU's guess of an MSI
folder from the most files is left out.

Mole hides every `Microsoft.Windows.*` package. Photos
and Dev Home are exceptions here, because Settings can
remove them.

## From Mole

| Feature | Reference file | Phase | Status |
|---|---|---|---|
| Clean: temp files, logs, crash reports, browser, app, developer and game launcher caches, system items when elevated | `bin/clean.ps1`, `lib/clean/*.ps1`, `.claude/rules/clean.md` | 1, 6 | screen built in demo, real work not started |
| Projects: build folders such as `node_modules`, `target`, `.venv` | `bin/purge.ps1`, `.claude/rules/purge.md` | 1, 6 | screen built in demo, real work not started |
| Installers: old `.msi` files in Downloads | `bin/installer.ps1` | 1, 6 | screen built in demo, real work not started |
| Storage: folder sizes, largest files, treemap | `cmd/analyze/scanner.go`, `dir_enum_windows.go`, `file_id_bitmap.go`, `protect_windows.go` | 1, 7 | screen built in demo, real work not started |
| Tune-up: drive optimisation, DNS flush, ARP flush, disk health, system image check, SFC, Windows Update check | `bin/optimize.ps1`, `.claude/rules/optimize.md` | 1, 8 | screen built in demo, real work not started |
| Status: CPU, memory, disk, network, battery, top processes, health score | `cmd/status/metrics_windows.go`, `metrics.go`, `metrics_health.go`, `collection.go` | 1, 8 | screen built in demo, real work not started |
| Exclusion list obeyed by every deleting feature | `lib/core/base.ps1` | 1, 2 | tested (step 2c: defaults, user file, unreadable list retains everything; step 2d door enforces it on every removal) |
| History of every operation | `lib/core/log.ps1` | 1, 2 | screen built in demo; operation log (rule 13) built and tested in step 2e in `safety`, not yet connected to the Activity page. Step 4g, part 3: runs write one record per finished app through `safety` only, to the removals' file (`LogAction::Uninstalled`, written as "uninstalled", old lines still read); a lost record never changes the app's result and Finished says so |

## From PatchCleanerPS

| Feature | Reference file | Phase | Status |
|---|---|---|---|
| Unused Windows Installer files | `ref/patchcleaner/patchcleanerscript.ps1` | 1, 10 | screen built in demo, real work not started |

## Safety (PLAN section 7)

The thirteen numbered rules and the Program Files exception are built in
Phase 2. Step 2a (the `platform` file primitives: identity, final path,
handle disposition delete and `RecycleItem` recycle) is tested, and
step 2b (the `safety` path checks for rules 2 to 5 and 7, with the
typed/resolved judging and the full protected lists) is tested, and
step 2c (exclusions, rule 10: the 16 defaults plus a user file,
literal-before-wildcard matching, junction canonicalisation, an
unreadable list retaining everything) is tested, and step 2d
(the removal door, rules 1, 6, 8, 9, 11 and 12: no-follow walk,
identity rechecks, deepest-first single-entry deletes, owner
guard, recycle without fallback, and a source scan proving
only `safety` deletes) is tested, and the step 2d fix, part 1
(exclusions: case-insensitive expansion of any existing
variable, pre-use normalisation of quotes, slashes, `\\?\`
and `.`/`..`, a bad line or an unresolvable excluded folder
making the whole list unreadable with its line number
recorded, and wildcard patterns covering their descendants)
is tested, and the step 2d fix, part 2 (the removal door
around one `RemovalContext` with the protected forms built
once, `OwnerGuard` stating the owner explicitly, the purpose
stored in a private-field `ValidatedTree`, `PartialFailure`
reporting, a stack walk with cancellation, and a
`clippy.toml` Rule 1 lint plus the wider one-door text
search) is tested, and step 2e (the operation log, rule
13: one escaped tab-separated record per removal written by
the door itself, sizes recorded during the walk with
freed and recycled bytes separate, a reader that skips and
counts damaged lines, unsafe log paths refused, rotation
strictly over 5 MB to one `.old` file with the only rename
in the crate) is tested. The log is not connected to the
app yet; `docs/PROGRESS.md` tracks the rest until Phase 2
is done.

The Program Files exception (rule 3, first exception) is
tested in step 2f: `Test-MoleInstallFolder`,
`Test-MoleInstallContentFree`, `Get-MoleInstallOwners`,
`Test-UninstallEntryGone` and `Test-MoleLeftoverOwnership`
ported from `bin/uninstall.ps1`, including the name lists,
Steam rules and the 4,096-entry / 257-folder / 2-second
content limits; strictly-inside-Program-Files in both
spellings, below-list refusal, written-and-final owner
comparison, and icon/uninstall-command pointing inside;
a private, non-Clone `ProgramFolderPermission` created
only by the ownership check, recycled by value after a
full recheck, with only the Program Files refusal lifted.
Store packages are read from the AppModel Repository
`Packages` registry key (read-only, synchronous), not
through the WinRT `PackageManager`, which has no
synchronous install location in `windows` 0.62. The
program-folder command check now tries every possible
ending at a space for an unquoted path, so
`C:\PROGRA~1\Acme Tools Pro\un.exe /S` protects
`C:\Program Files\Acme Tools Pro`; an extra match
only refuses more. Not
built yet: the second exception (unused Windows Installer
files) and leftover search; an elevated helper would read
a different user's apps, so the permission must not be
wired to the helper until that is solved (see
`docs/PROGRESS.md`).

Phase 2 was then reviewed (`docs/phases/review/PHASE2-REVIEW.md`):
every rule has a refused and an allowed test, mutation
testing caught each rule, and the review added reserved
device name refusal, an owner re-proof before each entry,
a testable no-fallback seam for recycle, a strengthened
one-door scan and attack tests for junctions, swaps,
locks, the log and large trees.

A second outside review of the program-folder and registry
code (Part 5 of `docs/phases/review/PHASE2-REVIEW.md`) was then fixed:
32-bit uninstall roots open the plain `Uninstall` path with
the view flag (Mole's fingerprint opening), state checks
share the enumeration subpath, Store packages read
`PackageRootFolder` and refuse with the package named when
no folder is readable, the real-list test checks counts
per root and Store folders, uninstall commands are matched
anywhere after variable expansion and slash normalisation
with a terminator rule and 8.3 resolution, `steamapps`
refuses on content, program-folder errors log the
permission's path, ownership/fingerprint/identity are
re-proved after the walk, the program-folder recycle has a
replaceable recycle call with no fallback, and the log
reader counts invalid UTF-8 lines as damaged instead of
losing the file. The program-folder name lists and limits
were re-compared with Mole item by item: containers 8/8,
shared 9 vs 10 (extra `ModifiableWindowsApps`), not-an-app
17/17, game folders 9/9 after the fix, records 2/2,
virtual disks 4/4, limits 4096/257/2000 ms. `scripts/ci.ps1`
passes completely (62 app, 40 platform, 180 safety, 12
`upkeepme-core` tests). Phase 2 is not yet declared
complete; Phase 3 has not started.

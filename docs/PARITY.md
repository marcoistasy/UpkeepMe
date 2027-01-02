# Parity: what has been taken over

One row for each feature in section 4 of `docs/PLAN.md`. Update a row in one line when you finish a step. Write a real difference under "Different by design".

**Status:** *To Do*, *Demo only* (the page exists with invented data), *Built* (works, not yet switched on or not yet proven on a real PC), *Done*.

Reference files are relative to `ref/bcu/source` for BCU and `ref/mole` for Mole.

## From BCU

| Feature | Reference | Step | Status |
|---|---|---|---|
| Registry apps: 64-bit, 32-bit, machine and user | `UninstallTools/Factory/RegistryFactory.cs` | 3b | Done |
| Merging duplicates | `UninstallTools/Factory/ApplicationEntryTools.cs`; `Merge-InstalledApps` in Mole's `bin/uninstall.ps1` | 3c | Done |
| Store apps | `StoreAppHelper/AppManager.cs`, `UninstallTools/Factory/StoreAppFactory.cs` | 3d | Done |
| Steam games | `UninstallTools/Factory/SteamFactory.cs` | 3e | Built. No test PC has Steam |
| Scoop and Chocolatey, listed only | `UninstallTools/Factory/ScoopFactory.cs`, `ChocolateyFactory.cs` | 3e, 4g-1 | Built. No test PC has them |
| Windows Features | `UninstallTools/Factory/WindowsFeatureFactory.cs` | 3e | Done |
| Unregistered apps in program folders | `UninstallTools/Factory/DirectoryFactory.cs`, `Factory/InfoAdders/AppExecutablesSearcher.cs` | 3f | Done |
| Sizes, icons and the saved list | `UninstallTools/Factory/ApplicationUninstallerFactory.cs` | 3g | Done |
| Search, filters, sorting and details | `UninstallTools/ApplicationUninstallerEntry.cs` | 1d, 3h | Done |
| Optional columns | `BulkCrapUninstaller/Forms/Windows/` | 9b | To Do |
| Selecting many apps, by mouse and keyboard | `BulkCrapUninstaller/Functions/AppUninstaller.cs` | 1d, 1g | Done |
| Export to CSV and JSON | `BulkCrapUninstaller/Forms/Wizards/` | 3h | Done |
| The uninstall command, and following an uninstaller | `UninstallTools/Uninstaller/BulkUninstallEntry.cs`; `Get-UninstallLaunch` in Mole's `bin/uninstall.ps1` | 4a to 4c | Built |
| Queue with pause, stop, skip and end | `SortIntelligently` in `BulkCrapUninstaller/Functions/AppUninstaller.cs`, `UninstallTools/Uninstaller/BulkUninstallTask.cs` | 4d | Built |
| Removing Store apps and Windows Features | `StoreAppHelper/AppManager.cs` | 4e | Built |
| Apps that need administrator rights | none, our own design | 4f | Built |
| Review, Run and Finished | `UninstallTools/Uninstaller/BulkUninstallTask.cs` | 4g-1 to 4j | Built. A scan no longer disturbs an open Review sheet (4g-4); uninstalling was switched on for one start with `--try uninstall` (4g-5) and is on by default (4j); the real Apps, Review, Run and Run-test files were split by subject with no behaviour change (4g-6) |
| Leftovers with ratings and reasons | `UninstallTools/Junk/` | 5a to 5t | Built. 5a scoring, 5b name matching, 5c similar-name and still-used penalties, 5d before-a-run snapshot, 5e search traits, fakes and real readers, 5f drive-folder search, 5g install-folder and uninstaller searches, 5h shortcut, prefetch and WER searches, 5i Software registry-key search, 5j uninstaller-key, Installer Folders, RegisteredApplications, AppCompatFlags and UserAssist searches, and 5k FirewallRules, EventLog, Tracing, HeapLeakDetection, DebugTracing and AudioPolicyConfig searches, and 5l the one-list manager that runs every search on worker threads and merges, de-duplicates and cleans up the results, and 5m the ownership gate (`check_leftover_folder`: Program Files folders through `check_program_folder` with `Leftover`, folders elsewhere through `check_path` plus a complete inventory in which no other app is at, above or below the folder; failures stay listed, untickable, with the reason), and 5n the registry `.reg` backup (`safety::registry_backup`: a key with everything below it or one value, version 5, UTF-16 with BOM, every value type, in `%LOCALAPPDATA%\UpkeepMe\Registry backups`, through the temporary-file swap), and 5o the registry-removal door (`safety::remove_registry_item`: only with a finished 5n backup, re-read and compared before deleting, allowlist from steps 5i, 5j and 5k, deepest first, every result logged), and 5p the second-step removal (`safety::remove_leftovers`: files and folders re-checked against their shown identity and step 5m/Program Files permission before recycling, registry items through 5o with their shown backup, failures kept with a reason, recycled bytes never counted as freed, `Feature::Leftovers` off by default), and 5q the elevated helper's leftover requests (`apps::uninstall::leftover`: recycle one Program Files folder or remove one HKLM registry item, each naming only the item and the removed app's uninstall key; the helper re-proves the entry is gone, reads the complete inventory through the safety doors, backs the registry item up itself, and refuses every leftover request when the administrator is a different user from the one who uses the app), and 5r the real Finished screen: a real run notes removed apps before it starts, searches for their leftovers after it (5l, gated by 5m), captures each tickable item as shown (5p), and removes the ticked items through `safety::remove_leftovers` or the helper, off by default behind `Feature::Leftovers`, and 5t the hard-case proof (`crates/apps/src/leftovers_hard_cases_tests.rs`: one test per case from the app list to the ticked items — two apps from one publisher, a name that is part of another's, a shared folder, a Steam library, an app installed directly into Program Files, a 4-letter name — plus 2,000 deterministic random lists asserting nothing ticked beforehand belongs to a still-installed app; no production code needed changing) |
| Program folders nobody owns | `UninstallTools/Junk/ProgramFilesOrphans.cs` | 5s | Built. `apps::leftovers::orphans::find_program_files_orphans`: BCU's recursive Program Files search with its reasons (empty, executables/files, >100 files, name and publisher still used, questionable name, depth, no subfolders), standalone and not part of the per-target leftover searches; gated by `gate_orphans` through `check_program_folder` with `Orphan`; shown in the 5r `FinishedLeftovers` list, never pre-ticked |
| Startup manager | `UninstallTools/Startup/` | 8h to 8m | Demo only |
| Actions on one app | `BulkCrapUninstaller/Forms/Windows/` | 9g, 9h | To Do |
| Restore point | `BulkCrapUninstaller/Functions/Tools/SystemRestore.cs` | 9j | Demo only |
| Several uninstalls at once | `UninstallTools/Uninstaller/BulkUninstallTask.cs` | 9k | To Do, optional |

## From Mole

| Feature | Reference | Step | Status |
|---|---|---|---|
| Safe deletion, protected paths, Recycle Bin | `lib/core/base.ps1`, `lib/core/file_ops.ps1` | 2a to 2d, 2f | Done |
| Exclusions | `lib/core/base.ps1` | 2c, 9c | Built. No page yet |
| History of every operation | `lib/core/log.ps1` | 2e, 4g-3, 9e | Built. Runs are logged. Activity is demo only |
| Caches: Windows, browsers, apps, games | `lib/clean/user.ps1`, `caches.ps1`, `apps.ps1` | 6d to 6h | Demo only |
| Caches: developer tools | `lib/clean/dev.ps1` | 6i to 6m | Demo only |
| System items | `lib/clean/system.ps1` | 6u | Demo only |
| Project build folders | `bin/purge.ps1` | 6q to 6s | Demo only |
| Old installers in Downloads | `bin/installer.ps1` | 6t | Demo only |
| Storage: folder sizes, largest files, treemap | `cmd/analyze/` | 7a to 7j | Demo only |
| Tune-up | `bin/optimize.ps1` | 8a to 8g | Demo only |
| Live readings and health score | `cmd/status/` | 8n to 8q | Demo only |

## From PatchCleanerPS

| Feature | Reference | Step | Status |
|---|---|---|---|
| Unused Windows Installer files | `ref/patchcleaner/patchcleanerscript.ps1`; section 11 of `docs/PLAN.md` | 10a to 10l | Demo only |

## Different by design

**Finding apps**

- Folders are compared by whole path parts. BCU looks for text inside text, so `C:\Games\Foo` also matches `C:\Games\Foobar` there.
- Two apps with different install folders never merge. That is Mole's rule, and it comes before BCU's score.
- Protected apps are shown with a lock. Mole hides them.
- Store packages in the Windows folder are hidden. Photos and Dev Home are exceptions, because Settings can remove them.
- A Store package whose manifest cannot be read is listed and marked "cannot tell". Mole hides it.
- Chocolatey, Steam and Scoop are read from their files. BCU starts programs for this.
- Unregistered apps: a whole drive, a shared folder and the inside of an installed app are never searched, and a folder that holds an installed app's files is never listed. UpkeepMe's own folder is never listed as an app either.
- The search for unregistered apps is skipped when the registry list is incomplete.
- A folder shared by several apps has no measured size.
- BCU's Windows tweaks are not apps, so they are not listed.
- An MSI app's folder comes from Windows Installer's own list. BCU's guess from the most files is left out.

**Uninstalling**

- Exit code 3010 means success with a restart needed. BCU calls it a failure.
- Nothing is ended or tried again without a click. BCU can do both by itself.
- An MSI uninstall never "looks stuck", because the work happens in a Windows service.
- Only `.exe` files are started, never scripts, and never from a network path.
- A program that any user could have changed never gets the helper's rights. Windows shows its own prompt for it.
- A release build outside Program Files refuses the helper before Windows' prompt appears, with the same Program Files check the helper itself uses.

**Safety**

- `ModifiableWindowsApps`, `Hyper-V` and `Installer2` were added to Mole's list of shared folders.
- Store packages are read from the registry for the ownership check, because that needs no waiting.

The notes behind this page are in `docs/history/PARITY-PHASES-0-TO-4.md`.

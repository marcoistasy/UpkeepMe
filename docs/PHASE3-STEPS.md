# Phase 3 steps: Finding apps

This file splits Phase 3 of `PLAN.md` into steps. Do one step per session, in order. `PLAN.md` and `AGENTS.md` still apply in full. If this file and `PLAN.md` disagree, stop and ask the user.

## Rules for every step

1. Follow "Start of each session" in `AGENTS.md`. Do only the step you were asked for.
2. Open the reference files the step names. Before coding, list the thresholds, special cases and failure cases you found.
3. Write each test first and show it failing.
4. **Phase 3 only reads.** Nothing in it may uninstall, delete, move or change an app, a setting or the registry. The only files it may write are UpkeepMe's own cache (step 3g) and an export the user asks for (step 3h).
5. Tests use fakes. A test that reads the real PC may only read, must be named `real_...`, and must not fail because this PC has different apps from another one.
6. A failed read is "unknown" with a reason. It is never an empty list, 0 or false. One bad entry never loses the others.
7. Do not start PowerShell or any program found on the PC. Use the `windows` crate.
8. Ask before adding a dependency. More features of the `windows` crate are fine.
9. If something fails, first assume our code is at fault. Do not call it a quirk of this PC without a small separate program that proves it.
10. Finish with `scripts/ci.ps1` passing completely and show the real output. Update `docs/PROGRESS.md` and `docs/PARITY.md`, make one commit (more only where the step says so), and stop.
11. A real scan that finds nothing, or a Windows feature that seems to be missing, is treated as our bug. Before recording it as a fact about this PC, check it with a separate method that shares no code, IDs or paths with ours, such as a built-in read-only PowerShell command.

---

## Step 3a: Close Phase 2, then the app record

Make two commits.

**Commit 1: short names in uninstall commands.** `token_points_inside` only resolves a path that exists exactly as written, so these commands do not protect `C:\Program Files\Acme Tools`:

- `rundll32.exe C:\PROGRA~1\ACMETO~1\x.dll,Uninstall` (text after the file name)
- `C:\PROGRA~1\ACMETO~1\deleted.exe /S` (the file no longer exists)
- `C:\PROGRA~1\Acme Tools\un.exe /S` (short name, then a space, with no quotes)

For every drive path found anywhere in the command, resolve its longest existing parent folder, put the rest back, and compare that. Add a test for each command, using a fake resolver that only knows paths that exist. Then turn the correction off, confirm that all three tests fail, and restore it.

Add one read-only test, `real_every_registered_install_folder_is_readable`. It prints every real entry whose install folder `safety` cannot resolve, by name and reason. It must not fail because of them. One such entry currently blocks every program folder, so put the list in `docs/PROGRESS.md` for the user.

Record in `docs/PHASE2-REVIEW.md` and `docs/PROGRESS.md` that the user has approved Phase 2.

**Commit 2: the app record.**

Read: `ApplicationUninstallerEntry.cs`, `UninstallerType.cs`.

- In `upkeepme-core`, define the app record with plain types. Include: a stable ID; name; publisher; version; size; install date; install folder; uninstall command; quiet command; modify command; icon source; source; uninstaller type; 32-bit or 64-bit; and web link.
- Include flags for update, system component, protected, not registered, and only the current user's.
- Keep **every** registry key and package name an app was found under. Phase 5 needs them all.
- Size, date and similar fields are "known" or "unknown with a reason". Record where a size came from: registry or measured.
- The stable ID comes from the registry key or full package name, never from the display name. Two apps can share a name.
- In `apps`, define the traits for registry, files, Store packages, Windows Features and clock, each with a fake for tests. A scanner returns the apps it found plus a list of problems.
- Move nothing out of the demo code yet.

---

## Step 3b: Registry apps

Read: `Factory/RegistryFactory.cs`; `ConvertFrom-UninstallEntry` and the functions it calls in Mole's `bin/uninstall.ps1`; `tests/Uninstall.Tests.ps1`.

Extend the reader in `platform/registry_apps.rs`. Do not write a second one, and do not change what `safety` receives from it. The open method fixed in the Phase 2 review must stay: the plain path plus a view flag.

- All four locations. One unreadable entry becomes a problem and the scan continues. (`safety` still refuses on any error. That difference is deliberate.)
- Hidden values: if `UninstallString` is missing, accept a value whose name starts with it, such as `UninstallString_hidden`. The same applies to `QuietUninstallString`. If there is still no normal command, use the quiet one.
- An entry with no name, no publisher and no command is dropped. An entry with a publisher or command but no name is kept and labelled.
- `EstimatedSize` is in kilobytes. Some apps write text instead of a number. A number above 2 GB can read back as negative.
- Dates are `YYYYMMDD`. If that is impossible, try `YYYYDDMM`. Otherwise the date is unknown.
- `SystemComponent`, `NoRemove` and `WindowsInstaller` may be numbers or text.
- It is an update if it has a `ParentKeyName`, a `ReleaseType` containing Update or Hotfix, or a default value starting with `KB` and digits.
- Uninstaller type: MSI, Inno Setup, Steam or NSIS where the registry shows it, otherwise unknown. Do not open the uninstaller file in this step.
- Protected apps: port Mole's `$script:ProtectedApps` list in full and show the count. Mole hides these. We keep them and mark them protected. Protected means only `NoRemove` or a protected name; keep `SystemComponent` and update status as separate flags, not as protected. A visible entry merging with a system component or update is always the one kept; the result is a system component or update only if both entries were.

Tests: malformed values, text where a number belongs, missing names, hidden commands, both date orders, a negative size, an unreadable entry among good ones, and non-English names. Add a read-only `real_` test that prints counts per location, plus the number of updates, system components, protected apps and problems.

---

## Step 3c: Merging duplicates

Read: `Factory/ApplicationEntryTools.cs`; `MergeResults` in `Factory/ApplicationUninstallerFactory.cs`; `Merge-InstalledApps` in Mole's `bin/uninstall.ps1`; `Sift4` and `StripStringFromVersionNumber` in `KlocTools`.

Pure code in `upkeepme-core` with no Windows calls.

- **Within the registry list**, use Mole's rules. Merge when the folder and name match, when the uninstall command matches, or when name, version and publisher all match. The richer entry wins: 4 points for an install folder, 2 for a checked size.
- **Between lists**, port BCU's scoring exactly, with every fail, unsure and success value. A best score of 1 or more is a match. Show the ported table next to BCU's in your report.
- **Mole's extra rule comes before any score:** two entries that both have an install folder, and whose folders differ, never merge.
- Two empty folders or two empty commands are not "equal".
- Merging fills in missing details only and never overwrites a known one. Keep every registry key and package name from both entries. A merged entry is protected if either one was. When both entries are hidden (a system component or an update), the result stays hidden and keeps both flags, even if one is a system component and the other an update. When either entry is a visible registered entry or Store app, the result is visible: a visible entry merging with a hidden one is always kept, and both flags clear. An unregistered folder never replaces the entry it merges into and never makes a hidden entry visible: the registered entry keeps its ID, source and system and update flags, and the folder only fills in missing details.
- The result must not depend on the order the registry was read in.
- Unregistered folders are merged last (step 3f).

Tests: each merge rule with one case that merges and a similar one that must not; the same app in 32-bit and 64-bit; two copies in different folders; two different apps with similar names; and shuffled input giving the same result. Time 1,000 entries.

---

## Step 3d: Store apps

Read: `StoreAppHelper/AppManager.cs`, `Factory/StoreAppFactory.cs`; `Test-ListableAppxPackage`, `Test-RemovableAppxManifest` and `$script:ProtectedPackageNames` in Mole's `bin/uninstall.ps1`.

- List the current user's packages with the Windows `PackageManager`, in `platform`. If a call only works asynchronously, wait for it with a time limit on a worker thread. Leave `read_store_packages`, which `safety` uses, as it is.
- Hide framework, resource and bundle packages, packages signed as System, names starting `Microsoft.Windows.`, and packages inside the Windows folder.
- Hide packages whose manifest allows external content. A desktop app registers those, and its own uninstaller removes them. If the manifest cannot be read, keep the package and mark it "cannot tell". Mole hides these; note the difference in `docs/PARITY.md`.
- Mark Mole's six protected package names as protected with no unlock.
- Turn `ms-resource:` names into real names. If that fails, use the package name. Never show `ms-resource:` text.
- Keep the full package name, because Phase 4 needs it to remove the app.
- Size is unknown for now. Step 3g measures it.

Tests use a fake package list. Add a read-only `real_` test that prints how many packages were listed, hidden (by reason) and protected.

---

## Step 3e: Steam, Scoop, Chocolatey and Windows Features

Read: `Factory/SteamFactory.cs` and the `SteamHelper` project it calls, `ScoopFactory.cs`, `ChocolateyFactory.cs`, `WindowsFeatureFactory.cs`.

Make one commit per source. BCU runs helper programs for these. We read files or call Windows instead.

- **Steam:** find it through the registry, read `steamapps\libraryfolders.vdf` for every library, then each `appmanifest_*.acf`. Libraries can be on several drives. A drive that is not connected is a problem, not a crash. Do not measure Steam's own folder, because it contains the games.
- **Scoop:** the user and global folders, including the `SCOOP` and `SCOOP_GLOBAL` variables and both `config.json` places. Reading JSON needs a parser, so ask the user before adding one.
- **Chocolatey:** read the `.nuspec` files in its `lib` folder. Do not run `choco`. Record in `docs/PARITY.md` that BCU runs it.
- **Windows Features:** enabled features only, through WMI, with BCU's 40-second limit. It must never hold up the other lists. If it needs administrator rights here, report that as a problem.
- A source that is not installed gives an empty result with no problem. A source that is installed but unreadable gives a problem. Test both for each one.
- A Steam game that is also in the registry must become one app after merging. Test this.

---

## Step 3f: Unregistered apps on disk

Read: `Factory/DirectoryFactory.cs`, `Factory/InfoAdders/AppExecutablesSearcher.cs`, `Factory/FactoryThreadedHelpers.cs`.

- Look in both Program Files folders and the user's `Programs` folder. Include BCU's two ways of finding extra ones: a parent folder shared by two or more registered apps, and its list of folder names at the root of fixed drives. Skip network drives, and skip removable drives by default.
- Skip folders already used by a registered app, by install folder, uninstaller or icon.
- Go no more than two levels deep. Skip a folder holding more than 40 programs. Port BCU's rules for `bin`-style folders, language folders, short names and `7z.exe`.
- Do not enter junctions or symbolic links.
- Compare folders by whole path parts. BCU uses "contains", so `C:\Games\Foo` also skips `C:\Games\Foobar`. Do not copy that bug. Record it in `docs/PARITY.md`.
- Reuse the shared and system folder name lists from `safety`. Do not make a second copy.
- Mark these "Not registered". Merge them last.
- "Unused program folder" is only a hint here. Whether it may be recycled is still decided by `safety` in Phase 5. Never call `check_program_folder` for every row, because it is slow.
- The scan must be cancellable.

Tests use a temporary folder tree: exactly 40 and 41 programs, levels 2 and 3, a junction, `Foo` beside `Foobar`, a `bin` subfolder, and an unreadable folder.

---

## Step 3g: Running the scan

Read: the rest of `Factory/ApplicationUninstallerFactory.cs`; `Get-RegistryAppSize`, `Get-AppxInstallSizeKB`, `Get-UninstallInventoryFingerprint` and `Get-InstalledApplications` in Mole's `bin/uninstall.ps1`. Read "Threads" and "Unknown is not zero" in section 6 of `PLAN.md`.

- Run the scanners separately on worker threads. One that fails, hangs or panics must not stop the others. Send the registry apps first, then the rest as they arrive.
- An app must not change its ID or lose its place because a later list was merged into it.
- Every scan has a generation number, can be cancelled, and reports progress at most 10 times a second. Results from an older scan are dropped.
- **Sizes:** use the registry size. If it is missing, or above 10 GB (10,485,760 KB), measure the folder. Above 10 GB, use the measurement only if it is at least 10 times smaller. Do not enter links. Give up after 15 seconds and report unknown. Only measure a folder that belongs to one app, never a shared folder or a Steam library.
- **Icons:** load in the background from the registered icon, then the main program. A missing icon is normal and falls back to the letter used in the demo. Limit the memory they use.
- **Cache:** store results with a fingerprint of the uninstall keys and package list. Ignore the cache if the fingerprint differs, if it is over 24 hours old, dated in the future, damaged or from another version. Cached rows are for display only and never permit a removal.
- Rule 1 says only `safety` may change a file. Add one small function there that writes UpkeepMe's own cache under `%LOCALAPPDATA%\UpkeepMe`. It writes a temporary file and then swaps it in, refuses links, and cannot write anywhere else. Extend the rule 1 test to allow exactly that function and nothing more.

Tests use fake scanners: one fails, one hangs, one panics, cancelling midway, and an old scan finishing after a new one. Also test every cache rule. Report the real time to the first results with and without the cache. The target is one second.

---

## Step 3h: Connect the Apps page

Read section 8 of `PLAN.md`: Apps, "States every page needs" and "Slint notes".

- Without `--demo`, the Apps page shows this PC's real apps. With `--demo`, nothing changes, and demo mode still cannot reach any real implementation. Prove that with a test.
- Reuse the finished page and controls. Do not redesign anything. Share the search, sort, filter and selection code between demo and real apps instead of copying it.
- **Nothing real can be removed yet.** Real apps can be ticked, but Uninstall is disabled and says "Uninstalling arrives in the next phase". Add a test that no path leads from a real app to a run. The other pages must not show demo data as if it were real. Without `--demo`, they say they are not ready yet.
- Rows appear as scanners finish. The scroll position, ticks, focused row and open details must stay put while rows, sizes and icons arrive.
- If a source fails, use the existing "some results missing" state and name the source. Unknown size and date say "Unknown", sort last, and are left out of totals, with a note that the total is incomplete.
- Protected apps have a lock and cannot be ticked. Updates and system components are hidden until their filter is on.
- Add export of the list to CSV and JSON, with a file chooser. In CSV, a name starting with `=`, `+`, `-` or `@` must not run as a formula in Excel. Rule 1 applies, so the export writer also belongs in `safety`. It may only create a new file or replace the file the user picked.
- Test mouse and keyboard in `keyboard_tests.rs`. Test with 1,000 apps while updates are arriving.
- Take light and dark screenshots at 1180x760 and 900x600, using invented data only. **Never commit a screenshot or export of the user's real apps.**

Stop and ask the user to run `cargo run --release` without `--demo`.

---

## Step 3i: Phase 3 review

Assume the code is wrong until a test proves otherwise. Add no features. Create `docs/PHASE3-REVIEW.md`.

1. **Table.** One row for every line in Phase 3 of `PLAN.md` and every rule in this file, with the function and the exact test name.
2. **Prove the tests work.** For each rule about merging, hiding, protecting, sizes, the cache and "real apps cannot be removed", break the code, record which test failed, then restore it. If none failed, write a better test. Never commit a broken rule.
3. **Compare with BCU.** The user will provide an export from BCU and one from UpkeepMe, saved outside the repo. Match them by registry key or package name first, then by name. List every app found by only one of them and every difference in name, version, publisher or size. Explain each one with evidence. "Different by design" needs the rule that causes it. Put the reasons and counts in `docs/PARITY.md`, not the user's full app list.
4. **Try to break it.** 5,000 entries, a name of 10,000 characters, right-to-left names, an install folder of `C:\`, a folder that contains itself through a junction, an app uninstalled during the scan, a disconnected drive, a damaged cache, and at least ten ideas of your own.
5. **Read-only proof.** List every place added in Phase 3 that can write a file, start a program or change the registry. The only file writers allowed are the cache and the export.
6. **Phase 2 still holds.** Rerun all `safety` tests. Confirm that the reader changes did not alter what `safety` receives.

Commit each problem's failing test and its fix together. Never weaken a rule or change what an existing test expects. If a test looks wrong, stop and ask. Run `scripts/ci.ps1` three times. End with the problems found, what was fixed, and what could not be tested and why. Do not start Phase 4.
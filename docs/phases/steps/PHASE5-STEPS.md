# Phase 5 steps: Leftovers

**Status:** To Do

After an app is gone, UpkeepMe looks for what it left behind, rates each item, and removes only what the user confirms in a second, separate step. Reference paths below are in `ref/bcu/source/UninstallTools` unless they say otherwise.

How to use this file is explained under "Working through the steps" in `AGENTS.md`. Steps marked **Risk: High** can lose data or break the PC if they are wrong. Always send the check prompt after one of those.

## Rules for every step

1. Searching only reads. Nothing real is removed before step 5v. Tests remove only folders and test keys that a test created.
2. Never search for leftovers of an app whose `Outcome::may_still_run()` is true, or that is still installed.
3. A score is not a permission. BCU's score says how likely a match is. Only `safety` decides whether something may go.
4. Compare folders by whole path parts. `C:\Games\Foo` does not match `C:\Games\Foobar`. BCU gets this wrong.
5. A list that could not be read means "unknown". An item is then shown without a tick box.
6. Do one step at a time, in order. Do only the step you were asked for.
7. Write each test first and show it failing.
8. A failed read is "unknown" with a reason. It is never empty, 0, false or gone.
9. Never do anything real on the development PC. See "Never on the real machine" in `AGENTS.md`.
10. If a step seems wrong or does not fit the code, stop and ask. Do not guess.

## Overview

| Step | Functionality added | Status |
|---|---|---|
| 5a | Each leftover gets a rating, such as "Very good", with reasons in plain words. | Done |
| 5b | UpkeepMe can tell whether a folder name belongs to an app. | Done |
| 5c | A folder that may belong to another app gets a lower rating. | Done |
| 5d | UpkeepMe notes what belongs to an app while the app is still there to ask. | Done |
| 5e | Leftover searches can be tested without touching the PC. | Done |
| 5f | Folders in AppData, ProgramData and Program Files that match an app's name are found. | Done |
| 5g | The app's own folder and uninstaller file are found if they stayed behind. | Done |
| 5h | Dead shortcuts and Windows' small records about the app are found. | Done |
| 5i | Settings that the app left in the registry are found. | Done |
| 5j | The app's uninstall records and Windows' lists of known apps are checked. | Done |
| 5k | Firewall rules and Windows' diagnostic entries for the app are found. | Done |
| 5l | Everything found becomes one list without doubles, and one failed search does not stop the others. | Done |
| 5m | Only leftovers that provably belong to no other app can be ticked. | Done |
| 5n | Before a registry item is removed, it is saved to a file that can restore it. | Done |
| 5o | One registry key or value can be removed, and only after its backup. | Done |
| 5p | The leftovers that the user ticked are removed in a second, separate step. | Done |
| 5q | Leftovers in Program Files and in the machine's registry can be removed through the helper. | Done |
| 5r | After a run, the user sees what was left behind, with reasons, and chooses. | Done |
| 5s | Old folders in Program Files that belong to no installed app are found. | Done |
| 5t | Proof that no leftover of one app can take something from another. | Done |
| 5u | The leftover code has been checked by someone who did not write it. | To Do |
| 5v | UpkeepMe has really removed leftovers, and the other apps still work. | To Do |
| 5w | Leftover removal works in the normal app. | To Do |

## Step 5a: Scores and ratings

**Status:** Done

**Functionality added:** Each leftover gets a rating, such as "Very good", with reasons in plain words.

**Risk:** Low

**Prompt:**

> Do step 5a only, from `docs/phases/steps/PHASE5-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `Junk/Confidence/ConfidenceRecords.cs` and `ConfidenceCollection.cs`.
>
> 1. Make `crates/upkeepme-core/src/leftovers.rs`: a leftover with its kind (folder, file, registry key or registry value), its place, the app's ID and its reasons.
> 2. Port every reason in `ConfidenceRecords.cs` with its exact number. Give each one a plain sentence, such as "Its name matches exactly" or "Still used by another app".
> 3. Add the numbers up. Below 0 is Bad (the window calls it Uncertain), 0 and 1 Questionable, 2 to 4 Good, 5 or more Very good. No reasons at all means unknown.
> 4. The same reason counts once. Test every number, and both sides of every limit.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 5b: Matching names

**Status:** Done

**Functionality added:** UpkeepMe can tell whether a folder name belongs to an app.

**Risk:** Low

**Prompt:**

> Do step 5b only, from `docs/phases/steps/PHASE5-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `Junk/Confidence/ConfidenceGenerators.cs` and `crates/upkeepme-core/src/sift4.rs`.
>
> 1. Port `MatchStringToProductName` in the same order, with the existing `sift4` function. Names of 4 characters or fewer never match.
> 2. Port `ItemNameEqualsCompanyName` and `GenerateConfidence`, including the score for depth: 2 minus twice the level.
> 3. Before coding, list every limit you found. Test each with a name that matches and one that just does not.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 5c: Other apps with a similar name

**Status:** Done

**Functionality added:** A folder that may belong to another app gets a lower rating.

**Risk:** Low

**Prompt:**

> Do step 5c only, from `docs/phases/steps/PHASE5-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `TestForSimilarNames` in `Junk/Confidence/ConfidenceGenerators.cs`; `CheckIfDirIsStillUsed` and `GetOtherInstallLocations` in `Junk/Finders/JunkCreatorBase.cs`.
>
> 1. Port the penalty for similarly named apps, and the one for a folder that another app still uses.
> 2. Test: two apps from one publisher, an app whose name is part of another's, and a shared folder.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 5d: What to remember before uninstalling

**Status:** Done
Checked: Yes

**Functionality added:** UpkeepMe notes what belongs to an app while the app is still there to ask.

**Risk:** High

**Prompt:**

> Do step 5d only, from `docs/phases/steps/PHASE5-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `SortedExecutables` in `Factory/InfoAdders/AppExecutablesSearcher.cs`, and `crates/apps/src/directory.rs`.
>
> 1. Make `crates/apps/src/leftovers/before.rs`. Just before a run, keep for each app: its record, every registry key and package name, its install folder, its uninstaller's path, and the names of its `.exe` files.
> 2. Reuse the program search in `directory.rs`. Do not write a second one. Do not enter links.
> 3. A folder that could not be read is "unknown", not empty. Limit the time to 5 seconds for each app.
> 4. Test with a pretend PC.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 5e: Pretend folders and registry

**Status:** Done

**Functionality added:** Leftover searches can be tested without touching the PC.

**Risk:** Low

**Prompt:**

> Do step 5e only, from `docs/phases/steps/PHASE5-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `crates/apps/src/types.rs` and `fakes.rs`.
>
> 1. Add traits for what the searches read: folders and files, shortcuts, and registry keys and values. Give each a real version in `platform` and a fake.
> 2. A read answers "found", "not there" or "could not be read".
> 3. Every later search takes only these traits. Test the fakes, and test the real ones with a temporary folder and a test key under the current user.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 5f: Leftover folders

**Status:** Done

**Functionality added:** Folders in AppData, ProgramData and Program Files that match an app's name are found.

**Risk:** Low

**Prompt:**

> Do step 5f only, from `docs/phases/steps/PHASE5-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `Junk/Finders/Drive/CommonDriveJunkScanner.cs`, and `JunkSearchDirs` and `QuestionableDirectoryNames` in `UninstallToolsGlobalConfig.cs`.
>
> 1. Port the search: the same starting folders, the same depth, and the same reasons.
> 2. Leave out system folders, known folders and links.
> 3. Test each reason once, a folder at the deepest level and one below it, and an unreadable folder.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 5g: Install folder and uninstaller

**Status:** Done

**Functionality added:** The app's own folder and uninstaller file are found if they stayed behind.

**Risk:** Low

**Prompt:**

> Do step 5g only, from `docs/phases/steps/PHASE5-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `Junk/Finders/Drive/InstallLocationScanner.cs`, `UninstallerLocationScanner.cs` and `SpecificUninstallerKindScanner.cs`.
>
> 1. Port the three searches, with the facts kept in step 5d.
> 2. Never list a drive root, a shared folder, Windows' own `msiexec.exe` or anything in `C:\Windows\Installer`.
> 3. Test each search with one leftover, one still used by another app, and one that is not there.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 5h: Shortcuts, prefetch and error reports

**Status:** Done

**Functionality added:** Dead shortcuts and Windows' small records about the app are found.

**Risk:** Low

**Prompt:**

> Do step 5h only, from `docs/phases/steps/PHASE5-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `Junk/Finders/Misc/ShortcutJunk.cs`, `Junk/Finders/Drive/PrefetchScanner.cs` and `WerScanner.cs`.
>
> 1. Port the three searches.
> 2. A shortcut counts only if it pointed into the app's own folder or at its uninstaller. One that could not be read is not listed.
> 3. A prefetch or error record whose program name another app also uses gets the penalty for it.
> 4. Items in the Windows folder are protected by `safety`. List them without a tick box.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 5i: Registry: the Software keys

**Status:** Done

Checked: Yes

**Functionality added:** Settings that the app left in the registry are found.

**Risk:** High

**Prompt:**

> Do step 5i only, from `docs/phases/steps/PHASE5-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `Junk/Finders/Registry/SoftwareRegKeyScanner.cs`.
>
> 1. Port the search, including BCU's list of key names to skip and the VirtualStore places. Show that list next to BCU's in your report.
> 2. Each place is read once, in the 64-bit and the 32-bit view. The two views must not give the same key twice.
> 3. Never list these keys themselves: `Software`, `Microsoft`, `Classes`, `Policies`, `Wow6432Node`, `RegisteredApplications`, or a publisher's key that holds other products.
> 4. Test each rule with one key that is listed and a similar one that is not.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 5j: Registry: records about the app

**Status:** Done

**Functionality added:** The app's uninstall records and Windows' lists of known apps are checked.

**Risk:** Low

**Prompt:**

> Do step 5j only, from `docs/phases/steps/PHASE5-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `UninstallerKeySearcher.cs`, `InstallerFoldersScanner.cs`, `RegisteredApplicationsFinder.cs`, `AppCompatFlagScanner.cs` and `UserAssistScanner.cs` in `Junk/Finders/Registry`.
>
> 1. Port the five searches, one test file for each.
> 2. `SOFTWARE\Classes\Installer` and `Installer\UserData` belong to Windows Installer. List what is found there without a tick box.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 5k: Registry: small Windows lists

**Status:** Done

**Functionality added:** Firewall rules and Windows' diagnostic entries for the app are found.

**Risk:** Low

**Prompt:**

> Do step 5k only, from `docs/phases/steps/PHASE5-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `FirewallRuleScanner.cs`, `EventLogScanner.cs`, `TracingScanner.cs`, `HeapLeakDetectionScanner.cs`, `DebugTracingScanner.cs` and `AudioPolicyConfigScanner.cs` in `Junk/Finders/Registry`.
>
> 1. Port the six searches. Do not port `ComScanner.cs`.
> 2. A firewall rule counts only when its program path is inside the app's own folder.
> 3. Test each search with one match, one rule of another app, and a value that cannot be parsed.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 5l: One list

**Status:** Done

**Functionality added:** Everything found becomes one list without doubles, and one failed search does not stop the others.

**Risk:** Low

**Prompt:**

> Do step 5l only, from `docs/phases/steps/PHASE5-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `Junk/JunkManager.cs`.
>
> 1. Run every search for every removed app on a worker thread. Report progress, and allow stopping.
> 2. The same place found twice becomes one item with the reasons of both. Leave out known folders, UpkeepMe's own files, and a folder that holds another listed app.
> 3. A search that fails becomes a problem with its name. The others go on.
> 4. Write a test that ends with the same list whatever order the searches run in.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 5m: May it be removed?

**Status:** Done

Checked: Yes

**Functionality added:** Only leftovers that provably belong to no other app can be ticked.

**Risk:** High

**Prompt:**

> Do step 5m only, from `docs/phases/steps/PHASE5-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `crates/safety/src/program_folder.rs`, and `Test-MoleLeftoverOwnership` in `ref/mole/bin/uninstall.ps1`.
>
> 1. For a folder in Program Files, use `check_program_folder` with `Leftover` and the app's uninstall key. Do not change that function.
> 2. For a folder elsewhere, add `check_leftover_folder` in `safety`. It needs a normal path that `check_path` allows, and a complete list of apps and packages in which no other app is at, above or below the folder. Reuse the comparison in `program_folder.rs`.
> 3. A folder that fails is shown for information only, with the reason and no tick box.
> 4. Test: two apps from one publisher, a shared folder, a Steam library, an app installed directly into Program Files, and a list that cannot be read.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 5n: Backing up registry items

**Status:** Done
Checked: Yes

**Functionality added:** Before a registry item is removed, it is saved to a file that can restore it.

**Risk:** High

**Prompt:**

> Do step 5n only, from `docs/phases/steps/PHASE5-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read section 5 of `docs/PLAN.md` (registry leftovers), and `crates/safety/src/export_file.rs`.
>
> 1. In `safety`, write one key with everything below it, or one value, to a `.reg` file in `%LOCALAPPDATA%\UpkeepMe\Registry backups`. Use version 5 of the format, UTF-16 with a byte order mark.
> 2. Support every value type. Names and text with quotes, backslashes and line breaks must be escaped.
> 3. Write a temporary file, then swap it in. If anything could not be read or written, the backup failed.
> 4. Test with a key that the test made under the current user: write it, read the file back, and compare every value.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 5o: Removing registry items

**Status:** Done
Checked: Yes

**Functionality added:** One registry key or value can be removed, and only after its backup.

**Risk:** High

**Prompt:**

> Do step 5o only, from `docs/phases/steps/PHASE5-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read step 5n, rules 1 and 2 in section 7 of `docs/PLAN.md`, and `crates/safety/src/one_door_tests.rs`.
>
> 1. In `safety`, add the only function that deletes a registry item. It takes the finished backup as an argument, so no backup means no delete.
> 2. Allow only items below `Software` in the two hives, and the exact lists from steps 5j and 5k. Refuse every key that step 5i never lists.
> 3. Read the item again just before. If it differs from the backup, keep it. Delete the deepest keys first, never a whole tree in one call. Do not follow registry links.
> 4. Extend the one-door test to registry deletion. Log every result.
> 5. Test only with keys the test made under the current user.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 5p: Removing leftovers

**Status:** Done
Checked: Yes

**Functionality added:** The leftovers that the user ticked are removed in a second, separate step.

**Risk:** High

**Prompt:**

> Do step 5p only, from `docs/phases/steps/PHASE5-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `crates/safety/src/program_folder_recycle.rs`, and steps 5m and 5o.
>
> 1. Add `Feature::Leftovers`, written `leftovers`. It is off by default.
> 2. Files and folders go to the Recycle Bin through `safety`. Registry items go through step 5o. If recycling fails, keep the item and say so.
> 3. Check every item again just before. Anything that changed since the list was shown is kept.
> 4. Never count recycled items as freed space.
> 5. Test with a temporary folder and a test key: a success, a changed item, an item in use, and a failed recycle.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 5q: Leftovers that need administrator rights

**Status:** Done
Checked: Yes

**Functionality added:** Leftovers in Program Files and in the machine's registry can be removed through the helper.

**Risk:** High

**Prompt:**

> Do step 5q only, from `docs/phases/steps/PHASE5-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `crates/apps/src/uninstall/helper.rs` and `message.rs`, and "Administrator rights" in section 6 of `docs/PLAN.md`.
>
> 1. Add two requests: recycle one leftover folder, and remove one registry item. Each names the item and the removed app's uninstall key. Nothing else is accepted.
> 2. The helper repeats every check itself, including the complete list of apps. It trusts nothing from the app.
> 3. An administrator can be a different user from the one who uses the app. The helper compares the user of the connected process with its own. If they differ, it refuses every leftover request, because it would read the wrong user's apps.
> 4. Test with a pretend line: an accepted request, a folder another app uses, a different user, and a wrong message.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 5r: Leftovers on the Finished screen

**Status:** Done

**Functionality added:** After a run, the user sees what was left behind, with reasons, and chooses.

**Risk:** Low

**Prompt:**

> Do step 5r only, from `docs/phases/steps/PHASE5-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read "Finished" in `crates/app/ui/run.slint`, `crates/app/src/demo_run.rs`, and `real_run.rs`.
>
> 1. Show the list from step 5l. Each item shows its rating, and its reasons when opened.
> 2. Tick an item beforehand only if it is Good or better and passed step 5m. Never tick Questionable or Uncertain ones.
> 3. Hide Uncertain items behind "Show uncertain items".
> 4. The button names the action, such as "Move 3 items to the Recycle Bin". It is enabled only while `Feature::Leftovers` is on.
> 5. Test: what is ticked beforehand, the hidden items, and an unreadable list.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 5s: Folders nobody owns

**Status:** Done

**Functionality added:** Old folders in Program Files that belong to no installed app are found.

**Risk:** Low

**Prompt:**

> Do step 5s only, from `docs/phases/steps/PHASE5-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `Junk/ProgramFilesOrphans.cs`, and the "unused program folders" filter in `crates/app/src/apps_model.rs`.
>
> 1. Port the search and its reasons. It starts only when the user asks for it.
> 2. Use the same list as step 5r, and never tick anything beforehand. Use `check_program_folder` with `Orphan`.
> 3. Test an empty folder, one with programs, one with more than 100 files, and one that an app uses.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 5t: The hard cases

**Status:** Done
Checked: Yes

**Functionality added:** Proof that no leftover of one app can take something from another.

**Risk:** High

**Prompt:**

> Do step 5t only, from `docs/phases/steps/PHASE5-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read the Phase 5 part of `docs/PLAN.md`.
>
> 1. Write one test for each case, from the list of apps to the ticked items: two apps from one publisher; an app whose name is part of another's; a shared folder; a Steam library; an app installed directly into Program Files; a 4-letter app name.
> 2. Then make 2,000 random lists of apps and folders. Nothing ticked beforehand may belong to an app that is still installed.
> 3. If a case fails, fix the code, never the test.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 5u: Phase 5 review

**Status:** To Do

**Functionality added:** The leftover code has been checked by someone who did not write it.

**Risk:** Low

**Prompt:** use the prompts in `docs/phases/review/PHASE5-REVIEW.md`, one after the other, each in a new chat. This step is Done when every part there is Done.

## Step 5v: Leftovers on the real PC

**Status:** To Do

**Functionality added:** UpkeepMe has really removed leftovers, and the other apps still work.

**Risk:** High

**First, you do this yourself:**

1. Do everything under "Before every test" in `docs/TESTING.md`.
2. Install five test apps that you do not need. Use each one once, so that it makes settings. Take two from the same publisher if you can.
3. Copy `%APPDATA%` and `%LOCALAPPDATA%` to another drive, or at least the folders of the programs you care about. Files that are open cannot be copied. That is normal.
4. Start with `upkeepme.exe --try leftovers`. Uninstall **one** test app and look at every ticked leftover. Does any belong to an app that is still installed? If so, stop and do not confirm.
5. Remove the leftovers. Check the Recycle Bin: they must be there. Put one back.
6. Uninstall two more test apps, and do the same. Restart. Check that the other two, and your own programs, still have their settings.
7. Restore one registry backup by double-clicking it. Then send the prompt below.

**Prompt:**

> Do step 5v only, from `docs/phases/steps/PHASE5-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file.
>
> 1. Here are the results of my test: (paste them).
> 2. Put them in the results part of `docs/phases/review/PHASE5-REVIEW.md`, without app names.
> 3. For each wrong tick or missing leftover, find the cause. Write a failing test, then fix it.
> 4. If anything that belongs to an installed app was ticked or removed, do not set this step to Done. Tell me to test again.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 5w: Switch leftovers on

**Status:** To Do

**Functionality added:** Leftover removal works in the normal app.

**Risk:** High

**Prompt:**

> Do step 5w only, from `docs/phases/steps/PHASE5-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read step 5v in `docs/phases/review/PHASE5-REVIEW.md`, and `crates/app/src/allowed.rs`.
>
> 1. Check that step 5v is Done. If not, stop.
> 2. Add `Feature::Leftovers` to `ON_BY_DEFAULT`, and change its test.
> 3. Set Phase 5 to Done here and in `docs/PROGRESS.md`. Ask me to approve it.
>
> Then finish the step as `AGENTS.md` says, and stop.

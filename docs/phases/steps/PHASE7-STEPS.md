# Phase 7 steps: Storage

**Status:** To Do

This phase shows what fills a drive, as a treemap, a folder list and a list of the largest files. Reference paths below are in `ref/mole/cmd/analyze`.

How to use this file is explained under "Working through the steps" in `AGENTS.md`. Steps marked **Risk: High** can lose data or break the PC if they are wrong. Always send the check prompt after one of those.

## Rules for every step

1. The scan only reads. Removal arrives in step 7j, goes to the Recycle Bin, and only through `safety`.
2. Never enter a link. Never open a file's contents. Never scan a network drive unless the user picks it.
3. A folder that could not be read is named, and its parent's total is marked incomplete.
4. Do one step at a time, in order. Do only the step you were asked for.
5. Write each test first and show it failing.
6. A failed read is "unknown" with a reason. It is never empty, 0, false or gone.
7. Never do anything real on the development PC. See "Never on the real machine" in `AGENTS.md`.
8. If a step seems wrong or does not fit the code, stop and ask. Do not guess.

## Overview

| Step | Functionality added | Status |
|---|---|---|
| 7a | UpkeepMe can list a folder with sizes and file IDs in one go. | To Do |
| 7b | There is a simple calculation that the fast scan can be checked against. | To Do |
| 7c | A whole drive is scanned in parallel. | To Do |
| 7d | Sizes appear while the scan runs, and it can be stopped at any moment. | To Do |
| 7e | The biggest files on the drive are listed. | To Do |
| 7f | System and personal top folders can be opened but not ticked. | To Do |
| 7g | The treemap and folder list show a real drive. | To Do |
| 7h | The user can find and open the place of a big file. | To Do |
| 7i | A drive with a million files does not freeze the app or fill the memory. | To Do |
| 7j | Ticked files and folders can be moved to the Recycle Bin. | To Do |
| 7k | The storage code has been checked by someone who did not write it. | To Do |
| 7l | Storage works in the normal app. | To Do |

## Step 7a: Reading a folder fast

**Status:** To Do

**Functionality added:** UpkeepMe can list a folder with sizes and file IDs in one go.

**Risk:** High

**Prompt:**

> Do step 7a only, from `docs/phases/steps/PHASE7-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `dir_enum_windows.go` and `dir_enum_records.go`.
>
> 1. In `platform`, read a folder's entries with name, size on disk, attributes and file ID, through `GetFileInformationByHandleEx`. Look up the structure in the `windows` crate. Never write its layout from memory.
> 2. If a drive does not support file IDs, use the normal way and mark the ID as unknown.
> 3. Port Mole's tests for damaged and cut-off buffers.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 7b: The slow, sure way

**Status:** To Do

**Functionality added:** There is a simple calculation that the fast scan can be checked against.

**Risk:** Low

**Prompt:**

> Do step 7b only, from `docs/phases/steps/PHASE7-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `disk_size.go` and `hardlink_windows_test.go`.
>
> 1. In `crates/care`, write a plain scan of one folder tree, one folder at a time. A file with several names counts once.
> 2. Add a helper for tests that builds a tree in a temporary folder: nested folders, several names for one file, a junction, an unreadable folder, an empty file, and names in other alphabets.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 7c: The fast scan

**Status:** To Do

**Functionality added:** A whole drive is scanned in parallel.

**Risk:** High

**Prompt:**

> Do step 7c only, from `docs/phases/steps/PHASE7-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `scanner.go` and `constants.go`.
>
> 1. Scan with several threads: as many as the processor has, at least 2 and at most 12.
> 2. Count each file once by drive and file ID, as `file_id_bitmap.go` does. Skip the folders in `skipSystemDirs` at a drive's root.
> 3. Use no recursion deep enough to overflow. Use a list of folders still to do.
> 4. For the tree of step 7b, and for 200 random trees, both scans must give the same totals.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 7d: Live results and stopping

**Status:** To Do

**Functionality added:** Sizes appear while the scan runs, and it can be stopped at any moment.

**Risk:** High

**Prompt:**

> Do step 7d only, from `docs/phases/steps/PHASE7-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `live_scan.go`.
>
> 1. Send the folders found so far at most 10 times a second. Number each scan, and drop results of an older one or of a folder that is no longer open.
> 2. Stopping keeps what was found and says that it is incomplete. It takes less than half a second.
> 3. Keep the last 64 opened folders, so that going back is instant.
> 4. Test with a pretend folder list that can be paused.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 7e: The largest files

**Status:** To Do

**Functionality added:** The biggest files on the drive are listed.

**Risk:** Low

**Prompt:**

> Do step 7e only, from `docs/phases/steps/PHASE7-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `heap.go`, `shouldSkipFileForLargeTracking` in `scanner.go`, and `skipExtensions` in `constants.go`.
>
> 1. Keep the 200 largest files during the scan, without keeping all the others. Mole keeps 20. UpkeepMe shows more.
> 2. Skip files under 1 MB and Mole's list of source code endings.
> 3. A file with several names appears once.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 7f: What may not be removed

**Status:** To Do

**Functionality added:** System and personal top folders can be opened but not ticked.

**Risk:** High

**Prompt:**

> Do step 7f only, from `docs/phases/steps/PHASE7-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `protect_windows.go`.
>
> 1. Port `isProtectedPath` and `isUserHead` in full, next to the lists in `safety`. Show the lists next to Mole's in your report.
> 2. Storage uses both these and the normal rules. Anything that cannot be resolved is protected.
> 3. Turn Mole's tests for these functions into Rust tests.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 7g: The Storage page

**Status:** To Do

**Functionality added:** The treemap and folder list show a real drive.

**Risk:** Low

**Prompt:**

> Do step 7g only, from `docs/phases/steps/PHASE7-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read "Storage" in section 8 of `docs/PLAN.md`, `crates/app/src/demo_storage.rs` and `treemap.rs`.
>
> 1. Make `crates/app/src/real_storage.rs`. The user picks a drive or folder first. Nothing is scanned by itself.
> 2. Opening a folder in the map, the list or the trail changes all three. Draw at most 400 tiles and put the rest in "Smaller items".
> 3. Tiles may move only when the scan sends new sizes. The focused row stays the same.
> 4. Test every state, and that the demo cannot reach the real scan.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 7h: The largest files tab

**Status:** To Do

**Functionality added:** The user can find and open the place of a big file.

**Risk:** Low

**Prompt:**

> Do step 7h only, from `docs/phases/steps/PHASE7-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `crates/app/src/demo_storage.rs` and step 7e.
>
> 1. Show name, folder, size and date. Add "Open folder", which shows the file in Explorer and never opens the file itself.
> 2. Starting Explorer needs a place in `platform`. Extend the one-starter test for exactly this call, with a fixed program and one checked path.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 7i: Speed and memory

**Status:** To Do

**Functionality added:** A drive with a million files does not freeze the app or fill the memory.

**Risk:** High

**Prompt:**

> Do step 7i only, from `docs/phases/steps/PHASE7-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read the Phase 7 part of `docs/PLAN.md`.
>
> 1. Test one million pretend files. Record the time and the most memory used. Files that are not among the largest may not be kept one by one.
> 2. Add a `real_` test that scans the system drive read-only and prints only counts, seconds and megabytes. It is ignored by default. Ask me to run it.
> 3. If the window's thread ever waits more than 50 ms, fix it.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 7j: Files to the Recycle Bin

**Status:** To Do

**Functionality added:** Ticked files and folders can be moved to the Recycle Bin.

**Risk:** High

**Prompt:**

> Do step 7j only, from `docs/phases/steps/PHASE7-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `recycle_guard_windows.go`, `crates/safety/src/removal.rs`, and step 6o.
>
> 1. Add `Feature::Storage`, written `storage`, off by default.
> 2. Ticked items join the tray under "Move to Recycle Bin". If a folder and something inside it are both ticked, keep only the folder.
> 3. Recycle through `safety` with `Purpose::Other`. Check again just before. A failed recycle keeps the item.
> 4. Scan only the changed folder again afterwards. Test in a temporary folder.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 7k: Phase 7 review

**Status:** To Do

**Functionality added:** The storage code has been checked by someone who did not write it.

**Risk:** Low

**Prompt:** use the prompts in `docs/phases/review/PHASE7-REVIEW.md`, one after the other, each in a new chat. This step is Done when every part there is Done.

## Step 7l: Try it and switch it on

**Status:** To Do

**Functionality added:** Storage works in the normal app.

**Risk:** High

**First, you do this yourself:**

1. Do everything under "Before every test" in `docs/TESTING.md`.
2. Start with `upkeepme.exe --try storage`. Scan drive C:. This part only reads.
3. Compare three large folders with "Properties" in Explorer. Small differences are normal.
4. Make a new folder with a few files. Recycle only that folder, then put it back from the Recycle Bin.
5. Try to tick Windows, Program Files and your Documents folder. None may work.
6. Then send the prompt below.

**Prompt:**

> Do step 7l only, from `docs/phases/steps/PHASE7-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read step 7l, and `crates/app/src/allowed.rs`.
>
> 1. Here are the results of my test: (paste them).
> 2. Put them in the results part of `docs/phases/review/PHASE7-REVIEW.md`. Fix each problem with a failing test first.
> 3. If everything worked, add `Feature::Storage` to `ON_BY_DEFAULT`, change its test, and set Phase 7 to Done here and in `docs/PROGRESS.md`. Ask me to approve it.
>
> Then finish the step as `AGENTS.md` says, and stop.

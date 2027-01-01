# Phase 10 steps: Unused Windows Installer files

**Status:** To Do

This is the riskiest feature. Section 11 of `docs/PLAN.md` is its specification. Read that section in full before every step of this phase.

How to use this file is explained under "Working through the steps" in `AGENTS.md`. Steps marked **Risk: High** can lose data or break the PC if they are wrong. Always send the check prompt after one of those.

## Rules for every step

1. **When in any doubt, keep the file.** Any failure while building the list means that nothing is offered at all.
2. Never touch the real `C:\Windows\Installer` or the real holding folder in a test. Use temporary folders and invented lists.
3. Never copy code from `ref/patchcleaner`. It has no licence file. Use it only to understand the behaviour.
4. Move only by renaming. Never copy and then delete. Never overwrite.
5. Do one step at a time, in order. Do only the step you were asked for.
6. Write each test first and show it failing.
7. A failed read is "unknown" with a reason. It is never empty, 0, false or gone.
8. Never do anything real on the development PC. See "Never on the real machine" in `AGENTS.md`.
9. If a step seems wrong or does not fit the code, stop and ask. Do not guess.

## Overview

| Step | Functionality added | Status |
|---|---|---|
| 10a | UpkeepMe can list the installer file that each installed product needs. | To Do |
| 10b | The files of all patches are listed too, including old ones. | To Do |
| 10c | A third, separate list catches anything the first two missed. | To Do |
| 10d | One list says which installer files are needed, or that UpkeepMe cannot tell. | To Do |
| 10e | UpkeepMe can read which product an installer file belongs to. | To Do |
| 10f | Each file is offered only when every single check says it is unused. | To Do |
| 10g | There is a safe place where moved files wait. | To Do |
| 10h | One unused installer file can be moved, and nothing else in the Windows folder. | To Do |
| 10i | A moved file can be put back exactly where it was. | To Do |
| 10j | Files that have waited long enough can be deleted for good. | To Do |
| 10k | The check and the moves run with administrator rights. | To Do |
| 10l | Unused Windows installer files can be checked, moved and put back. | To Do |
| 10m | The riskiest code has been checked by someone who did not write it. | To Do |
| 10n | Files have really been moved, and every app can still be repaired and removed. | To Do |
| 10o | Moving unused installer files works in the normal app. | To Do |

## Step 10a: Files of installed products

**Status:** To Do

**Functionality added:** UpkeepMe can list the installer file that each installed product needs.

**Risk:** High

**Prompt:**

> Do step 10a only, from `docs/phases/steps/PHASE10-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `crates/platform/src/msi_folders.rs`, and `Build-KeepSet` in `ref/patchcleaner/patchcleanerscript.ps1`.
>
> 1. In `platform`, list every product for all users and all contexts with `MsiEnumProductsExW`, and its local package with `MsiGetProductInfoExW`.
> 2. Only "no more items" ends the list well. Anything else is an error with its code.
> 3. Never use `Win32_Product`. It can start repairs.
> 4. Add a trait with a fake. Add a `real_` test that prints only counts.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 10b: Files of patches

**Status:** To Do

**Functionality added:** The files of all patches are listed too, including old ones.

**Risk:** High

**Prompt:**

> Do step 10b only, from `docs/phases/steps/PHASE10-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read step 10a.
>
> 1. List every patch in every state (applied, superseded, obsolete and registered) with `MsiEnumPatchesExW`, and its local package with `MsiGetPatchInfoExW`.
> 2. Use the same rules for errors as step 10a. Test with the fake: a superseded patch, a product of another user, and a denied read.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 10c: Files named in the registry

**Status:** To Do

**Functionality added:** A third, separate list catches anything the first two missed.

**Risk:** High

**Prompt:**

> Do step 10c only, from `docs/phases/steps/PHASE10-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `USER_DATA` in `crates/platform/src/msi_folders.rs`.
>
> 1. Read every `LocalPackage` value below `Installer\UserData`, for every user listed there, for products and patches.
> 2. Our existing functions read only two users on purpose. Do not change them. Write a new one.
> 3. A key that cannot be read is an error for the whole list.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 10d: The list of files in use

**Status:** To Do

**Functionality added:** One list says which installer files are needed, or that UpkeepMe cannot tell.

**Risk:** High

**Prompt:**

> Do step 10d only, from `docs/phases/steps/PHASE10-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read steps 1 and 2 of section 11 in `docs/PLAN.md`.
>
> 1. In `crates/care`, join the three lists. Compare full resolved paths, and also file names alone. A match on either keeps the file.
> 2. Offer nothing if any list failed, if the joined list is empty, if no file in the folder matches it, if another installation runs, or if Windows waits for a restart.
> 3. Write one test for each way this can fail. Each must end in "nothing offered" with its reason.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 10e: Looking inside a file

**Status:** To Do

**Functionality added:** UpkeepMe can read which product an installer file belongs to.

**Risk:** High

**Prompt:**

> Do step 10e only, from `docs/phases/steps/PHASE10-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read step 4 of section 11 in `docs/PLAN.md`, and `Test-InstallerMsiStream` in `ref/mole/bin/installer.ps1`.
>
> 1. In `platform`, open an `.msi` read-only and read its product code, name and publisher. For an `.msp`, read every product code it targets.
> 2. Opening must never start a repair or an installation. Use the database functions only, never the product functions.
> 3. A file that cannot be opened or has no code is an error, and is kept.
> 4. Test with small installer files that the test makes itself in a temporary folder.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 10f: Is it really unused?

**Status:** To Do

**Functionality added:** Each file is offered only when every single check says it is unused.

**Risk:** High

**Prompt:**

> Do step 10f only, from `docs/phases/steps/PHASE10-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read steps 3 and 4 of section 11 in `docs/PLAN.md`, and `Is-Excluded` in `ref/patchcleaner/patchcleanerscript.ps1`.
>
> 1. Port steps 3 and 4 as one function. It returns "unused" or "kept" with a reason.
> 2. Test these nine, and only the last is offered: in use; a superseded patch of an installed app; an app of another user; a denied read; an empty list; an unreadable file; a file younger than 30 days; an Acrobat patch; a truly unused file.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 10g: The holding folder

**Status:** To Do

**Functionality added:** There is a safe place where moved files wait.

**Risk:** High

**Prompt:**

> Do step 10g only, from `docs/phases/steps/PHASE10-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read "Removing files" in section 11 of `docs/PLAN.md`.
>
> 1. In `safety`, make `UpkeepMe\Held installers` in ProgramData. Only administrators and the system may write there. Check the rights and that it is not a link, every time.
> 2. Save a record for each file first: original path, size, hash, code, app name and date. Write it as a new file and swap it in.
> 3. If the folder or the record is not right, nothing may be moved.
> 4. Test in a temporary folder.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 10h: The permission to move

**Status:** To Do

**Functionality added:** One unused installer file can be moved, and nothing else in the Windows folder.

**Risk:** High

**Prompt:**

> Do step 10h only, from `docs/phases/steps/PHASE10-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read "The safety exception" in section 11 and rule 3 in section 7 of `docs/PLAN.md`; `crates/safety/src/program_folder.rs` as the example.
>
> 1. Add a permission type in `safety` that only the check of step 10f can create. It names one file and is used up by one move.
> 2. Just before the move, repeat every check and compare the file's identity. Move by renaming. On any failure, the file stays.
> 3. Do not loosen the protection of the Windows folder. Test that the permission cannot be used for another path, another folder or a delete.
> 4. Test that a file which becomes used between the check and the move is kept.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 10i: Putting a file back

**Status:** To Do

**Functionality added:** A moved file can be put back exactly where it was.

**Risk:** High

**Prompt:**

> Do step 10i only, from `docs/phases/steps/PHASE10-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read "Removing files" in section 11 of `docs/PLAN.md`.
>
> 1. Check the record and the file's hash. Move it back by renaming. If something is already there, stop and say so.
> 2. Test that the path, contents and rights are the same as before. Test a missing record, a changed file, and a taken place.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 10j: Deleting held files

**Status:** To Do

**Functionality added:** Files that have waited long enough can be deleted for good.

**Risk:** High

**Prompt:**

> Do step 10j only, from `docs/phases/steps/PHASE10-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read "Removing files" in section 11 of `docs/PLAN.md`.
>
> 1. Delete only from the holding folder, only files with a valid record, through `safety`. Ask once for each batch.
> 2. Suggest it after 30 days. Never do it automatically. Only now does the space count as freed.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 10k: The helper's part

**Status:** To Do

**Functionality added:** The check and the moves run with administrator rights.

**Risk:** High

**Prompt:**

> Do step 10k only, from `docs/phases/steps/PHASE10-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `crates/apps/src/uninstall/helper.rs` and `message.rs`.
>
> 1. Add four requests: list unused installer files, move one, put one back, delete one held file. A file is named by its file name only, never by a path.
> 2. Before each move, the helper does the whole check again by itself.
> 3. Test with a pretend line. A wrong name, such as `..\x.msi`, must be refused.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 10l: The Installers tab

**Status:** To Do

**Functionality added:** Unused Windows installer files can be checked, moved and put back.

**Risk:** Low

**Prompt:**

> Do step 10l only, from `docs/phases/steps/PHASE10-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read "Screen" in section 11 of `docs/PLAN.md`, and `crates/app/src/demo_installers.rs`.
>
> 1. Connect the second group to the helper. The check starts only with the Check button. Nothing starts ticked.
> 2. Use the exact texts of section 11. Show the "Kept" and "Held files" lists.
> 3. Add `Feature::HeldInstallers`, written `held-installers`, off by default. Checking works without it. Moving does not.
> 4. In Review, use "Move to holding folder" with the note that it frees no space yet.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 10m: Phase 10 review

**Status:** To Do

**Functionality added:** The riskiest code has been checked by someone who did not write it.

**Risk:** High

**Prompt:** use the prompts in `docs/phases/review/PHASE10-REVIEW.md`, one after the other, each in a new chat. This step is Done when every part there is Done.

## Step 10n: On the real PC

**Status:** To Do

**Functionality added:** Files have really been moved, and every app can still be repaired and removed.

**Risk:** High

**First, you do this yourself:**

1. Do everything under "Before every test" in `docs/TESTING.md`.
2. **Copy the whole folder `C:\Windows\Installer` to another drive**, as administrator. It can be several gigabytes. Without this copy, do not do this test.
3. Install three MSI test apps. Update one if you can, and uninstall one.
4. Run PatchCleanerPS's own dry run and save its list. You run that tool, not the model. Never let it move or delete anything.
5. Start with `upkeepme.exe --try held-installers`. Press Check and compare the two lists. If UpkeepMe offers a file that PatchCleanerPS keeps, stop here and send the prompt.
6. Move **one** file. Restart. Put it back, and check that it is in its old place.
7. Move five files, then the rest. After each round, repair one test app and two of your own MSI programs, in Windows' list of installed apps.
8. Uninstall a test app. Then send the prompt below.
9. Keep the copy and the held files for at least a month. Problems can show up only at a program's next update.

**Prompt:**

> Do step 10n only, from `docs/phases/steps/PHASE10-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file.
>
> 1. Here are the results of my test, with both lists: (paste them).
> 2. Put counts and reasons in the results part of `docs/phases/review/PHASE10-REVIEW.md`, without app names. Explain every difference between the two lists in `docs/PARITY.md`.
> 3. If any app could not be repaired, updated or removed, do not set this step to Done. Find the cause and tell me to test again.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 10o: Switch it on

**Status:** To Do

**Functionality added:** Moving unused installer files works in the normal app.

**Risk:** High

**Prompt:**

> Do step 10o only, from `docs/phases/steps/PHASE10-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read step 10n in `docs/phases/review/PHASE10-REVIEW.md`, and `crates/app/src/allowed.rs`.
>
> 1. Check that step 10n is Done. If not, stop.
> 2. Add `Feature::HeldInstallers` to `ON_BY_DEFAULT`, and change its test.
> 3. Set Phase 10 to Done here and in `docs/PROGRESS.md`. Ask me to approve it.
>
> Then finish the step as `AGENTS.md` says, and stop.

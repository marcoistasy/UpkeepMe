# Phase 9 steps: Activity, Settings and joining up

**Status:** To Do

This phase connects what is left: settings that are saved, a real history, and the small actions on an app. At the end, no page shows invented data in normal mode.

How to use this file is explained under "Working through the steps" in `AGENTS.md`. Steps marked **Risk: High** can lose data or break the PC if they are wrong. Always send the check prompt after one of those.

## Rules for every step

1. A damaged settings file never stops the app. Only unreadable exclusions stop all deletion.
2. Every new file is written by `safety`, as a new file that is then swapped in.
3. Add no setting that section 8 of `docs/PLAN.md` does not name.
4. Do one step at a time, in order. Do only the step you were asked for.
5. Write each test first and show it failing.
6. A failed read is "unknown" with a reason. It is never empty, 0, false or gone.
7. Never do anything real on the development PC. See "Never on the real machine" in `AGENTS.md`.
8. If a step seems wrong or does not fit the code, stop and ask. Do not guess.

## Overview

| Step | Functionality added | Status |
|---|---|---|
| 9a | Choices in Settings are still there after a restart. | To Do |
| 9b | The theme, row height and what is scanned can be chosen. | To Do |
| 9c | The user can choose folders that UpkeepMe never touches. | To Do |
| 9d | The user can choose where projects are, and what Review starts with. | To Do |
| 9e | Everything UpkeepMe has done is listed by day. | To Do |
| 9f | Home suggests up to four useful things to do. | To Do |
| 9g | The details panel can open an app's folder, show its registry key and copy its name. | To Do |
| 9h | An app's own "Change" or "Repair" window can be opened. | To Do |
| 9i | A protected app can be unlocked, one at a time, with a clear warning. | To Do |
| 9j | Windows can make a restore point before a run. | To Do |
| 9k | Up to four quiet uninstalls can run side by side, if the user wants that. | To Do |
| 9l | Every page shows real data in normal mode. | To Do |
| 9m | The code has been checked by someone who did not write it. | To Do |
| 9n | The whole app has been used normally. | To Do |

## Step 9a: Saving settings

**Status:** To Do

**Functionality added:** Choices in Settings are still there after a restart.

**Risk:** High

**Prompt:**

> Do step 9a only, from `docs/phases/steps/PHASE9-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `crates/safety/src/app_cache_file.rs` and `export_file.rs`, and `crates/platform/src/json.rs`.
>
> 1. In `upkeepme-core`, define the settings with their defaults, and turn them into JSON and back. Unknown names in the file are kept when saving.
> 2. Write them through `safety` to `%LOCALAPPDATA%\UpkeepMe\settings.json`. Write a new file, then swap it in.
> 3. A damaged file is renamed to a backup, and the defaults are used. Say so once.
> 4. Test: missing, damaged, from a newer version, half written, and read-only.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 9b: Theme, density and sources

**Status:** To Do

**Functionality added:** The theme, row height and what is scanned can be chosen.

**Risk:** Low

**Prompt:**

> Do step 9b only, from `docs/phases/steps/PHASE9-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read "Settings" in section 8 of `docs/PLAN.md`, and `crates/app/src/demo_settings.rs`.
>
> 1. Make `crates/app/src/real_settings.rs`. Connect the theme (Windows, light, dark), the row density, the scan sources and the extra program folders.
> 2. Add a menu to the Apps heading that shows or hides the version, source and install date columns. The choice is saved too.
> 3. Each change works at once and is saved.
> 4. A source that is switched off is not scanned, and the Apps page says so.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 9c: Exclusions in Settings

**Status:** To Do

**Functionality added:** The user can choose folders that UpkeepMe never touches.

**Risk:** High

**Prompt:**

> Do step 9c only, from `docs/phases/steps/PHASE9-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `crates/safety/src/exclusions.rs` and `exclusions_text.rs`, and rule 10 in section 7 of `docs/PLAN.md`.
>
> 1. Show Mole's defaults, locked, and the user's own folders. Add and remove only the user's own.
> 2. Write the file through `safety`, then read it back and compare. If it differs, restore the old one and say so.
> 3. If the file cannot be read, show it clearly: "UpkeepMe will not delete anything until this is fixed", with the line number.
> 4. Test that a folder added here is refused by `remove_item` at once.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 9d: Project folders and defaults

**Status:** To Do

**Functionality added:** The user can choose where projects are, and what Review starts with.

**Risk:** Low

**Prompt:**

> Do step 9d only, from `docs/phases/steps/PHASE9-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `Get-SearchPaths` in `ref/mole/bin/purge.ps1`, and `crates/app/src/real_settings.rs`.
>
> 1. Connect the project folders and the log folder. The log folder only opens in Explorer. It cannot be changed.
> 2. Hide "parallel uninstalls" until step 9k has been decided.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 9e: Activity from the log

**Status:** To Do

**Functionality added:** Everything UpkeepMe has done is listed by day.

**Risk:** Low

**Prompt:**

> Do step 9e only, from `docs/phases/steps/PHASE9-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read "Activity" in section 8 of `docs/PLAN.md`, `crates/app/src/demo_activity.rs`, and `read_log` in `crates/safety/src/op_log_write.rs`.
>
> 1. Make `crates/app/src/real_activity.rs`. Read the log and its older file, group by run, then by day.
> 2. Opening a run lists every item with its result. Say how many lines were damaged, if any.
> 3. Freed space counts only what was deleted permanently. Show what went to the Recycle Bin separately.
> 4. Link to the Recycle Bin and to the registry backups.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 9f: Suggestions on Home

**Status:** To Do

**Functionality added:** Home suggests up to four useful things to do.

**Risk:** Low

**Prompt:**

> Do step 9f only, from `docs/phases/steps/PHASE9-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read "Home" in section 8 of `docs/PLAN.md`, and `crates/app/src/real_home.rs`.
>
> 1. Suggest only from finished scans and real readings: an almost full drive, a large cache, large apps not used for long, old installers, a failed run.
> 2. Each suggestion opens the right page with the right filter. It never starts anything.
> 3. Never use fear. Test each suggestion just above and just below its limit.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 9g: Actions on one app

**Status:** To Do

**Functionality added:** The details panel can open an app's folder, show its registry key and copy its name.

**Risk:** Low

**Prompt:**

> Do step 9g only, from `docs/phases/steps/PHASE9-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `BulkCrapUninstaller/Forms/Windows/` in `ref/bcu/source` for the list of actions, and step 7h.
>
> 1. Add a menu and the same buttons in the details: Open folder, Show in Registry Editor, Copy name, Copy uninstall command, Search the web.
> 2. Each opens one fixed Windows program with one checked value. Extend the one-starter test for exactly these calls.
> 3. Searching the web opens the browser with only the app's name. UpkeepMe itself never uses the network.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 9h: Modify or repair an app

**Status:** To Do

**Functionality added:** An app's own "Change" or "Repair" window can be opened.

**Risk:** High

**Prompt:**

> Do step 9h only, from `docs/phases/steps/PHASE9-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `crates/apps/src/uninstall/command.rs` and `one_app.rs`.
>
> 1. Build the command from the entry's modify command with the same rules as an uninstall command. For MSI, use `msiexec /i` with the product code.
> 2. It uses the same start, checks and administrator rules as an uninstall. It is refused during a run.
> 3. Test with a pretend PC. Never start one on this PC.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 9i: Unlocking one app

**Status:** To Do

**Functionality added:** A protected app can be unlocked, one at a time, with a clear warning.

**Risk:** High

**Prompt:**

> Do step 9i only, from `docs/phases/steps/PHASE9-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read the last row of section 5 in `docs/PLAN.md`, and `unlocked` in `crates/apps/src/uninstall/one_app.rs`.
>
> 1. Unlock works only from the app's details. Say what may stop working. It lasts until the next scan and is never saved.
> 2. A Store package that Windows depends on never unlocks.
> 3. Pass `unlocked` to `Approved::review` for that app only. Test that other apps stay locked.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 9j: Restore point

**Status:** To Do

**Functionality added:** Windows can make a restore point before a run.

**Risk:** High

**Prompt:**

> Do step 9j only, from `docs/phases/steps/PHASE9-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `BulkCrapUninstaller/Functions/Tools/SystemRestore.cs` in `ref/bcu/source`, and "Restore point" in section 5 of `docs/PLAN.md`.
>
> 1. Add one helper request that makes a restore point through `SRSetRestorePointW`. Check afterwards that it really exists, because Windows may skip one within 24 hours of the last.
> 2. Show the switch in Review again. It is off by default, and the choice is remembered.
> 3. If there is no restore point, say so and ask whether to go on. Nothing runs before the answer.
> 4. Test with a pretend line: made, skipped, failed, and declined.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 9k: Several uninstalls at once

**Status:** To Do

**Functionality added:** Up to four quiet uninstalls can run side by side, if the user wants that.

**Risk:** High

**Good to know:**

- This step is optional. Ask the user first. If the answer is no, change section 5 of `docs/PLAN.md` to "always one at a time", and set this step to Done.

**Prompt:**

> Do step 9k only, from `docs/phases/steps/PHASE9-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `UninstallTools/Uninstaller/BulkUninstallTask.cs` in `ref/bcu/source`, and `crates/apps/src/uninstall/queue.rs`.
>
> 1. First ask me whether I want this. Stop until I answer.
> 2. If I do: port BCU's collision rules. Two MSI uninstalls never run together, nor two apps with the same publisher or folder. Only quiet ones run side by side.
> 3. One is the default. Every old test must still pass with one.
> 4. Pause, Stop, Skip and End must still work for each app. Test every rule with the pretend PC.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 9l: No invented data left

**Status:** To Do

**Functionality added:** Every page shows real data in normal mode.

**Risk:** Low

**Prompt:**

> Do step 9l only, from `docs/phases/steps/PHASE9-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `docs/PARITY.md` and `crates/app/src/main.rs`.
>
> 1. Remove `mark_pages_not_ready` and everything that says "arrives in the next phase".
> 2. Add a test that normal mode cannot reach any `demo_` file, and that demo mode cannot reach any `real_` file.
> 3. Go through `docs/PARITY.md`. Every row is tested, or has a written reason. List the ones that are not, and ask me.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 9m: Phase 9 review

**Status:** To Do

**Functionality added:** The code has been checked by someone who did not write it.

**Risk:** Low

**Prompt:** use the prompts in `docs/phases/review/PHASE9-REVIEW.md`, one after the other, each in a new chat. This step is Done when every part there is Done.

## Step 9n: Use it for a day

**Status:** To Do

**Functionality added:** The whole app has been used normally.

**Risk:** Low

**First, you do this yourself:**

1. Do everything under "Before every test" in `docs/TESTING.md`.
2. Use every page once. Change each setting, restart the app, and check that it stayed.
3. Exclude a folder, and check that it cannot be cleaned or recycled.
4. Uninstall a test app with UpkeepMe's own restore point. Check in Windows that the restore point exists.
5. Look at Activity. Does it list everything you did?
6. Then send the prompt below.

**Prompt:**

> Do step 9n only, from `docs/phases/steps/PHASE9-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file.
>
> 1. Here is what I found: (paste it).
> 2. Put it in the results part of `docs/phases/review/PHASE9-REVIEW.md`. Fix each problem with a failing test first.
> 3. When nothing is left, set Phase 9 to Done here and in `docs/PROGRESS.md`. Ask me to approve it.
>
> Then finish the step as `AGENTS.md` says, and stop.

# Phase 4 steps: Uninstalling

**Status:** To Do

Steps 4a to 4g-3 are done. Their prompts are short versions, kept as a record. Continue at the first step that says To Do.

How to use this file is explained under "Working through the steps" in `AGENTS.md`. Steps marked **Risk: High** can lose data or break the PC if they are wrong. Always send the check prompt after one of those.

## Rules for every step

1. **Nothing real is uninstalled before step 4i.** Until step 4j, a real run needs the switch `--try uninstall`, and only the user may use it, in a virtual machine.
2. Tests use `Outside` with a pretend PC and a pretend clock, as in `crates/apps/src/uninstall_run_tests.rs`. A test that starts a real process may start only the test program itself.
3. Only `platform/src/process_family.rs` may start or end a program, and only `platform/src/elevation.rs` may show Windows' administrator prompt. Only `apps/src/uninstall/real.rs` may call either. `one_starter_tests.rs` checks this.
4. Never build a command from text that the UI or another process sends. A command comes from the registry entry, read at that moment.
5. An app is removed only when its uninstall entry is gone. An entry that could not be read is not gone.
6. Never end a process without a click. Never run an uninstaller twice by itself.
7. Do one step at a time, in order. Do only the step you were asked for.
8. Write each test first and show it failing.
9. A failed read is "unknown" with a reason. It is never empty, 0, false or gone.
10. Never do anything real on the development PC. See "Never on the real machine" in `AGENTS.md`.
11. If a step seems wrong or does not fit the code, stop and ask. Do not guess.

## Overview

| Step | Functionality added | Status |
|---|---|---|
| 4a | For each app, UpkeepMe knows exactly which program would remove it, or why none can. | Done |
| 4b | UpkeepMe notices when an uninstaller has really finished, even if it starts other programs. | Done |
| 4c | One app is uninstalled, and UpkeepMe proves that it is gone. | Done |
| 4d | Several apps are uninstalled one after another, with pause, stop, skip and end. | Done |
| 4e | Store apps and optional Windows Features can be removed too. | Done |
| 4f | Apps installed for all users can be removed after one Windows prompt. | Done |
| 4g-1 | The Review sheet shows the real apps, how each will go, and what cannot be removed. | Done |
| 4g-2 | The user can watch a run, and pause, stop, skip or end it. | Done |
| 4g-3 | After a run, the user sees what was removed, what was not, and why. Every uninstall is in the log. | Done |
| 4g-4 | A scan in the background no longer changes the Review sheet while you read it. | Done |
| 4g-5 | Features that change the PC stay off until they have been tested. Uninstalling can be switched on for one start. | Done |
| 4g-6 | Nothing new for the user. The code is easier to work on. | Done |
| 4h | The uninstall code has been checked by someone who did not write it. | Done |
| 4h-1 | Small faults from the first trial run are gone. | To Do |
| 4i | UpkeepMe has really removed five kinds of app, and nothing else changed. | To Do |
| 4j | Uninstalling works in the normal app, without a test switch. | To Do |

## Step 4a: The exact command

**Status:** Done

**Functionality added:** For each app, UpkeepMe knows exactly which program would remove it, or why none can.

**Risk:** High

**Good to know:**

- Code: `crates/apps/src/uninstall/command.rs`.
- Stricter than Mole: a program without a folder is looked for only in Windows' folder (and `winget` in its one place), a network path is refused, and only an `.exe` is started.

**Prompt:**

> Do step 4a only, from `docs/phases/steps/PHASE4-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `ref/mole/bin/uninstall.ps1` (`Get-UninstallLaunch`).
>
> 1. Port Mole's rules for MSI, Inno Setup, NSIS and Steam. Never use a shell. Return the exact program and arguments, or the reason there is none.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 4b: Following a program

**Status:** Done

**Functionality added:** UpkeepMe notices when an uninstaller has really finished, even if it starts other programs.

**Risk:** High

**Good to know:**

- Code: `crates/platform/src/process_family.rs`. The program starts paused, is put in a job object, and only then runs.

**Prompt:**

> Do step 4b only, from `docs/phases/steps/PHASE4-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `ref/bcu/source/UninstallTools/Uninstaller/BulkUninstallEntry.cs`.
>
> 1. Start a program in a Windows job object, and report how many of its programs still run and how busy they are.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 4c: One app

**Status:** Done

**Functionality added:** One app is uninstalled, and UpkeepMe proves that it is gone.

**Risk:** High

**Good to know:**

- Code: `crates/apps/src/uninstall/one_app.rs` and `result.rs`.
- An MSI uninstall never "looks stuck", because the Windows Installer service does the work. It can be ended but not skipped.
- Exit codes 3010, 1641, 1602, 1605 and 1618 count for every kind of uninstaller, because the bundles around MSI packages pass them on.
- A merged app runs one command, from the entry its details came from.

**Prompt:**

> Do step 4c only, from `docs/phases/steps/PHASE4-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read the Phase 4 part of `docs/PLAN.md`.
>
> 1. Read the entry again, compare the command with the reviewed one, start it once, follow it, then check the entry.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 4d: The queue

**Status:** Done

**Functionality added:** Several apps are uninstalled one after another, with pause, stop, skip and end.

**Risk:** High

**Good to know:**

- Code: `crates/apps/src/uninstall/queue.rs`. Every app gets exactly one `Finished` event, also when the run stops early.

**Prompt:**

> Do step 4d only, from `docs/phases/steps/PHASE4-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `SortIntelligently` in `ref/bcu/source/BulkCrapUninstaller/Functions/AppUninstaller.cs`.
>
> 1. Port BCU's order. Run one app at a time. Stop finishes the current app and starts no other.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 4e: Store apps and Windows Features

**Status:** Done

**Functionality added:** Store apps and optional Windows Features can be removed too.

**Risk:** High

**Good to know:**

- Code: `crates/platform/src/store_removal.rs` and `crates/apps/src/uninstall/package.rs`.
- A package whose manifest cannot be read is listed but not removed. An updated package is "changed since review", not "removed".
- Scoop and Chocolatey are left out of version 1. They answer `NotSupportedYet`. The user confirmed this.

**Prompt:**

> Do step 4e only, from `docs/phases/steps/PHASE4-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `Test-RemovableAppxManifest` in `ref/mole/bin/uninstall.ps1`.
>
> 1. Remove a Store app by its exact full package name, for the current user. Turn a feature off with `Dism.exe`. Read the package again just before.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 4f: The administrator helper

**Status:** Done

**Functionality added:** Apps installed for all users can be removed after one Windows prompt.

**Risk:** High

**Good to know:**

- Code: `crates/helper`, `crates/apps/src/uninstall/helper.rs` and `message.rs`, `crates/platform/src/pipe.rs` and `elevation.rs`.
- The helper accepts a registry key or a feature name, never a command. The reviewed command is only compared with the one it builds itself.
- It starts only `msiexec` with a product code, `Dism.exe` for a feature, and programs in Program Files or `ProgramData\Package Cache`. Anything else gets Windows' own prompt, one for each app.
- Steam never runs as administrator. If the app closes, the helper starts nothing more. If the helper closes, the run stops.
- `cargo run` builds only the app. Run `cargo build` first, so that `upkeepme-helper.exe` is beside it.

**Prompt:**

> Do step 4f only, from `docs/phases/steps/PHASE4-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read "Administrator rights" in section 6 of `docs/PLAN.md`.
>
> 1. Build the helper and its pipe as section 6 describes. Both sides check who is at the other end.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 4g-1: The real Review sheet

**Status:** Done

**Functionality added:** The Review sheet shows the real apps, how each will go, and what cannot be removed.

**Risk:** Low

**Good to know:**

- Commit: "Step 4g part 1". Code: `crates/app/src/real_review.rs`.
- Only `RealApps::start` supplies the real PC, `ThisPc::new()`. Everything else gets it from a factory, so tests can pass a pretend one.
- Scoop and Chocolatey apps cannot be ticked, and their details say why.

**Prompt:**

> Do step 4g-1 only, from `docs/phases/steps/PHASE4-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `crates/apps/src/uninstall/one_app.rs`, and "The tray, Review and Run" in section 8 of `docs/PLAN.md`.
>
> 1. Check every ticked app with `Approved::review` on a worker thread. Show approved apps in run order, and the others with their reason.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 4g-2: The real Run view

**Status:** Done

**Functionality added:** The user can watch a run, and pause, stop, skip or end it.

**Risk:** High

**Good to know:**

- Commit: "Step 4g part 2". Code: `crates/app/src/real_run.rs`, and the words for every result in `crates/app/src/outcome_words.rs`.
- Only an `Event` changes a row. The buttons only call `Controls`.
- No real run can start yet: `RealApps::start` passes no run factory. Only tests pass one.

**Prompt:**

> Do step 4g-2 only, from `docs/phases/steps/PHASE4-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `crates/apps/src/uninstall/queue.rs` and `result.rs`.
>
> 1. Run the approved apps on one new thread with one `Outside`. Send each event to the window in order, and drop events from an older run.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 4g-3: Finished, the log and a new scan

**Status:** Done

**Functionality added:** After a run, the user sees what was removed, what was not, and why. Every uninstall is in the log.

**Risk:** High

**Good to know:**

- Commit: "Step 4g part 3". Code: `crates/app/src/real_run.rs`, and `LogAction::Uninstalled` in `crates/safety/src/op_log.rs`.
- "Try with its own window" is offered only here, after `Failed` or `StillInstalled`. It opens the Review sheet and never starts by itself.

**Prompt:**

> Do step 4g-3 only, from `docs/phases/steps/PHASE4-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `crates/safety/src/op_log.rs` and `crates/app/src/real_run.rs`.
>
> 1. Show the results, write one log record for each app, and scan again when the run ends.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 4g-4: The Review sheet stays as it is

**Status:** Done

**Functionality added:** A scan in the background no longer changes the Review sheet while you read it.

**Risk:** High

**Good to know:**

- Found in an outside check: lines 1 and 2 were proven with tests that fail today. They matter as soon as Run is switched on, because a new scan starts after every run.

**Prompt:**

> Do step 4g-4 only, from `docs/phases/steps/PHASE4-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `apply` and `push_tray` in `crates/app/src/real_apps.rs`, and `open`, `deliver`, `try_window`, `deliver_try` and `run_button` in `crates/app/src/real_review.rs`.
>
> 1. Every scan update calls `push_tray`, which switches the Run button off and changes the sheet's label and totals. While the Review sheet is open, a scan update may change only the tray. Test it: open Review, scan again, and check that the rows, the total and the Run button are the same.
> 2. If the user closes the sheet while "Try with its own window" is still checking, `deliver_try` opens it again. Give every check a number, in `open` and in `try_window`. An answer that is not for the newest check, or that arrives after the sheet was closed, is dropped. Test both.
> 3. With a run factory but no approved app, the Run button says "Uninstalling is not switched on yet". It must say "Nothing here can be uninstalled".
> 4. If `safety` can name no log file, `run_jobs` writes nothing and says nothing. Count that as a lost log, so that the Finished screen says so.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 4g-5: The switch for real changes

**Status:** Done

**Functionality added:** Features that change the PC stay off until they have been tested. Uninstalling can be switched on for one start.

**Risk:** High

**Prompt:**

> Do step 4g-5 only, from `docs/phases/steps/PHASE4-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `crates/app/src/main.rs`, `demo_state.rs`, `RealApps::start` in `real_apps.rs`, and `no_this_pc_for_window_anywhere_in_the_app_crate` in `real_run_tests.rs`.
>
> 1. Make `crates/app/src/allowed.rs` with an enum `Feature` with one value, `Uninstall`, written `uninstall`, and a constant list `ON_BY_DEFAULT`, which is empty. Test that the list is exactly that.
> 2. Add `--try <name>`, which can be given more than once. It switches one feature on for this start only. An unknown name, or `--try` together with `--demo`, stops the app with a message.
> 3. While a feature is on through `--try`, the window title ends with "(testing: uninstall)".
> 4. Only when `Feature::Uninstall` is on, `RealApps::start` passes a run factory that makes `ThisPc::for_window(window)`. Otherwise it still passes `None`. Put this choice in a small function, and test both answers without starting anything.
> 5. Change the test named above: `ThisPc::for_window` may appear in `real_apps.rs` and nowhere else. This is the only old test you may change.
> 6. In `records.rs`, the details of a Store app say "Uninstalling arrives in the next phase". Say "Quietly" for a live Store app, and "Waiting for the scan" for a saved row.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 4g-6: Smaller files

**Status:** Done

**Functionality added:** Nothing new for the user. The code is easier to work on.

**Risk:** Low

**Prompt:**

> Do step 4g-6 only, from `docs/phases/steps/PHASE4-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `crates/app/src/real_apps.rs`, `real_run.rs`, `real_review.rs` and `real_run_tests.rs`.
>
> 1. These files are much longer than 500 lines. Split them by subject, such as the Finished screen out of `real_run.rs`, and the tests by part.
> 2. Only move code. Change no behaviour, no text and no test's meaning. The number of tests stays the same.
> 3. Tests that read source files by name must still find the moved code.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 4h: Phase 4 review

**Status:** Done

**Functionality added:** The uninstall code has been checked by someone who did not write it.

**Risk:** Low

**Prompt:** use the prompts in `docs/phases/review/PHASE4-REVIEW.md`, one after the other, each in a new chat. This step is Done when every part there is Done.

## Step 4h-1: Faults from the trial run

**Status:** To Do

**Functionality added:** Small faults from the first trial run are gone.

**Risk:** Low

**Good to know:**

- The trial run is described under "Trial run without Windows" in `docs/phases/review/PHASE4-REVIEW.md`.

**Prompt:**

> Do step 4h-1 only, from `docs/phases/steps/PHASE4-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `crates/app/ui/review.slint`, `crates/app/src/real_run/jobs.rs`, `crates/apps/src/uninstall/real.rs` and `crates/apps/src/directory.rs`.
>
> 1. On the real Review sheet, the Uninstall button fills half the footer. The text that took up the space is hidden with the restore point. Put an empty stretching element there, so that both buttons keep their own width on the right.
> 2. On the Review sheet, the reason why an app cannot be removed is cut off with "...". An app without a method may use that column too, and the reason may take two lines.
> 3. Closing the app during a run leaves no trace of the uninstaller that was started. Write a log record when an app starts: add `LogAction::Started`, written as "started" and read back. Old log lines must still read. The record for the result stays as it is.
> 4. UpkeepMe lists its own folder as an app that is not registered. Leave out the folder that `upkeepme.exe` runs from. Pass that folder in, so that a test can use a pretend one.
> 5. If a release build is not in Program Files, a machine-wide app fails with "the helper did not answer". Say "UpkeepMe must be installed in Program Files for this". The app can know this before it starts the helper, so Windows' prompt must not appear at all. Use the same check as the helper, in one place.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 4i: Real uninstalls in a virtual machine

**Status:** To Do

**Functionality added:** UpkeepMe has really removed five kinds of app, and nothing else changed.

**Risk:** High

**First, you do this yourself:**

1. Make a virtual machine with Windows 11 and take a snapshot. Windows Sandbox is not enough: it has no Store and cannot restart.
2. On your PC, run `cargo build --release`. Copy `upkeepme.exe` and `upkeepme-helper.exe` into `C:\Program Files\UpkeepMe` in the virtual machine. If the app does not start, install Microsoft's Visual C++ Redistributable (x64) there.
3. Install at least one app of each kind: MSI, Inno Setup, NSIS, Store, and one installed only for your user. Install a sixth one to cancel.
4. Start it with `upkeepme.exe --try uninstall`. Uninstall all six in one run. When the sixth one asks, cancel it. If it never asks, cancel it with "Try with its own window" in another run.
5. Install an app with an uninstaller that waits for an answer, and leave its window alone for a minute. "Looks stuck" must appear. Try Keep waiting, then End.
6. Uninstall one more machine-wide app, and say No to Windows' prompt. It must say so, and the app must still be there.
7. Restart the virtual machine. Check that the other apps still work.
8. Write down for each app: its kind, what UpkeepMe said, and whether it is really gone. Then send the prompt below.

**Prompt:**

> Do step 4i only, from `docs/phases/steps/PHASE4-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file.
>
> 1. Here are the results of my virtual machine test: (paste them).
> 2. Put them in the results part of `docs/phases/review/PHASE4-REVIEW.md`. Use kinds of app, not names.
> 3. For each difference between what UpkeepMe said and what happened, find the cause in the code. Write a failing test with a pretend PC, then fix it.
> 4. Do not set this step to Done if an app was called removed and was not. Tell me to test again.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 4j: Switch uninstalling on

**Status:** To Do

**Functionality added:** Uninstalling works in the normal app, without a test switch.

**Risk:** High

**Prompt:**

> Do step 4j only, from `docs/phases/steps/PHASE4-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read step 4i in `docs/phases/review/PHASE4-REVIEW.md`, and `crates/app/src/allowed.rs`.
>
> 1. Check that step 4i is Done and that its results show all five kinds removed. If not, stop.
> 2. Add `Feature::Uninstall` to `ON_BY_DEFAULT`, and change its test. Remove the words "not switched on yet".
> 3. Update the comments that say nothing calls the uninstall code.
> 4. Set Phase 4 to Done in this file and in `docs/PROGRESS.md`. Ask me to approve the phase before Phase 5.
>
> Then finish the step as `AGENTS.md` says, and stop.

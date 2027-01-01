# Phase 8 steps: Tune-up, Startup and Status

**Status:** To Do

This phase makes three pages real: Tune-up, Startup, and the live readings on Home. They share little code, so the steps are in three groups.

How to use this file is explained under "Working through the steps" in `AGENTS.md`. Steps marked **Risk: High** can lose data or break the PC if they are wrong. Always send the check prompt after one of those.

## Rules for every step

1. Nothing real is changed before step 8s. Tests use fakes, or a test key under the current user.
2. Never reset Winsock, and never rebuild the search index, icon, font or Store caches.
3. Disabling a startup item never deletes it. It must be possible to undo.
4. A reading that failed is "unknown". It is never 0, and it never counts as healthy.
5. Do one step at a time, in order. Do only the step you were asked for.
6. Write each test first and show it failing.
7. A failed read is "unknown" with a reason. It is never empty, 0, false or gone.
8. Never do anything real on the development PC. See "Never on the real machine" in `AGENTS.md`.
9. If a step seems wrong or does not fit the code, stop and ask. Do not guess.

## Overview

| Step | Functionality added | Status |
|---|---|---|
| 8a | Tune-up knows its tasks, what each does, and when each last ran. | To Do |
| 8b | UpkeepMe knows whether a drive is healthy and whether the PC is plugged in. | To Do |
| 8c | Tune-up can report drive health, waiting Windows updates and the state of the system image. | To Do |
| 8d | The DNS and ARP caches can be emptied. | To Do |
| 8e | Windows' own drive optimisation can be run safely. | To Do |
| 8f | Windows' system files can be checked, with a clear result in every language. | To Do |
| 8g | The Tune-up page runs the real tasks and remembers when they last ran. | To Do |
| 8h | Programs that start with Windows are listed, with their real state. | To Do |
| 8i | Apps that start through the Task Scheduler are listed. | To Do |
| 8j | Background services that are not from Microsoft are listed. | To Do |
| 8k | A startup item can be switched off and on again, as in Task Manager. | To Do |
| 8l | Scheduled tasks and services can be switched off and on again. | To Do |
| 8m | The Startup page shows and switches the real items. | To Do |
| 8n | Processor, memory and network use are read every second. | To Do |
| 8o | Drive space, battery, uptime and the busiest programs are read. | To Do |
| 8p | The PC gets a score, and every point lost has a reason. | To Do |
| 8q | Home shows the real state of this PC. | To Do |
| 8r | The code has been checked by someone who did not write it. | To Do |
| 8s | Tasks and startup switches have really been used, and can be undone. | To Do |
| 8t | Tune-up and Startup work in the normal app. | To Do |

## Step 8a: The list of tasks

**Status:** To Do

**Functionality added:** Tune-up knows its tasks, what each does, and when each last ran.

**Risk:** Low

**Prompt:**

> Do step 8a only, from `docs/phases/steps/PHASE8-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read "Tune-up" in section 8 of `docs/PLAN.md`, and `ref/mole/.claude/rules/optimize.md`.
>
> 1. In `crates/care`, define a task: name, what it does, usual time, needs administrator rights, and whether it only reads or changes something.
> 2. Add the tasks of this phase without their work. Results are: fine, found a problem, skipped with a reason, failed, unknown.
> 3. SFC is never part of "Run selected" unless it was ticked by hand.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 8b: Drive health and power

**Status:** To Do

**Functionality added:** UpkeepMe knows whether a drive is healthy and whether the PC is plugged in.

**Risk:** High

**Prompt:**

> Do step 8b only, from `docs/phases/steps/PHASE8-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `Test-DiskHealth`, `Test-MoleDiskPowerReady` and `Get-MoleExtraTrimVolumes` in `ref/mole/bin/optimize.ps1`; `crates/platform/src/features.rs` for how we use WMI.
>
> 1. Read drives, disks and partitions through WMI (`ROOT\Microsoft\Windows\Storage`), and batteries as Mole does. Reuse the WMI code we have.
> 2. Port the three functions as pure rules over those readings. No battery means a desktop. Unknown power means "not plugged in".
> 3. Turn the matching tests in `ref/mole/tests/Optimize.Tests.ps1` into Rust tests.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 8c: Checks that only read

**Status:** To Do

**Functionality added:** Tune-up can report drive health, waiting Windows updates and the state of the system image.

**Risk:** Low

**Prompt:**

> Do step 8c only, from `docs/phases/steps/PHASE8-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `Test-WindowsUpdate` and `Test-SystemImage` in `ref/mole/bin/optimize.ps1`.
>
> 1. Windows Update: ask the local list only, never online, and give up after 5 seconds. Incomplete means unknown, not "no updates".
> 2. System image: only the quick health check. It needs the helper. If a repair is needed, show the command and explain it. Never run it.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 8d: Network tasks

**Status:** To Do

**Functionality added:** The DNS and ARP caches can be emptied.

**Risk:** High

**Prompt:**

> Do step 8d only, from `docs/phases/steps/PHASE8-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `Clear-DnsCache` and `Optimize-Network` in `ref/mole/bin/optimize.ps1`, and `crates/platform/src/tool_run.rs` from step 6j.
>
> 1. DNS: `ipconfig.exe /flushdns` from the system folder, as a normal user. ARP: `netsh.exe interface ip delete arpcache`, in the helper.
> 2. Both are fixed commands through `tool_run.rs`. Judge by the exit code, because the text is translated.
> 3. The helper gets one request: run the tune-up task with this name.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 8e: Optimising drives

**Status:** To Do

**Functionality added:** Windows' own drive optimisation can be run safely.

**Risk:** High

**Prompt:**

> Do step 8e only, from `docs/phases/steps/PHASE8-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `Optimize-DiskDrive` and `Invoke-MoleExtraRetrim` in `ref/mole/bin/optimize.ps1`, and step 8b.
>
> 1. In the helper, call Windows' own `Optimize` on the system drive, and only a retrim on other drives that pass `Get-MoleExtraTrimVolumes`.
> 2. Never start it on a drive with a known problem, or on battery. The helper repeats both checks.
> 3. Never defragment another drive. Test every refusal with fake readings.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 8f: System File Checker

**Status:** To Do

**Functionality added:** Windows' system files can be checked, with a clear result in every language.

**Risk:** High

**Prompt:**

> Do step 8f only, from `docs/phases/steps/PHASE8-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `Test-SystemFiles`, `Get-CbsLogLength`, `Read-SfcCbsVerdict` and `ConvertTo-SfcCbsVerdict` in `ref/mole/bin/optimize.ps1`.
>
> 1. Run `sfc.exe /scannow` in the helper. Read the result only from the `[SR]` lines that `CBS.log` gained since the start.
> 2. A log that is shorter than before, unreadable or without a finished pass proves nothing. Say "could not tell".
> 3. Turn Mole's tests for this into Rust tests with invented log files.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 8g: The Tune-up page

**Status:** To Do

**Functionality added:** The Tune-up page runs the real tasks and remembers when they last ran.

**Risk:** Low

**Prompt:**

> Do step 8g only, from `docs/phases/steps/PHASE8-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `crates/app/src/demo_tuneup.rs` and steps 8a to 8f.
>
> 1. Make `crates/app/src/real_tuneup.rs`. Tasks that change something need `Feature::TuneUp`, written `tuneup`, which is off by default. Checks that only read work without it.
> 2. One task at a time, on a worker thread. Each result is a sentence.
> 3. Write each run to the log. Read "last ran" from the log.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 8h: Startup items

**Status:** To Do

**Functionality added:** Programs that start with Windows are listed, with their real state.

**Risk:** Low

**Prompt:**

> Do step 8h only, from `docs/phases/steps/PHASE8-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `Normal/StartupEntryFactory.cs`, `Normal/NewStartupDisable.cs` and `Normal/StartupEntry.cs` in `ref/bcu/source/UninstallTools/Startup`.
>
> 1. Read the Run and RunOnce keys and both startup folders. Read the on/off state from the `StartupApproved` keys: a first byte of 2, or no value, means on.
> 2. Show the name, the command, the program's publisher, and where it starts from. Mark an item whose program is gone.
> 3. Never write in this step. Test with fakes: on, off, no state, an empty command, and a missing program.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 8i: Scheduled tasks

**Status:** To Do

**Functionality added:** Apps that start through the Task Scheduler are listed.

**Risk:** Low

**Prompt:**

> Do step 8i only, from `docs/phases/steps/PHASE8-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `Task/TaskEntryFactory.cs` in `ref/bcu/source/UninstallTools/Startup`.
>
> 1. Read the tasks through the Windows Task Scheduler interface in `platform`. Show only tasks that run at sign-in or start-up and are not Microsoft's.
> 2. BCU reads only the top folder. Read the folders below it too, and note the difference in `docs/PARITY.md`.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 8j: Services

**Status:** To Do

**Functionality added:** Background services that are not from Microsoft are listed.

**Risk:** Low

**Prompt:**

> Do step 8j only, from `docs/phases/steps/PHASE8-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `Service/ServiceEntryFactory.cs` in `ref/bcu/source/UninstallTools/Startup`.
>
> 1. Read the services through the Windows service functions in `platform`, with their start type. Leave out drivers and services whose program is in the Windows folder.
> 2. A service whose program has Microsoft as its publisher is not shown.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 8k: Switching startup items off

**Status:** To Do

**Functionality added:** A startup item can be switched off and on again, as in Task Manager.

**Risk:** High

**Prompt:**

> Do step 8k only, from `docs/phases/steps/PHASE8-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `GetStartupApprovedKey` and `SetDisabled` in `Normal/NewStartupDisable.cs`.
>
> 1. In `safety`, add the only function that writes a `StartupApproved` value. It writes BCU's 12 bytes for on and off, and nothing else.
> 2. Read the item again first. If it changed, do nothing and say so. Never delete or change the Run value itself.
> 3. Items for all users go through the helper, named by their key and value name. The helper checks that they exist.
> 4. Test with a test key under the current user, and with a pretend line.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 8l: Switching tasks and services off

**Status:** To Do

**Functionality added:** Scheduled tasks and services can be switched off and on again.

**Risk:** High

**Prompt:**

> Do step 8l only, from `docs/phases/steps/PHASE8-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `Task/TaskEntry.cs` and `Service/ServiceEntryFactory.cs` in `ref/bcu/source/UninstallTools/Startup`.
>
> 1. A task is enabled or disabled. It is never deleted. A service changes its start type to Disabled. Save the old start type first, so that Undo restores exactly that one.
> 2. Never stop a running service. Say "Takes effect after a restart".
> 3. Refuse a service whose program is in the Windows folder, and one that another service needs.
> 4. Both need the helper. It repeats every check.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 8m: The Startup page

**Status:** To Do

**Functionality added:** The Startup page shows and switches the real items.

**Risk:** Low

**Prompt:**

> Do step 8m only, from `docs/phases/steps/PHASE8-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `crates/app/src/demo_startup.rs` and steps 8h to 8l.
>
> 1. Make `crates/app/src/real_startup.rs`. The switches need `Feature::Startup`, written `startup`, which is off by default.
> 2. A switch changes only after Windows has accepted it. Offer Undo. Nothing asks for confirmation.
> 3. A list that failed is named. The others stay.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 8n: Fast readings

**Status:** To Do

**Functionality added:** Processor, memory and network use are read every second.

**Risk:** Low

**Prompt:**

> Do step 8n only, from `docs/phases/steps/PHASE8-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `cmd/status/metrics_windows.go` and `metrics.go` in `ref/mole`.
>
> 1. In `platform`, read processor, memory, disk and network activity. In `crates/care`, turn two readings into a rate.
> 2. A first reading has no rate. A counter that went backwards gives "unknown", not a huge number. Two readings closer than 100 ms give no rate.
> 3. Turn Mole's tests for these calculations into Rust tests.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 8o: Slow readings and programs

**Status:** To Do

**Functionality added:** Drive space, battery, uptime and the busiest programs are read.

**Risk:** Low

**Prompt:**

> Do step 8o only, from `docs/phases/steps/PHASE8-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `collection.go`, `process_watch.go` and `metrics_windows.go` in `ref/mole/cmd/status`.
>
> 1. Read the programs every second and the slow readings every 30 seconds, as `collection.go` plans it.
> 2. Stop all readings while the window is minimised or another page is open.
> 3. A battery's health stays unknown unless every battery was read.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 8p: The health score

**Status:** To Do

**Functionality added:** The PC gets a score, and every point lost has a reason.

**Risk:** Low

**Prompt:**

> Do step 8p only, from `docs/phases/steps/PHASE8-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read `cmd/status/metrics_health.go` and `metrics_health_test.go` in `ref/mole`.
>
> 1. Port `calculateHealthScore` and `batteryHealthLabel` exactly, in `upkeepme-core`. Copy every number from the file.
> 2. Turn each of Mole's tests for the score into a Rust test with the same numbers.
> 3. If a reading it needs is unknown, leave that part out and say which one.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 8q: Home

**Status:** To Do

**Functionality added:** Home shows the real state of this PC.

**Risk:** Low

**Prompt:**

> Do step 8q only, from `docs/phases/steps/PHASE8-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read "Home" in section 8 of `docs/PLAN.md`, and `crates/app/src/demo_home.rs`.
>
> 1. Make `crates/app/src/real_home.rs`: the sentence, the readings with 60 seconds of history, the five busiest programs, and the score with its reasons.
> 2. Suggestions come only from finished scans and real readings. At most four. With nothing to say, show none.
> 3. With Home open and nothing else running, the app uses less than 1 percent of the processor. Ask me to check it in Task Manager.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 8r: Phase 8 review

**Status:** To Do

**Functionality added:** The code has been checked by someone who did not write it.

**Risk:** Low

**Prompt:** use the prompts in `docs/phases/review/PHASE8-REVIEW.md`, one after the other, each in a new chat. This step is Done when every part there is Done.

## Step 8s: Try it on the real PC

**Status:** To Do

**Functionality added:** Tasks and startup switches have really been used, and can be undone.

**Risk:** High

**First, you do this yourself:**

1. Do everything under "Before every test" in `docs/TESTING.md`.
2. Install two test apps that start with Windows, and one that adds a service. Take a picture of the Startup page in Task Manager.
3. Start with `upkeepme.exe --try tuneup --try startup`. Run each task once, one at a time. SFC can take 15 minutes. Plug a laptop in first.
4. Switch off **only the test apps**. Check in Task Manager that they show Disabled. Restart, and check that they did not start.
5. Switch them on again. Restart, and check that they started. Compare the Startup page with your picture.
6. If Task Manager and UpkeepMe ever disagree about an item, write it down.
7. Then send the prompt below.

**Prompt:**

> Do step 8s only, from `docs/phases/steps/PHASE8-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file.
>
> 1. Here are the results of my test: (paste them).
> 2. Put them in the results part of `docs/phases/review/PHASE8-REVIEW.md`. Fix each problem with a failing test first.
> 3. If something could not be switched on again, do not set this step to Done. Tell me to test again.
>
> Then finish the step as `AGENTS.md` says, and stop.

## Step 8t: Switch them on

**Status:** To Do

**Functionality added:** Tune-up and Startup work in the normal app.

**Risk:** High

**Prompt:**

> Do step 8t only, from `docs/phases/steps/PHASE8-STEPS.md`. Read `AGENTS.md` and the rules at the top of that file. Then read step 8s in `docs/phases/review/PHASE8-REVIEW.md`, and `crates/app/src/allowed.rs`.
>
> 1. Check that step 8s is Done. If not, stop.
> 2. Add `TuneUp` and `Startup` to `ON_BY_DEFAULT`, and change its test.
> 3. Set Phase 8 to Done here and in `docs/PROGRESS.md`. Ask me to approve it.
>
> Then finish the step as `AGENTS.md` says, and stop.

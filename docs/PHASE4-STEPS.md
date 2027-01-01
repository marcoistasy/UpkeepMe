# Phase 4 steps: Uninstalling

This file splits Phase 4 of `PLAN.md` into steps. Do one step per session, in order. `PLAN.md` and `AGENTS.md` still apply in full. If this file and `PLAN.md` disagree, stop and ask the user.

## Rules for every step

1. Follow "Start of each session" in `AGENTS.md`. Do only the step you were asked for.
2. **Never uninstall anything on the development PC, not even to test.** No real app, no Store package, no Windows feature. Real runs happen only in step 4h, in a virtual machine, started by the user.
3. Tests use `Outside` with a pretend PC and a pretend clock, as in `uninstall_run_tests.rs`. A test that starts a real process may start only the test program itself, as in `uninstall_process_tests.rs`.
4. Only `platform/src/process_family.rs` may start or end a program, and only `apps/src/uninstall/real.rs` may call it. `one_starter_tests.rs` checks this. If a step needs another place, stop and ask.
5. Never build a command from text the UI or another process sends. A command comes from the registry entry, read at that moment.
6. An app is removed only when its uninstall entry is gone. An entry that could not be read is not gone.
7. Never end a process without a click. Never run an uninstaller twice by itself.
8. A failed read is "unknown" with a reason, never "gone", 0 or false.
9. Write each test first and show it failing. For each rule in this file, break the code once, note which test failed, and restore it.
10. Run `scripts/ci.ps1` without switches before each commit. Update `docs/PROGRESS.md` and `docs/PARITY.md`, make one commit, and stop.

## Steps

| Step | What | Who | State |
|---|---|---|---|
| 4a | The exact command for one app | outside | written |
| 4b | Start a program and follow everything it starts | outside | written |
| 4c | Run one app and prove it is gone | outside | written |
| 4d | The queue: order, pause, stop, skip, end | outside | written |
| 4e | Store apps and Windows Features (Scoop and Chocolatey later) | outside | written |
| 4f | The elevated helper | outside | to do |
| 4g | Review, Run and Finished with real results; the log | local model | to do |
| 4h | Phase review, then real runs in a virtual machine | local model, then the user | to do |

## Steps 4a to 4d: what is there

- `uninstall/command.rs`: Mole's rules for MSI, Inno Setup, NSIS and Steam. Stricter than Mole: a program without a folder is looked for only in Windows' folder (and `winget` in its one place), a network path is refused, and only an `.exe` is started.
- `platform/process_family.rs`: the program starts paused, is put in a job object, and only then runs.
- `uninstall/one_app.rs`: waits for Windows Installer, reads the entry again, compares the command with the reviewed one, starts it once, follows it, then checks the entry.
- `uninstall/queue.rs`: BCU's order. Every app gets exactly one `Finished` event, also when the run stops early.
- `uninstall/result.rs`: exit codes and the possible endings.

Decisions made while writing them:

- **An MSI uninstall never "looks stuck".** The Windows Installer service does the work, so `msiexec` itself is always idle. BCU watches every `msiexec` on the PC instead, which needs administrator rights to do reliably. The 30-minute limit still applies.
- **An MSI uninstall can be ended but not skipped**, as in BCU. Later MSI uninstalls would only wait for it.
- **Exit codes 3010, 1641, 1602, 1605 and 1618 count for every kind of uninstaller**, because the bundles that wrap MSI packages pass them on.
- **A browser the uninstaller opened does not hold up the run**, unless the browser is the app being removed.
- **A merged app runs one command**, from the entry its details came from. Success is that entry being gone.
- **Several at once** (the setting for 2 to 4) is not built. It needs BCU's collision rules and is left until the rest has been proven in a virtual machine.

## Step 4e: the other kinds of app

- **Store apps** (`platform/store_removal.rs`, `uninstall/package.rs`): removed by exact full package name, for the current user. The package is read again just before. One that Windows depends on, or that a desktop app owns, is refused even if the list offered it. `one_starter_tests.rs` allows one file to remove a package.
- **Windows Features:** `Dism.exe` from the system folder. The feature being off is the proof. Its files stay on the PC, so it can be turned on again. It needs the helper.
- **A package whose manifest cannot be read is listed but not removed**, because a desktop app may own it. Mole does the same.
- **An updated package is not a removed one.** The version is part of the full name, so the old name disappears. That ends as "changed since review".
- **Windows cannot be told to stop removing a package**, so End is hidden when `can_be_ended()` is false. Skip works.
- **Scoop and Chocolatey are not built.** They answer `NotSupportedYet`. Neither test PC has them, so nothing could be proven. Scoop is also a PowerShell script, so rule 4 and "never a shell" need the user's decision first.

## Step 4f: the elevated helper

Everything in "Administrator rights" in section 6 of `PLAN.md`, and:

- A request names a registry key in `HKEY_LOCAL_MACHINE` or a package, never a command, path or argument.
- The helper reviews the app itself. The app sends what the user was shown; if the helper's own command differs, it does not run it.
- A `HKEY_CURRENT_USER` key is refused, always.
- The pipe has a random name and an access list for the current user only. Both sides check the other's process.
- If the pipe closes, the helper starts nothing more. It does not end an uninstaller that is running.

## Step 4g: joining it to the app

- Demo mode must still be unable to reach any of this.
- The Run view shows each `Event`. "Looks stuck" also says that the uninstaller may be waiting for an answer in its own window.
- Skip is hidden when `can_be_skipped()` is false, and End when `can_be_ended()` is false.
- `NotSupportedYet` is said on the row, before Review, not after Run.
- "Try with its own window" makes a new `Approved` with `Style::OwnWindow`, after a click.
- Each app writes one record to the operation log. A lost record never fails an uninstall.
- After the run, scan again. Do not only take rows away.

## Step 4h: review and real runs

A review like step 3i, then a virtual machine with a snapshot. Remove at least one MSI, Inno Setup, NSIS, Store and per-user app, and cancel one of them half-way.

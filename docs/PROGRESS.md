# Progress

Keep this file under 100 lines. Replace old text. Never add a diary. Details belong in the commit message.

## Now

- **Phase:** 4, Uninstalling — done, waiting for the user's approval before Phase 5
- **Next step:** 5r, Leftovers on the Finished screen
- **Approved by the user:** Phases 0, 1, 2 and 3
- **Switched on for real use:** uninstalling, by default. `--try uninstall` still marks the window title as testing.

## Done so far

| Phase | State |
|---|---|
| 0 Setup | Done |
| 1 The whole GUI in demo mode | Done |
| 2 Safety | Done |
| 3 Finding apps | Done |
| 4 Uninstalling | Done: 4j switches uninstalling on by default, so it works in the normal app without a test switch. A trial run under Wine worked, and the user accepted it as step 4i |
| 5 to 11 | To Do |

## Decisions that later steps must keep

**The app list**

1. Lists finish in any order but are merged in a fixed one, so the same PC always gives the same result.
2. The search for unregistered apps is skipped when the registry list is incomplete.
3. A row keeps the ID it was first shown with. Never use that ID as a registry key or package name. Use `registry_keys` and `package_names`.
4. A saved row has no command, key or package name, so it cannot remove anything. Its tick box stays disabled until the live row arrives.
5. The page compares an update's `generation` with `ScanEngine::generation` on the window's thread.
6. The list is saved only when every source worked and nothing changed during the scan.
7. Sizes and icons are never read from a network path.
8. A folder from `engine/details.rs` is a guess. It may stop a folder from being called unregistered, but it may never be the only reason to delete one.

**Uninstalling**

9. Make one `ThisPc::for_window(...)` for each run, on the run's own thread. It keeps the user's answer to Windows' prompt, and the helper ends when it is dropped.
10. Scoop and Chocolatey apps are listed but not removed in version 1. The user decided this.
11. One app at a time. Several at once is step 9k, and optional.

12. Only `RealApps::start` makes the real PC for Review and runs. Everything else gets it from a factory.
13. Only an `Event` from the queue changes a row in the Run view. Buttons only call `Controls`.
14. Every app that starts gets a `LogAction::Started` record before its result record, so closing the app mid-run still leaves a trace.
16. Leftover searches take only `LeftoverFileSystem`, `ShortcutSource` and `RegistrySearchSource`. A read answers found, not there or could not be read (`ReadOutcome`); a failed read is unknown, never empty, zero or false.

**Removing**

14. The program-folder permission must not be used in the helper before step 5q. An administrator can be a different user, and the helper would then read the wrong user's apps.
15. Step 4j put `Feature::Uninstall` in `ON_BY_DEFAULT`: uninstalling is on by default. `--try uninstall` still marks the window title as testing, for the user's real-PC tests in `docs/TESTING.md`.
16. Step 5p captures each ticked leftover as shown: a file/folder identity snapshot and, for registry items, the step 5n backup. Do not refresh either before `remove_leftovers` runs, or the changed-since-shown check is lost.
17. Step 5q: leftover requests through the helper carry only the item and the removed app's uninstall key. The helper re-proves everything itself (complete inventory, entry gone, its own registry backup) and refuses every leftover request when the administrator is a different user, by comparing SIDs.

**Testing**

- There is no virtual machine. The user tests on the real PC with restore points, as `docs/TESTING.md` says. A restore point does not bring back deleted files. So anything that is deleted for good needs the strictest checks in code, and never rely on a restore point in a design.

## Open problems

- Step 5r is half done: the Finished display (pre-ticks, hidden Uncertain items, expandable reasons, gated button) is shared by demo and real run, but no search fills the real list yet and Remove still does nothing in the real run. Left: capture before-run snapshots, run the step 5l searches after a real run, apply step 5m ownership, then wire ticked items to steps 5p/5q.
- The helper is only as safe as its folder. Step 11b solves this. Until then, do not give UpkeepMe to anyone else.
- Uninstalling has never run on real Windows. The user accepted the trial run under Wine instead. The list after step 4j checks the rest. Not yet seen: the administrator prompt during a run, removing a Store app, "Looks stuck" with Skip and End, and an app that needs a restart. If one of these goes wrong, look here first.

## History

The full notes of Phases 0 to 4 are in `docs/history`. Do not read them unless a step or the user asks for it.

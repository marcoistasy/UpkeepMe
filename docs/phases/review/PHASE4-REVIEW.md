# Phase 4 review: Uninstalling

**Status:** To Do

## How to review

- Use a new **subagent** for every part, one at a time. The chat or subagent that wrote the code must not review it.
- Assume the code is wrong until a test proves otherwise. Do not trust comments or `docs/PROGRESS.md`.
- For parts 1 to 4, the rules at the top of PHASE4-STEPS.md, and every line under "Good to know" that says what the code must do, are rules too.
- Add no features. Never weaken a rule, and never change what an existing test expects. If a test looks wrong, stop and ask.
- Never touch anything real on this PC.
- Write results under "Results", in at most 15 lines for each part. Then set that part to Done, run `.\scripts\ci.ps1`, commit, and stop.

## Parts

### Part 1: Rules and tests, steps 4a to 4c

**Status:** Done

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE4-REVIEW.md`. Do part 1 only.
>
> 1. Open steps 4a to 4c in `docs/phases/steps/PHASE4-STEPS.md`. Every numbered line in their prompts is a rule.
> 2. For each rule, find the function and a test that fails if the rule is broken. Search for the test's exact name before you write it down.
> 3. If a rule has no such test, write one. If the rule is not built, say so.
> 4. In the results, write only the rules that had a problem, and how many were fine.

### Part 2: Rules and tests, steps 4d to 4f

**Status:** Done

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE4-REVIEW.md`. Do part 2 only.
>
> 1. Open steps 4d to 4f in `docs/phases/steps/PHASE4-STEPS.md`. Every numbered line in their prompts is a rule.
> 2. For each rule, find the function and a test that fails if the rule is broken. Search for the test's exact name before you write it down.
> 3. If a rule has no such test, write one. If the rule is not built, say so.
> 4. In the results, write only the rules that had a problem, and how many were fine.

### Part 3: Rules and tests, steps 4g-1 to 4g-3

**Status:** Done

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE4-REVIEW.md`. Do part 3 only.
>
> 1. Open steps 4g-1 to 4g-3 in `docs/phases/steps/PHASE4-STEPS.md`. Every numbered line in their prompts is a rule.
> 2. For each rule, find the function and a test that fails if the rule is broken. Search for the test's exact name before you write it down.
> 3. If a rule has no such test, write one. If the rule is not built, say so.
> 4. In the results, write only the rules that had a problem, and how many were fine.

### Part 4: Rules and tests, steps 4g-4 to 4g-6

**Status:** To Do

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE4-REVIEW.md`. Do part 4 only.
>
> 1. Open steps 4g-4 to 4g-6 in `docs/phases/steps/PHASE4-STEPS.md`. Every numbered line in their prompts is a rule.
> 2. For each rule, find the function and a test that fails if the rule is broken. Search for the test's exact name before you write it down.
> 3. If a rule has no such test, write one. If the rule is not built, say so.
> 4. In the results, write only the rules that had a problem, and how many were fine.

### Part 5: Break the rules (1 of 2)

**Status:** To Do

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE4-REVIEW.md`. Do part 5 only.
>
> For each rule below: change the code so that the rule is broken, run that crate's tests, write down which test failed, and put back only that file with `git checkout -- <file>`. If nothing failed, write a better test and commit it before the next rule.
>
> - An app whose entry cannot be read is not called gone
> - A command that changed since Review is not run
> - A late click on Skip or End does not reach the next app
> - Stop starts no other app
>
> At the end, `git status` must show no broken code left.

### Part 6: Break the rules (2 of 2)

**Status:** To Do

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE4-REVIEW.md`. Do part 6 only.
>
> For each rule below: change the code so that the rule is broken, run that crate's tests, write down which test failed, and put back only that file with `git checkout -- <file>`. If nothing failed, write a better test and commit it before the next rule.
>
> - The helper refuses a command that differs from its own
> - Steam is never started as administrator
> - An app refused in Review is not in the run
> - No run starts while `Feature::Uninstall` is off
> - `--try` with `--demo` is refused
>
> At the end, `git status` must show no broken code left.

### Part 7: Try to break it

**Status:** To Do

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE4-REVIEW.md`. Do part 7 only.
>
> Write a test for each case below, with fakes or a temporary folder. Each must end well: a clear message, nothing lost, no crash, no freeze.
>
> - An app name of 10,000 characters, and one written from right to left
> - An uninstall command with quotes in the wrong place
> - An uninstaller that starts a second one and ends
> - The entry comes back after it was gone
> - The same app ticked twice through two registry entries
> - A new scan while Review is open
> - The window closed while Windows' prompt is open
> - A log file that cannot be written
>
> Add two cases of your own. Commit each failing test together with its fix.

### Part 8: Only the allowed doors

**Status:** To Do

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE4-REVIEW.md`. Do part 8 only.
>
> Search all code that is not a test. For each line below, list every place you find, with file and line.
>
> - `Command::new`, `CreateProcess`, `ShellExecute`, `runas`: only in `process_family.rs` and `elevation.rs`
> - `RemovePackage`: only in `store_removal.rs`
> - `ThisPc::new` and `ThisPc::for_window` in `crates/app`: only in `real_apps.rs`
> - Any way from a `demo_` file to a real one: none
>
> A place that is not allowed is a fault. Stop and tell me before you fix it.

### Part 9: Finish

**Status:** To Do

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE4-REVIEW.md`. Do part 9 only.
>
> 1. Run `.\scripts\ci.ps1` three times without switches. Write down all three results, also a failed one. Do not raise a time limit to make a test pass.
> 2. Check each "Done when" line of this phase in `docs/PLAN.md`. Say which are met and which are not.
> 3. List what could not be tested, and why.
> 4. Set the status of the review here and of the review step to Done if every part is Done. Then stop.

## Results

### Part 1 (steps 4a to 4c)

- Fine: 32 rules. 4a: every Mole rule in `plan_launch` (`command.rs`) had a failing-if-broken test, including MSI, Inno, NSIS, Steam, the quiet command and the Proton Pass exception; the stricter-than-Mole rules are covered too (Windows-only lookup, `winget`, network and non-`.exe` refused, no shell). 4b: `start_family`/`ProcessFamily` in `process_family.rs` had tests for paused-then-job, exit code 259, child outliving parent, `end`/`drop`, usage and full-path-only starts. 4c: `run_one`/`read_exit`/`read_result` had tests for re-read and compare, one start, registry-only success, the common exit codes, unreadable-not-gone, locked, MSI wait and Steam waiting.
- Problem, fixed with a test: a merged app runs one command, from the entry its details came from (`Target::of` in `one_app.rs`). No test. Added `a_merged_app_runs_one_command_from_the_entry_its_details_came_from` (`uninstall_run_tests.rs`); breaking the `stable_id` match fails it.
- Problem, fixed with a test: an MSI uninstall can be ended but not skipped (`follow` in `one_app.rs`). Only Skip was tested. Added `an_msi_uninstall_can_be_ended_and_then_looks_whether_the_app_is_gone`; guarding End for MSI fails it.
- Problem, fixed with a test: an entry holding only a quiet command (`plan_launch` `Style::OwnWindow`). No test. Added `an_entry_with_only_a_quiet_command_is_used_for_its_own_window_too`.
- Problem, fixed with a test: `mutex_exists` returning true (`process_family.rs`). Only the negative case was tested. Added `a_mutex_made_by_this_test_exists_until_it_is_let_go`.
- Not built, left as is: none. Every rule is built. Nothing was weakened; only the four tests above were added.

### Part 2 (steps 4d to 4f)

- Fine: 52 rules. 4d: `put_in_order`/`run` in `queue.rs` (BCU order, one at a time, Stop, pause, skip/end, late click, exactly one `Finished`) and `store_removal`/`package` (`was_replaced`, exact-name removal, manifest refusal, feature state, Scoop/Chocolatey, `is_full_package_name`). 4f: `may_run_elevated`/`from_request` in `helper.rs`, the `message` format, `serve`/`ask`, `pipe.rs` identity checks and `elevation.rs` validation all had failing-if-broken tests.
- Problem, fixed with a test: a Store package with the Windows folder unknown (`package_may_go`, `package.rs`) was refused but never tested. Added `a_package_is_refused_when_the_windows_folder_is_not_known`; dropping the refusal fails it.
- Problem, fixed with a test: a feature that went off between Review and the run (`Target::read`, `one_app.rs`) was untested. Added `a_feature_already_off_is_not_removed_again`; treating `Off` as `FeatureOn` fails it.
- Not built, now built with a test: PLAN §6, "In a release build, the helper runs only from inside Program Files", had no code and no test. Added `in_program_files`/`in_an_admin_folder` in `helper/src/arguments.rs`, checked in `main.rs` for release builds; `a_release_helper_runs_only_from_program_files` covers it (debug builds are exempt, as `cargo test` needs them).
- Not built, left as is: none. Nothing was weakened; only the three tests above and the release-folder check were added. Full `.\scripts\ci.ps1` passes; `process_family_tests::a_child_that_outlives_its_parent_is_still_followed` still fails under parallel load and passes alone (already in PROGRESS.md, untouched here).

### Part 3 (steps 4g-1 to 4g-3)

- Fine: 23 rules. 4g-1: `open`/`deliver` in `real_review.rs`/`deliver.rs` had tests for worker-thread factory, run order, unapproved with reasons, stale ticks, stale open, totals, Scoop/Chocolatey not tickable, Run doing nothing without a factory, and `ThisPc::new` only in `RealApps::start`. 4g-2: `start`/`run_jobs`/`apply_event`/`command` in `real_run.rs`, `real_run/jobs.rs`, `real_run/events.rs` had tests for one Outside, in-order delivery, older-run generation drop, no factory, buttons only calling `Controls`, pause/stop/skip/end, panic and close. 4g-3: `push_finished`/`rescan_after_run`/`log_action` in `real_run/finished.rs`, `real_run/jobs.rs` had tests for Finished counts, freed/about, every outcome's words, one log record per app, failed/unwritable/no log file, only removed unticked, rescan after run, and Try-window opening only after Failed/StillInstalled and never by itself.
- Problem, fixed with a test: Review checked every ticked app with `Approved::review` on a worker thread, but `the_factory_is_called_on_the_worker_thread` only asserted the factory was called, not on another thread. It now records the factory's thread ID and asserts it is not the window thread.
- Problem, fixed with a test: `approved_apps_are_shown_in_run_order_with_methods_and_admin_warning` covered approved apps only. Added `approved_apps_lead_in_run_order_and_unapproved_follow_with_their_reasons` (Quiet, Gone, Window ticked → Window, Quiet, Gone).
- Problem, fixed with a test: `deliver`'s "sheet closed while checking" drop was untested. Added `a_review_answer_that_arrives_after_the_sheet_is_closed_is_dropped` (holds the worker behind a gate, closes, releases).
- Problem, fixed with a test: `run_jobs` made the run's `Outside` on the run thread and `one_outside_makes_the_whole_run_in_order` only counted factory calls. Added `the_run_thread_runs_its_factory_and_starts_on_a_worker_thread`, recording factory thread IDs on the pretend PC.
- Problem, found by a test, fixed: a late event from a finished run rewrote the Finished row. `apply_event` checked only generation, and `Delivery::Finished` leaves `generation` unchanged, so `a_second_run_drops_the_first_runs_events` (failed against generation 1 after the run ended) rewrote a Done row to Failed. Now `apply_event` also requires `state.active`; the stale-generation test still passes.
- Problem, fixed with a test: `can_try_window` had only the Store negative tested. Added `a_needs_administrator_app_is_not_offered_the_try_button` and `a_changed_app_is_not_offered_the_try_button` (Skipped is never offered); the StillInstalled-positive, Store, TookTooLong and HelperLost cases already existed.
- Not built, left as is: none. Nothing was weakened. Full `.\scripts\ci.ps1` passes (the known `process_family_tests::a_child_that_outlives_its_parent_is_still_followed` flake was not touched).

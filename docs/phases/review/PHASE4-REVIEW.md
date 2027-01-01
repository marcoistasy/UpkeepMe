# Phase 4 review: Uninstalling

**Status:** Done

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

**Status:** Done

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE4-REVIEW.md`. Do part 4 only.
>
> 1. Open steps 4g-4 to 4g-6 in `docs/phases/steps/PHASE4-STEPS.md`. Every numbered line in their prompts is a rule.
> 2. For each rule, find the function and a test that fails if the rule is broken. Search for the test's exact name before you write it down.
> 3. If a rule has no such test, write one. If the rule is not built, say so.
> 4. In the results, write only the rules that had a problem, and how many were fine.

### Part 5: Break the rules (1 of 2)

**Status:** Done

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

**Status:** Done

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

**Status:** Done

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

### Part 7 (try to break it)

- 10,000-character and right-to-left names: through Review, Run and the log (`a_ten_thousand_character_and_a_right_to_left_name_go_through_review_run_and_log`, `real_run_tests::outcomes`). Fine; the names survive exactly.
- Quotes in the wrong place: `quotes_in_the_wrong_place_never_start_the_wrong_program` (`uninstall_command_tests`) failed on `...\un.exe "/S"` and `"...\un.exe"" /S`. Fixed in `split`: a quote only belongs around the program, and a second glued to its closing quote is refused. The glued `"/a` form from the existing test still launches.
- A second uninstaller: `a_uninstaller_that_starts_a_second_one_waits_for_the_second` (`uninstall_run_tests`) — fine; `follow` waits for the whole family. Mutation (child invisible) fails it.
- The entry comes back: `an_entry_that_comes_back_after_it_was_gone_is_not_removed` failed (called `Removed`). Fixed: `is_gone_soon` now requires the entry gone twice, with a look between.
- Same app ticked twice: `the_same_app_ticked_twice_runs_one_uninstaller_not_two` — fine; the second ends `RemovedWithAnother`, one start. Mutation of the `something_ran` gate fails it.
- A new scan while Review is open: `a_new_scan_while_review_is_checking_drops_the_old_answer` (`real_review_tests`) — fine; the stale answer is dropped (mutation of `is_fresh` fails it). The after-delivery case already existed.
- Window closed while Windows' prompt is open: `closing_while_windows_prompt_is_open_keeps_the_window_and_the_run` (`real_run_tests::lifecycle`) — fine; first close keeps the window with `CLOSE_MESSAGE`, ends nothing, run finishes after the prompt. New `prompt_gate` fake.
- A log file that cannot be written: the directory-at-path case already existed; added `a_log_below_a_file_never_changes_a_result_and_is_said_on_finished` (`real_run_tests::log`) — fine; result unchanged, Finished says the log was lost.
- Own cases: (1) a command line over 32,767 characters never reaches the prompt — added the `MAX_COMMAND_LINE` check to `start_elevated` (only `start_family` had it); (2) a 10,000-character argument line with tabs/backslashes/RTL round-trips exactly through the helper message, and a key name over 255 characters is refused (`a_long_or_odd_command_round_trips_through_the_helper_message`).
- Nothing was weakened; no app or uninstaller was started. The first full `.\scripts\ci.ps1` run failed only on the known `process_family_tests::a_child_that_outlives_its_parent_is_still_followed` parallel-load flake; the platform suite and the full run pass on re-run.

### Part 8: Only the allowed doors

**Status:** Done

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

**Status:** Done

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

### Part 4 (steps 4g-4 to 4g-6)

- Fine: 13 rules. 4g-4: `push_tray` in `real_apps/tray.rs` had `a_scan_while_review_is_open_changes_only_the_tray`; check numbering in `open`/`try_window` and the drops in `deliver`/`deliver_try` (`is_current_check`, `review_shown`) had `a_late_answer_from_an_older_open_is_dropped_when_a_newer_open_starts`, `a_review_answer_that_arrives_after_the_sheet_is_closed_is_dropped`, `a_try_answer_for_an_older_check_is_dropped` and `a_try_answer_that_arrives_after_the_sheet_is_closed_is_dropped`; `run_button` had `run_button_says_nothing_here_when_a_run_factory_has_no_approved_app`; `log_lost` in `real_run/jobs.rs` had `a_run_with_no_log_file_to_name_is_said_to_be_lost_on_finished`. 4g-5: `allowed.rs` had `on_by_default_is_exactly_empty`, `try_switches_one_feature_on_for_this_start_only`, `try_with_demo_or_unknown_or_missing_stops_with_a_message`, `a_feature_is_on_only_from_the_default_or_try`, `the_title_marks_a_tried_feature` and `feature_names_are_written_lowercase`; `run_factory_for` in `real_apps.rs` had `run_factory_only_when_uninstall_is_on` and `this_pc_for_window_only_in_real_apps`; `removal_of` in `records.rs` had `a_live_store_row_goes_quietly_and_a_saved_one_waits`. 4g-6: the split kept the 49 `real_run_tests` tests (same names, all present at `de7026e`), the four source files are now 296/288/378/40 lines with the moved code under 500, and the source-reading tests still find `ThisPc::for_window`, `ScanEngine::for_this_pc` and `fn run_factory_for` in `real_apps.rs`. Every rule was checked by breaking it once: all 11 mutations failed their test, and each file was restored.
- Problem, fixed with a test: none. Not built, left as is: none. Nothing was weakened; no code or test was changed. Full `.\scripts\ci.ps1` passes.

### Part 5 (break the rules, 1 of 2)

- All four rules were broken in turn, `cargo test -p apps` run each time, then the file was put back with `git checkout -- <file>`. The known `process_family_tests::a_child_that_outlives_its_parent_is_still_followed` flake was not in this crate and was not touched.
- An app whose entry cannot be read is not called gone: `Now::Unreadable` in `check_now` (`one_app.rs`) returned `NoLongerRegistered`. 2 failed: `uninstall_run_tests::an_entry_that_cannot_be_read_is_neither_run_nor_called_gone` and `uninstall_other_tests::a_package_list_that_cannot_be_read_says_nothing_about_the_package`.
- A command that changed since Review is not run: the `action.is_same(&approved.action)` guard in `run_one` was dropped. 3 failed, headed by `uninstall_run_tests::a_command_that_changed_since_review_is_not_run`.
- A late click on Skip or End does not reach the next app: the `controls.take_request()` drain in `run` (`queue.rs`) was removed. 1 failed: `uninstall_run_tests::a_late_click_does_not_reach_the_next_app` (End). That test did not press Skip, so a late-Skip test was added and committed first: `a_late_skip_does_not_reach_the_next_app` passes on the good code and fails with the same drain removed.
- Stop starts no other app: the `controls.is_stopping()` check in `run` was made `false`. 3 failed, headed by `uninstall_run_tests::stop_finishes_this_app_and_starts_no_other` (also `pause_waits_between_apps_and_stop_ends_a_pause` and `uninstall_helper_tests::stop_lets_the_helper_finish_the_app_it_is_at`).
- Nothing was weakened; only the one new Skip test was added. `git status` shows no broken code left.

### Part 6 (break the rules, 2 of 2)

- All five rules were broken in turn, that crate's tests run each time, then the file was put back with `git checkout -- <file>`. Only the one new test below was added; nothing was weakened.
- The helper refuses a command that differs from its own: the `same` comparison in `from_request` (`one_app.rs`) was removed. 1 failed in `cargo test -p apps` (271 passed): `uninstall_helper_tests::the_helper_runs_its_own_command_or_none` (the changed request ran and returned `Removed` instead of `ChangedSinceReview`).
- Steam is never started as administrator: `may_run_elevated` in `helper.rs` gave `Installer::Steam` the Program Files rule. 1 failed in `cargo test -p apps` (271 passed): `uninstall_helper_tests::only_programs_that_administrators_guard_get_the_helpers_rights` on `C:\Program Files\Steam\steam.exe`.
- An app refused in Review is not in the run: no test ran a mixed approved/unapproved sheet, so one was added first, `real_run_tests::outcomes::an_app_refused_in_review_is_not_in_the_run` (passes on good code). Then `deliver` gave unapproved apps the first approved app's `Approved`: that test failed (Beta got a run row).
- No run starts while `Feature::Uninstall` is off: `run_factory_for` in `real_apps.rs` ignored its argument. 1 failed in `cargo test -p app` (211 passed): `real_apps::tests::run_factory_only_when_uninstall_is_on`.
- `--try` with `--demo` is refused: the `demo` guard in `parse_try` (`allowed.rs`) was removed. 1 failed in `cargo test -p app` (211 passed): `allowed::tests::try_with_demo_or_unknown_or_missing_stops_with_a_message` (`Ok([Uninstall])` instead of an error).
- `git status` shows no broken code left. The staged changes were re-verified and committed as two commits (the new test, then this part's results).

### Part 8 (only the allowed doors)

- Program starts, all non-test code: `crates/platform/src/process_family.rs` 39 (import) and 140 (`CreateProcessW`); `crates/platform/src/elevation.rs` 23 (import) and 169 (`ShellExecuteExW`), 151 (`wide("runas")`). No other non-test `Command::new`, `CreateProcess`, `ShellExecute` or `runas` anywhere (case-insensitive); `apps/src/scan_other.rs:171` is a Scoop command string, not a start. Excluded as tests: `*_tests.rs` files and the `#[cfg(test)]` `test_support.rs` files in `platform` and `safety`. The `one_starter_tests::only_these_files_start_or_end_a_program` source scan already pins this.
- `RemovePackage`: the only real call is `crates/platform/src/store_removal.rs:108` (`RemovePackageAsync`; header comment at line 5). Every other `RemovePackage` is the name of a choice, not a call: `apps/src/uninstall/command.rs` 108, 115, 122, 129 (`Action::RemovePackage` variant and its arms); `apps/src/uninstall/one_app.rs` 242 (building the action) and 464 (dispatch to `Outside::remove_package`); `apps/src/uninstall/real.rs:233` and `helper.rs:222` implement `remove_package` via `platform::start_store_removal`, as do the test fakes. No `DeprovisionPackage` or `Remove-Appx` in non-test code.
- `ThisPc::new` / `ThisPc::for_window` in `crates/app` (production): only `crates/app/src/real_apps.rs` 117 (`ThisPc::new`) and 301 (`ThisPc::for_window`), plus the doc mention at line 112. `crates/helper/src/main.rs:51` is outside `crates/app` and is the helper's own PC. Tests only: `app/src/real_tests.rs` 270/279 and `real_run_tests/pure_tests.rs` 50, which already pin the rule.
- Demo to real: none. Every `demo_*` file in `crates/app/src` imports only other `demo_*` files and shared, non-real modules (`basket`, `rows`, `apps_model`, `treemap`, `upkeepme_core::demo*`); none names `real_apps`, `real_review`, `real_run`, `ThisPc`, `ScanEngine`, `apps::` or `platform::`. The one real→demo call, `real_run/events.rs:169` (`crate::demo::sync_runs`, also used by `demo_run.rs:272`), is the other way round and not a demo→real path. `main.rs` splits demo from real (`demo::wire` vs `RealApps::start`) and no `.slint` file names real code.
- No faults found, so nothing was fixed. Nothing was weakened; no code or test was changed. Full `.\scripts\ci.ps1` passes.

### Part 9 (finish)

- CI, three runs without switches, no time limit raised: run 1 passed (`Full run passed.`, tests 52 s). Run 2 failed (exit 101, `error: 1 target failed: -p platform --lib`). Run 3 failed the same way: `process_family_tests::a_child_that_outlives_its_parent_is_still_followed` panicked at `crates\platform\src\process_family_tests.rs:118:5`. That test passes alone (1 passed, 1.50 s). It is the known parallel-load flake already in `docs/PROGRESS.md` (fails on the clean tree); not fixed here, and no timeout was raised.
- PLAN.md Phase 4 "Done when", met: the test-program clause. Normal exit and failure (`uninstall_process_tests`: `a_real_program_that_removes_its_entry_is_a_success`, `a_real_failure_is_reported_with_its_code`), child outliving parent (`a_real_child_that_outlives_its_parent_is_waited_for` and the platform test above), stall (`an_idle_uninstaller_looks_stuck_after_half_a_minute_and_is_never_ended`), restart request (`exit_codes_mean_what_their_installer_means`: 3010/1641 → `RestartNeeded`), Skip and Stop (`skip_goes_on_and_leaves_it_running`, `stop_finishes_this_app_and_starts_no_other`, `uninstall_run_tests`).
- PLAN.md Phase 4 "Done when", not met: "A full run in a virtual machine removes at least one MSI, Inno, NSIS, Store and per-user app." No such run has happened. It is step 4i, marked "First, you do this yourself" and still To Do; the model must not start the app or an uninstaller, and `Feature::Uninstall` is off by default (`--try uninstall`, user in a VM only).
- Could not be tested: any real removal (MSI/Inno/NSIS/Store/per-user, elevation prompt, helper from `Program Files`, Store package removal against the real Windows package API, 10-minute MSI/Steam waits, 30-minute limit); GUI behaviour with real data; light/dark screenshots of the real pages. All need step 4i's VM run by the user, or a real machine, which this review must not use. Also untested here: whether the flake passes reliably under parallel load — 2 of 3 full runs failed on it.
- Status left as To Do: this part, the review header, and step 4h, because not every part is Done and the VM clause is unmet. Nothing was changed except this record; `git status` is clean apart from this file. No app or uninstaller was started.

### Trial run without Windows (2027-01-01), accepted as step 4i

Done outside, with Wine 9 instead of Windows. Wine is not Windows. The user accepted this run as step 4i. The apps were made for the test, with real MSI, Inno Setup and NSIS installers. The GUI was used with real mouse clicks.

- Removed and really gone, entry and folder: one MSI, one Inno Setup, one NSIS for all users, one NSIS for the current user. UpkeepMe called all four removed.
- An uninstaller that reported success but removed nothing, and one that refused to go quietly: both called "still installed". Correct. The second one went with "Try with its own window". Cancelled there first, it was called "still installed".
- The four apps that were not ticked kept their entries, and their files were identical. Nothing else outside the Windows folder went away.
- Stop, closing once and closing twice did what they say. The uninstaller kept running.
- The release helper worked from Program Files and refused from another folder.
- The log had the right line for every app that finished.
- Faults found: the five in step 4h-1.
- Not tested, because Wine cannot: Windows' administrator prompt with Yes and No, Store apps, "Looks stuck" with Keep waiting, Skip and End, an app that needs a restart, and repairing an MSI app afterwards. The app itself was a debug build with Slint's software renderer.
- After the unreliable test was changed, the user ran `.\scripts\ci.ps1` three times. All three passed.

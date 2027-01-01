# Progress

## Current phase

Phase 3: Finding apps, all of steps 3a to 3h done,
plus the outside-review fixes for steps 3d to 3f
(one commit per fix, see below). Step 3e added Steam,
Scoop, Chocolatey and Windows Features (one commit
per source); step 3f added the unregistered-app
directory scan. Step 3g added the scan engine
(running the scan, sizes, icons and cache, see
below). Step 3h part 1 (below) connected the Apps
page to the engine, part 2 covers missing results
and unknown values, and part 3 (below) added export
to CSV/JSON and the light/dark screenshots. Step 3i
is done: items 1, 2, 4, 5 and 6 are recorded in
`docs/phases/review/PHASE3-REVIEW.md`; item 3 was done outside
this PC. Phase 3 is approved by the user on
2027-01-01, after the user ran the real app
without `--demo` (`cargo run --release`, step 3h
ending). Phase 4 is current: steps 4a to 4d in
`docs/PHASE4-STEPS.md` were written outside and
are in the code but not connected to the app.
Phase 2 is approved by the user
(see `docs/phases/review/PHASE2-REVIEW.md`, Part 6); Phase 1 is approved,
including the screenshots in `docs/screens`. Phase 0 done and
approved. Steps 2a (file wrappers
in `platform`), 2b (path checks in `safety`, rules 2 to 5 and 7),
2c (exclusions, rule 10), 2d (the removal door, rules 1, 6, 8,
9, 11 and 12), 2e (the operation log, rule 13) and 2f (the
program-folder permission, rule 3 first exception) are done,
plus the step 2d fix, parts 1 (exclusions only) and 2 (the
removal door, see below). Before 2e, the
`searching_1000_apps_is_quick` test was made stricter as its
own commit (fastest of five runs per search text, every one
under 50 ms), and the demo Apps controller was changed in a
separate commit so the test passes under the parallel suite.
The operation log is built but not connected to the app: the
Activity page keeps its demo data.

The Windows checks for step 2a are done (see below): `scripts/ci.ps1`
passes on this machine. The screenshots use Slint's software
renderer; the app uses Skia, so edges may differ slightly.

## Step 4g, part 3: Finished, the operation log and the new scan

When `queue::run` returns, Finished is shown (a panicked
run thread shows it too). Only `is_removed()` counts as
removed; every other app is listed with its
`outcome_words` word and detail. `QueueEnd` is said in
plain words: Stopped, "You stopped the run."; TookTooLong,
"The run stopped, because an uninstaller is still running.";
HelperLost, "The run stopped, because the administrator
helper closed. An uninstaller may still be running." The
freed amount is an "about" over removed apps with a
known size only, and the number of unknown sizes is
said; no leftovers and no "Remove" button are shown, and
the screen says "Looking for leftovers arrives in the next
phase." `FailureItem` gained `can-try-window`: "Try with
its own window" is offered only after `Failed` or
`StillInstalled`, when `how()` was `Quietly` and the
installer is not Store, Feature or Steam. A click
re-reviews that one app with `Style::OwnWindow` on a
worker thread and shows the Review sheet with only it;
it never starts by itself (this replaces part 2's
auto-retry from the Run view).

`safety::LogAction::Uninstalled` is written as
"uninstalled" and read back; old lines still read. On
the run's thread, one record is written as each app
finishes: `Uninstalled` when `is_removed()`, `Failed`
for a failed row, `Skipped` for the rest. The path
field holds the app's ID, the detail its name and
words, the size its known size or `None`, and the
entries are 1 of 1 when removed, otherwise 0 of 1.
Records go through `safety` only, to the same file the
removals use (`safety::operation_log_path`, shared with
`RemovalContext::from_real`). A record that could not
be written never changes the app's result; Finished
then says "Some of this run could not be written to
the log." A new scan starts when the run ends, whatever
the result; no rows are taken away by hand, and only
removed apps are unticked.

Tests: 13 new in `real_run_tests.rs` (44 in total: Finished
counts and "about" freed, each `QueueEnd`'s words, no
leftovers, try-window eligibility including a Store
failure, the Review-sheet try flow, one record per app
with `Uninstalled`/`Failed`/`Skipped`, an unwritable log
that changes nothing, the rescan and removed-only
unticks, a panic showing Finished, and unit tests for
`queue_end_text` and `log_action`), 3 new `LogAction`
tests in `op_log_tests.rs`, and 2 click tests in
`keyboard_tests.rs` for the Finished Try and Finish
buttons. Every test run uses a fresh temporary folder
for its log. `slint-viewer --check` passes for `run.slint`
and `main.slint`, and `--demo` starts. Real uninstalling
stays switched off: `RealApps::start` still passes no
run factory. `scripts/ci.ps1` with no switches passed:
app 190, apps 266 passed (7 ignored), platform 138
passed (6 ignored), safety 205, upkeepme-core 90.

## Step 4g, part 2: the real Run view

New `crates/app/src/real_run.rs`: one run is one new
thread, which makes one `Outside` from the run factory with
the window's handle and calls `queue::run` with the
reviewed `Approved` list. Every `Event` is sent back to
the window's thread in order, numbered by run, and dropped
when it arrives from an older run. The `Controls` are shared
with the thread: Pause, Stop, Keep waiting, Skip and End
only call `Controls`, and only an `Event` changes a row.
The run has its own factory,
`Option<Arc<dyn Fn(isize) -> Box<dyn Outside> + Send + Sync>>`:
`RealApps::start` passes `None`, so Run stays disabled;
only tests pass `Some`. A source test reads every `src/*.rs`
file and fails if `ThisPc::for_window` appears anywhere in
`crates/app`. `crates/app/src/outcome_words.rs` gives every
`Outcome` its row state, word and detail with no catch-all
arm, and details also show on skipped and done rows.
`RunItem` gained `can-skip`, `can-end`, `can-try-window`
and `word`; Skip and End hide by `can_be_skipped()` /
`can_be_ended()`, and "Try with its own window" stays
hidden while a run goes, then retries one failed app with
`Style::OwnWindow`. During a run, Rescan, ticking and a
second Run do nothing. Closing the window during a run is
kept open once with "An app is still being removed. Close
again to leave its uninstaller running."; a second close
closes the app and asks no app to end. A panicked run thread
marks the last app Unknown and says the run stopped.
Finished, leftovers, the operation log and the post-run
rescan are still not built. Real uninstalling stays
switched off: nothing in production starts a run.

Tests: 31 in `real_run_tests.rs` over a pretend `Outside`
with a pretend clock (every outcome's words, the order of
events and one `Outside` for the whole run, hidden buttons,
each button reaching `Controls`, an old run's events
dropped, closing twice, a panic, and no run when the
factory is `None`), plus 4 click and key tests in
`keyboard_tests.rs` for Pause, Stop, Keep waiting, Skip
and End. Demo defaults are unchanged (new `RunItem`
fields set to what the demo showed); `slint-viewer --check`
passes and light and dark screenshots of the Run view were
checked in a temp folder, not committed.
`scripts/ci.ps1` with no switches passed: app 175,
apps 266 passed (7 ignored), platform 138 passed (6
ignored), safety 202, upkeepme-core 90.

## Step 4g, part 1: the real Review sheet

New `crates/app/src/real_review.rs` (425 lines; the
logic is not in `real_apps.rs`). Opening Review snapshots
the ticked live apps and the scan generation, shows
"Checking…", and a worker thread calls the factory and
`Approved::review(app, Style::Quiet, false, outside)` for
each. The factory is
`Arc<dyn Fn(isize) -> Box<dyn Outside> + Send + Sync>`,
supplied only by `RealApps::start` (the real one makes
`ThisPc::new()`); tests pass a pretend one, and
`real_review.rs` never names `ThisPc`. The answer is
delivered through `invoke_from_event_loop` and dropped
when the generation or the ticked set has changed.
Approved apps are shown in `put_in_order` order with
their `how()` wording and "Needs administrator rights"
when `needs_administrator()`; each `Approved` is kept
for part 2. Unapproved apps stay on the sheet with
plain words for every `NotApproved` and `NoLaunch`
value (no catch-all arm), and are not in the run.
Totals count approved apps only; an unknown size is
left out and said to be unknown, never counted as
zero. The administrator line is said once on the sheet
when any approved app needs it. Removing an item
unticks its app. Scoop and Chocolatey are not
tickable (select-all, invert and ranges skip them)
and their details say "UpkeepMe can't remove this
kind of app yet". The restore-point option is hidden
for real apps and Run is disabled, labelled
"Uninstalling is not switched on yet", and does
nothing. Nothing is uninstalled in this part.

Tests: 10 new pretend-`Outside` tests in
`real_review_tests.rs` (every reason's words, a late
answer dropped, removing an item, the administrator
line, Run doing nothing, Scoop/Chocolatey, totals),
plus a records test for Scoop/Chocolatey. The demo
test was extended to cover `real_review.rs` and to
prove only `real_apps.rs` builds `ThisPc::new()`.
Demo defaults are unchanged (new Slint properties
default to the old behaviour); light and dark
`slint-viewer` screenshots of the sheet were checked
in a temp folder, not committed. `scripts/ci.ps1`
with no switches passed: app 140, apps 266 passed
(7 ignored), platform 138 passed (6 ignored), safety
202, upkeepme-core 90.

## Step 3i: outside check of the review

1. The one failed `scripts/ci.ps1` run was the test's
   fault. `a_failed_source_is_named_even_while_a_search_...`
   asserted the failed state as soon as the first row was
   there; the failure may arrive after the row. It now
   waits for both, and so does
   `one_failed_source_keeps_the_other_rows_and_names_the_source`,
   which had the same fault.
2. `a_source_reported_as_failed_stays_failed_if_it_answers_
   before_its_turn`, rewritten in item 4, no longer proved
   its rule: with the rule removed it still passed, because
   the registry had already finished. The registry now waits
   behind a second door, and the test fails without the rule.
3. The merge index from item 4 did not trim text where
   `same_text` does, so a stray space could hide a match.
   The scanner trims names already, so no real list was
   affected. The old and new merges were compared on 80,000
   random lists: no difference after the fix.

## Step 3i, items 5 and 6: read-only proof and safety still holds

Part 4 of `docs/phases/review/PHASE3-REVIEW.md` has the full
evidence, file and line for every hit.

**Item 5.** Added-line audit of
`git diff f6e0c63..HEAD` (the commit before step 3a
commit 1) plus a current-code search of production
files for the Win32/COM/MSI/WMI spellings. The only
production file writers added in Phase 3 are the two
allowed ones: the cache,
`crates/safety/src/app_cache_file.rs:109`
(`AppCacheFile::write`, lines 117, 121–127, 132), and
the export, `crates/safety/src/export_file.rs:43`
(`write_export_file`, lines 51, 56–62, 69). Their
only production callers delegate and open no file
(`crates/apps/src/engine/real.rs:192`,
`crates/apps/src/engine/coordinator.rs:399`,
`crates/app/src/real_apps.rs:200`). No production
place added in Phase 3 starts a program
(`std::thread::spawn` is a Rust thread; the
`powershell.exe` / `Dism.exe` / `choco.exe` strings
in `crates/apps/src/scan_other.rs:133–171` are
uninstall-command data for Phase 4, never launched)
or changes the registry (every registry open added
or changed uses `KEY_READ`; no `RegSetValue` /
`RegCreateKey` / `RegDelete*` token appears in any
added line). Test-only writes and `cmd` / `icacls`
starts are listed by file and line in Table 5.2 of
the review: all in `*_tests.rs` or `#[cfg(test)]`
helpers, inside temporary folders the test created.
No other writer, launcher or registry change was
found, so nothing was stopped on.

**Item 6.** `cargo test -p safety --no-fail-fast`:
199 passed, 0 failed. Supporting reruns:
`cargo test -p platform registry_apps` — 5 passed;
`cargo test -p platform registry_raw` — 13 passed.
For `safety`, `UninstallEntryRecord` /
`read_store_packages` / `uninstall_entry_state` /
`uninstall_root_counts` are unchanged in shape, values
read and error behaviour, and
`program_folder_inventory.rs` was not touched. One
change must be stated plainly: HKCU View32 now opens
the literal `WOW6432Node` path with the 64-bit flag
instead of the plain path with the 32-bit flag, so
`safety` receives each distinct HKCU key once instead
of twice (the plain path returns the same names under
either flag, proved by
`real_hkcu_views_return_the_same_key_names`); the
safety test
`real_app_list_can_be_read_without_changing_anything`
asserts per-root counts and distinct keys and passes.
The full `scripts/ci.ps1` was run three times for this
step; the results of all three runs are recorded under
"Step 3i, items 5 and 6: full CI runs" below. Phase 3
is not marked approved and Phase 4 was not started.

## Step 3i, items 5 and 6: full CI runs

Three runs of `scripts/ci.ps1` with no switches, on
the same tree (docs only changed afterwards to record
these results). All three passed `cargo fmt --check`
and `cargo clippy --all-targets -D warnings`, and
`safety` passed 199/199 in every run.

1. **FAILED (exit 101).** One test failed:
   `real_steady_tests::a_failed_source_is_named_even_while_a_search_has_no_match`
   (`crates/app/src/real_steady_tests.rs:406`,
   assertion `left: 1`,
   `right: 4` — scan state still 1 instead of the
   expected partial-failure state 4). Counts: app
   128 passed / 1 failed; apps 183 passed; platform
   116 passed; safety 199 passed; upkeepme-core 89
   passed. This is an `app` timing-sensitive scan
   test, not a safety failure, and it was not fixed
   in this session, which was limited to items 5
   and 6.
2. **Passed.** "Full run passed." Counts: app 129,
   apps 183, platform 116, safety 199, upkeepme-core
   89 (plus 0-test targets).
3. **Passed.** "Full run passed." Same counts as
   run 2: app 129, apps 183, platform 116, safety
   199, upkeepme-core 89.

So the three runs are 2 passes and 1 failure, not
three passes. The failing test passes in runs 2 and 3
and in the dedicated safety run above; no code was
changed between the runs to make it pass.

## Step 3i, item 4: try to break it

Three commits, each with its failing tests and fix
together, full `scripts/ci.ps1` before each. See Part 3
of `docs/phases/review/PHASE3-REVIEW.md` for every case, test name and
result. Problems found and fixed:

1. Merging was quadratic with an allocating comparison
   per pair: 5,000 entries took 23 s + 46 s in debug.
   Kept entries are now indexed (folder+name, command,
   name+version+publisher; between lists only same-folder
   or folderless entries are scored) and always verified
   with the original match/score functions: 50 ms + 137 ms.
   Two apps both reporting install folder `C:\` merged
   into one on the shared-folder score of 100; a folder
   only short-circuits when it names something below the
   drive letter. `paths_equal` now compares segment by
   segment, so `C:/Apps/Acme/` equals `C:\Apps\Acme`.
2. A registered app was listed as unregistered when the
   scan root held a short name anywhere in it (the user
   profile is often `MARCOI~1`): child paths built from
   the root as given never matched the long-spelling
   skip list. Both spellings are now checked on both
   sides in `scan_folder`, `first_level_diagnostics` and
   the `skip_folders` root guard.
3. One timing-sensitive failure was reproduced
   (`nothing_from_an_older_scan_arrives_after_a_new_one_
   starts`, once in five `apps` runs): `start` only
   spawns the coordinator thread, so the two registry
   workers raced for the first call. The test now waits
   until the first worker has entered. Two deadline tests
   that raced a sleep against the source limit now hold
   the answer behind a door until the `Failed` state is
   observed. No limit was raised and no retry was added.
   The second failure recorded below could not be
   reproduced in six full runs; see the review for which
   tests were checked and what could not be tested.

## Step 3i, items 1 and 2 only

`docs/phases/review/PHASE3-REVIEW.md` now has one row for every line in
Phase 3 of `PLAN.md` and every rule in `PHASE3-STEPS.md`,
with the function and the exact test name (each name was
searched for and confirmed before being written down; rules
with no test say so). Item 2 broke 64 rules one at a time
— merging, hiding, protecting, sizes, the cache, "real
apps cannot be removed", `directory_roots.rs` and
`engine/ownership.rs` — ran the named test, restored the
code with `git checkout`, and checked `git diff` was empty
after each. Every break was caught by a test. Four tests
were added because the old ones did not pin the rule:
`a_score_of_exactly_one_is_a_match`,
`a_folder_counts_more_than_a_size_for_richness`,
`empty_strings_are_not_equal_folders_or_commands` and
`unregistered_apps_do_not_own_folders`. No existing test
expectation was changed and no rule was weakened. Item 3
(the BCU comparison) was already done and was not repeated.
Items 4 to 6 were not started at that point (item 4 is
recorded above). Full `scripts/ci.ps1`
passes: 129 app, 165 apps, 116 platform, 199 safety and
84 `upkeepme-core` tests.

## Fix: the Apps header tick box did not deselect

The header tick box bound its state to `selected-count ==
apps.length`. `selected-count` is every ticked app, and
`apps.length` is every visible row, so a visible locked or
saved row (or a tick hidden by the filter) kept the box on
partial forever; `CheckBox.flip` then went back to 1 and
selected again. The state is now computed in
`apps_model::List::select_all_state` from the visible
tickable rows only (1 all ticked, -1 some, 0 none) and
pushed as `select-all-state` by both the demo and the real
controllers; the Slint binding is just that property. A
second click from state 1 still sends `clear-requested`.
Tests: three model tests, a real mouse-click test in
`keyboard_tests` (select, then deselect, with locked rows
present), and a real-scan test with a protected row. The
first two full-suite runs each failed one unrelated,
timing-sensitive scan test under parallel load; both
passed alone, and `cargo test --workspace -- --test-threads=4`
passes completely (129 app, 153 apps, 116 platform, 199
safety, 81 upkeepme-core). `slint-viewer --check` passes
for `apps.slint` and `main.slint`; light and dark
screenshots at 1180x760 were taken and checked (sample
data has no selection, so they match the committed ones
and were not re-committed).

## Step 3g: running the scan

Written outside this PC and delivered as a patch. The code
is in `crates/apps/src/engine`:

- `mod.rs`: `ScanEngine` (`start`, `cancel`, `generation`),
  `ScanInputs` (everything read from the PC, so tests can
  replace it), `ScanLimits` (every time limit) and
  `ScanUpdate` (what the page receives).
- `coordinator.rs` and `coordinator/start.rs`: one thread
  owns the list, workers only send it messages.
- `list.rs`: rows keep their ID and place.
- `sizes.rs`, `icons.rs`, `cache.rs`: the rules for each.
- `real.rs`: the real sources.

Decisions a later step must keep:

1. Sources finish in any order but are merged in a fixed
   one, so the same PC always gives the same list.
2. The folder scan is skipped, with a problem, when the
   registry list is incomplete. Otherwise installed apps
   would be shown as "Not registered".
3. When a visible entry takes over a hidden one between
   lists, the row keeps the ID it was shown with
   (`merge_into_base`). Never use a row's `id` as a package
   name or registry key; use `package_names` and
   `registry_keys`.
4. A saved row (`CachedApp`) has no command, key or package
   name, so it cannot remove anything. Show it, but keep its
   tick box disabled until the live row replaces it.
5. The page must compare an update's `generation` with
   `ScanEngine::generation` on the UI thread, because an
   update may already be queued when a new scan starts.
6. The list is saved only when every source worked and no
   app came or went during the scan.
7. Sizes and icons are never read from a network path.

Checked before delivery: compiled for Windows and tested
under Wine, and thirteen rules broken on purpose, each caught
by a test. Not checked before delivery, because Wine cannot:
the junction tests, the Store and Windows Features sources,
and all real times. Add them here from this PC:

- First rows without a saved list: 0.108 s (debug build).
- First rows with a saved list: 0.014 s (debug build,
  target one second).
- Whole scan with sizes and icons: 1.3 s (debug build).

## Step 3h, part 1: connect the Apps page

The Apps page now runs the real scan without `--demo`.
Search, sort, filter and selection live in one shared
model, `crates/app/src/apps_model.rs`, used by both the
demo controller and the new `crates/app/src/real_apps.rs`.
Updates arrive through `slint::invoke_from_event_loop`
and are dropped there when their `generation` is not the
newest. Saved rows are shown with the tick box disabled
until the live row of the same ID replaces them; the
visible list is one `VecModel` updated in place, so the
scroll position, ticks, focused row and open details stay
put while rows, sizes and icons arrive. Protected apps
show a lock and cannot be ticked; updates and system
components stay hidden until the system filter is on.
Real apps can be ticked, but Uninstall is disabled and
says "Uninstalling arrives in the next phase"; every
other page says it is not ready yet without `--demo`.

Not done yet (part 2): export to CSV/JSON, the
"some results missing" state beyond the failed-source
notice, and the light/dark screenshots.

The four rules were broken on purpose (demo reaches
the real inputs, generation drop, ticks by ID, real app
to a run), each failing test shown, then restored.

### Outside review fixes: step 3h, part 1

Each has a test in `crates/app/src/real_steady_tests.rs`
that failed before the fix:

1. The open details panel was remembered by position, so
   rows arriving above it switched it to another app. It is
   now remembered by ID (`List::open_details`). The demo had
   the same fault when sorting.
2. Before the first source answered, the page could say "No
   apps found". It says "Looking for apps".
3. A search with no match said "No apps found". It says "No
   apps match" and offers to clear the search.
4. An unknown date sorted as the oldest and matched the
   "old" filter; an unknown size matched "small". Unknown
   dates sort last, and unknown values match neither.
5. Each refresh made every icon again, so every row with an
   icon was replaced each time. Pixels are now shared.
6. The tray kept its old total when a size arrived later.
7. The app count included hidden system entries.
8. "Lock" and "Unlock" did nothing. They say they arrive in
   the next phase.
9. Settings showed switches that did nothing. It says it is
   not ready yet, like the other pages.

Merging was slow in debug builds because each name was
trimmed again for every comparison. It is now trimmed once
per entry, with the same result on 200,000 random lists.
`scripts/ci.ps1` now judges by exit codes only, so
redirected output no longer stops it in PowerShell 5.1.

## Step 3h, part 2: missing results and unknown values

Only `crates/app/src/real_apps.rs` and its tests in
`crates/app/src/real_steady_tests.rs` changed. No
`crates/apps/src/engine` change, no export, no
screenshots.

Nine tests were written first. Three passed at once
(the settled failed-source display already worked):
`one_failed_source_keeps_the_other_rows_and_names_the_source`,
`two_failed_sources_are_both_named` and
`every_source_failed_says_so_and_names_every_source`.
Six failed before the fix: a failed source hidden
behind a no-match search, a cancelled scan shown as
plain results, both unknown-size totals saying
"0 B" / hiding the incomplete note, and both rescan
tests (at first `rescan_keeps_tick_focus_and_details_while_a_source_has_not_answered_yet`
passed only because a saved cache kept the row; with
the saved list disabled it failed, as the rescan
tests now do).

What landed. `scan_view` now puts a cancelled scan
first: state 4 with "Stopped early. The list is
incomplete: ..." and the rows found so far kept.
Failed sources are checked before "No apps match", so
a search with no match still names the failed source
in plain words under "Some apps may be missing"
(state 4, or state 5 when nothing at all is listed).
`selected_total_text` counts ticked rows by ID,
leaves unknown sizes out of the sum, says "Size
unknown" when every ticked size is unknown, and
appends "(total incomplete)" when some are; the
selected summary, the tray and the Review totals all
use it. A rescan holds the previous scan's rows by
ID, keeping a row only while its own source is still
`Waiting` in the new scan, and drops `previous`
when the new scan reports its outcome; the first
update of a new generation resets `live`, so a scan
that merges nothing shows nothing stale.

Proved by, by name: failed sources -
`one_failed_source_keeps_the_other_rows_and_names_the_source`,
`two_failed_sources_are_both_named`,
`every_source_failed_says_so_and_names_every_source`,
`a_failed_source_is_named_even_while_a_search_has_no_match`;
cancelled - `a_cancelled_scan_keeps_rows_found_so_far_and_says_the_list_is_incomplete`;
unknown totals -
`unknown_sizes_are_left_out_and_say_size_unknown_when_all_are_unknown`,
`a_mixed_known_and_unknown_total_says_it_is_incomplete`;
rescan by ID -
`rescan_keeps_tick_focus_and_details_while_a_source_has_not_answered_yet`
(tick, focus and open details stay on the Store row
while the Store has not answered) and
`a_rescan_drops_the_tick_of_an_app_that_is_really_gone_once_it_finishes`
(the Store row stays while its source is pending;
Beta's tick is gone once the scan finishes). A first
version that held every previous row until the scan
finished regressed
`real_tests::stale_updates_are_dropped_by_generation`;
the per-source rule above is what that test and the
rescan tests now both pass. `scripts/ci.ps1` passes
completely: 108 app, 141 apps, 107 platform, 192
safety, 72 `upkeepme-core` tests.

Outside review fix: a second rescan before the first had
answered emptied the list and dropped its ticks, because
only the unfinished scan's rows were held. Every row on the
page is now held
(`a_second_rescan_before_the_first_answers_keeps_ticks_and_rows`).

## Step 3h, part 3: export and screenshots

Three commits, tests first each time (compile failures,
then assertion failures, then green). No
`crates/apps/src/engine` change, no new dependency
(the `Win32_UI_Shell_Common` feature of the existing
`windows` crate was added for `COMDLG_FILTERSPEC`).

**Commit 1: writing the file.** Pure `upkeepme_core::export`
(`to_csv`, `to_json`): name, publisher, version, size in
bytes, size source, install date, source, install folder,
uninstall command, registry keys (full paths) and package
names, in that order. Unknown is empty in CSV and `null`
in JSON, never `0`. CSV prefixes a value starting with `=`,
`+`, `-`, `@`, a tab or a carriage return with `'`, quotes
commas/quotes/line breaks, and starts with a UTF-8 BOM.
One writer, `safety::write_export_file`: temporary file
beside the target, synced, swapped in by rename, so a
failed write leaves the old file whole; refuses links,
folders, relative and network paths. Registered in
`FILE_WRITERS` in `one_door_tests.rs`; the swap test now
expects exactly `app_cache_file.rs`, `export_file.rs` and
`op_log_write.rs`, one rename each, and the export
writer's network refusal. 9 export tests and 6 writer
tests. One pre-existing clippy fix rode along:
`bytes.len() % 2 != 0` in `exclusions_text.rs` (the
1.99 clippy `manual_is_multiple_of` lint).

**Commit 2: the page.** `platform::show_save_dialog`
(`IFileSaveDialog`, CSV first then JSON, `FOS_OVERWRITEPROMPT`
so Windows asks before replacing). `app::export` holds
the `SaveDialog` trait (fake in tests, `WindowsSaveDialog`
in production); the demo says "Export is not available in
demo mode" and never builds a dialog. `RealApps::on_export`
exports only the visible live rows, in the order shown
(saved rows are dropped by `live_in_order`), stays
disabled until the scan finishes, and says the export is
incomplete, naming the failed source or the stop, when
a source failed or the scan was cancelled. Cancelling
does nothing; success says how many apps were saved;
failures say why in plain words. 11 export tests with a
fake dialog (including Tab-then-Return on the button)
and a demo mouse-and-keyboard test in `keyboard_tests.rs`.

**Commit 3: screenshots.** Sixteen pictures in
`docs/screens/apps-export-*`, light and dark at 1180x760
and 900x600, from `slint-viewer --load-data` on invented
data only (`apps-data.json` and variants): normal list,
open details, "Some apps may be missing", and an
incomplete total. All sixteen were opened and checked:
no overlap or clipped text from the new Export list
button. Row names elide beside the 340 px details panel
at 900x600 (pre-existing narrow behaviour), and the
details shots show the tray mid-rise (the pre-existing
`slint-viewer` capture limitation). No screenshot or
export of real apps was committed.

### Outside review fixes: step 3h, part 3

1. **Steam.** An `InstallPath` whose folder is gone was
   reported as a problem, so a PC where Steam had been
   uninstalled said "Some apps may be missing" on every scan
   and failed `real_steam_counts`. The step 3e rule was
   wrong. It is now a problem only when the drive is missing
   too; otherwise Steam is not installed.
2. **File type.** Choosing "JSON file" could save JSON as
   `apps.csv`. The dialog now has a default extension, which
   Windows changes with the type, and the name decides the
   format.
3. **Dialog options** are added to Windows' own instead of
   replacing them, and COM is balanced after `S_FALSE`.
4. **A file open in Excel** failed only after the temporary
   file was written, left it behind, and advised another
   folder. It is now found out first, and says the file is
   open in another program. Read-only and disk full have
   their own words too.
5. **The note** wraps on its own line. A long one pushed the
   page past the edge of a 900-wide window. A new scan clears
   it.

## Comparison with BCU (step 3i, item 3)

Done outside this PC from the user's own exports, which are
not in the repo. BCU 6.3.0.0 listed 271 entries and UpkeepMe
219. Matched by registry key, package name or folder:

- **Registry: identical.** Every key in one list is in the
  other. No visible entry was hidden or the reverse, except
  that UpkeepMe merges an MSI with the installer that holds
  it into one row.
- **Windows Features: identical**, 12 of 12.
- **Only in BCU, 57:** 42 packages in the Windows folder
  (hidden by design), 10 Windows tweaks (not apps), 3 loose
  folders inside other apps, one Explorer-menu package
  that belongs to a listed app, and Photos.
- **Only in UpkeepMe, 6:** folders of installed apps shown a
  second time as "Not registered".

Fixed from it:

1. **Folders of installed apps** (`engine/details.rs`,
   `platform::msi_folders`). An MSI often has no
   `InstallLocation`. Its folder now comes from Windows
   Installer's component list, and an NSIS or Inno Setup
   app's from its uninstaller. A folder that holds an
   installed app, an `<app>-updater` folder and a
   vendor-and-product folder of an installed app are not
   listed.
2. **Install dates** that the entry leaves out come from the
   uninstaller's or folder's creation date, as in BCU.
3. **Photos** is listed.
4. **Quotes** around an install folder are removed.
5. **MSI icons.** Most MSI entries have no `DisplayIcon`;
   Windows Installer keeps the icon under its own product key
   (`platform::msi_product_icon`). The real scan test now says
   why an icon is missing, without names.

6. **Icons asked for too early.** Icons were requested as
   soon as the registry had answered, before
   `engine/details.rs` had found where MSI icons are, and
   each app was asked for only once. A changed request is now
   asked again, and an answer to an older one is ignored.
   `platform::icon_frames`, written on a wrong first guess,
   is removed: on the second PC it never gave an icon that
   Windows did not.
7. **Folders listed twice.** A vendor folder shared by
   several apps is a root of its own and was also searched
   as part of Program Files. Second PC: one repeated ID.
8. **Parts of installed apps listed as "Not registered".**
   The second PC's comparison showed 33 such folders, of
   which about 8 were right. `directory_roots.rs` now
   decides which shared parents may be searched: never a
   whole drive (two apps directly on `C:\` were enough),
   never below a Windows or shared folder, never inside a
   registered app. `engine/ownership.rs` also asks Windows
   Installer which folders hold an installed app's files.
   If that list cannot be read, no folder is listed and the
   scan reports a problem. `Hyper-V` and `Installer2` joined
   `safety`'s name lists, so they are also refused for
   deletion. Phase 5 must keep relying on `safety`, not on
   this list being right.

After fixes 1 to 4, on the user's PC (debug build): first
rows 0.11 s, or 0.02 s with a saved list; whole scan 1.6 s;
Store 48, Windows Features 12, no folder listed as "Not
registered", 0 problems.

For Phase 4: a folder from `engine/details.rs` is inferred.
It may stop a folder from being called unregistered, but must
never be the only reason to delete one.

## Outside review fixes: steps 3d to 3f

One commit per fix, each test written first and
shown failing before its fix (compile failure,
assertion or panic). Items 1 to 6 were also broken
on purpose after fixing, confirmed failing, and
restored. Step 3g was not started.

1. **Folder scan (`crates/apps/src/directory.rs`).**
   `icon_directory` cut unquoted paths at the first
   space; it now takes quoted and unquoted paths
   whole, strips a trailing `,0` / `,-101`, and
   expands `%NAME%` variables (unknown names left
   as written). `GetDirectoriesToSkip`'s guard is
   ported: a skip candidate that is a scan root or
   above one is dropped, so an app installed in
   `C:\Program Files` or `C:\` no longer skips every
   folder. Mutation: removing the guard failed both
   root tests. Tests cover `C:\Program Files\Foo\foo.exe,0`,
   quoted and unquoted spaced paths, variables, and
   roots with an unregistered sibling still found.
2. **Windows Features (`platform::features`).** The
   WbemLocator CLSID was wrong (now the windows
   crate's `WbemLocator`, 4590F811-1D3A-11D0-891F-
   00AA004B2E24), the namespace was `ROOT\DEFAULT`
   (now `ROOT\CIMV2`), and `CoSetProxyBlanket` with
   impersonation is called on the services object.
   The `real_windows_features_counts` assertion
   inverted when the query succeeded and was
   corrected. Every "this PC has no WMI" claim was
   deleted: an independent `Get-CimInstance
   Win32_OptionalFeature` showed 91 features, 12
   enabled, before the fix. Mutation: reverting the
   namespace failed the strengthened live test.
   Live query now lists 90 features, 12 enabled
   (one `InstallState` 3 row skipped, as BCU
   skips it); `Win32_System_Rpc` was enabled for
   the blanket constants.
3. **Store names.** `extract_from_pri` now stops
   at the first NUL (`pri_text_from_buffer`, tested);
   an unresolved manifest name falls back to
   `package.DisplayName()` before the package name,
   and a publisher is never `ms-resource:` text
   (platform drops it, `apps` marks it unknown).
   Mutation: dropping the NUL stop failed the
   pri-text test. The real Store test now asserts
   no name or publisher contains a control
   character, is over 256 characters, or shows
   `ms-resource:` text.
4. **Never unlock.** `merge_pair` ORs
   `protected_never_unlock` and
   `external_content_unknown` (decision recorded
   in `merge.rs`: OR for both, like `protected`; a
   non-Store entry's `false` is not evidence about
   a Store manifest, so AND would erase "cannot
   tell" whenever anything merged). Both are in
   the randomised test. The `merge.rs` module docs
   now list every `App` field and how merging
   treats it. Mutation: dropping the ORs failed
   the direct test.
5. **Links.** `scan_directory`'s subfolder loop
   used `path.is_dir()` (follows links) and the bin
   loop used `exe.is_file()`; both now use
   no-follow metadata. Tests: junctions at level
   1 (existing), level 2, as a `bin` folder, and
   inside a `bin` folder. Mutation: restoring
   `is_dir()` failed the level-2 and bin tests.
6. **Unregistered details.** A folder directly
   inside a scan root (level 1) has no publisher;
   the publisher comes from the parent only when the
   parent is not a scan root. Bin-style names match
   by beginning: a listed name followed by a
   separator or digit (`app-1.2.3`, `app2`) is
   bin-style, so `Squirrel\app-1.2.3` is named
   Squirrel; `WinRAR` and `AppName` stay normal.
   Mutation: exact-match only failed the Squirrel
   test. One pre-existing expectation (level-1
   publisher) was corrected, not weakened.
7. **Steam.** The shell-open fallback passed
   `HKEY_LOCAL_MACHINE\` inside the subkey path;
   it now opens the subpath under the hive. An
   `InstallPath` whose folder is missing is a
   problem, not "not installed" (shell fallback
   tried first). `installdir` must be a single
   folder name: `..`, separators and drive
   letters are refused and reported.
8. **Other sources.** Chocolatey: `lib\chocolatey\
   chocolatey.nuspec` merges into Chocolatey
   itself, keeping its version. Scoop: an app
   folder named `scoop` is skipped, UTF-8 BOMs
   are accepted in JSON, `root_from_shim` tries
   `scoop.ps1` when `scoop.cmd` is missing, and
   `expand_env_with` no longer repeats the text
   before an unknown variable. Store:
   `icon_source` is threaded from the platform
   record through `StorePackage` to the app.
9. **IDs.** `ids_tests` joins every fake source
   and asserts no two apps share an ID. Mutation:
   giving the Steam client the Scoop ID failed it.
10. **Tidy (last fix commit).** `store_manifest.rs`
    and `chocolatey.rs` share one XML reader in
    `platform::xml`; `apps/src/lib.rs` (896 lines)
    split into `types.rs`, `helpers.rs`,
    `scan_registry.rs`, `scan_store.rs` and
    `scan_other.rs` with no behaviour change.

**Real counts, no names** (independent read-only
PowerShell where one exists):

| Source | UpkeepMe | PowerShell |
|---|---|---|
| Registry entries | 177 keys, 150 apps after dropping bare keys (177 read, 0 problems) | 177 subkeys (55 + 107 + 15 + 0) |
| Store packages | 92 listed by the platform scan (46 listed, 46 hidden by the apps scan) | 135 `Get-AppxPackage` (all types) |
| Enabled Windows Features | 12 of 90 listed | 12 of 91 |
| Unregistered folders | 20 apps from 4 roots | no equivalent command |

Differences: the 27 registry keys not in the app
count are bare keys (no name, publisher or command)
dropped by design; PowerShell's Store list includes
framework, resource and bundle packages, which the
`PackageTypes.Main` scan excludes; the one
unlisted feature has `InstallState` 3, skipped by
BCU's mapping. Directory first level: 62 looked at,
17 skipped for a registered app, 30 skipped as
system folders, 3 links, 0 unreadable roots.
`scripts/ci.ps1` passes completely: 62 app, 83
apps, 101 platform, 185 safety, 71
`upkeepme-core` tests.

## Step 3f: unregistered apps on disk

Reference thresholds listed before coding. BCU
`DirectoryFactory` (Apache-2.0): roots from
`GetProgramFilesDirectories` (both Program Files
folders plus `Programs` under AppData, LocalAppData
and CommonAppData), extra roots from a parent shared
by two or more apps (excluding `Common Files`) and
good names at fixed-drive roots (Apps, App,
Applications, Programs, Games, Game, Portable*,
PortableApps, LiberKey; network skipped, removable
only when configured), skip install folders,
uninstaller directories and icon directories;
`AppExecutablesSearcher`: top-level `*.exe` plus
`bin`-style subfolders, language folders (length 5,
`-` at position 2), short names held back, `7z.exe`
removed, more than 40 programs skips the folder.
Level 0 in `TryCreateFromDirectory` is the folder
passed in; the step's "no more than two levels deep"
is implemented as root 0, children 1, grandchildren
2, so a level-3 app is not found (stricter than
BCU's helper call).

What landed. `crates/apps/src/directory.rs`
(`directories_to_scan`, `stock_roots_from_env`,
`scan_directories`): whole-segment skip comparisons
(BCU's `Contains` bug not copied: `Foo` does not
skip `Foobar`), safety's `CONTAINER_NAMES`,
`SHARED_NAMES` and `NOT_APP_NAMES` reused (now
`pub` in `safety::program_folder_rules`) plus
`Windows...` names for system folders, junctions
and links never entered, cancellation checked
before each folder, an unreadable folder is a
problem while the others list, entries marked
`not_registered` with `AppSource::Unregistered`
and merged last by the caller. `platform::drives`
enumerates logical drives through the `windows`
crate. No `check_program_folder` call anywhere:
"unused program folder" is only the
`not_registered` mark; `safety` decides in Phase 5.

Tests first: 15 in `directory_tests.rs` (compile
failure before the module, then green) covering
40/41 programs, levels 2 and 3, a junction, `Foo`
beside `Foobar`, `bin` as a subfolder and as a
candidate, language folders and `7z.exe`, an
unreadable folder (live `icacls` denial, skipped
when the machine refuses), cancellation, both
extra-root rules, and merging last. Real scan
then found 0 apps; the outside-review pass
above fixed the icon parsing and root guard, and
the same scan now finds 20 apps. `scripts/ci.ps1` passes completely (62 app, 69
apps, 88 platform, 185 safety, 70 `upkeepme-core`
tests). Not built here: the scan orchestration,
sizes and cache (step 3g).

## Step 3e: Steam, Scoop, Chocolatey and Windows Features

One commit per source. Reference thresholds listed
before coding. Steam (`SteamHelper` /
`SteamFactory`, Apache-2.0): HKLM `InstallPath`
(`SOFTWARE\Valve\Steam`, then `WOW6432Node`),
fallback to the `steam` shell-open command; both
`config\libraryfolders.vdf` and
`SteamApps\libraryfolders.vdf`; `appmanifest_*.acf`
with `name` / `SizeOnDisk` / `installdir`, install
folder under `common\` only when it exists, name
falling back to `installdir`, client fixed 700 MiB.
Scoop (`ScoopFactory`): `SCOOP` / `SCOOP_GLOBAL`,
shim in `PATH`, both `config.json` places
(`root_path`, `global_path`), `apps\<name>\current\
manifest.json`; BCU runs PowerShell `scoop export`.
Chocolatey (`ChocolateyFactory`): BCU runs `choco
--version` then `choco list --detail`; we read
`.nuspec` files in `lib` instead. Windows Features
(`WindowsFeatureFactory` / `WmiQueries`):
`Win32_OptionalFeature`, `InstallState` 1 enabled /
2 disabled, 40-second join limit.

What landed. `platform::steam` (registry + VDF +
appmanifest parsing, missing vdf-listed library is
a problem, other libraries still list), `platform::scoop`
plus a small hand-rolled `platform::json` parser
(no JSON dependency added, following the
store-manifest precedent), `platform::chocolatey`
(`.nuspec` parsing, deduplicated by id keeping the
higher version), `platform::features` (WMI through
`Win32_System_Wmi`, on a worker thread with the
40-second limit). `apps` gained `scan_steam`,
`scan_scoop`, `scan_chocolatey` and `scan_features`
with fake-tested sources and platform adapters.
`App::from_source` and `SizeSource::Estimated` were
added for the non-registry sources. A Steam game
that is also in the registry merges into one app,
tested. Real scans: this PC has no Steam, Scoop or
Chocolatey (empty, no problem each). The first
Windows Features attempt listed nothing because
the WbemLocator CLSID was wrong and the namespace
was `ROOT\DEFAULT`; an independent
`Get-CimInstance Win32_OptionalFeature` showed 91
features, 12 enabled, so the "no WMI" reading was
our bug. Fixed in the outside-review pass below:
correct CLSID, `ROOT\CIMV2`, `CoSetProxyBlanket`
with impersonation, and the live query lists 90
features, 12 enabled (one `InstallState` 3 row is
skipped, as BCU skips it). Not built
here: unregistered folders (step 3f), scan
orchestration, sizes and cache (step 3g).

## Step 3d: Store apps

Reference special cases listed before coding. BCU
`StoreAppHelper/AppManager.cs` (Apache-2.0):
`FindPackagesForUserWithPackageTypes` for the current
user with `PackageTypes.Main`, skipping packages whose
status is disabled or not available (framework and
resource checks commented out); `AppxManifest.xml`
in the install folder, `Properties` display name,
publisher and logo; `ms-resource:` names resolved
through `resources.pri` with
`SHLoadIndirectString`; first valid name skipping
empty and `ms-resource:` values; protected when
`SignatureKind` is System. `StoreAppFactory.cs`
(Apache-2.0): rating id is the prefix before the
first `_`, `SystemComponent` when protected or under
the Windows folder, and the helper process runs
`/query`. Mole `Test-ListableAppxPackage`,
`Test-RemovableAppxManifest` and
`$script:ProtectedPackageNames` in `bin/uninstall.ps1`
(GPL-3.0): hide framework, resource, bundle, System
signature, `Microsoft.Windows.*`, the six protected
names, `Test-ProtectedApp` names and packages inside
the Windows folder; `AllowExternalContent` absent,
`false` or `0` is removable, anything else hides, and
a missing `Properties` section or manifest hides.

What landed. `platform::store_packages` (plus the
pure `store_manifest`) lists the current user's main
packages through `PackageManager` on an STA thread:
`FindPackagesByUserSecurityIdWithPackageTypes` is
synchronous in the `windows` 0.62 bindings, so no
asynchronous wait is needed. The current user's SID
comes from the process token. `AppxManifest.xml` is
parsed by local name (namespaces do not matter),
`ms-resource:` names are resolved through
`resources.pri` in BCU's candidate order, and
`read_store_packages` (the `safety` inventory) is
unchanged. `apps::scan_store` hides by reason in
precedence order (status, framework, resource,
bundle, protected names kept, System signature,
`Microsoft.Windows.`, Windows folder, external
content); a manifest that cannot be read keeps the
package with `external_content_unknown` set, the
six protected names are kept with `protected` and
the new `protected_never_unlock` mark, and a name
that is still `ms-resource:` falls back to the
package name. `PlatformStoreSource` caches one
enumeration; a package that fails to load is a
problem and the rest still list. Sizes stay unknown
until step 3g.

Tests first: 10 `apps` fake tests and 8 `platform`
tests (compile failure before the code, then green).
Read-only real tests print counts only: `platform`
listed 91 packages in about 200 ms, all with an
install location, 87 removable, 4 external content,
0 cannot tell; `apps` listed 45, hidden 46 (41 System
signature, 1 `Microsoft.Windows.`, 4 external content),
protected 3, never unlock 3, cannot tell 0, problems
0, in about 200 ms, and merging with the registry
list gave 193 apps with 0 merged with a registry app
on this PC. `scripts/ci.ps1` passes completely
(62 app, 33 apps, 63 platform, 185 safety and 70
`upkeepme-core` tests). Not built here: Steam,
Scoop, Chocolatey and Windows Features (step 3e),
size measurement (3g) and wiring the scan into the
Apps page (3h).

## Step 3c merging fixes (first commit)

Two rules, each test written first and shown
failing (5 merge tests failed before the fix,
including the randomised test). An unregistered
folder never replaces the entry it merges into and
never makes a hidden entry visible: the registered
entry keeps its ID, source and system and update
flags, and the folder only fills missing details,
tested with a hidden system component merging with
its own folder in both orders. When both entries are
hidden, the result stays hidden and keeps both
flags, even when one is a system component and the
other an update; when either is a visible
registered entry or Store app, the result is
visible. `docs/PHASE3-STEPS.md` step 3c corrected
to match. The randomised test now puts
unregistered folders in the second list only and
checks both rules, including the OR of both flags
when every contributor is hidden. Mutation checks:
removing the folder guard in `merge_into_base`
failed `unregistered_folder_never_replaces_a_hidden_system_component`;
restoring the AND flag rule failed
`both_hidden_entries_keep_both_flags_even_when_they_differ`;
removing the folder branches in `merge_pair` failed
the hidden-system-component test at the flag check.
All restored, then green.

## Outside review fixes: steps 3b and 3c

Twelve review items fixed, one commit each, every test
written first and shown failing (compile failure or
panic/assertion) before its fix. Step 3d was not
started. Existing tests that encoded a changed rule
were updated, not weakened: the raw-record fixture in
`crates/apps/src/registry_source_tests.rs` (now
`no_remove: Some(true)` and `Option` flags, with an
empty `problems` list), the real-scan test in
`registry_raw_tests.rs` (unpacks the new
`(keys, problems)` list return and counts
`system_component == Some(true)`), and
`registry_apps_tests.rs` (the both-views test is now
`machine_views_open_the_plain_path_but_hkcu_32_bit_opens_the_literal_wow_path`,
with `uninstall_subpath`/`uninstall_root_path` taking
the hive, and a new module doc). Mutation checks for
items 1 to 5 (break, confirm the test fails, restore):
`fuzzy_name_match` back to byte slicing panics; the
flag `&=` back to `|=` fails
`system_and_update_flags_survive_only_when_both_entries_had_them`;
field-by-field filling fails
`command_sets_move_together_and_only_when_the_kept_entry_has_no_command`;
substring `contains` fails
`orphan_folder_checks_compare_whole_path_parts`;
dropping `|| no_remove_unreadable` fails
`an_unreadable_no_remove_counts_as_protected_and_a_problem`.

1. Non-English panics: `strip_string_from_version_number`,
   `extended_trim_end_any` and `fuzzy_name_match` use
   `get(..)` / suffix checks. Tests cover Café, Яндекс,
   日本語アプリ, Notepad™ and Zoé 2.0, a value named
   Название продукта, and a full merge with such names.
   Audit of every other positional string
   cut in apps, platform, safety and upkeepme-core: all
   remaining slices are at ASCII anchors (drive letter
   `X:\`, `\`, `%`, quotes), at `char_indices`/`rfind`
   boundaries, or guarded by a length/ASCII check
   first (drive-root checks in `paths.rs`/`lexical.rs`,
   `check.rs::parent_of`, `file_identity.rs::parent_of`,
   `recycle.rs::drive_root`, `program_folder_inventory`
   after its `bytes[0..2]` check, `%`-splitting in
   `expand_environment`/`exclusions_env.rs`, the
   `len() == 8` digit guard in `date_from_registry`, and
   `registry_raw_parse::is_update` whose indices are
   only ever tested with `is_ascii_digit` after a
   `len() > 6` guard).
2. Protected means only `NoRemove` or a protected name;
   `system_component` and `is_update` are separate
   flags. A visible entry merging with a system
   component or update is always kept, whatever its
   richness; the result is a system component or
   update only if both were, protected if either was,
   and all registry keys are kept. `docs/PHASE3-STEPS.md`
   step 3b (and 3c) corrected; the steps file was
   renamed from the untracked `PHASE3-STEPS.md.md` to
   its proper name.
3. Uninstall, quiet and modify commands and the
   uninstaller type move as one set: taken from the
   other entry only when the kept entry has no
   uninstall command at all, never mixed; an incoming
   type is ignored when the matched entry can already
   be uninstalled (`MergeResults`).
4. `related_score` folder checks compare whole path
   parts (`C:\Games\Foo` does not match
   `C:\Games\Foobar\un.exe`, matches
   `C:\Games\Foo\un.exe` quoted or not), and
   `uninstaller_directory` returns the full directory
   including unquoted spaced paths. Difference from
   BCU recorded in `docs/PARITY.md`.
5. One bad value makes only that field unknown and
   adds a `ScanProblem`; the app stays. Unreadable
   `SystemComponent`/`NoRemove`/`WindowsInstaller`
   are reported and an unreadable `NoRemove` counts
   as protected. One unreadable registry location is a
   problem while the others still read.
   `REG_EXPAND_SZ` values are expanded
   (`ExpandEnvironmentStringsW`), as .NET does.
6. `EstimatedSize` of 0 is unknown, not 0 bytes.
7. `App::rating_id` added (filled in step 3e), used
   before the registry key name in scoring.
8. HKCU: proved read-only that both view flags return
   identical key names (`real_hkcu_views_return_the_same_key_names`);
   HKCU 64-bit reads the plain path once and HKCU
   32-bit reads the literal `WOW6432Node` path with
   the 64-bit flag. HKLM is unchanged and
   `full_path` names the key really opened. `safety`
   uses the same `platform` locations; its real test
   now also asserts no duplicate keys. Real scan:
   HKLM 64-bit 55, HKLM 32-bit 107, HKCU 64-bit 14,
   HKCU 32-bit 0 (176 distinct keys, was 190 with 14
   HKCU duplicates).
9. `C:\PROGRA~1\Acme Tools Pro\un.exe /S` protects
   `C:\Program Files\Acme Tools Pro`: every possible
   ending at a space is tried; an extra match only
   refuses more.
10. Randomised merge test: 2,000 lists with mixed
    scripts, missing fields, hidden entries and shared
    folders, generated with a built-in xorshift PRNG
    (no new dependency); checks no panic, shuffle
    determinism, no lost registry key, never two known
    folders in one app, and command sets never mixing.
    Read-only real test
    `real_registry_counts_before_and_after_merging`
    prints counts only (no app names): before total
    149, visible 48, system 101, updates 0, protected
    18, problems 0; after total 148, visible 48,
    system 100, updates 0, protected 18.
Verified: `scripts/ci.ps1` passes completely
(`cargo fmt --check`, clippy `-D warnings`, and
62 app, 22 apps, 55 platform, 185 safety and 66
`upkeepme-core` tests).

## Step 3c: merging duplicates

Reference behaviour listed before coding. BCU
`ApplicationEntryTools.AreEntriesRelated` (Apache-2.0):
100 short-circuits for equal install locations, equal
uninstall strings and the two orphan rules, then
`AddScore` rows (fail/unsure/success): RatingId -5/0/+10;
base folder contains other's folder -8/0/-3; 64-bit
equal -5/0/+3; dates -3/-1/+5 (unknown or over 40
hours unsure, within 1 hour true, midnight unsure);
version relaxed -2/0/+5; publisher -5/0/+5; InstallSource
contains other's folder 0/0/+5; display name -5/-2/+8;
trimmed name -5/-2/+8 (only when the first is unsure or
false); name or trimmed name vs other's folder file name
-2/-2/+5. `MergeResults` takes the best score of 1 or
more and copies missing information into the base entry.
`CompareStrings` needs 5 characters (4 relaxed, prefix
wins), then Sift4 `SimplestDistance` with maxOffset 3
must be 0 or less than a sixth of the first string's
length. `Merge-InstalledApps` (Mole, GPL-3.0) merges
within the registry list on folder+name, uninstall
command, or name+version+publisher, with different
folders vetoing, and the richer entry wins (4 for a
folder, 2 for a checked size).

What landed, pure code in `upkeepme-core` only:
`src/merge.rs` (`merge_registry_entries`,
`merge_into_base`, `related_score`, `are_related`,
`registry_entries_match`, `paths_equal`,
`strip_string_from_version_number`) and `src/sift4.rs`
(`SimplestDistance`). Mole's folder veto comes before
any score in both. Merging fills missing details only,
never overwrites a known one, keeps every registry key
and package name, and sets protected/update/system
flags if either entry had them. Both merge functions
sort by canonical key (id, name, folder) and return
that order, so shuffling the input gives the same
result; unregistered folders merge last through
`merge_into_base`, as BCU merges drive results last.

Judgements, recorded. Two BCU inputs are not carried
by `App`: `InstallSource` (its row can never fire, as
in BCU when the value is empty) and a factory-set
`RatingId` distinct from the registry key name or
package prefix, which is derived from those two. The
orphan rules derive the uninstaller directory from the
uninstall command. A known size stands in for Mole's
checked size, which `App` does not flag separately.
Sift4 indexes Unicode scalar values, not UTF-16 code
units, so astral characters count once here. The
version/publisher rule needs both values present: two
missing versions are not a match, unlike PowerShell's
null-coalescing `-eq`.

Tests first: 5 Sift4 and 27 merge tests (compile failure
before the modules, then green; five initial failures
were wrong hand-computed scores in my tests, fixed in
the tests, not the code). Every rule has a merging and a
non-merging case, plus 32/64-bit, two copies in different
folders, similar names, shuffled input, and 1,000
entries (202 ms registry merge, 423 ms between lists,
debug). Verified: `scripts/ci.ps1` passes completely
and the app starts with `--demo`. Not built here: the
other scanners (step 3d), unregistered-folder merging
(step 3f), and wiring `merge_registry_entries` into the
scan (still fake-driven until those scanners land).

## Step 3b: registry apps

Reference behaviour listed before coding. BCU
`RegistryFactory.cs` (Apache-2.0): four roots (HKLM/HKCU x
direct/WOW6432Node); `GetKeyFuzzy` reads a hidden variant
only when the normal value is absent, first non-empty name
with the prefix; `GetUninstallString` falls back to the
quiet command; `EstimatedSize` via `Convert.ToInt64` (strings
occur, bad values empty); `InstallDate` eight digits
`YYYYMMDD` then `YYYYDDMM`; update = non-empty
`ParentKeyName`, `ReleaseType` containing Update/Hotfix, or
a default value longer than 6 starting with ordinal `KB`
with digits first and last; `SystemComponent`/`NoRemove`/
`WindowsInstaller` via `Convert.ToInt32`; type =
`WindowsInstaller`, then an `Inno Setup:` value name, then
a `Steam App ` subkey, then the command; an entry with no
`DisplayName`, no publisher and no uninstall is dropped,
otherwise a missing name becomes empty and falls back to
the key name. Mole `bin/uninstall.ps1` (GPL-3.0):
`Test-UninstallEntryFlag` parses a number or text; a DWORD
`EstimatedSize` above the signed range reads back negative
and wraps by 2^32; `Test-UninstallEntryIsUpdate` also
accepts `^KB\d{6,}`; `ConvertFrom-UninstallEntry` hides
nameless, command-less, system-component, `NoRemove`,
update and `$script:ProtectedApps` entries (12 `-like`
patterns, case-insensitive). Mole's NSIS/Inno detection
opens the uninstaller file, which this step does not do.

What landed. `crates/platform/src/registry_raw.rs` (plus
pure derivations in `registry_raw_parse.rs`) reads one
entry at a time through the same helpers as
`registry_apps.rs`: plain `Uninstall` path plus view flag,
shared `open_key`/`subkey_names`/`uninstall_subpath`.
`list_uninstall_keys` and `read_raw_uninstall_entry` return
a typed `RawRegistryEntry`: string/DWORD/QWORD values kept
apart, hidden uninstall and quiet values, quiet fallback,
about URL (first of `URLInfoAbout`/`URLUpdateInfo`/
`HelpLink` containing a dot), flags as number or text
(`true`/`false` text accepted too; other text is false, as
in Mole), update and protected derivations. Protected
means `NoRemove`, a protected name, a system component or
an update: Mole hides all of them, we keep and mark them.
`read_uninstall_entries` / `UninstallEntryRecord` are
unchanged, so `safety` still receives the same inventory
and still refuses on any error; here one bad entry is an
error for that entry only. `crates/apps`: `RegistryEntry`
carries the uninstaller type, `scan_registry` drops a
bare key (no name, no publisher, no command) and labels a
nameless entry with its key, `size_from_registry` wraps a
negative signed-range value by 2^32, and
`PlatformRegistrySource` adapts the raw reader to the
`RegistrySource` trait.

Judgements, recorded. NSIS is detected only by a
`Nullsoft` marker in the command itself; the file scan
BCU and Mole use is deferred, and the uninstaller file is
never opened here. The `KB` update rule follows BCU's
ordinal first/last-digit check, not Mole's six-digit
regex. A blank (not just absent) normal uninstall value
falls back to the quiet command.

Tests first: 7 `platform` tests (compile failure before
the module, then green) covering the full 12-pattern
protected list, wildcard matching, flag spellings, update
rules, registry-only type detection and hidden-name
matching, plus a read-only `real_registry_scan` test; 6
new `apps` tests for dropping, labelling, negative size,
impossible dates and flag/type passthrough. Real scan on
this PC: HKLM 64-bit 55, HKLM 32-bit 107, HKCU 64-bit
14, HKCU 32-bit 14 (190 keys, 190 read, 0 problems, 0
updates, 103 system components, 109 protected). Verified:
`scripts/ci.ps1` passes completely (62 app, 18 apps, 47
platform, 184 safety, 23 upkeepme-core tests) and the app
starts with `--demo`. Not built here: duplicate merging
(step 3c), size measurement above 10 GB, and file-based
Inno/NSIS detection.

## Step 3a, commit 2: the app record

Reference behaviour listed before coding, from
`ApplicationUninstallerEntry.cs` and `UninstallerType.cs`
(BCU, Apache-2.0): `DisplayName` falls back to
`RegistryKeyName` when blank; `DisplayNameTrimmed` /
`PublisherTrimmed`, `QuietUninstallPossible` and
`UninstallPossible` are derived, not stored; `EstimatedSize`
is a `FileSize` and `InstallDate` is a `DateTime` whose
`MinValue` means unknown; `Is64Bit` is `MachineType`
(Unknown, X86, X64, Ia64, ARM64); `UninstallerType` has
14 values in the order ported; `GetCacheId` uses a
rating id or name-plus-location, which this step
deliberately does not use as the stable ID. Registry
evidence from `RegistryFactory.cs`: `EstimatedSize` is
kilobytes via `Convert.ToInt64` (strings occur, bad
values become empty), `InstallDate` is an eight-digit
`YYYYMMDD` with a `YYYYDDMM` fallback, and
`SystemComponent` defaults to false. Special cases:
hidden `*_hidden` uninstall value names and unquoted
values are read in later steps, not here.

What landed. `crates/upkeepme-core/src/app.rs`: the
`App` record with a stable ID (registry key full path or
full package name), name, publisher, version, size,
install date, install folder, uninstall / quiet / modify
commands, icon source, source, uninstaller type,
32/64-bit architecture and web link; flags `is_update`,
`system_component`, `protected`, `not_registered` and
`current_user_only`; and `registry_keys` plus
`package_names` keeping every identity found. Size,
date and the other text fields are `KnownOrUnknown<T>`,
unknown with a reason, and size records `SizeSource`
(Registry or Measured). `crates/apps`: per-entry traits
for registry, Store packages, Windows Features, files
and the clock, each with a test-only fake, plus
`scan_registry`, which returns the apps it read and a
`ScanProblem` per entry that failed, parsing
`EstimatedSize` in kilobytes and `InstallDate` as
above (bad values become `Unknown`, one bad entry never
loses the others). Nothing was moved out of demo code;
no real reading exists yet.

Tests first: 11 core tests (compile failure before the
types, then green) and 12 `apps` scanner tests (compile
failure before the traits, then green after fixing a
real `days_from_civil` era factor and a non-deterministic
fake registry order, both caught by the tests).

## Step 3a, commit 1: short names in uninstall commands

`command_points_inside` in `crates/safety/src/program_folder.rs`
judged an uninstall command by its tokens' written spelling
or by resolving the whole token, so short 8.3 names, deleted
files and unquoted spaced folders did not protect
`C:\Program Files\Acme Tools`. It now scans the expanded
command for every drive path (quoted, after `=`, or unquoted
with spaces in intermediate segments, stopping before a `/S`
switch), resolves the longest existing prefix with the
final-path resolver and puts the dropped segments back,
and falls back to the substring search only if that misses.

Tests first: three tests using a fake resolver that only
knows `C:\PROGRA~1`, `C:\PROGRA~1\ACMETO~1` and
`C:\PROGRA~1\ACMETO~1\x.dll` all failed before the fix
(returned `None`), passed after it, and all three failed
again when the parent-resolution step was turned off, then
passed when it was restored. One existing expectation
changed with the reordering: the `%ProgramFiles%` test now
expects the offending path as found after expansion
instead of the candidate spelling.

New read-only test
`real_every_registered_install_folder_is_readable` prints
every real entry whose install folder has no resolved
final spelling, by name and reason, and does not fail on
them. On this PC it printed five (193 uninstall entries,
139 Store packages):

- `HKEY_CURRENT_USER\...\Uninstall\Microsoft EdgeWebView`
  and the same key under `WOW6432Node`:
  `C:\Users\marcoistasy\AppData\Local\Microsoft\EdgeWebView\Application`
  does not exist.
- Store package `aimgr_0.20.66.0_arm64__8wekyb3d8bbwe`:
  `C:\Program Files\Microsoft Office\root\vfs\ProgramFilesCommonx64\Microsoft Shared\Office16\AI`
  does not exist.
- Store package
  `Microsoft.Office.ActionsServer_16.0.20729.20116_neutral__8wekyb3d8bbwe`:
  `...\Office16\ActionsServer` does not exist.
- Store package
  `Microsoft.OfficePushNotificationUtility_16.0.20729.20116_neutral__8wekyb3d8bbwe`:
  `...\Office16` does not exist.

Discrepancy with the step text, proved by the test itself:
none of the five is in a form that blocks every program
folder under the current `owner_spellings` (a folder that
does not exist is judged by its written spelling; only a
parse failure, an existing-but-unresolvable folder or a
read error refuses). No entry of those blocking forms was
found in this run. If a blocking entry appears, this test
prints it with its reason; do not weaken `owner_spellings`
to make the list empty.

Phase 2 approval: the user has approved Phase 2, recorded
in `docs/phases/review/PHASE2-REVIEW.md` Part 6.

## Phase 2 review

`docs/phases/review/PHASE2-REVIEW.md` is the review record: one row per
rule with refused and allowed tests, mutation results for
every row, attack tests, the one-door audit, and the
problems found. Four things were fixed: reserved device
names (`CON`, `NUL`, `COM1`...) were accepted and are now
refused; the removal door checked the owner only once, and
now re-proves it before each entry and the root; a failed
recycle could not be forced deterministically, so
`remove_recycle_inner` takes the recycle call as a parameter
and a failing-stub test proves no fallback to deletion; and
the one-door text scan missed `rename(`, `fs::write`,
`File::create`, `OpenOptions` and other write-side calls,
which it now catches (with a file-specific exemption only
for the operation-log writer). 27 new tests in
`safety/src/review_tests.rs`, 13 in `program_folder_tests.rs`
and 1 locked-file test in `platform` were added. Mutation
testing caught every rule except the `POSIX_SEMANTICS` flag
(Windows refuses non-empty directories either way) and the
old rule-12 fallback, which the new seam test now catches.
Performance, recorded not fixed: 10,000 files validate and
remove in 60 s debug / 12 s release, because every entry
binds its whole ancestor chain. Could not test: a locked
exclusion file (std cannot lock a file against a second read;
the same branch is covered by directory/damaged-file
tests), a file added inside the recycle shell-call window,
and other users' Store packages in the real inventory (see
the open problem below). Phase 2 is not declared complete
in this session; the user has not approved the review.

## Second outside review (Phase 2, program folders and registry)

Eleven problems found by an outside review are fixed, one
commit per item, each with its failing test written first
(see `docs/phases/review/PHASE2-REVIEW.md`, Part 5, for the PowerShell
evidence, the Mole comparison and the mutation results).
In short: the 32-bit uninstall view now opens the plain
`Uninstall` path with the view flag, as Mole's fingerprint
does; uninstall state checks open through the same subpath
helper as enumeration; Store packages are read from
`PackageRootFolder` (every AppModel subkey on this PC has
it, none has `InstallLocation`) and a package with no
readable folder refuses, naming the package; the real
app-list test now checks entry counts per root and that
Store packages have folders; uninstall commands are
searched anywhere after variable expansion and slash
normalisation, with a real terminator rule and 8.3
resolution; `steamapps` is a game-folder name; program-folder
recycle errors always log the permission's path; ownership,
fingerprint and identity are re-proved after the walk,
immediately before recycling; the program-folder recycle
takes a replaceable recycle call with no fallback; and the
log reader counts an invalid UTF-8 line as one damaged line
and starts a new record on a new line when the log has no
trailing break. `scripts/ci.ps1` passes completely (62
app, 40 platform, 180 safety, 12 `upkeepme-core` tests).
Phase 2 is still not declared complete and Phase 3 has not
started; the user has not approved the review.

## Step 2a fix, before step 2b

Reworked the wrappers against Mole's `lib/core/file_ops.ps1` and
`lib/core/base.ps1`; the old path-based delete, read-only
clear/restore, `GetFileInformationByHandle` identity reads and
`()`-returning recycle are gone. What landed:

1. **Paths.** `strip_prefix_ci` uses `path.get(..n)` (no panic on
   `C:\é`, `C:\Caché\x`, `C:\日本語`). `normalize` refuses `/`,
   NUL, any `:` after the drive, a non-letter drive, and any
   segment ending in a dot or a space. Opens use the `\\?\\`
   form of the normalized path.
2. **Delete.** `delete_entry` opens once with `DELETE` +
   `FILE_READ_ATTRIBUTES` (`0x80`) and `FLAGS_NO_FOLLOW`, checks
   the 64-bit volume / 128-bit file ID read with
   `GetFileInformationByHandleEx` (`FileIdInfo`) on that handle,
   and deletes through the same handle with
   `FileDispositionInfoEx` (`DELETE` | `POSIX_SEMANTICS` |
   `IGNORE_READONLY_ATTRIBUTE`). No path-based delete, no
   read-only clear/restore; unsupported drives keep the entry.
   The swapped-file, non-empty folder, junction and read-only
   tests still pass.
3. **Recycle.** `recycle(path, &PathSnapshot)` rechecks the
   snapshot immediately before `RecycleItem`, keeps the real
   error code on failure, reads the recycled path with
   `SIGDN_FILESYSPATH` (freeing the string) and returns it.
   Tests check the item exists there with the same contents.
   `SHUpdateRecycleBinIcon` remains omitted (not in the
   `windows` 0.62 bindings, cosmetic).

Verified on this Windows machine: `scripts/ci.ps1` passes —
`cargo fmt --check`, `cargo clippy --workspace --all-targets
-- -D warnings`, and the full workspace test suite (34 platform
tests). `safety` is still an empty stub and nothing calls the
wrappers yet; step 2b has not started.

## Step 2b: path checks in `safety`

Before coding, the Mole special cases were listed from
`Test-SafePath` (`lib/core/file_ops.ps1:105`) and
`Test-ProtectedPath`, `Test-MoleProtectedPathForm`,
`Get-MoleProtectedPathForms` and `Test-PathHasSegment`
(`lib/core/base.ps1`): judge the typed spelling and the resolved
final path separately; each protected entry is compared in its
typed and resolved forms; whole-segment, case-insensitive
matching; trailing-dot/space aliases are trimmed and re-checked
before being refused; alternate data streams, `GLOBALROOT` and
bare `\\?` prefixes fail closed; an existing but unresolvable
path is protected; the profile root is exact only; the clean-only
list applies only under Mole's clean guard; `LocalAppData\Packages`
is protected with a single Teams WebView `Cache` / `Code Cache` /
`GPUCache` exception while cleaning.

**What landed** (`crates/safety/src/`): `check.rs`
(`check_path` / `check_path_with_locations`, returning a typed
`RefusalReason` per refusal), `lists.rs`, `locations.rs`,
`lexical.rs`. The caller states `Purpose::Cleaning` or
`Purpose::Other`; there is no global switch, so the 40-entry
clean-only list applies only while cleaning. `SystemLocations`
is supplied by the caller (`from_env` reads the real
environment), and a missing or empty Windows, Program Files,
ProgramData, user profile or Local AppData location refuses
everything rather than skipping its entry. Segment matching
folds every letter with Unicode lowercasing, so
`C:\Users\ZOË` matches `C:\Users\Zoë`. Resolution walks up to
the longest existing prefix, so a short name or junction in a
parent is judged even when the child does not exist yet.
Stricter than Mole: a drive root is refused, and so is any
folder containing a protected folder (for example `C:\Users`).
No deletion, exclusions or log yet; `DefaultWhitelistPatterns`
(16) belongs to step 2c.

**Tests:** 19 in `safety`, each rule with a refused and a
similar allowed case (`Microsoft\Crypto` refused,
`Microsoft\Cryptography` allowed), plus whole-list sweeps for
the 6 and 40 segment lists, the counts 15 / 1 / 6 / 40,
real protected folders, 8.3 names in both directions and a
junction into `C:\Windows`. No test deletes anything.
Verified: `scripts/ci.ps1` passes (`cargo fmt --check`,
`cargo clippy --workspace --all-targets -- -D warnings`, full
workspace suite: 62 app, 36 platform, 19 safety and 12
`upkeepme-core` tests). One gap, recorded: no deterministic
non-destructive fixture forces an existing-but-unresolvable
candidate in `safety`; the `Unresolvable` refusal is wired
from `platform::final_path`, whose three states step 2a
already covers.

## Step 2c: exclusions (rule 10)

**What landed** (`crates/safety/src/exclusions.rs`, plus
`check_path_with_exclusions` in `check.rs`): the 16
`DefaultWhitelistPatterns` from `base.ps1:167`, expanded from
`SystemLocations` (which gained `APPDATA`), and a user file
loaded once into an `ExclusionState`. Literal matching runs
before wildcard interpretation, so a copied path with real
brackets stays protected; wildcards are PowerShell `-like`
(`*` crosses separators, `?` one character, `[...]` classes with
a leading `!`, backtick escapes). A literal root that exists is
also added in its final spelling, so a junction exclusion
matches by link and by target. User lines are trimmed, blanks
and `#` comments skipped, and `%VAR%` references expanded from
the supplied locations. A missing file means no user patterns;
a file that exists but cannot be read, or is not BOM'd UTF-16
or strict UTF-8, sets `retain_all` and excludes every path
(`RefusalReason::ExclusionsUnreadable` through the combined
check, `RefusalReason::Excluded` for a matched pattern) --
rule 10, an unreadable list means nothing is deleted. Stricter
than Mole: Mole falls back to the ANSI code page for a file
that is not UTF-8; this port has no code-page decoder, so such
a file retains everything rather than risking a garbled
reading that protects nothing.

**Tests:** 14 new in `exclusions_tests.rs` (33 in `safety`
total), each with refused and allowed cases: the full default
list and its cleanable parts (`.cargo\registry\cache`,
`.rustup\downloads` stay cleanable), the Gradle and JetBrains
wildcards, literal children vs prefix siblings, wildcard
shapes, env-var expansion, missing and empty files, unreadable
files (a directory at the file path, invalid UTF-8, a NUL byte),
UTF-8 / UTF-16 LE / BE readings of a non-ASCII path, a
bracket-containing file name, and a real junction matched by
both spellings. No test deletes anything.
Verified: `cargo fmt --check` and `cargo clippy --workspace
--all-targets -- -D warnings` pass, and `cargo test` passes
for `safety` (33), `platform` (36) and `upkeepme-core` (12).
One pre-existing failure remains in the full workspace run:
`page_tests::searching_1000_apps_is_quick` times out at
50 ms only under the parallel suite (it passes alone in
about 30 ms, and fails identically on the clean tree before
step 2c). Recorded, not fixed: it is not safety code and
step 2c must not touch it.

## Step 2d: removal door (rules 1, 6, 8, 9, 11 and 12)

**What landed** (`crates/safety/src/removal.rs`): the one
delete/recycle door, ported from Mole's `Remove-SafeItem`,
`Remove-SafeDirectoryTree`, `Get-SafeDirectoryTreeItems` and
`Move-MoleItemToRecycleBin` (`lib/core/file_ops.ps1`). `remove_item`
checks protection and exclusions, binds the target and its
ancestors with `platform::snapshot`, and then either validates
the tree and removes it one entry at a time, deepest first
(length descending), rechecking protection, exclusions and
identity immediately before each entry and the root, or
recycles it as one shell item with the leaf-link flag off. A
directory is validated first, so every entry is checked and
bound before anything is removed; `validate_tree` and
`remove_validated_tree` are public, so a caller can preview
and execute separately, and a change between them still stops
the removal. The walk uses no-follow metadata, so links are
listed as leaves and never descended into, and a parent link
refuses through the snapshot. Recycle never falls back to
permanent deletion: a failed recycle keeps the item. `OwnerCheck`
blocks removal unless it proves `Some(false)`: a running owner
and an unreadable process list (`None`) both count as running
(rule 11). Errors are `RemovalError`: `Refused` for a check,
`Changed` for an identity mismatch, `OwnerRunning`, and
`Platform` carrying the operation, target and Windows code.

**Tests:** 15 removal tests plus 3 rule-1 tests (51 in `safety`
total): plain-file and nested-tree deletes, protected and
excluded refusals, an excluded child refusing the whole tree
before any deletion, a junction child not walked into, a leaf
junction removed as only the link, a file through a junction
parent refused but allowed by its real spelling, a child
swapped after validation refused, a folder that gained a file
after the walk failing at the root, owner running / unknown /
clear, recycle of a file and a directory with the recycled
path read back, and a failed recycle of a link keeping the
link. `one_door_tests.rs` scans the production source of the
other crates for deletion calls, checks `safety` uses only the
two `platform` primitives, and confines `platform`'s deletion
code to its three primitive files; test files are excluded.
Verified: `scripts/ci.ps1` passes formatting and clippy with
warnings as errors, `safety` (51) and `platform` (36) pass,
and the app starts with `--demo` and stays up. The one
pre-existing failure remains `page_tests::searching_1000_apps_is_quick`
(79 ms against the 50 ms limit only under the parallel suite;
14 ms alone) — not safety code, left untouched as in 2c.
Not built: the operation log (rule 13), and the tool's own
clean-command half of rule 12, which belongs with the clean
commands in Phase 6.

## Step 2d fix, part 1: exclusions only

**Tests first.** Six new tests written against the old API
failed before any fix (case-insensitive `%NAME%`, forward
slashes/quotes/`\\?\`, `.`/`..` resolution, wildcard
descendants, unknown-variable and relative lines), and the
two old expectations that encoded the old behaviour changed
with them. Three more tests for the new API
(`load_with_env`, `unreadable_line`, the unresolvable-folder
branch) failed to compile until the API existed. The tests
cover `%LocalAppData%\Foo`, `%OneDrive%\Work` (supplied by
the test), `D:/Work`, `"D:\Work"`, `\\?\D:\Work`, and a file
inside `D:\Code\*\keep`.

**What landed** (`crates/safety/src/exclusions.rs`, split into
`exclusions_env.rs` (159 lines) and `exclusions_text.rs` (152)
to keep the main file at 474): `%NAME%` names match in any
letter case, and any variable that exists is expanded, as
Mole's `[Environment]::ExpandEnvironmentVariables` does.
`ExclusionState::load` snapshots the process environment
(known locations first); `load_with_env` takes caller-supplied
values instead (supplied values first), so tests supply their
own values and never mutate process-wide state. Each line is
prepared before use: surrounding quotes stripped, `/` turned
into `\`, a `\\?\` prefix removed, and `.`/`..` resolved.
A line that still has an unknown or unterminated variable, is
not a full drive-letter path (relative, drive-relative,
network, alternate-data-stream, a lone drive root, or a `..`
escaping the root), or otherwise cannot be used, makes the
whole list unreadable: `retain_all` and the first bad line
number recorded in `ExclusionState::unreadable_line()`, for
the app to show. A literal excluded folder that exists but
whose final path cannot be resolved (`Unresolvable`, or an
error) does the same, via `canonical_root` returning `Err`
instead of swallowing it. `from_patterns` normalizes too,
so a default built from a missing location retains everything
instead of leaving a `%VAR%` placeholder that matches
nothing. A wildcard pattern is now checked against the path
and each of its parents, so it covers everything below what
it matches; the literal prefix test already did this for
literal roots. `build_with_resolver` takes the final-path
resolver as an argument, so the unresolvable branch is
tested deterministically with an injected resolver (no real
fixture forces `Unresolvable`: an ACL-deny probe on a temp
folder did not, as recorded after step 2b).

**Tests:** 9 new in `exclusions_tests.rs` (60 in `safety`
total, was 51). Verified: `cargo fmt --check` and clippy
pass; `cargo test -p safety -p platform -p upkeepme-core`
passes (60, 36, 12). `scripts/ci.ps1` exits 1 only on the
pre-existing `page_tests::searching_1000_apps_is_quick`
(86.504 ms against the 50 ms limit under the parallel
workspace run; 61 other app tests pass, and the test
passes alone) — recorded after steps 2c and 2d, untouched,
and unrelated to exclusions. The app starts with `--demo`
and stays up. Not built here: the operation log, and
showing `unreadable_line` in the GUI, which belongs with
the Settings page.

## Step 2d fix, part 2: the removal door

**Tests first.** The removal tests were rewritten against the
new API before any fix, and failed to compile: no
`RemovalContext`, no `OwnerGuard`, no `CancelSignal`, and the
old `Option<&dyn OwnerCheck>` signatures. Nine tests were added
(8 in the new `removal_context_tests.rs`, 1 one-door test) for
the context, the stored purpose, the recycle owner order, the
partial-failure counts and cancellation in the walk and the
removal; two of them initially expected a total of 3, forgetting
the intermediate directory entry, and were corrected to 4 once
the failure output showed the real count.

**What landed** (`crates/safety/src/removal.rs`,
`removal_error.rs`, `check.rs`): `RemovalContext` holds the
system locations, the exclusion state and the protected folder
forms. Production code can only build it with
`RemovalContext::from_real(exclusion_file)`, which reads the
real environment; `for_test` (fake locations, hand-made
exclusions) is `#[cfg(test)] pub(crate)]`. All removal
functions take the context, and `check_path_with_forms` checks
against the context's prebuilt forms, so a large tree no longer
resolves the protected folders again for every entry.
`Option<&dyn OwnerCheck>` became `OwnerGuard::NoOwner` /
`OwnerGuard::Check`, and a recycle runs the owner check after
the walk (a directory with an excluded child and a running
owner now refuses with `Excluded`, not `OwnerRunning`).
`ValidatedTree`'s fields are private and it stores the purpose
it was checked under; removal rechecks under the stored
purpose (proved by a Teams WebView cache leaf, allowed only
while cleaning). A failure in `remove_validated_tree` returns
`RemovalError::PartialFailure { removed, total, stopped_at,
cause }`. The walk uses an explicit stack, and both the walk
and the removal accept a `&dyn CancelSignal` (any
`Fn() -> bool`). The error, owner-guard and cancel types moved
to `removal_error.rs` to keep `removal.rs` readable. Rule 1
gained a `clippy.toml` at the workspace root: disallowed
methods for `platform::delete_entry`, `platform::recycle`,
`std::fs::remove_file`, `remove_dir`, `remove_dir_all` and
`rename`, allowed only in `removal.rs` (attribute on the two
calling functions) and in `#[cfg(test)]` modules. The one-door
text search also covers `DeleteFile`, `RemoveDirectory`,
`MoveFile`, `SetFileInformationByHandle`, `SHDeleteKey` and
braced `platform::{...}` imports of `recycle` / `delete_entry`.
`page_tests::searching_1000_apps_is_quick` now repeats each
search five times and judges the fastest run, still under
50 ms.

**Proof.** A temporary `std::fs::remove_file` call in
`care/src/lib.rs` made `cargo clippy -p care -- -D warnings`
fail with `use of a disallowed method` (exit 101); it was
removed again. Verified: `scripts/ci.ps1` passes completely
(`cargo fmt --check`, clippy with warnings as errors, and
the full suite: 62 app, 36 platform, 69 safety and 12
`upkeepme-core` tests), and the app starts with `--demo`
and stays up. Not built here: the operation log (rule 13).

## Step 2e: the operation log (rule 13)

**Mole special cases listed before coding**, from
`Write-MoleOperation`, `ConvertTo-MoleLogValue`,
`Assert-MoleSafeLogPath` and `Add-MoleOperationText` in
`ref/mole/lib/core/log.ps1`: control characters
(`U+0000`–`001F`, `0x7F`) are escaped (`\t`, `\n`, `\r`, else
`\xNN` lowercase) so a name cannot forge a record, while
backslashes stay literal; a log path is refused when empty,
when any existing ancestor is a reparse point, or when the
file itself is a reparse point or a folder; a write is a
no-op under `MO_NO_OPLOG=1` or for an empty path, labels
itself with the command and run ID from the environment,
writes an empty detail as `-`, and makes the detail
parenthesis-free (`(` → `[`, `)` → `]`) so a reader can
split it from a path with parentheses; only on the first
write does it create the parent directory, rotate a file
strictly over 5 MB to `.old`, and add a session header;
every failure is swallowed except a debug line, and appends
retry only `IOException`, five times, sleeping
`20 × attempt` ms, in UTF-8 with no BOM.

**Tests first.** `op_log_tests.rs` and `removal_log_tests.rs`
were written against the new API and failed to compile
before any implementation (no `op_log` module, no
`bytes_freed` / `bytes_recycled` / `log_written` on
`RemovalOutcome`, no `RemovalContext::for_test_with_log`).
After the first implementation pass, 8 of 94 safety tests
failed; five were real bugs (a lost record was not counted
when the path check failed before the retry loop, a
single-digit `\x` escape was accepted, directory entries
made a byte total unknown, a link root reported `Some(0)`
bytes, and a failed rotation test searched raw text for a
path whose backslashes are stored escaped) and three were
test fixtures, all fixed and recorded here rather than
weakened.

**What landed** (`crates/safety/src/op_log.rs`,
`op_log_write.rs`, and the door in `removal.rs`,
`removal_impl.rs`, `removal_walk.rs`): one tab-separated
record per removal — version, UTC timestamp
(`YYYY-MM-DDTHH:MM:SSZ`), run ID, action (`removed`,
`recycled`, `skipped`, `failed`), path, size, entries
removed out of the total, and the result or reason — with
every field escaped (controls as `\t`/`\n`/`\r`/`\xNN`,
backslashes as `\\`), so `read_log` reads a record back
exactly, including brackets, quotes and non-English
letters, skips and counts damaged lines, and never loses
the rest. The sizes are recorded during the walk
(`TreeEntry::size`, `ValidatedTree::total_size`); freed
bytes and recycled bytes are separate fields on
`RemovalOutcome`, and a partial failure carries
`bytes_removed` and says so in its log detail. A refusal,
owner block or cancellation before any entry goes logs as
`skipped`; anything else that fails logs as `failed`.
`RemovalContext` owns the log and run ID
(`from_real` writes `USERPROFILE\.config\upkeepme\operations.log`
under a fresh run ID; tests use a log in their own
temporary folder), and `remove_item` / `remove_validated_tree`
write the record themselves, exactly once; `validate_tree`
writes none. A write that fails after the five short
retries (20–80 ms) never fails the removal: it is counted
in `RemovalContext::log_lost_count()` and reported as
`log_written: false` on success. The log path is refused
when empty, relative, a folder, a link, or below a link.
Rotation is strictly over 5 MB to one `.old` file and is
the only rename in the crate, in `rotate_if_needed` in
`op_log_write.rs`, with a comment explaining why; a failed
rotation still writes the record. No new dependency, and
nothing is connected to the app.

**Tests:** 12 in `op_log_tests.rs` and 13 in
`removal_log_tests.rs` (94 in `safety` total): escape and
round-trip round trips, damaged-line skipping, unsafe
paths including a junction parent and a junction as the
file, parent-directory creation, rotation at exactly
5 MB and over it, a failed rotation still recording, UTC
formatting, per-action records with sizes, partial-failure
and owner-block logging, unknown sizes, a log that cannot
be written, and validation writing nothing. Verified:
`scripts/ci.ps1` passes (see the final run in this
session's report). Not built here: connecting the log to
the Activity page, which stays on demo data.

## Step 2f: the program-folder permission (rule 3, first exception)

**Mole special cases listed before coding**, from
`Test-MoleInstallFolder`, `Test-MoleInstallContentFree`,
`Get-MoleInstallOwners`, `Test-UninstallEntryGone` and
`Test-MoleLeftoverOwnership` in `ref/mole/bin/uninstall.ps1`:
`Get-NormalizedFolderPath` (env expansion, quote stripping,
`/` to `\`, drive-letter only, no empty/`.`/`..` segments);
drive roots, `X:\Windows`, `X:\Users` and `X:\Users\<name>`
refused; last-segment refusal for the container (8), shared
(8) and not-app (17) name lists; the first `steamapps`
segment allowed only as `steamapps\common\<something>`, plus
a `steamapps` child or `libraryfolder.vdf` marking a Steam
library; equality with ten roots and anything below
SystemRoot refused; content checked only at the root and
its immediate child directories, with 4,096 entries, 257
folders and 2,000 ms refusing, any reparse point, game/save
folder names, `goggame-*.info`, `galaxy-2.0.db`,
`libraryfolder.vdf` and `.vhdx/.vhd/.vmdk/.vdi` refusing,
and a snapshot taken before and rechecked after each
visited folder; four uninstall roots with a missing root
skipped but any other read error or unresolvable non-blank
`InstallLocation` making the inventory incomplete; blank
locations skipped, hidden and duplicate keys still owning;
an entry gone when not found, when `DisplayName` is blank,
or when both uninstall strings are blank, and unreadable
counting as still there; ownership refused when any owner
path is at, above or below the folder.

**Tests first.** `program_folder_tests.rs` (36 tests) was
written against the new API and failed to compile before
any implementation (no `program_folder` module, no
`platform` registry wrappers). After the first pass, 33
failed for one real cause: the name-list checks ran on
every segment, so the fake Program Files' own `AppData`
ancestor refused everything. The checks now apply only
below the Program Files root. Two more failures were real
bugs fixed, not weakened: `steamapps\common\<Game>` tripped
Mole's bare `Common` name (now exempted only after a
`steamapps` segment), and an unquoted icon path was split
on whitespace at `Program Files` (now taken whole, with
only the `,index` suffix stripped).

**What landed** (`crates/safety/src/program_folder.rs`,
`program_folder_content.rs`, `program_folder_inventory.rs`,
`program_folder_recycle.rs`; `crates/platform/src/registry_apps.rs`):
`ProgramFolderPermission` with private fields, no `Clone`
and no serialisation, created only by `check_program_folder`.
The caller states `ProgramFolderClaim::Leftover { registry_key }`
or `Orphan`; a leftover needs its entry confirmed gone, and
an unreadable key counts as still there. The folder must be
strictly inside Program Files or Program Files (x86) in
both written and final spellings; any segment below that
root on Mole's lists (plus `ModifiableWindowsApps`)
refuses, and the Steam rules and content check are ported
in full with their limits. `safety` reads the inventory
itself through read-only `platform` wrappers: all four
uninstall roots (HKLM/HKCU × 64/32, missing roots fine, any
read error or unresolvable install path refuses and names
the entry) and Store packages from the AppModel Repository
`Packages` key (read-only and synchronous, where the WinRT
`PackageManager` has no synchronous install location in
the `windows` 0.62 bindings). Owner comparison uses both
spellings, and an entry with no install folder still
refuses when its icon or uninstall command points inside
the folder. `recycle_program_folder` takes the permission
by value only, so there is no permanent-delete path
through it; it repeats the full check, compares the
inventory fingerprint and the folder identity, then walks
with `check_path_with_forms_except_trees`, lifting only
the Program Files tree refusal while Defender, protected
segments, exclusions, links, identity, the running-app
check and the log all still apply. Every refusal is a
typed `ProgramFolderRefusal` naming the folder or entry.

**Tests:** 36 new in `program_folder_tests.rs` (130 in
`safety` total), all inside a fake Program Files in a new
temporary folder with a fake registered-app list that only
exists in test code: normal leftover and orphan allowed,
Program Files root and outside-Program-Files refused,
vendor folder holding another app, folder inside another
app, `Common Files\Vendor`, entries with only an uninstall
command (still present, and pointing inside), failed
registry read and unreadable entry, excluded file inside
(check passes, recycle refuses), folder replaced after the
check, app registered after the check, content, Steam,
both limits, a recycle that succeeds, owner running, and
one read-only test of the real app list. Nothing writes
to the real Program Files or registry. Verified:
`scripts/ci.ps1` passes completely (`cargo fmt --check`,
clippy with warnings as errors, full suite: 62 app, 36
platform, 130 safety, 12 `upkeepme-core` tests) and the
app starts with `--demo` and stays up. Not built here: the
second exception (Windows Installer files) and leftover
search, and this is not connected to the app.

**Open problem, to solve when the elevated helper is built:**
an elevated helper running as a different user would read
that user's apps (HKCU uninstall entries and Store
packages), not the invoking user's, so its ownership check
could miss an app registered under the user who asked for
the removal. The helper must read the invoking user's
inventory (for example by passing the user's identity and
opening their hives explicitly) and recheck as that user,
or refuse the program-folder exception entirely when it
cannot. Recorded here so step 2f's permission is not
wired to the helper until this is solved.

## Last finished step

Phase 2, step 2a: the file wrappers in `platform`. Nothing calls
them yet.

**What landed** (`crates/platform/src/`): `error.rs` (`PlatformError`
with operation, target and Windows error code; `is_sharing_violation`
for codes 32/33), `paths.rs` (lexical `GetFullPath` equivalent plus
`\\?\` prefix folding), `win32.rs` (shared open-handle helpers), and
the five wrappers the step named: `file_identity.rs`
(`snapshot`/`snapshot_still_matches`, 64-bit volume + 128-bit file
ID for the leaf and every ancestor, leaf-first), `final_path.rs`
(`final_path`/`resolve_safe`/`is_link`, three states: not found,
resolved, exists-but-unresolvable), `delete_entry.rs` (one entry,
handle disposition only), and `recycle.rs` (`ITransferSource::RecycleItem` on an STA
thread, fixed drives only, links refused, snapshot rechecked
before the call, recycled `SIGDN_FILESYSPATH` path returned and
source verified gone, no fallback).

**Design call, recorded.** The step puts the delete/recycle
primitives in `platform` while PLAN section 7 rule 1 says only
`safety` may delete or recycle. The resolution: only `platform` may
use `unsafe`, so the Win32 calls live here as raw primitives that
check no policy; `safety` becomes the one door that rechecks
protection, whitelist and identity before calling them. No
deletion call exists outside `platform` today.

**Behaviour ports, from Mole's `lib/core/file_ops.ps1` and
`lib/core/base.ps1`.** Identity binds every component and refuses a
link anywhere above the leaf; a leaf link needs an explicit flag
(and recycle binds with it off). The final path comes from
`GetFinalPathNameByHandle` on a handle opened *following* reparse
points, so a junction resolves to its target; the identity and link
reads open *without* following, so a link is judged as itself.
`GetFinalPathNameByHandle`'s returned size is the character count
excluding the terminator (verified by probe). Directory opens need
`FILE_FLAG_BACKUP_SEMANTICS` on every PC; Mole already sets it
(`0x02200000` in `file_ops.ps1:57`, `0x02000000` in
`base.ps1:408`). A non-empty folder fails a non-recursive delete
and stays; a link is deleted as a link only; recycling verifies
the source is gone. `SHUpdateRecycleBinIcon` is not in the
`windows` 0.62 bindings, so the desktop icon refresh is omitted
(cosmetic only; noted in `recycle.rs`).

**Tests:** 34 in `platform`, all passing, each rule with a refused
and an allowed case, all inside folders the test created.
Junctions are made with `mklink` (no elevation needed) and the
8.3 case ran for real on this volume. `scripts/ci.ps1` passes
(fmt, clippy `-D warnings`, full workspace suite). The
`upkeepme-core` unused-dependency warning in `platform` predates
this step and still appears in CI output.

## Previous step (Phase 1)

Steps 5a to 5e and the Phase 1 review.

**Pages.** Clean (Caches, Projects, Installers with the unused Windows
Installer files), Storage, Home, Tune-up, Startup, Activity and Settings.
The sidebar opens them. Ticks on Apps, Clean and Storage share one tray
(`basket.rs`), and Review, Run and Finished work from that tray instead of
fixed lists. A finished run takes its items off the pages and appears in
Activity.

**Where things are.** `ui/list.slint` is the list every page except Apps
uses. `ui/page.slint` is the frame around it, with the scan states.
`ui/list-pages.slint` sets it up for four pages. `ui/overlays.slint` holds
every layer that opens over a page. In `src/`, `demo.rs` connects the
window to one controller per page, `rows.rs` has what they share, and
`treemap.rs` lays out tiles. The run is played by a timer in
`demo_run.rs`; `run.slint` only shows it.

**Looking at the states.** `cargo run -p app -- --demo --demo-state X`,
with X one of scanning, empty, partial, failed or admin. Search for
something that is not there to see "no matches".

**Fixed in the review.** Chivo was never bundled, so Windows' own font was
used. Letters stood in for icons. Pages were grey instead of white. Run's
progress bar was drawn in the middle. Sheet footers were not at the right.
Warnings hid how an app would be removed. The tray could cover the focused
row. A row button that went away took the keyboard focus with it. Lock and
Open install folder in the details panel did nothing. The tray's summary
did not open its list. Search matched only the start of a name. The
"Publisher" heading sorted by name.

**Decision confirmed on Phase 1 approval.**
- Caches start with nothing ticked, and group ticks and Ctrl+A skip the
  costly items: shader caches and game recordings stay unticked.

**Decisions to confirm.**
- "System items are hidden" from the Apps picture is not built. The
  Filter menu's "System items" still means "only system items".
- "Same as Windows" is light in the demo, which reads nothing real.
- The demo skips a stuck app after 7 seconds so it can end by itself.

**Not built.** The unmatched parts of the pictures are the app count (184
there, 1,000 here) and "0.9 GB", which the app writes as "900 MB".
Windows high contrast and reduced motion are not handled yet.
`run-data` and `finished-data` samples were removed: their properties
changed.

## Previous step

Fixed two layout bugs, nothing else. Tray: the divider line had no
`y`, so it fell to the bottom edge of the tray instead of the top
edge; it is now pinned to `y: 0`. The tray's `HorizontalLayout` had
`y: 0` and full tray height, so its children sat at the top; the
layout is now centred vertically at `control-height`. Run view: an
expanded `RunRow` was 132 px high while the "Try with its own
window" button sits at `row-height + 36px` with a 36 px height, so
its bottom edge reached the next row; the row is now
`row-height + 36px + control-height` (116 px) high, and the detail
line is centred in its 44 px band so it clears the button. Screenshots
refreshed in `docs/screens/`: `run-*` at 1180x760 and 900x600 in
light and dark, and `frame-1180x760-*` (the tray itself is only
verifiable standalone, since `slint-viewer --screenshot` captures
before the 180 ms rise completes). Verified: `slint-viewer --check`
exits 0 for all eight `.slint` files, `scripts/ci.ps1` passes (fmt,
clippy `-D warnings`, 28 app tests and 8 core tests), and the app
starts under `--demo` and stays up. Demo data only; no behaviour
changed.

Made keyboard control work, and tested it with real key events.
The list compared keys with typed arrow characters and control
codes, which Slint never sends; it now uses Slint's `Key` names.
Also fixed:

- Shift ranges flipped rows on every step. A range now grows and
  shrinks from its anchor and keeps earlier ticks. Rust owns the
  anchor, by app. Shift-click works on the row and the tick.
- Ctrl+Enter in the list opened details instead of Review.
- Buttons did nothing on Enter or Space.
- Sorting twice by one column kept reversing the list. `main.slint`
  no longer calls `sort-requested` when the sort properties change.
- Ticking replaced the whole list. It now updates rows in place, so
  the scroll position stays.
- A tick box clicked once stopped following the model. Boxes bound
  to a model now set `controlled: true`.
- The Filter menu was drawn outside the page and had no keys.
- Review, Run and Finished take the focus when they open, keep Tab
  inside, and Review gives the focus back (`OverlayScope`).

The keyboard works from launch: an arrow key enters the list.

`crates/app/src/keyboard_tests.rs` holds 20 tests that send keys and
clicks to the real window through `i-slint-backend-testing`. They
need no desktop, so they run over remote desktop and in CI. Checked
on Linux with the Windows-only calls stubbed: 28 tests, formatting
and clippy pass. Still owed: `scripts/ci.ps1` and a try by hand on
Windows. The Apps screenshots need retaking.

## Previous step

Rebuilt Apps-list keyboard control to the six rules added to
section 8, Accessibility. The list is now one Tab stop: a single
`FocusScope` wraps the `ListView`, and every row tick box is
`focusable: false`, so Tab lands on the list once, at the last
focused row, and Tab again leaves it. The scope owns Up, Down,
Page Up, Page Down, Home and End (Page steps by the whole rows
the viewport shows), Space ticks, Shift+Up and Shift+Down
extend the range, and Enter opens details. Focus draws a 2 px
Petrol outline on the focused row, distinct from the yellow
selection edge. The focus is tracked by app id in Rust
(`AppsController::cursor_app`, resolved by
`resolve_cursor_position`): sorting or filtering keeps focus on
the same app, or moves it to the first row when that app is
hidden. The SearchField's own `key-pressed` intercepts Ctrl+A
and selects the text before any outer binding can fire. Demo
data only; no new controls. Screenshots in `docs/screens/`:
`kb-focused*`, `kb-range`, `kb-paged` at 1180x760 light and
dark, plus `kb-900x600` light and dark. Verified:
`slint-viewer --check` exits 0 for all eight `.slint` files,
`scripts/ci.ps1` passes (fmt, clippy `-D warnings`, 16 tests),
and the app starts under `--demo` and stays up.

Unfinished or different from the plan: the six rules could not
be driven live in this session. The desktop is an RDP session,
so synthetic input never reaches the winit window (the viewer
stayed up and responded, but neither clicks nor keys landed;
the foreground handle never stayed with it). The rules were
verified instead by `slint-viewer --load-data` screenshots of
each state and by Rust unit tests for the cursor-resolution
logic. Live key-by-key testing on a physical desktop is still
owed. The Page Up/Page Down step uses the viewport height in
whole rows, measured from the ListView's `visible-height`; if
that measure is stale on a resize, the step is approximate.

## Previous step

Fixed arrow-key navigation in the Apps list. The navigation
handler previously lived only on the page-level `FocusScope`,
but Tab lands focus on each row's nested `CheckBox` `FocusScope`,
which rejected Up/Down/Enter and never reached the page scope.
`CheckBox` forwarded Up/Down and Enter from its own
`FocusScope`; `AppRow` forwarded them to `move-cursor` and the
row toggle, and the page scope kept its handler for when focus
was elsewhere. The 2 px Petrol left edge marked the cursor
row and stayed distinct from the yellow selection edge. No new
controls; demo data only. Screenshots in `docs/screens/`:
`apps-cursor-*` and the plain Apps page at 1180x760 and
900x600 in light and dark. Verified: `slint-viewer --check`
exits 0 for all eight `.slint` files, `scripts/ci.ps1` passes
(fmt, clippy `-D warnings`, 13 tests), and the app starts under
`--demo` and stays up.

Unfinished or different from the plan: the cursor did not reset
on search, filter or sort changes, so it could point past the
end of a shortened list until the next arrow press clamped it.
Enter on a locked row was a no-op through the Rust controller,
as with the tick box. Both were fixed by the keyboard-control
rebuild above.

## Previous step

Added keyboard navigation to the Apps list. Up and Down move a
focus cursor through the visible rows and scroll the list so the
cursor row stays in view (`ensure-row-visible`, driven by a
`scroll-cursor` property mirrored inside the `ListView`, since
the list's id is not visible from the `if` that declares it);
the cursor row carries a 2 px Petrol left edge, distinct from
the yellow selection edge. Enter selects or deselects the
cursor row (with the details panel open, it toggles the open
app, as Space does). Shift+arrow extends the range from the
anchor, like Shift-click. Clicking a row now also moves the
cursor to it, so the next arrow continues from where the mouse
left off. The `cursor-index` property is forwarded through
`MainWindow` so `--load-data` screenshots can show the cursor.
No new controls; demo data only. Screenshots in `docs/screens/`:
`apps-cursor-*` at 1180x760 and 900x600 in light and dark (the
Petrol edge on Lumen Photo Editor), plus the plain Apps page at
both sizes and themes. Verified: `slint-viewer --check` exits 0
for all eight `.slint` files, `scripts/ci.ps1` passes (fmt,
clippy `-D warnings`, 13 tests), and the app starts under
`--demo` and stays up.

## Previous step

Bug fix after step 4c: demo selection did not work. Three causes
in the Apps selection path. (1) `AppRow`'s full-size row
`TouchArea` was declared last, so per Slint's sibling stacking it
sat on top of the `CheckBox` and every click on a tick opened
details instead; it is now declared first, under the tick box.
(2) The row's `toggled(value)` only fired on `value == 1`, so
unchecking never reached Rust; it now fires on 1 and 0. (3) The
Rust handlers for toggle, range, select-all and invert only
refreshed the row model and never the tray or Review models, so
the tray stayed hidden after a pick; they now call `refresh_tray`
and `ReviewController::refresh` after every change, like the clear
and remove paths already did. No new controls: the existing
`CheckBox` was the fix. Screenshots in `docs/screens/`: Apps
selected (six apps ticked) and the plain Apps page at 1180x760
and 900x600 in light and dark, plus a shell render proving the
tray binds from the selection. Verified: `slint-viewer --check`
exits 0 for all eight `.slint` files, `scripts/ci.ps1` passes
(fmt, clippy `-D warnings`, 13 tests), and the app starts under
`--demo` and stays up. No real-machine behaviour changed; demo
data only.

Unfinished or different from the plan, recorded rather than built
ahead: `slint-viewer --screenshot` captures before the tray's
initial 180 ms rise completes, so load-data screenshots show the
tray at height 0 even with `tray-mode` set; the live demo rises it
from `refresh_tray` as before. Keyboard selection still depends
on the page `FocusScope` being focused; the `CheckBox`'s own
`FocusScope` can be reached with Tab but is unreachable by mouse
clicks on rows (see Step 4a note). The generic `Row` control in
`controls.slint` has the same overlay order as `AppRow` had, but
it has no tick inside and its only click is `row-clicked`, so no
selection is blocked; left untouched.

## Previous step

Phase 1, step 4c: built the Run view and the Finished screen,
`crates/app/ui/run.slint`, from section 8, "The tray, Review and
Run", and the reference pictures `docs/reference-screens/3-run-*`
and `4-finished-*`. The Review list turns into a progress list in
place: uninstalls first, then a leftover-search note row, then
caches and files; each row shows Waiting, Removing, Done, Skipped,
Failed or Looks stuck. Failures explain themselves in one line
with a "Try with its own window" next step; the stuck row offers
Keep waiting, Skip and End it. Footer: Pause after this one (or
Resume when paused) and Stop, which finishes the current item
safely. Finished shows the result sentence, the Recycle Bin
reported separately, the failure with its next step, and the
leftovers as a separate list with their own button: ticked rows
carry the yellow edge, ratings read Very good / Good /
Questionable / In use, "Unknown" sizes stay "Unknown", and the
In use item shows a lock instead of a tick. Reused Label, Button,
CheckBox and ProgressLine; two new controls, `RunRow` and
`LeftoverRow`, added to the gallery. Demo data only:
`upkeepme_core::demo` carries `demo_run_plan` (the six apps and
five rest items of the Run picture) and `demo_leftovers` (the five
Finished-picture leftovers); `crates/app/src/demo_run.rs` builds
the models, and a Slint `Timer` drives the demo script (Lumen
Photo Editor fails, Orbit Meetings stalls) so the live run works
from mouse and keyboard alone with no Rust thread. The views are
overlays on the Apps page via `RunOverlay`/`FinishedOverlay`,
like the Review sheet. Screenshots in `docs/screens/`: Run and
Finished at 1180x760 and 900x600 in light and dark. Verified:
`slint-viewer --check` exits 0 for all eight `.slint` files,
`scripts/ci.ps1` passes (fmt, clippy `-D warnings`, 13 tests), and
the app starts under `--demo` and stays up.

Differences from the plan, recorded rather than built ahead: the
demo run is a fixed script, not a worker thread (Phase 4); the
stall is a demo stand-in for BCU's idle test, and a further tick
treats it as skipped so the run finishes on its own unless the
user decides; "Try with its own window", "Remove N leftovers" and
"Leave them and finish" are recorded as no-ops in demo mode; the
Finished failure row is fixed wording for the one scripted
failure; and the Recycle Bin figure is the sum of the ticked
folder leftovers (276 MB), not the reference picture's 5.8 GB,
which counted the whole tray. The expanded Run rows put the
action buttons on their own line beneath the detail text, so
explanations never clip at 900x600; the reference shows them
beside the text at 1180x760.

## Previous step

Phase 1, step 4b: built the Review sheet, `crates/app/ui/review.slint`,
from section 8, "The tray, Review and Run", and the reference
pictures `docs/reference-screens/2-review-light.png` and
`2-review-dark.png`: three sections shown only when used
(Uninstall, Move to Recycle Bin, Delete permanently), each with a
subtitle and a right-aligned total; per-app method (Quietly, Opens
its own window, Handled by Steam); warnings beside the item
(needs administrator rights, Steam confirmation, app open, same
publisher); a remove (×) per item that takes it back out of the
tray; and a footer with the restore point switch (off by default,
kept in memory in demo mode) and a run button that names the
action. Reused Label, Button, Switch and ScrollView; one new
control, `ReviewRow`, added to the gallery. The demo tray now
counts real selection plus the five non-app extras from
`upkeepme_core::demo::demo_review_extras`, and the Rust controller
`crates/app/src/demo_review.rs` builds the three section models
from the Apps selection. The sheet is an overlay on the Apps page,
opened by the tray Review button or Ctrl+Enter, closed by Back
or Esc. The seven section 8 scan states do not apply to Review:
it shows only what the tray holds, and sections hide when empty.
Keyboard: Tab reaches every remove button, the switch and both
footer buttons. Screenshots in `docs/screens/`: Review at 1180x760
and 900x600 in light and dark. Verified: `slint-viewer --check`
exits 0 for all seven `.slint` files, `scripts/ci.ps1` passes
(fmt, clippy `-D warnings`, 8 tests), and the app starts under
`--demo` and stays up.

Differences from the plan, recorded rather than built ahead: the
run button only closed the sheet for now (the Run view was step
4c, now done); removing a non-app item removes it from the demo
tray, but the extras return on the next app restart since they
are generated demo data, not persisted; and the tray's item list
(clicking the summary) is still a no-op refresh, since the sheet
is the item list's home. The Steam warning is fixed wording for
every Steam app; the same-publisher warning names the first other
selected app from that publisher.

## Previous step

Phase 1, step 4a: built the Apps page, `crates/app/ui/apps.slint`,
from section 8, Apps, and the reference pictures
`docs/reference-screens/1-apps-light.png` and `1-apps-dark.png`:
header, search, Filter menu, Refresh, the `6 selected, 28.4 GB`
sub-line, sort headers (Name, Size, Installed), a virtualised
ListView over 1,000 demo apps and a 340 px details panel. Reused
Label, Button, CheckBox, SearchField, Menu, SidePanel and
ProgressLine. One new control, `AppRow` (tick or lock, icon
square, name + publisher, tag, Size and Installed columns), added
to the gallery. Slint 1.19 has no `for`/`while` statements, so the
Rust controller `crates/app/src/demo_apps.rs` owns the model,
filtering, sorting and selection and pushes the visible rows to the
page; `crates/upkeepme-core/src/demo.rs` generates the
deterministic 1,000 apps (the first 13 verbatim from the reference
picture) and `scripts/gen-apps-json.py` mirrors it for
`slint-viewer --load-data`. All seven section 8 states are built:
scanning, results, empty, no matches, partly failed, fully failed
and needs-administrator-rights. Keyboard: Ctrl+F focuses search,
Ctrl+A selects the filtered list, Space toggles the focused row,
F5 rescans, Esc closes the top layer, Shift-click selects a range,
Ctrl+Enter requests Review through the Shell. Demo data only:
nothing here reads the registry, touches files or starts processes.
Screenshots in `docs/screens/`: Apps at 1180x760 and 900x600 in
light and dark, plus menu, details and all seven states.
Verified: `slint-viewer --check` exits 0 for all six `.slint`
files, `scripts/ci.ps1` passes (fmt, clippy `-D warnings`, 6
tests), and the app starts under `--demo` and stays up.

Differences from the plan, recorded rather than built ahead:
search is a case-insensitive prefix match on name or publisher
because Slint 1.19 has no `contains` on strings; the Publisher
sort header shows only above 700 px; the Refresh button is text
until icons arrive; the details panel's Lock, Open install folder
and Copy name buttons only `debug()` for now; Invert is wired in
Rust but has no UI trigger yet; and a demo rescan flips the scan
state immediately back to results because there is no async scan.
The Review and Run sheets behind the tray were steps 4b and 4c;
the other pages arrive in step 5.

Steps 1 and 2 summary: step 1 built `crates/app/ui/theme.slint`
(every section 8 colour, type role, spacing step, corner, row height,
sidebar/tray/panel widths, Chivo family name; light/dark resolved
from a `dark` property) and `crates/app/ui/controls.slint` (Button,
CheckBox with partial state, Switch, SearchField, Label, Row, Menu,
Tooltip, Tabs, Sheet, SidePanel, ProgressLine, LineChart; 2 px
Petrol focus rings; theme values only — no raw colours in either
file). Step 2 built `crates/app/ui/gallery.slint` showing every
control in every state, driven by public properties for
`slint-viewer --load-data`. Screenshots in `docs/screens/`: gallery
at 1180x760 and 900x600 in light and dark, plus menu, sheet and
side-panel variants.

Open for steps 1 and 2, recorded here rather than built ahead: Chivo
font files are not yet in `ui/fonts/` (the theme names the family; the
platform default stands in until the SIL OFL files land in
`slint-project.json` `fonts`).

Step 3 is done, but the tray item list (clicking the summary) and
the Review sheet behind it arrive with step 4b, and Settings wiring
arrives with step 5; the frame's `tray-summary`, `tray-cleared` and
`review-requested` callbacks are forwarded to `MainWindow`, whose
review and clear handlers are stubs until the sheets land. NavRow
icons are single letters until real icons arrive; the compact-mode
tooltip for a hovered icon is not built yet.

Setup fixes after Phase 0:

- The crate formerly named `core` was renamed to `upkeepme-core`
  (`crates/upkeepme-core`); every crate now depends on it as
  `upkeepme_core`. No workspace package or dependency alias is called
  `core`, `std` or `alloc`.
- Slint edition 1.19 is set in `crates/app/slint-project.json`
  (`"edition": "1.19"`, `main`: `ui/main.slint`). `crates/app/build.rs`
  compiles the project folder (`slint_build::compile(".")`), and
  `slint-viewer` checks/screenshots of a single `.slint` file pass
  `--project-root crates/app`. `main.rs` uses only
  `slint::include_modules!()`, no `slint!` macro, so no edition
  attribute is needed yet.

## Open problems

- Phase 1, Phase 2 and Phase 3 are approved. Phase 3 (steps 3a to
  3h, plus step 3i items 1, 2, 4, 5 and 6) is finished, and
  the user ran the real app without `--demo`
  (`cargo run --release`, step 3h ending). Phase 4 is
  current: steps 4a to 4d in `docs/PHASE4-STEPS.md` were
  written outside and are in the code but not connected
  to the app.
- Timing-sensitive failures are not fully closed. One
  recorded under "Fix: the Apps header tick box did
  not deselect" could not be reproduced in six full
  `cargo test --workspace` runs and 12 `apps` runs
  (step 3i item 4, Part 3 of
  `docs/phases/review/PHASE3-REVIEW.md`); it is not identified. The
  one reproduced case, `nothing_from_an_older_scan_…`,
  was fixed by making the test wait for the first worker
  to enter. The failure in one of the three full runs for
  items 5 and 6 is explained and fixed (see "Outside check
  of the review").
- Not proved, recorded in Part 2 of
  `docs/phases/review/PHASE3-REVIEW.md`: the quiet-command fallback
  wiring in `registry_raw.rs`, the Store async-wait /
  time-limit shape, leaving `read_store_packages`
  unchanged (checked by diff, not by a test), never
  calling `check_program_folder` for every row, and the
  missing-icon letter fallback. Step 3i item 6 checked
  the reader by diff and by the safety suite (199 tests),
  not by a new test.
- Not tested on a real machine, recorded in Part 3 of
  `docs/phases/review/PHASE3-REVIEW.md`: a 10,000-character folder
  name on disk (Windows path limit), per-SID partial
  failure of `platform::msi_product_files`, a real
  disconnected drive, and an app uninstalled during a
  real scan (all covered with fakes instead).
- The operation log is built but not connected to the
  app: the Activity page keeps its demo data. The other
  pages say "not ready yet" without `--demo` until their
  phases land.

# Phase 5 review: Leftovers

**Status:** Done

## How to review

- Use a **new chat** for every part. The chat that wrote the code must not review it.
- Assume the code is wrong until a test proves otherwise. Do not trust comments or `docs/PROGRESS.md`.
- Add no features. Never weaken a rule, and never change what an existing test expects. If a test looks wrong, stop and ask.
- Never touch anything real on this PC.
- Write results under "Results", in at most 15 lines for each part. Then set that part to Done, run `.\scripts\ci.ps1`, commit, and stop.

## Parts

### Part 1: Rules and tests, steps 5a to 5c

**Status:** Done

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE5-REVIEW.md`. Do part 1 only.
>
> 1. Open steps 5a to 5c in `docs/phases/steps/PHASE5-STEPS.md`. Every numbered line in their prompts is a rule.
> 2. For each rule, find the function and a test that fails if the rule is broken. Search for the test's exact name before you write it down.
> 3. If a rule has no such test, write one. If the rule is not built, say so.
> 4. In the results, write only the rules that had a problem, and how many were fine.

### Part 2: Rules and tests, steps 5d to 5f

**Status:** Done

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE5-REVIEW.md`. Do part 2 only.
>
> 1. Open steps 5d to 5f in `docs/phases/steps/PHASE5-STEPS.md`. Every numbered line in their prompts is a rule.
> 2. For each rule, find the function and a test that fails if the rule is broken. Search for the test's exact name before you write it down.
> 3. If a rule has no such test, write one. If the rule is not built, say so.
> 4. In the results, write only the rules that had a problem, and how many were fine.

### Part 3: Rules and tests, steps 5g to 5i

**Status:** Done

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE5-REVIEW.md`. Do part 3 only.
>
> 1. Open steps 5g to 5i in `docs/phases/steps/PHASE5-STEPS.md`. Every numbered line in their prompts is a rule.
> 2. For each rule, find the function and a test that fails if the rule is broken. Search for the test's exact name before you write it down.
> 3. If a rule has no such test, write one. If the rule is not built, say so.
> 4. In the results, write only the rules that had a problem, and how many were fine.

### Part 4: Rules and tests, steps 5j to 5l

**Status:** Done

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE5-REVIEW.md`. Do part 4 only.
>
> 1. Open steps 5j to 5l in `docs/phases/steps/PHASE5-STEPS.md`. Every numbered line in their prompts is a rule.
> 2. For each rule, find the function and a test that fails if the rule is broken. Search for the test's exact name before you write it down.
> 3. If a rule has no such test, write one. If the rule is not built, say so.
> 4. In the results, write only the rules that had a problem, and how many were fine.

### Part 5: Rules and tests, steps 5m to 5o

**Status:** Done

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE5-REVIEW.md`. Do part 5 only.
>
> 1. Open steps 5m to 5o in `docs/phases/steps/PHASE5-STEPS.md`. Every numbered line in their prompts is a rule.
> 2. For each rule, find the function and a test that fails if the rule is broken. Search for the test's exact name before you write it down.
> 3. If a rule has no such test, write one. If the rule is not built, say so.
> 4. In the results, write only the rules that had a problem, and how many were fine.

### Part 6: Rules and tests, steps 5p to 5r

**Status:** Done

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE5-REVIEW.md`. Do part 6 only.
>
> 1. Open steps 5p to 5r in `docs/phases/steps/PHASE5-STEPS.md`. Every numbered line in their prompts is a rule.
> 2. For each rule, find the function and a test that fails if the rule is broken. Search for the test's exact name before you write it down.
> 3. If a rule has no such test, write one. If the rule is not built, say so.
> 4. In the results, write only the rules that had a problem, and how many were fine.

### Part 7: Rules and tests, steps 5s to 5t

**Status:** Done

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE5-REVIEW.md`. Do part 7 only.
>
> 1. Open steps 5s to 5t in `docs/phases/steps/PHASE5-STEPS.md`. Every numbered line in their prompts is a rule.
> 2. For each rule, find the function and a test that fails if the rule is broken. Search for the test's exact name before you write it down.
> 3. If a rule has no such test, write one. If the rule is not built, say so.
> 4. In the results, write only the rules that had a problem, and how many were fine.

### Part 8: Break the rules (1 of 2)

**Status:** Done

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE5-REVIEW.md`. Do part 8 only.
>
> For each rule below: change the code so that the rule is broken, run that crate's tests, write down which test failed, and put back only that file with `git checkout -- <file>`. If nothing failed, write a better test and commit it before the next rule.
>
> - A name of 4 characters never matches
> - A folder that another app uses gets the penalty for it
> - `C:\Games\Foo` does not match `C:\Games\Foobar`
> - An incomplete list of apps means no tick box
>
> At the end, `git status` must show no broken code left.

### Part 9: Break the rules (2 of 2)

**Status:** Done

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE5-REVIEW.md`. Do part 9 only.
>
> For each rule below: change the code so that the rule is broken, run that crate's tests, write down which test failed, and put back only that file with `git checkout -- <file>`. If nothing failed, write a better test and commit it before the next rule.
>
> - No backup means no registry delete
> - An item that changed since the list was shown is kept
> - The helper refuses when its user is a different one
> - Questionable items are never ticked beforehand
> - Nothing is removed while `Feature::Leftovers` is off
>
> At the end, `git status` must show no broken code left.

### Part 10: Try to break it

**Status:** Done

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE5-REVIEW.md`. Do part 10 only.
>
> Write a test for each case below, with fakes or a temporary folder. Each must end well: a clear message, nothing lost, no crash, no freeze.
>
> - An app named `Data`, and one named `Common`
> - A publisher with the same name as its app
> - An app reinstalled while its leftovers are shown
> - A leftover folder that is a junction into Documents
> - A registry key with a name that holds a backslash in text, and a value without a name
> - A registry key that points to another key
> - A `.reg` backup on a full drive
> - 5,000 leftovers
>
> Add two cases of your own. Commit each failing test together with its fix.

### Part 11: Only the allowed doors

**Status:** Done

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE5-REVIEW.md`. Do part 11 only.
>
> Search all code that is not a test. For each line below, list every place you find, with file and line.
>
> - `RegDelete`: only in the one function in `safety`
> - `RegSetValue` and `RegCreateKey`: only in tests, on test keys
> - `recycle(` outside `safety`: none
> - A removal that does not write a log record: none
>
> A place that is not allowed is a fault. Stop and tell me before you fix it.

### Part 12: Finish

**Status:** Done

**Prompt:**

> Read `AGENTS.md` and "How to review" in `docs/phases/review/PHASE5-REVIEW.md`. Do part 12 only.
>
> 1. Run `.\scripts\ci.ps1` three times without switches. Write down all three results, also a failed one. Do not raise a time limit to make a test pass.
> 2. Check each "Done when" line of this phase in `docs/PLAN.md`. Say which are met and which are not.
> 3. List what could not be tested, and why.
> 4. Set the status of the review here and of the review step to Done if every part is Done. Then stop.

## Results

### Part 1: steps 5a to 5c

- Problem (5b.1, test only): no test that a publisher occurring twice in the product name is trimmed every time. Added `a_publisher_occurring_twice_is_trimmed_every_time`.
- Problem (5b.2, test only): no test for `generate_confidence` at level over 0 with no parent path. Added `a_level_over_zero_with_no_parent_path_adds_neither_parent_record`.
- No code defects found. The other 7 numbered rules (5a.1-4, 5b.3, 5c.1-2) each had a function and a test that fails if the rule is broken; all 9 are now covered. Full `.\scripts\ci.ps1` passed.

### Part 2: steps 5d to 5f

- Problem (5d.3, test only): the timeout mechanism was tested with a short limit, but nothing pinned `EXECUTABLE_LIMIT` to 5 seconds. Added `the_executable_limit_is_five_seconds`.
- Problem (5e.3, test only): the real shortcut adapter was tested only for not-there; the platform reader covered unreadable, not the adapter. Added `the_real_shortcut_source_answers_unreadable_for_a_plain_file`.
- Problem (5f.1, test only): `junk_search_roots` duplicate-dropping was untested (only `find_drive_folders` dedup was). Added `junk_search_roots_drop_duplicate_roots_case_insensitively`.
- Problem (5f.2, test only): no test for a folder under the Downloads directory, only for Windows. Added `a_folder_under_the_downloads_directory_is_skipped`.
- No code defects found. The other 6 numbered rules (5d.1-2, 5d.4, 5e.1-2, 5f.3) each had a function and a test that fails if the rule is broken; all 10 are now covered. Full `.\scripts\ci.ps1` passed.

### Part 3: steps 5g to 5i

- Problem (5g.2, test only): `SpecificUninstaller` Installer/shared/drive-root bans were tested only for InstallShield, and `UninstallerLocation`'s shared-folder ban was untested. Added `specific_uninstaller_in_windows_installer_is_not_listed_for_every_kind`, `specific_uninstaller_in_a_shared_folder_is_not_listed`, `installshield_uninstaller_at_a_drive_root_is_not_listed`, and `uninstaller_folder_in_a_shared_folder_is_not_listed`.
- Problem (5h.2, test only): the uninstaller shortcut test had the uninstaller inside the install folder, so the uninstaller match was masked. Added `a_shortcut_at_the_uninstaller_outside_the_install_folder_is_found` (verified it fails when that match is removed).
- Problem (5h.3, test only): prefetch penalty was tested only against an exact name, not a prefix sibling. Added `a_prefetch_name_only_a_sibling_executable_uses_gets_no_penalty`.
- Problem (5i.1, test and documentation only): no test that `RegisteredApplications` children are skipped, and the blacklist was not shown next to BCU's. Added `a_key_under_registered_applications_is_not_reached` and `key_blacklist_is_bcu_s_list_in_order`; the comment above `KEY_BLACKLIST` now shows BCU's list next to ours (identical, in the same order).

### Part 4: steps 5j to 5l

- Problem (5j.2, test only): `Classes\Installer` and `UserData` findings were tested as untickable, but no test asserted the same for `Installer\Folders` values. Added `a_value_in_the_installer_folders_key_is_listed_without_a_tick_box` (verified it fails when `set_tickable(false)` is removed).
- Problem (5l.1, test only): worker-thread and progress tests each used one target, so nothing pinned every search running for every target. Added `every_search_runs_for_every_target_on_a_worker_thread`.
- Problem (5l.4, test only): the order test only reversed `merge_leftovers` input, not the searches run through `find_leftovers`. Added `find_leftovers_gives_the_same_list_whatever_order_the_searches_run_in`.
- No code defects found. The other 6 numbered rules (5j.1, 5k.1-3, 5l.2-3) each had a function and a test that fails if the rule is broken; all 9 are now covered. Full `.\scripts\ci.ps1` passed.
- No code defects found. The other 7 numbered rules (5g.1, 5g.3, 5h.1, 5h.4, 5i.2, 5i.3, 5i.4) each had a function and a test that fails if the rule is broken; all 11 are now covered. Full `.\scripts\ci.ps1` passed.

### Part 5: steps 5m to 5o

- Problem (5m.2, test only): ownership elsewhere was tested for install folders and icons, but not for an uninstall command pointing inside. Added `an_uninstall_command_pointing_inside_the_folder_is_refused`.
- Problem (5m.3, test only): no test that `apply_ownership` keeps a failed folder listed, untickable, with the reason. Split it into `apply_ownership_with` and added `a_folder_that_fails_ownership_stays_listed_untickable_with_the_reason` (verified it fails when the untickable marking is removed).
- Problem (5n.2, test only): `escape_quoted` was tested, but not a value *name* with line breaks, quotes and backslashes through `format_value`. Added `a_value_name_with_line_breaks_quotes_and_backslashes_is_escaped`.
- Problem (5o.2, test only): the HKLM 32-bit view refusal was tested for a key, not a value. Added `a_hk_lm_32_bit_value_is_refused`.
- Problem (5o.4, test only): a refused removal through `remove_registry_item` had no log check. Extended `a_key_below_the_5i_depth_is_refused` to assert one `Skipped` record.
- No code defects found. The other 8 numbered rules (5m.1, 5m.4, 5n.1, 5n.3-4, 5o.1, 5o.3, 5o.5) each had a function and a test that fails if the rule is broken; all 13 are now covered. Full `.\scripts\ci.ps1` passed.

### Part 6: steps 5p to 5r

- Problem (5p.3, test only): a registry *key* changed since its backup was untested through `remove_leftovers` (only a changed value was). Added `a_registry_key_changed_since_its_backup_is_kept`.
- Problem (5q.2, test only): `SafetyLeftoverDoor`'s own entry-gone re-check and machine-only guard had no test (the `serve` tests use a fake door). Extracted the entry-gone decision unchanged into `check_entry_gone` and added `a_not_found_entry_is_gone`, `a_present_entry_with_a_name_and_a_command_is_still_present`, `an_entry_with_no_name_or_no_command_counts_as_gone` and `a_current_user_registry_request_is_refused_before_any_read` (verified the first two fail when the condition is flipped).
- Problem (5q.1, test only): extra-field rejection was tested for a folder request only, not a registry one. Added a `registry_good` extra-field case to `leftover_messages_round_trip_and_wrong_messages_are_refused`.
- No code defects found. The other 11 numbered rules (5p.1-2, 5p.4-5, 5q.3-4, 5r.1-5) each had a function and a test that fails if the rule is broken; all 14 are now covered. Full `.\scripts\ci.ps1` passed.

### Part 7: steps 5s to 5t

- Problem (5s.1, test only): executable detection was tested only for `.exe` and `.txt`, so a library extension could be dropped unnoticed. Added `a_folder_with_only_a_library_is_listed_with_executables_present` (verified it fails when `DLL` is removed from the list).
- Problem (5s.1, test only): nothing named the "starts only when the user asks" rule; the 19-search count only implied it. Added `the_orphan_search_is_not_one_of_the_standard_searches` (verified it fails when a standard search is renamed to an orphan search).
- No code defects found. The other 5 numbered rules (5s.2-3, 5t.1-3) each had a function and a test that fails if the rule is broken; all 6 are now covered, and no 5t case needed a code fix. Full `.\scripts\ci.ps1` passed.

### Part 8: break the rules (1 of 2)

- A 4-character name matching (`name_match.rs`: `<= 4` to `< 4`): failed `name_match_tests::a_name_of_four_or_fewer_characters_never_matches` (upkeepme-core). Restored.
- A folder another app is installed in not getting the penalty (`similar_names.rs`: inside-folder branch dropped): failed `similar_names_tests::a_folder_another_app_is_installed_in_is_still_used`, `a_folder_shared_with_another_app_loses_seven_points` and `the_still_used_check_is_case_insensitive_and_ignores_trailing_slashes` (upkeepme-core). Restored.
- `C:\Games\Foo` matching `C:\Games\Foobar` (`similar_names.rs`: `\` boundary dropped): failed `similar_names_tests::a_sibling_with_a_similar_name_is_not_the_shared_folder` (Shared vs Shared2, same shape) (upkeepme-core). Restored.
- An incomplete (unreadable) app list still allowing a tick box (`leftover_folder.rs`: inventory error treated as empty): failed `leftover_folder_tests::an_unreadable_app_list_refuses` (safety). Restored.
- No rule needed a new test: every break failed an existing test. No broken code left; `git status` clean before this results entry.

### Part 9: break the rules (2 of 2)

- No backup (`registry_removal.rs`: `BackupMissing` check dropped): failed `registry_removal_tests::a_missing_backup_file_is_refused_and_the_key_stays` (safety). Restored.
- Changed since shown (`leftover_removal.rs`: first `snapshot_still_matches` check disabled): failed `leftover_removal_tests::a_file_replaced_since_it_was_shown_is_kept` (safety). Restored.
- Different user (`uninstall/helper.rs`: `!same_user` check disabled): failed `uninstall_helper_tests::a_different_user_gets_no_leftover_request_through` (apps). Restored.
- Questionable pre-ticked (`finished_leftovers.rs`: `pre_ticked` also allowed `Questionable`): failed `finished_leftovers::tests::pre_ticked_only_good_or_better_and_tickable`, `finished_leftovers::tests::demo_leftovers_keep_their_pre_ticks_and_ratings` and two `real_run_tests::finished` tests (app). Restored.
- Problem (Leftovers off, test only): dropping the `!self.leftovers_on` guard in `real_run/finished.rs::remove_leftovers` failed no test — the enabled flag was tested, never a `Remove` command while off. Added `a_remove_command_with_leftovers_off_removes_nothing` (verified it fails with the guard dropped and passes restored; committed separately), then restored the guard.
- No broken code left: `git status` shows only this results entry before its commit.

### Part 10: Try to break it

- The other nine cases (`Data`/`Common`, publisher equal to app name, reinstalled app, junction into Documents, backslash and unnamed values, unwritable `.reg` backup, 5,000 leftovers, and the two own cases) were done in commits `5609b20` to `1b658cd` and `0abf8dc`.
- Case 6, a registry key that points to another key, is done with a real link: the platform test fixture builds one with `REG_OPTION_CREATE_LINK` and a `REG_LINK` `SymbolicLinkValue`, using the current user's SID from the token API. All three new tests first failed: removing the link, a tree with a link child, or a value through a link deleted the target's values.
- Fixed by `platform::registry_key_is_link` (opened with `REG_OPTION_OPEN_LINK`) and a `SymbolicLink` refusal in `remove_key_tree` and `remove_value` before any delete. All three tests now pass: link, parent and target stay intact, with one `Skipped` log record. Full `.\scripts\ci.ps1` passed.

### Part 11: Only the allowed doors

- `RegDelete*` (non-test): only `crates/platform/src/registry_delete.rs:76` (`RegDeleteValueW`) and `:113` (`RegDeleteKeyExW`), reached only via `crates/safety/src/registry_removal.rs:185` `remove_registry_item` (calls at `:313`, `:363`, `:384`); no `RegDelete*` in `safety` production code. Test-fixture deletes only at `crates/platform/src/registry_test_fixture.rs:230,318` (dev-only `test-fixtures` feature).
- `RegSetValue*`/`RegCreateKey*` (non-test production): none. Tests only: `crates/platform/src/leftover_reads_tests.rs:154,189,207,222` and `crates/platform/src/registry_test_fixture.rs:89,272,294,334`, all on keys under `Software\UpkeepMe\Tests\...` created by the fixture itself.
- `recycle(` calls outside `safety`: none. Definition only at `crates/platform/src/recycle.rs:66`; production calls only at `crates/safety/src/removal_impl.rs:265` and `crates/safety/src/program_folder_recycle.rs:198` (via `&platform::recycle` at `removal_impl.rs:219`, `program_folder_recycle.rs:101`, `leftover_removal.rs:163`).
- Removals without a log record: none. Every actual removal goes through a logging door: `crates/safety/src/removal.rs:390-413` (via `finish_recycle`/`remove_validated_tree`), `crates/safety/src/program_folder_recycle.rs:110-135`, `crates/safety/src/registry_removal.rs:185-217`, each logging on success and failure. Pre-door keeps in `crates/safety/src/leftover_removal.rs:282-325` and `crates/apps/src/uninstall/leftover.rs:85-131` remove nothing.
- No faults found; nothing changed. Full `.\scripts\ci.ps1` passed.

### Part 12: Finish

- `.\scripts\ci.ps1` (no switches) run three times: run 1 exit 0, run 2 exit 0, run 3 exit 0; each printed "Full run passed." No failed run, and no time limit was raised or changed.
- `docs/PLAN.md` Phase 5 has one "Done when" line (line 530). Met, as test coverage: two apps from one publisher (`two_apps_from_one_publisher`, `two_apps_from_one_publisher_refuse_the_shared_publisher_folder`); a name that is part of another's (`an_app_whose_name_is_part_of_anothers`); a shared folder (`a_shared_folder`, `a_shared_folder_at_the_same_place_is_refused`); a Steam library (`a_steam_library`, `a_steam_library_root_is_refused`); an app installed directly into Program Files (`an_app_installed_directly_into_program_files`, `an_app_installed_directly_into_program_files_uses_the_program_folder_check`).
- No pre-ticked item belonging to an installed app: `two_thousand_random_lists_tick_nothing_belonging_to_an_installed_app` (2,000 seeded lists) and `pre_ticked_only_good_or_better_and_tickable` assert it. Caveat: the fuzz uses a stand-in ownership check (see its header), so the real safety gate is proved separately in `safety`, not combined end-to-end with the real window.
- Not tested here: real-PC leftover search/removal, the helper under a real administrator prompt, Recycle Bin contents, and restoring a `.reg` backup on a real PC. Leftovers is still off by default (`crates/app/src/allowed.rs:35`), and steps 5v/5w are To Do; per the rules, nothing real was started or removed.
- Parts 1 to 11 were already Done, so with part 12 the review and step 5u are Done. Nothing in code changed.

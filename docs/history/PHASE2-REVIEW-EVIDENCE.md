# Phase 2 review: Safety (PLAN section 7 and Phase 2)

This session was a review, not new work. The code was assumed
wrong until a test proved otherwise; `docs/PROGRESS.md` was not
trusted. No feature was added. Tests only ever created new
temporary folders under `%TEMP%` and deleted inside them.
Checks against real folders only asked whether removal would
be allowed; nothing real was removed.

Commits from this review, in order:

1. `Phase 2 review: reserved names, owner recheck per entry,
   attack tests` — reserved device names refused; the owner
   re-proved before each entry and before the root; 27 new
   attack tests in `crates/safety/src/review_tests.rs`.
2. `Phase 2 review: locked-file test for delete_entry`.
3. `Phase 2 review: program-folder ownership attacks` (plus a
   formatting commit).
4. `Phase 2 review: close the one-door scan gaps`.
5. `Phase 2 review: make the no-fallback rule testable`.

The two test-expectation corrections in batch 1 (a `..` from
`C:\Users\tester` lands in `C:\Users`, not `C:\Windows`; a
single-file recycle has exactly one pre-shell cancel check)
and the two in batch 3 (`libraryfolder.vdf` refuses as a
Steam library before the content check; a junction pointing
outside Program Files refuses on its final spelling before the
link check) were errors in the new tests, not the code. The
Windows error 123 on a log file name containing a line break
is a Windows filename restriction, proved by the first run of
that test, which tried to create such a file and was refused
by the operating system.

## Part 1: the table

Test names are exact `#[test]` function names. Where a test
pairs a refused and an allowed case in one function, both
columns name that function and the assertion is stated. New
tests from this review are prefixed `review_` in
`review_tests.rs` or are the new `program_folder_tests::review_*`
tests; all other tests predate the review.

| # | Rule | Enforcing function(s) | Must be refused | Similar, must be allowed |
|---|---|---|---|---|
| 1 | One door | `safety::removal::remove_item`, `safety::removal_impl::{remove_validated_tree_inner, remove_recycle_inner}`, `safety::program_folder_recycle::recycle_program_folder_inner`; `safety::one_door_tests` scans all other crates; `clippy.toml` disallowed methods | `only_safety_may_delete_or_recycle_in_the_other_crates` | `safety_uses_only_platform_primitives_for_deletion` |
| 2 | Fail closed | `safety::check::check_path_with_locations`, `safety::locations::SystemLocations::validate`, `safety::check::build_protected_forms`, `safety::lexical::normalize_lexical` | `rule_2_empty_relative_and_drive_relative_are_refused`; `rule_2_missing_system_location_refuses_everything` | `rule_2_empty_relative_and_drive_relative_are_refused` (asserts `D:\Safe\cache\file.txt` is Ok) |
| 3 | Protected trees | `safety::check::judge_normalized` (trees and segment lists) | `rule_3_protected_trees_refuse_and_prefix_siblings_are_allowed` (`D:\Program Files\SomeApp\file.exe`) | Same test (`D:\Program Files2\SomeApp\file.exe` is Ok) |
| 4 | Profile root itself | `judge_normalized` (exact forms) | `rule_4_profile_root_is_exact_but_children_are_allowed` (`C:\Users\tester`) | Same test (`C:\Users\tester\Documents\file.txt` is Ok) |
| 5 | Cleaning-only list | `judge_normalized` (`purpose == Purpose::Cleaning`) | `rule_5_clean_only_segments_apply_only_while_cleaning`; `every_clean_only_segment_is_clean_only` | Same tests: the same `.ssh` path is Ok under `Purpose::Other` |
| 6 | Links | `platform::file_identity::snapshot_of`, `safety::removal_walk::walk`, `platform::recycle::recycle` | `snapshot_refuses_link_in_parent_chain`; `a_file_through_a_junction_parent_is_refused_but_the_real_spelling_deletes` | `a_file_through_a_junction_parent_is_refused_but_the_real_spelling_deletes` (deletes via the real spelling); `a_leaf_junction_is_removed_as_only_the_link` |
| 7 | Both spellings | `safety::check::check_path_with_locations` + `resolve_candidate`, `platform::final_path::final_path` | `a_junction_into_a_protected_tree_is_judged_by_its_final_path`; `short_name_spelling_of_a_protected_tree_is_judged_by_its_final_path` | `rule_7_prefix_ads_network_and_trailing_alias_spellings_are_judged` (`\\?\D:\Safe\file.txt` is Ok) |
| 8 | Identity | `platform::file_identity::snapshot_still_matches`, `platform::delete_entry::delete_entry` | `snapshot_refuses_when_directory_is_replaced`; `delete_entry_refuses_a_file_swapped_for_another_of_the_same_name` | `snapshot_still_matches_unchanged_tree`; `delete_entry_removes_plain_file` |
| 9 | Never recursive in one call | `safety::removal_impl::remove_validated_tree_inner` (deepest first, one entry at a time), `platform::win32::delete_open_handle` (`FileDispositionInfoEx`) | `a_folder_that_gained_a_file_after_the_walk_reports_partial_failure`; `delete_entry_refuses_nonempty_directory_and_keeps_it` | `delete_nested_tree_removes_every_entry_and_the_root` |
| 10 | Exclusions | `safety::exclusions::ExclusionState::load` / `is_excluded`, `safety::check::check_path_with_forms` | `an_unreadable_user_file_retains_everything`; `check_path_with_exclusions_refuses_excluded_and_allows_similar` | `check_path_with_exclusions_refuses_excluded_and_allows_similar` (`D:\Safe\keep-other\data.bin` is Ok); `missing_or_empty_user_file_keeps_only_the_defaults` |
| 11 | In use | `safety::removal_walk::ensure_owner_may_remove` | `owner_running_or_unknown_blocks_removal_until_it_is_clear` (`Some(true)` and `None`) | Same test (deletes once the owner proves `Some(false)`); `review_recycle_of_a_file_blocks_on_running_or_unknown_owner` (no-owner recycle Ok) |
| 12 | No fallback | `safety::removal_impl::remove_recycle_inner` (recycle call, no delete branch), `platform::recycle::recycle` | `a_failed_recycle_call_keeps_the_item_and_never_deletes_it_instead`; `a_failed_recycle_keeps_the_item_and_never_deletes_it_instead` | `recycle_plain_file_returns_its_recycled_path_with_same_contents` |
| 13 | Log everything | `safety::op_log_write::OperationLog::append`, logging in `safety::removal_walk::{finish_recycle, remove_validated_tree}` | `a_log_that_cannot_be_written_never_fails_the_removal_and_tells_the_caller` (record lost, `log_written: false`, removal succeeds) | `delete_logs_one_removed_record_with_the_file_size` |
| — | Program-folder exception (rule 3, first exception) | `safety::program_folder::check_with_source`, `safety::program_folder_recycle::recycle_program_folder` | `a_vendor_folder_holding_another_app_is_refused`; `the_program_files_root_is_refused` | `a_normal_leftover_is_allowed_when_its_entry_is_gone`; `a_normal_orphan_is_allowed` | Second outside review (Part 5): the recycle also re-proves ownership, fingerprint and identity after the walk (`recycle_keeps_a_folder_when_an_app_is_registered_during_the_walk`), and its recycle call is replaceable like the standard door's (`a_failed_recycle_call_keeps_the_program_folder_and_logs_failed`). |

### Phase 2 "Done when" rows

The Done-when text is: tests cover each numbered rule with one
case that must be refused and one similar case that must be
allowed, plus junctions in a parent folder, a folder swapped
between scan and delete, a file added after the walk, short
names, trailing dots, non-English names and an unreadable
exclusion list. The first clause is the 13-rule table above.
The remaining cases:

| Done-when case | Must be refused | Similar, must be allowed |
|---|---|---|
| Junction in a parent folder | `a_file_through_a_junction_parent_is_refused_but_the_real_spelling_deletes`; `review_junction_in_a_parent_is_refused_for_recycle_too` | Same tests (the real spelling deletes / recycles) |
| Folder swapped between scan and delete | `a_child_swapped_after_validation_reports_partial_failure`; `partial_failure_reports_the_first_entry_that_went_and_the_one_it_stopped_at` | `delete_nested_tree_removes_every_entry_and_the_root` |
| File added after the walk | `a_folder_that_gained_a_file_after_the_walk_reports_partial_failure` | `delete_nested_tree_removes_every_entry_and_the_root` (no late file) |
| Short names | `short_name_spelling_of_a_protected_tree_is_judged_by_its_final_path`; `final_path_via_short_name_reaches_long_name` (resolves, then the resolved form is refused in the first test) | `final_path_resolves_plain_path_to_itself` |
| Trailing dots | `rule_7_prefix_ads_network_and_trailing_alias_spellings_are_judged` (`D:\Program Files.\App`, `D:\Safe\foo.\bar`) | Same test (`D:\Safe\foo\bar` is Ok) |
| Non-English names | `case_folding_covers_non_ascii_letters` (`C:\Users\ZOË` refuses as the profile root) | Same test (`C:\Users\Zoë\Documents` and `C:\Users\Zoe` are Ok) |
| Unreadable exclusion list | `an_unreadable_user_file_retains_everything` | `missing_or_empty_user_file_keeps_only_the_defaults` |
| Operation log with rotation at 5 MB (Build) | `rotation_does_not_happen_at_exactly_the_limit` | `rotation_moves_an_over_limit_log_to_one_old_file` |
| Recycle Bin moves that never fall back to deletion (Build) | `a_failed_recycle_call_keeps_the_item_and_never_deletes_it_instead` | `recycle_plain_file_returns_its_recycled_path_with_same_contents` |

No Done-when case needed a new test except the attacks in
Part 3 that re-prove some of them through the door (junction
parent for recycle, junction child into a protected tree).

## Part 2: prove the tests work

For each row the rule was temporarily broken in the code, the
named tests were run, and the code was restored with
`git checkout -- <file>` before the next row. `git diff` was
empty at the end. Result: every mutation was caught, except
the POSIX-semantics flag (see below) and rule 12's fallback,
which was *not* caught by the old tests and drove the
testable-seam fix in commit 5.

| Rule / case | Break made | Test that failed |
|---|---|---|
| 1 One door | `std::fs::remove_file` call added to `crates/care/src/lib.rs` | `cargo clippy -p care` (disallowed method) and `only_safety_may_delete_or_recycle_in_the_other_crates` |
| 2 Fail closed | `validate` and both `build_protected_forms` loops changed to skip missing locations | `rule_2_missing_system_location_refuses_everything`. Note: breaking either guard alone was masked by the other; both guards are needed for the test to bite. |
| 3 Protected trees | Tree judging removed from `judge_normalized` | `rule_3_protected_trees_refuse_and_prefix_siblings_are_allowed` |
| 4 Profile root | Exact-form check removed from `judge_normalized` | `rule_4_profile_root_is_exact_but_children_are_allowed` |
| 5 Clean-only | Cleaning-only segment check removed | `rule_5_clean_only_segments_apply_only_while_cleaning` |
| 6 Links | Link check in `snapshot_of` disabled | `snapshot_refuses_link_in_parent_chain` |
| 7 Both spellings | Resolved spelling no longer judged in `check_path_with_locations` | `a_junction_into_a_protected_tree_is_judged_by_its_final_path`, `short_name_spelling_of_a_protected_tree_is_judged_by_its_final_path` |
| 8 Identity | `snapshot_still_matches` returns `true` always | `snapshot_refuses_when_directory_is_replaced` |
| 9 Never recursive | Entries sorted shallowest-first instead of deepest-first | `delete_nested_tree_removes_every_entry_and_the_root`. Dropping `POSIX_SEMANTICS` alone was **not** caught: Windows refuses a non-empty directory disposition either way, so the flag is defensive only. |
| 10 Exclusions | Unreadable exclusion file no longer sets `retain_all` | `an_unreadable_user_file_retains_everything` |
| 11 In use | Unknown owner (`None`) treated as not running | `owner_running_or_unknown_blocks_removal_until_it_is_clear` |
| 12 No fallback | Failed recycle fell back to `delete_entry` | **Not caught** by the old tests (the fallback only triggers when `platform::recycle` fails after every check passes, which no test could force). Fixed by the stub seam; the fallback mutation now fails `a_failed_recycle_call_keeps_the_item_and_never_deletes_it_instead`. |
| 13 Log | Rotation at `>=` instead of strictly over 5 MB | `rotation_does_not_happen_at_exactly_the_limit` |
| Program-folder exception | `!folded_eq(spelling, root)` (strictly inside) dropped | `the_program_files_root_is_refused`. Removing the ownership loop also fails `a_vendor_folder_holding_another_app_is_refused`. |
| Folder swapped | Identity check in `delete_entry` dropped | `delete_entry_refuses_a_file_swapped_for_another_of_the_same_name` |
| Trailing dots | `trimmed_variant` judging dropped in `judge_spelling` | `rule_7_prefix_ads_network_and_trailing_alias_spellings_are_judged` |
| Non-English | `fold_case` changed to ASCII-only | `case_folding_covers_non_ascii_letters`, `default_exclusion_case_folding_covers_non_ascii_letters` |
| Short names | `final_path` returns the lexical spelling without resolving | `final_path_through_junction_reaches_target`, `final_path_via_short_name_reaches_long_name`, `final_path_reports_missing_as_not_found`, `final_path_resolves_plain_path_to_itself` |

## Part 3: try to break it

All tests are in `crates/safety/src/review_tests.rs` (27),
`program_folder_tests.rs` (13 new `review_*` tests),
`delete_recycle_tests.rs` (1 new locked-file test) and the
existing suites named in the tables. Times are from this
machine; see "Problems found".

### Paths

| Attack | Test | Result |
|---|---|---|
| Short 8.3 names | `short_name_spelling_of_a_protected_tree_is_judged_by_its_final_path`, `final_path_via_short_name_reaches_long_name` | Refused / resolved to the long form |
| Trailing dots and spaces | `rule_7_prefix_ads_network_and_trailing_alias_spellings_are_judged` | Refused; a trailing-dot alias of a protected tree refuses as the tree |
| `\\?\` and `\\.\` | `review_device_prefix_spellings_are_judged_like_the_drive_spelling` | Both judged as the drive spelling, including `\\.\GLOBALROOT\...` and `\\.\PhysicalDrive0` |
| Alternate streams | `review_alternate_streams_and_network_spellings_are_refused`; `rule_7_...` | `file:$DATA`, `file:stream`, bare `:stream` refused |
| Network paths | `review_alternate_streams_and_network_spellings_are_refused` (`\\server`, `\\?\UNC\...`, `\\.\UNC\...`) | Refused as `NetworkPath` |
| Non-English letters | `case_folding_covers_non_ascii_letters`; `review_protected_segments_match_in_any_letter_case` | Unicode case folding catches `ZOË` and `MICROSOFT\CRYPTO` |
| Over 260 characters | `review_long_path_over_260_is_checked_and_removed` | A 300+ character path is allowed and deletes through the door |
| Reserved names (`NUL`, `CON`, `COM1` …) | `review_reserved_device_names_are_refused` | **Failed on first run, then fixed**: reserved stems, with or without extensions, are refused in `lexical::normalize_lexical`, `platform::paths::normalize` and install-location parsing. `COM10`, `NULL`, `CONSOLE` stay allowed. |

### Links

| Attack | Test | Result |
|---|---|---|
| Junction as the target | `a_leaf_junction_is_removed_as_only_the_link`; `recycle_refuses_link_and_keeps_target` | Delete removes only the link; recycle refuses |
| Junction in a parent | `a_file_through_a_junction_parent_is_refused_but_the_real_spelling_deletes`; `review_junction_in_a_parent_is_refused_for_recycle_too` | Both delete and recycle refuse through the parent |
| Junction inside the tree | `validate_tree_does_not_walk_into_a_junction_child`; `review_recycle_of_a_directory_with_a_junction_child_keeps_the_target`; `review_junction_child_into_protected_tree_refuses_the_whole_walk` | Walk lists the link as a leaf; recycle keeps the target; a link into `C:\Windows` refuses the whole walk |
| Junction swapped in after the check | `review_junction_child_swapped_for_a_real_folder_is_kept` | Partial failure; the replacement folder and file survive |

### Changes during a removal

| Attack | Test | Result |
|---|---|---|
| File added after the walk | `a_folder_that_gained_a_file_after_the_walk_reports_partial_failure` | Root stays, non-empty disposition fails |
| File replaced after validation | `a_child_swapped_after_validation_reports_partial_failure`; `delete_entry_refuses_a_file_swapped_for_another_of_the_same_name` | Identity mismatch stops the removal |
| File locked | `delete_entry_fails_while_a_file_is_locked_exclusively` (new) | Sharing violation; file survives until the handle closes |
| File made read-only after validation | `review_read_only_file_made_after_validation_still_removes` | Removes via `IGNORE_READONLY_ATTRIBUTE` |
| Cancel halfway | `a_cancelled_removal_stops_partway_and_reports_progress`; `review_cancelling_the_large_tree_walk_and_removal_removes_nothing_then_stops`; `review_cancel_signal_firing_in_a_directory_recycle_walk_keeps_everything`; `review_recycle_of_a_file_is_cancelled_before_moving` | Partial failure with progress; root stays |
| Owner starts during removal | `review_owner_starting_during_removal_stops_the_rest` | **Failed on first run, then fixed**: the owner is now re-proved before each entry and before the root |

### Exclusions

| Attack | Test | Result |
|---|---|---|
| Mixed-case variables | `env_var_names_match_in_any_letter_case` | `%localappdata%`, `%LoCaLaPpDaTa%` expand |
| Quotes | `forward_slashes_quotes_and_extended_prefix_are_normalized` | `"D:\Quoted"` expands and matches |
| Forward slashes | Same test (`D:/Work`) | Normalized to backslashes |
| Wildcards | `wildcard_shapes_match_power_shell_like_semantics`, `wildcard_exclusion_covers_everything_below_a_match`, `review_exclusion_star_matches_everything_under_the_drive` | `*` crosses separators and covers descendants |
| Locked file | No test — see "Could not test". A directory at the file path and damaged bytes cover the same `retain_all` branch | Unreadable list retains everything |
| Damaged file | `an_unreadable_user_file_retains_everything` (bad bytes, NUL byte); `review_truncated_utf16_exclusion_file_retains_everything` | `retain_all` |
| One bad line among good ones | `unknown_or_unterminated_variable_line_makes_whole_list_unreadable`; `unreadable_line_number_is_recorded` | Whole list unreadable, line number recorded |

### The log

| Attack | Test | Result |
|---|---|---|
| Locked / read-only file | `review_read_only_log_file_loses_the_record_but_not_the_removal` | Record lost, `log_written: false`, removal succeeds |
| Read-only folder / parent is a file | `review_log_below_a_file_as_parent_loses_the_record_but_not_the_removal` | Same: record lost, removal succeeds |
| File name containing a line break | `review_log_path_with_a_line_break_in_its_name_fails_closed` | Windows refuses control characters in file names (error 123), proved by the first run. The path check fails closed and the record is counted lost. A line break in a record's *path field* is escaped and reads back exactly (`format_and_read_back_preserve_every_field_exactly`) |
| Damaged line | `reader_skips_damaged_lines_and_counts_them_without_losing_the_rest` | Damaged lines counted, the rest read |
| Rotation during a run | `a_removal_over_the_limit_rotates_and_still_records`; `review_log_appends_twice_without_truncating_and_rotates_to_one_old` | Exactly one `.old`, newest over-limit generation replaces it, record still written |

### Program folders

| Another app using the folder via | Test | Result |
|---|---|---|
| Install location (equal, above, below) | `a_vendor_folder_holding_another_app_is_refused`, `a_folder_inside_another_app_is_refused`, `an_orphan_equal_to_a_registered_app_is_refused` | Refused |
| Install-location spellings (quotes, `/`, case, trailing `\`, through a junction) | `review_install_location_spellings_still_own_the_folder`; `review_install_location_through_a_junction_still_owns_the_folder` | Refused via written or final spelling |
| Icon only, with `,index` suffix and quotes | `an_entry_with_only_an_icon_pointing_inside_is_refused`; `review_icon_with_an_index_suffix_and_quotes_still_owns_the_folder` | Refused |
| Uninstall command only (quoted, unquoted, as argument, quiet) | `an_entry_with_only_an_uninstall_command_pointing_inside_is_refused`; `review_quiet_command_and_unquoted_command_still_own_the_folder` | Refused |
| Store package only | `review_a_store_package_owning_the_folder_is_refused` | Refused |
| Folder itself a junction / final spelling outside | `review_the_folder_itself_as_a_junction_is_refused`; `review_a_candidate_through_a_junction_whose_final_spelling_is_outside_is_refused` | Refused |
| Game / virtual-disk content | `a_game_folder_inside_refuses_on_content`, `a_virtual_disk_inside_refuses_on_content`, `review_game_record_and_virtual_disk_files_refuse_on_content` | Refused (content or Steam-library reason) |
| Registered after the check | `recycle_keeps_a_folder_when_an_app_is_registered_after_the_check` | Fingerprint mismatch keeps it |
| Excluded file inside | `recycle_refuses_when_a_file_inside_is_excluded`; `review_recycle_refuses_when_the_root_itself_is_excluded` | Recycle refuses; check passes, as documented |
| Reserved install location | `review_reserved_install_location_is_unresolvable_and_refuses` | Unresolvable, refuses |

### Large trees

| Case | Test | Measured |
|---|---|---|
| 10,000 files, one folder | `review_large_flat_tree_of_10000_files_validates_and_removes` | Debug: validated 28.9 s, removed 31.1 s (60.0 s total). Release: validated 8.1 s, removed 3.9 s (12.0 s total). See "Problems found". |
| 200 nested folders | `review_deep_tree_of_200_nested_folders_removes` | Passes; the leaf path is over 260 characters |
| Cancelling a large tree | `review_cancelling_the_large_tree_walk_and_removal_removes_nothing_then_stops` | Cancelled walk removes nothing; cancelled removal stops part-way with the root intact |

### Ten further ideas of my own

1. Protected segments in upper case (`MICROSOFT\CRYPTO`) — `review_protected_segments_match_in_any_letter_case`.
2. `..` reaching a protected tree (`D:\Safe\..\Program Files\...`) — `review_dot_dot_can_reach_a_protected_tree`.
3. Exclusion `D:\*` covering a whole drive — `review_exclusion_star_matches_everything_under_the_drive`.
4. Exclusion lines separated by lone CR and CRLF — `review_exclusion_lines_with_crlf_and_lone_cr_both_apply`.
5. Truncated UTF-16 exclusion file (BOM plus one dangling byte) — `review_truncated_utf16_exclusion_file_retains_everything`.
6. Environment value with a trailing backslash — `review_exclusion_value_with_trailing_backslash_expands`.
7. Second append does not truncate; two rotations leave only one `.old` — `review_log_appends_twice_without_truncating_and_rotates_to_one_old`.
8. Tree containing a link reports unknown freed size (`None`, not zero) — `review_delete_of_a_tree_containing_a_link_reports_unknown_size`.
9. Junction child pointing into `C:\Windows` refuses the whole walk — `review_junction_child_into_protected_tree_refuses_the_whole_walk`.
10. Owner starting mid-removal stops the rest — `review_owner_starting_during_removal_stops_the_rest`.
11. Exactly 256 child folders (257 including the root) is the limit and is allowed — `review_exactly_256_child_folders_is_allowed`.
12. `libraryfolder.vdf` refuses as a Steam library, before the content check — `review_game_record_and_virtual_disk_files_refuse_on_content`.
13. Install location reachable only through its final spelling (junction owner) — `review_install_location_through_a_junction_still_owns_the_folder`.
14. Icon with `,0` suffix and surrounding quotes — `review_icon_with_an_index_suffix_and_quotes_still_owns_the_folder`.
15. Log parent that is a file, not a directory — `review_log_below_a_file_as_parent_loses_the_record_but_not_the_removal`.
16. Recycle of a single file blocked by a running or unknown owner — `review_recycle_of_a_file_blocks_on_running_or_unknown_owner`.
17. Reserved install location (`D:\Safe\NUL`) is unresolvable — `review_reserved_install_location_is_unresolvable_and_refuses`.

## Part 4: the one door

Every production place that can delete, move, recycle or
overwrite a file, or change the registry, found by grepping
`crates/` for `remove_file`, `remove_dir`, `rename`,
`File::create`, `fs::write`, `fs::copy`, `hard_link`,
`OpenOptions`, `write_all`, `set_permissions`,
`create_dir_all`, `RegCreate`, `RegSet`, `RegDelete`,
`KEY_WRITE`, `DeleteFile`, `RemoveDirectory`, `MoveFile`,
`MoveFileEx`, `SHFileOperation`, `RecycleItem`,
`FileDisposition`, `SetFileInformationByHandle`, `Command::new`
and `mklink`/`rmdir`, plus `scripts/`:

| Place | What it does | Why it is allowed |
|---|---|---|
| `platform/src/delete_entry.rs` + `platform/src/win32.rs::delete_open_handle` | `SetFileInformationByHandle` with `FileDispositionInfoEx` on an open handle, after comparing the handle's file ID with the caller's expected identity | Raw primitive. Only `safety::removal_impl` calls it, after protection, exclusion and identity rechecks. `clippy.toml` disallows it everywhere else. |
| `platform/src/recycle.rs` | `ITransferSource::RecycleItem` on an STA thread, snapshot rechecked immediately before the call, recycled path read back, source verified gone | Raw primitive. Only `safety::removal_impl::remove_recycle_inner` and `program_folder_recycle::recycle_program_folder_inner` call it. No `FO_DELETE` path exists. |
| `safety/src/op_log_write.rs::append_text` | `OpenOptions` with `create(true)` + `append(true)` and `write_all` of one record | The operation log only. Append-only: it can never truncate or overwrite an existing record. The path is safety-checked (`assert_safe_log_path`) before every attempt. This is the only `OpenOptions` in production. |
| `safety/src/op_log_write.rs::append_inner` | `std::fs::create_dir_all(parent)` for the log's parent | Creates (never deletes or overwrites) only the log's parent directory, after the first safety check and before the second. |
| `safety/src/op_log_write.rs::rotate_if_needed` | `std::fs::rename(path, path.old)` | The only production `rename`. Moves only UpkeepMe's own operation log, after safety-checking the destination; failure is ignored and the record is still written. |
| `platform/src/registry_apps.rs`, `platform/src/lib.rs::windows_dark_mode` | `RegOpenKeyExW` with `KEY_READ`, `RegQueryValueExW`, `RegEnumKeyExW`, `RegCloseKey` | Read-only. No `RegCreateKey`, `RegSetValue`, `RegDeleteKey` or `KEY_WRITE` anywhere in the workspace (grep). |
| `platform/src/final_path.rs`, `file_identity.rs`, `win32.rs::open*` | `CreateFileW` with `FILE_READ_ATTRIBUTES` only | Read identity and final path; never `DELETE`, write or disposition except `delete_open_handle`. |
| `safety/src/exclusions.rs`, `op_log_write.rs::read_log`, `removal_walk.rs`, `program_folder*.rs` | `std::fs::read`, `read_dir`, `symlink_metadata`, `metadata` | Read-only inspection. |
| `crates/{app,apps,care,helper,upkeepme-core}` | No matches at all | Empty stubs or demo code with no file, registry or process mutation. |
| `scripts/ci.ps1`, `scripts/ci.sh`, `scripts/gen-apps-json.py` | No destructive matches | Build/test scripts only. |

There is **no** `File::create`, `std::fs::write`, `fs::copy`,
`hard_link`, `set_permissions` or `Command::new` in production
code. Every one of those, and every `remove_*` / `rename`, in
the workspace is in a `*_tests.rs` file or a `test_support.rs`
module, operating only on a fresh temporary folder the test
created (junctions are made and removed with `mklink` /
`rmdir` inside such folders; `TempTree::drop` uses
`remove_dir_all` on its own root).

`#[allow(clippy::disallowed_methods)]` occurs 20 times:

- 15 `#[cfg(test)]` modules: 11 in `crates/safety/src/lib.rs`
  (check, exclusions, one_door, op_log, program_folder,
  real, removal_context, removal_log, removal, review,
  test_support) and 4 in `crates/platform/src/lib.rs`
  (delete_recycle, file_identity, final_path, test_support).
- `removal_impl.rs::remove_validated_tree_inner`,
  `::remove_recycle` and `::remove_recycle_inner` — the door
  functions that call the platform primitives.
- `program_folder_recycle.rs::recycle_program_folder_inner` —
  the one function that calls `platform::recycle` for the
  Program Files exception.
- `op_log_write.rs::rotate_if_needed` — the one production
  `std::fs::rename`.

No other allow exists. The text scan in `one_door_tests.rs`
was strengthened in this review to catch `rename(`, `fs::write`,
`File::create`, `OpenOptions`, `write_all`, `fs::copy`,
`hard_link`, `set_permissions`, `create_dir_all`,
`mklink`/`"rmdir"`, `RegSetValue`, `RegCreateKey`,
`RegDeleteKey` and `MoveFileEx`, with a file-specific
exemption only for `op_log_write.rs`'s documented log-writer
tokens. `clippy.toml` now also disallows `std::fs::write`,
`fs::copy`, `hard_link`, `File::create` and `set_permissions`.

## Problems found, what was fixed, and what could not be tested

### Fixed

1. **Reserved device names were accepted.** `D:\Safe\NUL`,
   `CON.txt`, `COM1`, `LPT9` passed `check_path` and the
   platform normalizer. Fixed by refusing reserved stems
   (with or without an extension) in
   `lexical::normalize_lexical`, `platform::paths::normalize`
   and program-folder install-location parsing. Test:
   `review_reserved_device_names_are_refused`.
2. **The owner was checked only once.** An app starting during
   a tree removal deleted the whole tree. Fixed by re-proving
   the owner before each entry and before the root in
   `remove_validated_tree_inner`. Test:
   `review_owner_starting_during_removal_stops_the_rest`.
3. **Rule 12's no-fallback behaviour was untestable.** A
   failed recycle call could not be forced deterministically,
   so a fallback to deletion would not have been caught
   (proved by mutation). `remove_recycle_inner` now takes the
   recycle call as a parameter; production passes
   `platform::recycle`, and a failing-stub test proves the
   file is kept. Test: `a_failed_recycle_call_keeps_the_item_and_never_deletes_it_instead`.
4. **The one-door scan had gaps.** It missed `rename(`,
   `fs::write`, `File::create`, `OpenOptions`, `fs::copy`,
   `hard_link`, `set_permissions`, `create_dir_all`,
   `mklink`/`rmdir`, registry writes and `MoveFileEx`. All are
   now caught, with a file-specific exemption only for the
   operation-log writer. `clippy.toml` gained five write-side
   disallowed methods.

### Not a bug, recorded honestly

- Dropping `POSIX_SEMANTICS` from the delete disposition did
  not break the non-empty-directory test: Windows refuses a
  non-empty directory disposition either way. The flag stays
  as defence in depth.
- Breaking one fail-closed guard (validate or
  `build_protected_forms`) alone did not break the
  missing-location test: the two guards mask each other.
  Both must be broken for the test to fail.

### Performance (not a safety failure)

`review_large_flat_tree_of_10000_files_validates_and_removes`
takes 60.0 s in debug (validate 28.9 s, remove 31.1 s) and
12.0 s in release (validate 8.1 s, remove 3.9 s) for 10,000
files in one folder. The walk and the removal both bind the
whole ancestor chain for every entry (rule 8), as Mole's
per-item snapshot does, so this is parity, not a regression.
PLAN section 7 puts safety above speed; no optimization that
would drop an ancestor binding was made. A cache with this
many files will take seconds in release. Revisit only with a
proof that the ancestor chain is still bound at removal time.

### Could not test, and why

- **A locked exclusion file.** `ExclusionState::load` uses
  `std::fs::read`. A probe test proved that a std-only held
  `File::open` shares read/write, so no std test can lock the
  file against a second read; a Win32 no-share handle would
  be needed, and `safety` has no `windows` dependency. The
  same `retain_all` branch is covered deterministically by a
  directory at the file path and by damaged bytes, and the
  production code treats any non-`NotFound` read error
  identically. The locked-file primitive itself *is* tested in
  `platform` (`delete_entry_fails_while_a_file_is_locked_exclusively`).
- **A real file added between the recycle walk and the shell
  call.** `remove_recycle_inner` re-validates immediately
  before `platform::recycle`, and the shell call rechecks the
  root snapshot, but no hook can add a file deterministically
  inside that window. The delete door has no such window for
  entries: every entry is rechecked immediately before its own
  disposition, and a gained file makes the parent disposition
  fail.
- **A junction swapped in inside `remove_item`'s recycle
  window**, for the same reason as above. The delete door
  covers it (`review_junction_child_swapped_for_a_real_folder_is_kept`).
- **Store packages for other users in the real inventory.**
  `platform::read_store_packages` reads the HKCU AppModel
  Repository `Packages` key, as Mole's fingerprint does. Whether
  an elevated helper would see a different user's packages is
  the open problem already recorded in `docs/PROGRESS.md`
  from step 2f; the program-folder permission must not be
  wired to the helper until it is solved. Tests use a fake
  inventory, so no test touches the real registry for this.
- **Paths on a network share.** Refused before any filesystem
  call (`NetworkPath`), so there is nothing to test on a real
  share; no network was used.

## Part 5: second outside review, fixed

**Correction to "Problems found" above.** The four fixes in
Part 4 were not the whole story. An outside review found
eleven further problems in the program-folder and registry
code; every one is fixed in the commits below, each with a
failing test written first. Phase 2 is still not declared
complete in this session: the user has not approved the
review.

### What this PC actually showed (read-only PowerShell, before any code)

- **Value names on five subkeys** of
  `HKCU:\Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Packages`
  (138 subkeys in total): each carried 7–8 value names —
  `CapabilityCount`, `DisplayName`, `OSMaxVersionTested`,
  `OSMinVersion`, `PackageID`, `PackageRootFolder`,
  `PackageSid` (plus `SupportedUsers` on most) — and **none
  carried `InstallLocation`**. Every one carried
  `PackageRootFolder`.
- **Uninstall entries, Registry32 view:**
  `SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall` =
  **107** subkeys, and
  `SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall`
  = **107**. In the default 64-bit view the same roots hold
  56 and 107 subkeys. So the `WOW6432Node` path, read
  through the 32-bit view, returns the same set Mole's plain
  path returns — the two names must not be combined with the
  32-bit flag (see fix 2).
- **Store packages:** across all 138 subkeys,
  `PackageRootFolder` was present 138 times and
  `InstallLocation` 0 times. `Get-AppxPackage` (current
  user) returned 138 packages; 130 of the registry
  `PackageRootFolder` values matched a `Get-AppxPackage`
  `InstallLocation`. The other 8 are registrations whose
  folder is not installed for the current user (for example
  Office virtual-folder registrations and PowerToys
  context-menu registrations), some with folders that do
  not exist. No harmless case was proved, so a package
  with no readable folder refuses and names the package
  (fix 3).

### Fixes, in commit order

1. `0fa84a9` — The 32-bit uninstall view opens the plain
   `Uninstall` path with `KEY_WOW64_32KEY`, as Mole's
   `Get-UninstallInventoryFingerprint` does, instead of
   pairing the flag with a `WOW6432Node` path.
   Test: `registry_apps_tests::both_views_open_the_plain_uninstall_path_with_only_their_flag`.
2. `ff754a0` — `uninstall_entry_state` opens through the
   same `uninstall_subpath` helper as enumeration, so a
   leftover check opens the key that was read.
   Test: `an_uninstall_key_opens_the_same_subpath_it_was_read_from`.
3. `2d38813` — `read_store_packages` reads
   `PackageRootFolder` (field renamed from `install_location`);
   a missing or blank folder refuses, naming the package.
   Test: `a_store_package_without_a_folder_refuses_and_names_the_package`.
4. `beca1a7` — `real_app_list_can_be_read_without_changing_anything`
   now checks that every uninstall root that exists returns
   exactly as many entries as it has subkeys (new
   `platform::uninstall_root_counts`, opened the same way as
   the entry list), and that every Store package has a
   folder.
5. `234c525` — `contains_path` was replaced by a search
   over the whole uninstall command: `%VAR%` expansion,
   `/` to `\`, the folder anywhere in the text, followed
   only by `\`, a quote, a space, a tab, a comma or the
   end (a longer segment such as `Acme Tools2` is a
   different folder; anything else refuses). Path tokens
   are also extracted respecting quotes and `=` splits, and
   their final spelling is resolved, so a short 8.3
   argument is caught. Tests:
   `acme_tools_folder_is_owned_by_unquoted_and_argument_commands`,
   `acme_tools_folder_is_owned_by_a_programfiles_variable`,
   `acme_tools_folder_is_owned_by_a_short_8_3_path_argument`.
6. `7e27a41` — `steamapps` added to `GAME_FOLDER_NAMES`
   (9 names, as Mole). Test:
   `a_vendor_folder_containing_steam_steamapps_refuses_on_content`.
7. `92e3aba` — `record_error` in
   `program_folder_recycle.rs` now always logs the
   permission's own path, for every error type. Test:
   `record_error_always_logs_the_permission_path_for_every_error_type`
   (22 error values, read back through `read_log`).
8. `4f38a7c` — After the folder walk, the recycle repeats
   the full ownership check, compares the fingerprint and
   re-proves identity, immediately before recycling.
   Test: `recycle_keeps_a_folder_when_an_app_is_registered_during_the_walk`
   (the fake inventory registers the app only on the
   after-walk read; before the fix the folder recycled).
9. `0128bb4` — The program-folder recycle takes a
   replaceable recycle call, as `remove_recycle_inner`
   does; production passes `platform::recycle`, and a
   failing stub proves the folder is kept and logged as
   `failed`. Test:
   `a_failed_recycle_call_keeps_the_program_folder_and_logs_failed`.
10. `6273768` — `read_log` decodes each line separately,
    so an invalid UTF-8 line counts as one damaged line
    without losing the rest of the file; an append to a
    log that does not end in a line break starts on a new
    line. Tests:
    `reader_counts_invalid_utf8_line_as_one_damaged_line_without_losing_the_rest`,
    `append_starts_new_record_on_new_line_when_log_does_not_end_in_line_break`
    (the old `reader_rejects_invalid_utf8_and_missing_file`
    now expects the damaged-line count; the missing-file
    error assertion is unchanged).
11. `5ad6c4b` — clippy `redundant_guards` lint in
    `contains_expanded_path`, found by the final CI run.

### Mole comparison for the program-folder files

Compared item by item against `ref/mole/bin/uninstall.ps1`
(`Test-MoleInstallFolder`, `Test-MoleInstallContentFree`,
`Get-MoleInstallOwners`, `Get-NormalizedFolderPath`):

| List / limit | Mole | Rust | Verdict |
|---|---|---|---|
| Container names | 8 | 8, identical | Match |
| Shared-folder names | 9 | 10: same 9 plus `ModifiableWindowsApps` | Stricter, documented |
| Not-an-app names | 17 | 17, identical | Match |
| Game-folder names | 9 | 8 before, 9 after fix 6, identical | Match after fix |
| Game-record names | 2 | 2, identical | Match |
| Virtual-disk extensions | 4 | 4, identical | Match |
| Content entry limit | 4,096 | 4,096 | Match |
| Content folder limit | 257 | 257 | Match |
| Content time limit | 2,000 ms | 2,000 ms | Match |
| Steam segment / library rule | `steamapps\common\<game>`; `steamapps` child or `libraryfolder.vdf` | Same | Match |
| `Get-NormalizedFolderPath` | Expand, quotes, `/`, no empty/`.`/`..` | Same, plus reserved-device-name refusal | Stricter |
| Install-folder roots | 10 env roots refused, plus below `SystemRoot` | Program Files only, strictly inside, in both spellings; SystemRoot refused by the shared path check at recycle | Stricter, different mechanism |
| Owner roots | 4 uninstall roots + `Get-AppxPackage` `InstallLocation` | 4 uninstall roots (fix 1) + AppModel `PackageRootFolder` (fix 3), which matches `Get-AppxPackage` folders for installed packages | Equivalent inventory, registry form |

### Mutation results, items 1–8

Each fix was broken on purpose after committing, the named
test was run (it failed), and the code was restored with
`git checkout -- <file>` (the test then passed again).

| Item | Break made | Test that failed |
|---|---|---|
| 1 Value names | Read `InstallLocation` instead of `PackageRootFolder` (the original code) | Real-PC evidence: `InstallLocation` present 0/138, `PackageRootFolder` 138/138; after fix 4 the real test asserts every package has a folder |
| 2 32-bit root | `uninstall_root_path(View32)` back to the `WOW6432Node` path | `both_views_open_the_plain_uninstall_path_with_only_their_flag` |
| 3 Store folder | Helper accepted a missing/blank folder as an empty string | `a_store_package_without_a_folder_refuses_and_names_the_package` |
| 4 Same key | `uninstall_subpath` dropped the leaf subkey | `an_uninstall_key_opens_the_same_subpath_it_was_read_from` |
| 5 Real list | `uninstall_root_counts` reported one extra subkey per root | `real_app_list_can_be_read_without_changing_anything` |
| 6 Commands | First-token-only extraction and start-only substring search (the old behaviour) | `acme_tools_folder_is_owned_by_unquoted_and_argument_commands`, `acme_tools_folder_is_owned_by_a_short_8_3_path_argument` |
| 7 Steam | `steamapps` removed from `GAME_FOLDER_NAMES` | `a_vendor_folder_containing_steam_steamapps_refuses_on_content` |
| 8 Log path | `record_error` logged an empty path again | `record_error_always_logs_the_permission_path_for_every_error_type` |

Items 9–11 were proved by their failing-first tests (the
folder recycled, the log record was lost, and the records
glued together, respectively) before the fix, not by
post-commit mutation.

### Verification

`scripts/ci.ps1` passes completely after the final lint
fix: `cargo fmt --check`, `cargo clippy --workspace
--all-targets -- -D warnings` (only the pre-existing
unused-dependency manifest warnings), and `cargo test
--workspace`: 62 app, 40 platform, 180 safety and 12
`upkeepme-core` tests, 0 failed. The app was not run with
real destructive operations; the real-machine tests are
read-only.

## Part 6: approval

The user has approved Phase 2 (Safety), including this
review, the second outside review and its fixes. Phase 3
(step 3a) starts from here. The one follow-up found in
step 3a — uninstall commands naming a protected folder
through short names, a deleted file or an unquoted spaced
folder — is fixed in the first step-3a commit, and the
read-only `real_every_registered_install_folder_is_readable`
test reports the five real install folders with no
resolved spelling (see `docs/PROGRESS.md`, Step 3a commit 1).
The elevated-helper open problem recorded in
`docs/PROGRESS.md` (step 2f) still stands: the
program-folder permission must not be wired to the helper
until the helper reads the invoking user's inventory.

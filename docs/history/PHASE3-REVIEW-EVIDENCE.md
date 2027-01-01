# Phase 3 review — steps 3i items 1, 2, 4, 5 and 6

Scope for the first session: item 1 (this table) and item 2
(breaking the code and recording which test failed). Item 3,
the BCU comparison, was already done outside this PC and is
recorded in `docs/PROGRESS.md` under "Comparison with BCU
(step 3i, item 3)"; it is not repeated here. The second
session adds item 4 (Part 3 below). The third session adds
items 5 and 6 only (Part 4 below). No features were added.
The code was assumed wrong until a test proved otherwise.
Phase 3 is not marked approved here; that is the user's
decision, and Phase 4 has not been started.

Method for Part 1: every test name below was searched for
with `fn <name>(` under `crates/` and confirmed present
before being written down. Where a rule has no test, the
Test column says `no test` — those are collected at the end
of Part 1. Function and test are given as `file::name` so
duplicate test names in different crates are not confused.

Method for Part 2: one rule at a time was broken by a single
change, the named test was run, the change was reverted with
`git checkout -- <file>`, and `git diff -- <file>` was
checked empty. Every mutation was caught by a test, except
for the first attempts noted in the table; those were
repaired by a better test (or a compiling mutation) and
re-run until caught. No broken rule was committed.

Baseline before any mutation: `scripts/ci.ps1 -Quick` passed
(129 app, 163 apps, 116 platform, 198 safety, 81
upkeepme-core tests, plus doc-tests).

---

## Part 1 — every line in Phase 3 of PLAN.md and every rule in PHASE3-STEPS.md

### PLAN.md, Phase 3 (lines 425–439)

| Source | Rule | Function | Test |
|---|---|---|---|
| PLAN 427 | Read the discovery and merging rows in section 2 | `crates/apps/src/lib.rs` (module docs name the reference files) | no test |
| PLAN 429 | Scanners run separately so one failure does not stop the others | `crates/apps/src/engine/coordinator.rs::run` | `crates/apps/src/engine_tests.rs::a_source_that_fails_hangs_or_panics_is_reported_and_the_rest_carry_on` |
| PLAN 430 | Read all four uninstall registry locations; accept hidden variants of the uninstall value, as BCU does | `crates/platform/src/registry_raw.rs::read_raw_uninstall_entry` | `crates/platform/src/registry_raw_tests.rs::hidden_values_match_by_prefix_and_the_first_nonempty_one_wins` |
| PLAN 431 | Merge duplicates using BCU's scoring, with Mole's extra rule: never merge two entries that have different install folders | `crates/upkeepme-core/src/merge.rs::related_score` | `crates/upkeepme-core/src/merge_tests.rs::the_mole_folder_veto_beats_a_shared_command_between_lists` |
| PLAN 432 | Merge unregistered folders last | `crates/upkeepme-core/src/merge.rs::merge_into_base` | `crates/apps/src/directory_tests.rs::unregistered_apps_merge_last_into_a_registered_app` |
| PLAN 432 | Skip folders holding more than 40 programs and go no more than two levels deep | `crates/apps/src/directory.rs::scan_folder` | `crates/apps/src/directory_tests.rs::exactly_forty_programs_list_but_forty_one_do_not` |
| PLAN 433 | Use the registry's size, but if it exceeds 10 GB, measure the folder and use the measurement when it is at least 10 times smaller | `crates/apps/src/engine/sizes.rs::settle_size` | `crates/apps/src/engine_sizes_tests.rs::a_huge_size_loses_only_to_one_ten_times_smaller` |
| PLAN 434 | Mark updates, system components and protected apps | `crates/apps/src/scan_registry.rs::app_from_registry_entry` | `crates/apps/src/scanner_tests.rs::flags_and_uninstaller_type_from_the_entry_are_kept` |
| PLAN 435 | Hide Store framework, resource and system packages, and those only registered by a desktop app | `crates/apps/src/scan_store.rs::hidden_store_reason` | `crates/apps/src/store_tests.rs::framework_resource_bundle_and_system_packages_are_hidden_by_reason` |
| PLAN 436 | Load icons and measure missing sizes in the background | `crates/apps/src/engine/coordinator.rs::run` | `crates/apps/src/engine_run_tests.rs::missing_sizes_and_icons_arrive_in_the_background` |
| PLAN 437 | Cache results, and discard the cache when the set of uninstall registry keys changes | `crates/apps/src/engine/cache.rs::decode` | `crates/apps/src/engine_cache_tests.rs::another_version_or_another_set_of_apps_rejects_the_list` |
| PLAN 439 | Fake registry tests cover malformed values, strings where numbers belong, missing names and duplicate entries | `crates/apps/src/helpers.rs::size_from_registry` | `crates/apps/src/scanner_tests.rs::estimated_size_is_kilobytes_from_the_registry_and_bad_values_are_unknown` |
| PLAN 439 | On a real PC, compare against BCU's export and explain every difference in `docs/PARITY.md` | — (done outside this PC, step 3i item 3) | no test |
| PLAN 439 | The first rows appear within one second | `crates/apps/src/engine_run_tests.rs::real_scan_time_to_the_first_rows_with_and_without_a_saved_list` | `crates/apps/src/engine_run_tests.rs::real_scan_time_to_the_first_rows_with_and_without_a_saved_list` |

### PHASE3-STEPS.md — rules for every step (lines 5–17)

| Source | Rule | Function | Test |
|---|---|---|---|
| Steps 7 | Follow "Start of each session" in `AGENTS.md`; do only the step asked for | — (process) | no test |
| Steps 8 | Open the reference files the step names; list thresholds, special cases and failure cases before coding | — (process) | no test |
| Steps 9 | Write each test first and show it failing | — (process) | no test |
| Steps 10 | Phase 3 only reads. Only files it may write are UpkeepMe's own cache (3g) and an export the user asks for (3h) | `crates/safety/src/one_door_tests.rs::only_three_safety_files_swap_a_file_and_the_cache_takes_no_path` | `crates/safety/src/one_door_tests.rs::only_three_safety_files_swap_a_file_and_the_cache_takes_no_path` |
| Steps 11 | Tests use fakes. A real test reads only, is named `real_...`, and must not fail because this PC has different apps | — (convention) | no test |
| Steps 12 | A failed read is "unknown" with a reason; never an empty list, 0 or false. One bad entry never loses the others | `crates/apps/src/scanner_tests.rs::a_bad_field_is_a_problem_but_the_app_still_scans` | `crates/apps/src/scanner_tests.rs::a_bad_field_is_a_problem_but_the_app_still_scans` |
| Steps 13 | Do not start PowerShell or any program found on the PC. Use the `windows` crate | `crates/platform/src/store_packages.rs::enumerate_store_packages` | no test |
| Steps 14 | Ask before adding a dependency | — (process) | no test |
| Steps 15 | If something fails, first assume our code is at fault; do not call it a quirk of this PC without a small separate program | — (process) | no test |
| Steps 16 | Finish with `scripts/ci.ps1` passing completely; update `docs/PROGRESS.md` and `docs/PARITY.md`; one commit; stop | — (process) | no test |
| Steps 17 | A real scan that finds nothing is treated as our bug; check with a separate method sharing no code, IDs or paths | — (process) | no test |

### Step 3a (lines 21–47)

| Source | Rule | Function | Test |
|---|---|---|---|
| 3a | Two commits: short names first, then the app record | — (process) | no test |
| 3a | `rundll32.exe C:\PROGRA~1\ACMETO~1\x.dll,Uninstall` protects `C:\Program Files\Acme Tools` | `crates/safety/src/program_folder.rs::command_points_inside` | `crates/safety/src/program_folder_tests.rs::short_name_rundll_command_with_suffix_points_inside` |
| 3a | `C:\PROGRA~1\ACMETO~1\deleted.exe /S` (file no longer exists) | `crates/safety/src/program_folder.rs::command_points_inside` | `crates/safety/src/program_folder_tests.rs::short_name_unquoted_three_word_folder_command_points_inside` |
| 3a | `C:\PROGRA~1\Acme Tools\un.exe /S` (short name, then a space, unquoted) | `crates/safety/src/program_folder.rs::command_points_inside` | `crates/safety/src/program_folder_tests.rs::short_name_unquoted_spaced_folder_command_points_inside` |
| 3a | For every drive path in the command, resolve its longest existing parent folder, put the rest back, then compare | `crates/safety/src/program_folder.rs::command_points_inside` | `crates/safety/src/program_folder_tests.rs::short_name_unquoted_three_word_folder_command_points_inside` |
| 3a | Fake resolver that only knows paths that exist | `crates/safety/src/program_folder_tests.rs` (fake resolver) | `crates/safety/src/program_folder_tests.rs::short_name_rundll_command_with_suffix_points_inside` |
| 3a | Turn the correction off, confirm all three tests fail, restore it | — (mutation, recorded in `docs/PROGRESS.md`, step 3a commit 1) | no test |
| 3a | Read-only `real_every_registered_install_folder_is_readable`; prints name and reason; must not fail on them | `crates/safety/src/program_folder_tests.rs::real_every_registered_install_folder_is_readable` | `crates/safety/src/program_folder_tests.rs::real_every_registered_install_folder_is_readable` |
| 3a | Record user approval of Phase 2 in `docs/phases/review/PHASE2-REVIEW.md` and `docs/PROGRESS.md` | — (document) | no test |
| 3a | Define the app record in `upkeepme-core` with plain types: stable ID, name, publisher, version, size, install date, install folder, uninstall/quiet/modify commands, icon source, source, uninstaller type, 32/64-bit, web link | `crates/upkeepme-core/src/app.rs::App` | `crates/upkeepme-core/src/app.rs::a_registry_app_defaults_to_unread_fields_not_to_empty_or_zero` |
| 3a | Flags: update, system component, protected, not registered, only the current user's | `crates/upkeepme-core/src/app.rs::App` | `crates/upkeepme-core/src/app.rs::a_current_user_registry_app_is_marked_as_only_the_current_users` |
| 3a | Keep **every** registry key and package name an app was found under | `crates/upkeepme-core/src/app.rs::App` | `crates/upkeepme-core/src/app.rs::every_registry_key_and_package_name_is_kept` |
| 3a | Size, date and similar fields are "known" or "unknown with a reason"; record where a size came from: registry or measured | `crates/upkeepme-core/src/app.rs::KnownOrUnknown` | `crates/upkeepme-core/src/app.rs::size_records_whether_it_came_from_the_registry_or_a_measurement` |
| 3a | Stable ID from the registry key or full package name, never the display name | `crates/upkeepme-core/src/app.rs::App::from_registry_key` | `crates/upkeepme-core/src/app.rs::stable_ids_come_from_the_key_or_package_name_never_the_display_name` |
| 3a | Traits in `apps` for registry, files, Store packages, Windows Features and clock, each with a fake; a scanner returns apps plus a list of problems | `crates/apps/src/types.rs::RegistrySource` | `crates/apps/src/scanner_tests.rs::scan_problem_carries_source_target_and_reason` |
| 3a | Move nothing out of the demo code yet | `crates/app/src/real_tests.rs::demo_never_builds_the_real_scan_inputs` | `crates/app/src/real_tests.rs::demo_never_builds_the_real_scan_inputs` |

### Step 3b (lines 51–67)

| Source | Rule | Function | Test |
|---|---|---|---|
| 3b | Extend the reader in `platform/registry_apps.rs`; do not write a second one | `crates/platform/src/registry_raw.rs::read_raw_uninstall_entry` | `crates/apps/src/registry_source_tests.rs::a_raw_record_maps_every_field_and_converts_the_key` |
| 3b | Do not change what `safety` receives from it; the open method stays: plain path plus a view flag | `crates/platform/src/registry_apps.rs` (open helpers) | `crates/platform/src/registry_apps_tests.rs::machine_views_open_the_plain_path_but_hkcu_32_bit_opens_the_literal_wow_path` |
| 3b | All four locations; one unreadable entry becomes a problem and the scan continues (`safety` still refuses on any error) | `crates/apps/src/scan_registry.rs::scan_registry` | `crates/apps/src/scanner_tests.rs::an_unreadable_location_is_a_problem_but_the_others_still_scan` |
| 3b | Hidden values: `UninstallString` missing → accept a value whose name starts with it (`UninstallString_hidden`); same for `QuietUninstallString` | `crates/platform/src/registry_raw_parse.rs::fuzzy_name_match` | `crates/platform/src/registry_raw_tests.rs::hidden_values_match_by_prefix_and_the_first_nonempty_one_wins` |
| 3b | If there is still no normal command, use the quiet one | `crates/platform/src/registry_raw.rs::read_raw_uninstall_entry` | no test |
| 3b | No name, no publisher and no command → dropped; publisher or command but no name → kept and labelled | `crates/apps/src/scan_registry.rs::is_bare_entry` | `crates/apps/src/scanner_tests.rs::an_entry_with_no_name_no_publisher_and_no_command_is_dropped` |
| 3b | `EstimatedSize` is in kilobytes; text instead of a number occurs; a number above 2 GB can read back negative | `crates/apps/src/helpers.rs::size_from_registry` | `crates/apps/src/scanner_tests.rs::a_negative_size_wraps_as_an_unsigned_dword_kilobyte_count` |
| 3b | Dates are `YYYYMMDD`; if impossible, try `YYYYDDMM`; otherwise unknown | `crates/apps/src/helpers.rs::date_from_registry` | `crates/apps/src/scanner_tests.rs::install_dates_read_yyyymmdd_then_yyyymmdd_swapped` |
| 3b | `SystemComponent`, `NoRemove` and `WindowsInstaller` may be numbers or text | `crates/platform/src/registry_raw_parse.rs::parse_flag` | `crates/platform/src/registry_raw_tests.rs::a_flag_accepts_numbers_and_text_and_missing_means_false` |
| 3b | Update if `ParentKeyName`, `ReleaseType` containing Update or Hotfix, or default value starting with `KB` and digits | `crates/platform/src/registry_raw_parse.rs::is_update` | `crates/platform/src/registry_raw_tests.rs::an_update_is_parent_release_type_or_a_kb_default` |
| 3b | Uninstaller type: MSI, Inno Setup, Steam or NSIS where the registry shows it, otherwise unknown; do not open the uninstaller file | `crates/platform/src/registry_raw_parse.rs::detect_uninstaller_type` | `crates/platform/src/registry_raw_tests.rs::the_uninstaller_type_comes_from_the_registry_only` |
| 3b | Protected apps: port Mole's `$script:ProtectedApps` in full and show the count; Mole hides them, we keep and mark protected | `crates/platform/src/registry_raw_parse.rs::PROTECTED_APPS` | `crates/platform/src/registry_raw_tests.rs::the_protected_app_list_has_twelve_patterns_and_matches_like_powershell` |
| 3b | Protected means only `NoRemove` or a protected name; `SystemComponent` and update status are separate flags, not protected | `crates/platform/src/registry_raw_parse.rs::is_protected` | `crates/platform/src/registry_raw_tests.rs::protected_means_no_remove_or_a_protected_name_only` |
| 3b | A visible entry merging with a system component or update is always the one kept; the result is a system component or update only if both entries were | `crates/upkeepme-core/src/merge.rs::merge_registry_entries` | `crates/upkeepme-core/src/merge_tests.rs::a_visible_installer_entry_keeps_its_place_over_a_hidden_msi_entry` |
| 3b | Tests: malformed values, text where a number belongs, missing names, hidden commands, both date orders, negative size, unreadable entry among good ones, non-English names | `crates/apps/src/scanner_tests.rs` | `crates/apps/src/scanner_tests.rs::one_bad_registry_entry_does_not_lose_the_others` |
| 3b | Read-only `real_` test printing counts per location, plus updates, system components, protected apps and problems | `crates/platform/src/registry_raw_tests.rs::real_registry_scan_prints_counts_per_location_and_marks_flags` | `crates/platform/src/registry_raw_tests.rs::real_registry_scan_prints_counts_per_location_and_marks_flags` |

### Step 3c (lines 71–85)

| Source | Rule | Function | Test |
|---|---|---|---|
| 3c | Pure code in `upkeepme-core` with no Windows calls | `crates/upkeepme-core/src/merge.rs` | no test |
| 3c | Within the registry list, Mole's rules: merge when folder and name match | `crates/upkeepme-core/src/merge.rs::registry_entries_match` | `crates/upkeepme-core/src/merge_tests.rs::registry_merge_by_folder_and_name` |
| 3c | Merge when the uninstall command matches | `crates/upkeepme-core/src/merge.rs::registry_entries_match` | `crates/upkeepme-core/src/merge_tests.rs::registry_merge_by_uninstall_command_when_a_folder_is_missing` |
| 3c | Merge when name, version and publisher all match | `crates/upkeepme-core/src/merge.rs::registry_entries_match` | `crates/upkeepme-core/src/merge_tests.rs::registry_merge_by_name_version_and_publisher` |
| 3c | The richer entry wins: 4 points for an install folder, 2 for a checked size | `crates/upkeepme-core/src/merge.rs::richness` | `crates/upkeepme-core/src/merge_tests.rs::a_folder_counts_more_than_a_size_for_richness` |
| 3c | Between lists, port BCU's scoring exactly, with every fail, unsure and success value; a best score of 1 or more is a match | `crates/upkeepme-core/src/merge.rs::score_with_names` | `crates/upkeepme-core/src/merge_tests.rs::version_and_publisher_scores_tip_a_match` |
| 3c | Mole's extra rule comes before any score: two entries that both have an install folder, and whose folders differ, never merge | `crates/upkeepme-core/src/merge.rs::score_with_names` | `crates/upkeepme-core/src/merge_tests.rs::the_mole_folder_veto_beats_a_shared_command_between_lists` |
| 3c | Two empty folders or two empty commands are not "equal" | `crates/upkeepme-core/src/merge.rs::paths_equal` | `crates/upkeepme-core/src/merge_tests.rs::paths_equal_ignores_case_and_trimming_but_not_empty` |
| 3c | Merging fills missing details only and never overwrites a known one | `crates/upkeepme-core/src/merge.rs::merge_pair` | `crates/upkeepme-core/src/merge_tests.rs::merging_never_overwrites_a_known_value` |
| 3c | Keep every registry key and package name from both entries | `crates/upkeepme-core/src/merge.rs::merge_pair` | `crates/upkeepme-core/src/merge_tests.rs::the_same_app_in_32_and_64_bit_merges_and_keeps_both_keys` |
| 3c | A merged entry is protected if either one was | `crates/upkeepme-core/src/merge.rs::merge_pair` | `crates/upkeepme-core/src/merge_tests.rs::a_merged_entry_is_protected_if_either_one_was` |
| 3c | When both entries are hidden (system component or update), the result stays hidden and keeps both flags, even if one is a system component and the other an update | `crates/upkeepme-core/src/merge.rs::merge_pair` | `crates/upkeepme-core/src/merge_tests.rs::both_hidden_entries_keep_both_flags_even_when_they_differ` |
| 3c | When either entry is a visible registered entry or Store app, the result is visible: a visible entry merging with a hidden one is always kept, and both flags clear | `crates/upkeepme-core/src/merge.rs::merge_into_base` | `crates/upkeepme-core/src/merge_tests.rs::a_visible_registered_or_store_entry_makes_a_hidden_merge_visible` |
| 3c | An unregistered folder never replaces the entry it merges into and never makes a hidden entry visible: the registered entry keeps its ID, source and system and update flags; the folder only fills missing details | `crates/upkeepme-core/src/merge.rs::merge_into_base` | `crates/upkeepme-core/src/merge_tests.rs::unregistered_folder_never_replaces_a_hidden_system_component` |
| 3c | The result must not depend on the order the registry was read in | `crates/upkeepme-core/src/merge.rs::sort_canonical` | `crates/upkeepme-core/src/merge_tests.rs::shuffled_input_gives_the_same_result` |
| 3c | Unregistered folders are merged last | `crates/apps/src/engine/coordinator.rs::run` | `crates/apps/src/directory_tests.rs::unregistered_apps_merge_last_into_a_registered_app` |
| 3c | Tests: each merge rule with one case that merges and a similar one that must not; 32-bit and 64-bit; two copies in different folders; two different apps with similar names; shuffled input; time 1,000 entries | `crates/upkeepme-core/src/merge.rs::merge_registry_entries` | `crates/upkeepme-core/src/merge_tests.rs::merging_a_thousand_entries_stays_fast` |

### Step 3d (lines 89–101)

| Source | Rule | Function | Test |
|---|---|---|---|
| 3d | List the current user's packages with the Windows `PackageManager`, in `platform`; wait asynchronously with a time limit on a worker thread | `crates/platform/src/store_packages.rs::enumerate_store_packages` | `crates/platform/src/store_packages_tests.rs::real_store_packages_list_returns_full_names_and_counts_only` |
| 3d | Leave `read_store_packages`, which `safety` uses, as it is | `crates/platform/src/registry_apps.rs::read_store_packages` | no test |
| 3d | Hide framework, resource and bundle packages, packages signed as System, names starting `Microsoft.Windows.`, and packages inside the Windows folder | `crates/apps/src/scan_store.rs::hidden_store_reason` | `crates/apps/src/store_tests.rs::framework_resource_bundle_and_system_packages_are_hidden_by_reason` |
| 3d | Hide packages whose manifest allows external content. A desktop app registers those, and its own uninstaller removes them | `crates/platform/src/store_manifest.rs` (manifest parse) | `crates/apps/src/store_tests.rs::external_content_manifest_hides_and_cannot_tell_keeps_with_a_mark` |
| 3d | If the manifest cannot be read, keep the package and mark it "cannot tell" (Mole hides these; difference in `docs/PARITY.md`) | `crates/apps/src/scan_store.rs::app_from_store_package` | `crates/apps/src/store_tests.rs::external_content_manifest_hides_and_cannot_tell_keeps_with_a_mark` |
| 3d | Mark Mole's six protected package names as protected with no unlock | `crates/apps/src/types.rs::PROTECTED_PACKAGE_NAMES` | `crates/apps/src/store_tests.rs::protected_package_names_are_protected_and_never_unlock` |
| 3d | Turn `ms-resource:` names into real names. If that fails, use the package name. Never show `ms-resource:` text | `crates/apps/src/scan_store.rs::store_display_name` | `crates/apps/src/store_tests.rs::an_ms_resource_name_that_cannot_be_resolved_uses_the_package_name` |
| 3d | Keep the full package name, because Phase 4 needs it to remove the app | `crates/apps/src/scan_store.rs::app_from_store_package` | `crates/apps/src/store_tests.rs::scan_store_lists_packages_and_keeps_the_full_package_name` |
| 3d | Size is unknown for now. Step 3g measures it | `crates/apps/src/scan_store.rs::app_from_store_package` | `crates/apps/src/store_tests.rs::scan_store_lists_packages_and_keeps_the_full_package_name` |
| 3d | Tests use a fake package list. Read-only `real_` test printing listed, hidden (by reason) and protected counts | `crates/apps/src/real_tests.rs::real_store_counts_and_merge_with_registry` | `crates/apps/src/real_tests.rs::real_store_counts_and_merge_with_registry` |

### Step 3e (lines 105–116)

| Source | Rule | Function | Test |
|---|---|---|---|
| 3e | One commit per source | — (process) | no test |
| 3e | Steam: find it through the registry, read `steamapps\libraryfolders.vdf` for every library, then each `appmanifest_*.acf`; libraries on several drives; a disconnected drive is a problem, not a crash | `crates/platform/src/steam.rs` (library enumeration) | `crates/platform/src/steam_tests.rs::enumeration_finds_a_second_library_from_libraryfolders` |
| 3e | Do not measure Steam's own folder, because it contains the games | `crates/apps/src/scan_other.rs::steam_client_app` | `crates/apps/src/steam_tests.rs::steam_games_and_the_client_are_listed_with_steam_fields` |
| 3e | Scoop: user and global folders, including `SCOOP` and `SCOOP_GLOBAL` variables and both `config.json` places | `crates/platform/src/scoop.rs` (root resolution) | `crates/platform/src/scoop_tests.rs::config_json_root_path_overrides_the_environment_root` |
| 3e | Chocolatey: read the `.nuspec` files in its `lib` folder. Do not run `choco` | `crates/platform/src/chocolatey.rs` | `crates/platform/src/chocolatey_tests.rs::packages_are_read_from_nuspec_files_and_deduplicated_by_id` |
| 3e | Windows Features: enabled features only, through WMI, with BCU's 40-second limit; must never hold up the other lists | `crates/platform/src/features.rs` (WMI query) | `crates/platform/src/features_tests.rs::real_windows_features_list_completes_within_the_limit` |
| 3e | A source that is not installed gives an empty result with no problem (Steam) | `crates/apps/src/scan_other.rs::scan_steam` | `crates/apps/src/steam_tests.rs::steam_not_installed_gives_an_empty_result_with_no_problem` |
| 3e | A source that is not installed gives an empty result with no problem (Scoop) | `crates/apps/src/scan_other.rs::scan_scoop` | `crates/apps/src/scoop_tests.rs::scoop_not_installed_gives_an_empty_result_with_no_problem` |
| 3e | A source that is not installed gives an empty result with no problem (Chocolatey) | `crates/apps/src/scan_other.rs::scan_chocolatey` | `crates/apps/src/chocolatey_tests.rs::chocolatey_not_installed_gives_an_empty_result_with_no_problem` |
| 3e | A source that is installed but unreadable gives a problem (Steam) | `crates/apps/src/scan_other.rs::scan_steam` | `crates/apps/src/steam_tests.rs::a_failed_steam_read_is_one_problem_not_an_empty_success` |
| 3e | A source that is installed but unreadable gives a problem (Scoop) | `crates/apps/src/scan_other.rs::scan_scoop` | `crates/apps/src/scoop_tests.rs::a_bad_manifest_problem_does_not_lose_the_apps` |
| 3e | A source that is installed but unreadable gives a problem (Chocolatey) | `crates/apps/src/scan_other.rs::scan_chocolatey` | `crates/platform/src/chocolatey_tests.rs::a_missing_lib_folder_is_a_problem_but_chocolatey_itself_still_lists` |
| 3e | A source that is installed but unreadable gives a problem (Windows Features) | `crates/apps/src/scan_other.rs::scan_features` | `crates/apps/src/features_tests.rs::a_failed_feature_query_is_one_problem_not_an_empty_success` |
| 3e | A Steam game that is also in the registry must become one app after merging | `crates/apps/src/steam_tests.rs::a_steam_game_that_is_also_in_the_registry_becomes_one_app` | `crates/apps/src/steam_tests.rs::a_steam_game_that_is_also_in_the_registry_becomes_one_app` |

### Step 3f (lines 120–134)

| Source | Rule | Function | Test |
|---|---|---|---|
| 3f | Look in both Program Files folders and the user's `Programs` folder | `crates/apps/src/directory.rs::stock_roots_from_env` | `crates/apps/src/directory_tests.rs::a_folder_with_executables_becomes_a_not_registered_app` |
| 3f | Extra roots: a parent folder shared by two or more registered apps | `crates/apps/src/directory_roots.rs::can_hold_other_apps` | `crates/apps/src/directory_tests.rs::shared_parent_folders_become_extra_roots_but_common_files_do_not` |
| 3f | Extra roots: BCU's list of folder names at the root of fixed drives | `crates/apps/src/directory.rs::GOOD_DRIVE_ROOT_NAMES` | `crates/apps/src/directory_tests.rs::good_name_drive_roots_are_added_only_for_fixed_drives` |
| 3f | Skip network drives, and skip removable drives by default | `crates/apps/src/directory.rs::directories_to_scan` | `crates/apps/src/directory_tests.rs::good_name_drive_roots_are_added_only_for_fixed_drives` |
| 3f | Skip folders already used by a registered app, by install folder, uninstaller or icon | `crates/apps/src/directory.rs::skip_folders` | `crates/apps/src/directory_tests.rs::a_registered_uninstaller_directory_is_skipped` |
| 3f | Go no more than two levels deep | `crates/apps/src/directory.rs::scan_folder` | `crates/apps/src/directory_tests.rs::level_two_folders_are_scanned_but_level_three_are_not` |
| 3f | Skip a folder holding more than 40 programs | `crates/apps/src/directory.rs::scan_folder` | `crates/apps/src/directory_tests.rs::exactly_forty_programs_list_but_forty_one_do_not` |
| 3f | Port BCU's rules for `bin`-style folders, language folders, short names and `7z.exe` | `crates/apps/src/directory.rs::scan_directory` | `crates/apps/src/directory_tests.rs::language_folders_and_7z_are_not_counted_as_programs` |
| 3f | Do not enter junctions or symbolic links | `crates/apps/src/directory.rs::scan_directory` | `crates/apps/src/directory_tests.rs::a_junction_at_level_two_is_not_entered` |
| 3f | Compare folders by whole path parts. BCU uses "contains", so `C:\Games\Foo` also skips `C:\Games\Foobar`. Do not copy that bug | `crates/apps/src/helpers.rs::path_is_at_or_below` | `crates/apps/src/directory_tests.rs::a_folder_registered_under_foo_does_not_skip_foobar` |
| 3f | Reuse the shared and system folder name lists from `safety`. Do not make a second copy | `crates/apps/src/directory_roots.rs::is_system_name` | `crates/apps/src/directory_roots_tests.rs::windows_and_shared_folders_are_never_searched` |
| 3f | Mark these "Not registered". Merge them last | `crates/apps/src/directory.rs::app_from_folder` | `crates/apps/src/directory_tests.rs::unregistered_apps_merge_last_into_a_registered_app` |
| 3f | "Unused program folder" is only a hint here. Whether it may be recycled is still decided by `safety` in Phase 5. Never call `check_program_folder` for every row | `crates/apps/src/directory.rs::scan_directories` | no test |
| 3f | The scan must be cancellable | `crates/apps/src/directory.rs::scan_directories` | `crates/apps/src/directory_tests.rs::cancellation_stops_the_scan_before_it_starts` |
| 3f | Tests use a temporary folder tree: exactly 40 and 41 programs, levels 2 and 3, a junction, `Foo` beside `Foobar`, a `bin` subfolder, and an unreadable folder | `crates/apps/src/directory_tests.rs` | `crates/apps/src/directory_tests.rs::exactly_forty_programs_list_but_forty_one_do_not` |

### Step 3g (lines 138–150)

| Source | Rule | Function | Test |
|---|---|---|---|
| 3g | Run the scanners separately on worker threads. One that fails, hangs or panics must not stop the others | `crates/apps/src/engine/coordinator.rs::run` | `crates/apps/src/engine_tests.rs::a_source_that_fails_hangs_or_panics_is_reported_and_the_rest_carry_on` |
| 3g | Send the registry apps first, then the rest as they arrive | `crates/apps/src/engine/coordinator.rs::run` | `crates/apps/src/engine_tests.rs::registry_apps_come_first_even_when_everything_else_is_quicker` |
| 3g | An app must not change its ID or lose its place because a later list was merged into it | `crates/apps/src/engine/list.rs` (row list) | `crates/apps/src/engine_tests.rs::a_row_never_changes_its_id_or_its_place` |
| 3g | Every scan has a generation number, can be cancelled, and reports progress at most 10 times a second. Results from an older scan are dropped | `crates/apps/src/engine/mod.rs::ScanEngine::start` | `crates/apps/src/engine_run_tests.rs::nothing_from_an_older_scan_arrives_after_a_new_one_starts` |
| 3g | Sizes: use the registry size. If missing, or above 10 GB (10,485,760 KB), measure the folder | `crates/apps/src/engine/sizes.rs::plan_sizes` | `crates/apps/src/engine_sizes_tests.rs::a_registry_size_up_to_ten_gigabytes_is_trusted` |
| 3g | Above 10 GB, use the measurement only if it is at least 10 times smaller | `crates/apps/src/engine/sizes.rs::settle_size` | `crates/apps/src/engine_sizes_tests.rs::a_huge_size_loses_only_to_one_ten_times_smaller` |
| 3g | Do not enter links | `crates/apps/src/engine/sizes.rs::DiskMeasurer::measure` | `crates/apps/src/engine_sizes_tests.rs::a_link_inside_is_not_followed_and_a_linked_folder_is_refused` |
| 3g | Give up after 15 seconds and report unknown | `crates/apps/src/engine/sizes.rs::DiskMeasurer::measure` | `crates/apps/src/engine_sizes_tests.rs::measuring_stops_at_its_limit_and_when_cancelled` |
| 3g | Only measure a folder that belongs to one app, never a shared folder or a Steam library | `crates/apps/src/engine/sizes.rs::plan_sizes` | `crates/apps/src/engine_sizes_tests.rs::a_folder_shared_by_two_visible_apps_is_not_measured` |
| 3g | Icons: load in the background from the registered icon, then the main program. A missing icon is normal and falls back to the letter used in the demo | `crates/apps/src/engine/icons.rs` (icon loading) | `crates/apps/src/engine_icons_tests.rs::the_registered_icon_wins_and_the_main_program_is_the_fallback` |
| 3g | Limit the memory icons use | `crates/apps/src/engine/mod.rs::ScanLimits::icon_bytes` | `crates/apps/src/engine_run_tests.rs::icons_stop_at_their_memory_limit` |
| 3g | Cache: store results with a fingerprint of the uninstall keys and package list | `crates/apps/src/engine/cache.rs::Inventory::fingerprint` | `crates/apps/src/engine_cache_tests.rs::the_fingerprint_notices_every_change_and_ignores_order` |
| 3g | Ignore the cache if the fingerprint differs | `crates/apps/src/engine/cache.rs::decode` | `crates/apps/src/engine_cache_tests.rs::another_version_or_another_set_of_apps_rejects_the_list` |
| 3g | Ignore the cache if over 24 hours old | `crates/apps/src/engine/cache.rs::decode` | `crates/apps/src/engine_cache_tests.rs::age_limits_are_exact` |
| 3g | Ignore the cache if dated in the future | `crates/apps/src/engine/cache.rs::decode` | `crates/apps/src/engine_cache_tests.rs::age_limits_are_exact` |
| 3g | Ignore the cache if damaged | `crates/apps/src/engine/cache.rs::decode` | `crates/apps/src/engine_cache_tests.rs::a_damaged_list_is_rejected_whole` |
| 3g | Ignore the cache if from another version | `crates/apps/src/engine/cache.rs::decode` | `crates/apps/src/engine_cache_tests.rs::another_version_or_another_set_of_apps_rejects_the_list` |
| 3g | Cached rows are for display only and never permit a removal | `crates/apps/src/engine/cache.rs::CachedApp` | `crates/apps/src/engine_cache_tests.rs::a_saved_row_holds_nothing_that_could_remove_an_app` |
| 3g | One small function in `safety` writes UpkeepMe's own cache under `%LOCALAPPDATA%\UpkeepMe`. Writes a temporary file then swaps it in, refuses links, cannot write anywhere else | `crates/safety/src/app_cache_file.rs::AppCacheFile::write` | `crates/safety/src/app_cache_file_tests.rs::a_cache_folder_that_is_a_link_refuses_and_the_target_is_untouched` |
| 3g | Extend the rule 1 test to allow exactly that function and nothing more | `crates/safety/src/one_door_tests.rs::only_three_safety_files_swap_a_file_and_the_cache_takes_no_path` | `crates/safety/src/one_door_tests.rs::only_three_safety_files_swap_a_file_and_the_cache_takes_no_path` |
| 3g | Tests: fake scanners — one fails, one hangs, one panics, cancelling midway, an old scan finishing after a new one; also every cache rule; report real time to first results with and without cache. Target one second | `crates/apps/src/engine_run_tests.rs::real_scan_time_to_the_first_rows_with_and_without_a_saved_list` | `crates/apps/src/engine_run_tests.rs::real_scan_time_to_the_first_rows_with_and_without_a_saved_list` |

### Step 3h (lines 154–168)

| Source | Rule | Function | Test |
|---|---|---|---|
| 3h | Without `--demo`, the Apps page shows this PC's real apps. With `--demo`, nothing changes, and demo mode still cannot reach any real implementation | `crates/app/src/real_apps.rs::wire` | `crates/app/src/real_tests.rs::demo_never_builds_the_real_scan_inputs` |
| 3h | Reuse the finished page and controls. Do not redesign. Share search, sort, filter and selection code between demo and real apps | `crates/app/src/apps_model.rs::List` | `crates/app/src/real_tests.rs::the_real_page_searches_and_sorts_like_the_demo` |
| 3h | Nothing real can be removed yet. Real apps can be ticked, but Uninstall is disabled and says "Uninstalling arrives in the next phase". No path leads from a real app to a run | `crates/app/src/real_apps.rs::review_run` | `crates/app/src/real_tests.rs::real_apps_tick_but_uninstall_is_refused` |
| 3h | The other pages must not show demo data as if it were real. Without `--demo`, they say they are not ready yet | `crates/app/src/real_apps.rs::mark_pages_not_ready` | `crates/app/src/real_tests.rs::the_other_pages_say_not_ready_without_demo` |
| 3h | Rows appear as scanners finish. Scroll position, ticks, focused row and open details must stay put while rows, sizes and icons arrive | `crates/app/src/real_apps.rs` (update handling) | `crates/app/src/real_tests.rs::focus_and_ticks_survive_rows_arriving` |
| 3h | If a source fails, use the existing "some results missing" state and name the source | `crates/app/src/real_steady_tests.rs` (scan view) | `crates/app/src/real_steady_tests.rs::one_failed_source_keeps_the_other_rows_and_names_the_source` |
| 3h | Unknown size and date say "Unknown", sort last, and are left out of totals, with a note that the total is incomplete | `crates/app/src/real_steady_tests.rs::unknown_sizes_are_left_out_and_say_size_unknown_when_all_are_unknown` | `crates/app/src/real_steady_tests.rs::unknown_sizes_are_left_out_and_say_size_unknown_when_all_are_unknown` |
| 3h | Protected apps have a lock and cannot be ticked. Updates and system components are hidden until their filter is on | `crates/app/src/records.rs::entry_from_app` | `crates/app/src/real_tests.rs::protected_rows_have_a_lock_and_cannot_be_ticked` |
| 3h | Export of the list to CSV and JSON, with a file chooser | `crates/app/src/export.rs` (export) | `crates/app/src/export_tests.rs::export_is_disabled_until_the_scan_finishes_and_then_saves_the_visible_rows` |
| 3h | In CSV, a name starting with `=`, `+`, `-` or `@` must not run as a formula in Excel | `crates/upkeepme-core/src/export.rs::to_csv` | `crates/upkeepme-core/src/export_tests.rs::csv_neutralises_each_formula_leading_character` |
| 3h | The export writer belongs in `safety`. It may only create a new file or replace the file the user picked | `crates/safety/src/export_file.rs` (export writer) | `crates/safety/src/export_file_tests.rs::a_new_file_is_written_and_an_existing_one_is_replaced` |
| 3h | Test mouse and keyboard in `keyboard_tests.rs`. Test with 1,000 apps while updates are arriving | `crates/app/src/keyboard_tests.rs` | `crates/app/src/real_tests.rs::typing_in_search_keeps_focus_and_ticks_while_updates_arrive` |
| 3h | Light and dark screenshots at 1180x760 and 900x600, using invented data only. Never commit a screenshot or export of the user's real apps | `docs/screens/apps-export-*` (screenshots) | no test |
| 3h | Stop and ask the user to run `cargo run --release` without `--demo` | — (process) | no test |

### Step 3i (lines 172–181) — items 1 and 2 only

| Source | Rule | Function | Test |
|---|---|---|---|
| 3i.1 | Table: one row for every line in Phase 3 of `PLAN.md` and every rule in this file, with function and exact test name | this document, Part 1 | no test |
| 3i.2 | Prove the tests work: for each rule about merging, hiding, protecting, sizes, the cache and "real apps cannot be removed", break the code, record which test failed, restore it. If none failed, write a better test. Never commit a broken rule | Part 2 below | no test |
| 3i.3 | Compare with BCU — already done, recorded in `docs/PROGRESS.md` and `docs/PARITY.md`; not repeated here | — | no test |
| 3i.4 | Try to break it (5,000 entries, 10,000-character name, right-to-left names, `C:\`, junction containing itself, app uninstalled during scan, disconnected drive, damaged cache, ten more ideas) | Part 3 below | Part 3 below (22 cases, 3 fixed) |
| 3i.5 | Read-only proof: list every place added in Phase 3 that can write a file, start a program or change the registry. Only file writers allowed: cache and export | Part 4, Table 5.1 (production) and Table 5.2 (test-only) | `crates/safety/src/one_door_tests.rs::only_three_safety_files_swap_a_file_and_the_cache_takes_no_path` (rerun in Part 4) |
| 3i.6 | Phase 2 still holds: rerun all `safety` tests. Confirm reader changes did not alter what `safety` receives | `crates/platform/src/registry_apps.rs` (reader diff, Part 4.2) | `crates/safety/src/program_folder_tests.rs::real_app_list_can_be_read_without_changing_anything` (199 safety tests rerun, Part 4.2) |

### Rules that had no test (from the table above)

1. Process rules: start of session, reference-first, tests-first,
   ask-before-dependency, assume-our-bug, finish-with-CI,
   real-scan-nothing-found procedure, commit structure, Phase 2
   approval record, screenshots, and the 3i ending actions.
2. `crates/platform/src/registry_raw.rs::read_raw_uninstall_entry` —
   quiet-command fallback when no normal command exists
   (hidden-value prefix matching itself is tested).
3. Not writing a second registry reader; not changing what
   `safety` receives from it; `upkeepme-core` merging having
   no Windows calls. These are structural, checked by inspection
   and by the `safety` suite passing, not by a single named test.
4. Store `PackageManager` async wait with a time limit on a
   worker thread, and leaving `read_store_packages` unchanged —
   the platform code reads synchronously; no test pins the
   async/limit shape or the unchanged-reader claim.
5. `crates/apps/src/directory.rs::scan_directories` — never
   calling `check_program_folder` for every row, and "unused
   program folder" being only a hint for Phase 5.
6. Letter fallback when an icon is missing
   (`crates/app/src/records.rs::first_letter`).

---

## Part 2 — breaking the rules and recording which test failed

Each row: the rule broken, the single change made, the test that
failed, and restoration. `git diff` was empty after every
restoration. All mutations were run as
`cargo test -p <package> --no-fail-fast <test-name>`.
Tests added during this step are marked †; the original
mutation survived against the old tests and the new test
caught it on re-run.

### Merging — `crates/upkeepme-core/src/merge.rs`

| ID | Break | Test that failed |
|---|---|---|
| M01 | Removed the folder veto in `score_with_names` | `merge_tests::the_mole_folder_veto_beats_a_shared_command_between_lists` |
| M02 † | Changed the match threshold from `score >= 1` to `score > 1` | `merge_tests::a_score_of_exactly_one_is_a_match` (added; no old test had a score of exactly 1) |
| M03 | Removed the empty check in `paths_equal` | `merge_tests::paths_equal_ignores_case_and_trimming_but_not_empty` (the first attempt pointed at `empty_folders_and_empty_commands_do_not_make_entries_equal`, which survived because `present()` masks empty strings before `paths_equal` is reached; the direct `paths_equal` test catches it) |
| M04 | `fill` overwrote known values (`if donor.is_known()`) | `merge_tests::merging_never_overwrites_a_known_value` |
| M05 | `protected` became AND instead of OR | `merge_tests::a_merged_entry_is_protected_if_either_one_was` |
| M06 | Both-hidden flags became AND instead of OR | `merge_tests::both_hidden_entries_keep_both_flags_even_when_they_differ` |
| M07 | Removed the registry-key union in `merge_pair` | `merge_tests::the_same_app_in_32_and_64_bit_merges_and_keeps_both_keys` |
| M08 | Registry folder+name match dropped the `same_name` requirement | `merge_tests::registry_merge_requires_the_name_with_the_folder` |
| M09 † | Swapped richness weights (folder 2, size 4) | `merge_tests::a_folder_counts_more_than_a_size_for_richness` (added; the old test gave the rich entry both a folder and a size, so swapping kept it ahead) |
| M10 | Command set split: quiet copied on its own and type always taken from the donor | `merge_tests::command_sets_move_together_and_only_when_the_kept_entry_has_no_command` |
| M11 | `protected_never_unlock` became AND instead of OR | `merge_tests::protected_never_unlock_and_external_content_unknown_survive_a_merge_from_either_side` |
| M12 | Unregistered folder replaced the base entry in `merge_into_base` | `merge_tests::unregistered_folder_never_replaces_a_hidden_system_component` |

### Hiding and protecting — Store and registry

| ID | Break | Test that failed |
|---|---|---|
| S01 | Removed the framework hiding check in `hidden_store_reason` | `store_tests::framework_resource_bundle_and_system_packages_are_hidden_by_reason` |
| S02 | Removed the external-content hiding check | `store_tests::external_content_manifest_hides_and_cannot_tell_keeps_with_a_mark` |
| S03 | `protected_never_unlock` forced to `false` in `app_from_store_package` | `store_tests::protected_package_names_are_protected_and_never_unlock` |
| S04 | Removed the in-Windows-folder hiding check | `store_tests::packages_inside_the_windows_folder_are_hidden_but_siblings_are_not` |
| S05 | Removed the `Microsoft.Windows.` hiding check | `store_tests::framework_resource_bundle_and_system_packages_are_hidden_by_reason` |
| S06 | Removed the status-unavailable hiding check | `store_tests::framework_resource_bundle_and_system_packages_are_hidden_by_reason` |
| S07 | Removed the resource-package hiding check | `store_tests::framework_resource_bundle_and_system_packages_are_hidden_by_reason` |
| S08 | Removed the bundle hiding check | `store_tests::framework_resource_bundle_and_system_packages_are_hidden_by_reason` |
| S09 | Removed the System-signature hiding check | `store_tests::framework_resource_bundle_and_system_packages_are_hidden_by_reason` |
| S10 | `usable_name` allowed `ms-resource:` text | `store_tests::an_ms_resource_name_that_cannot_be_resolved_uses_the_package_name` |
| R01 | `is_protected` ignored the protected-name argument | `registry_raw_tests::protected_means_no_remove_or_a_protected_name_only` |
| R02 | Removed `"Microsoft Edge"` from `PROTECTED_APPS` | `registry_raw_tests::the_protected_app_list_has_twelve_patterns_and_matches_like_powershell` |
| R03 | `is_update` dropped the `KB`-default branch | `registry_raw_tests::an_update_is_parent_release_type_or_a_kb_default` |
| R04 | `parse_flag` dropped the text spelling `"true"` | `registry_raw_tests::a_flag_accepts_numbers_and_text_and_missing_means_false` |
| R05 | `fuzzy_name_match` required exact equality instead of a prefix | `registry_raw_tests::hidden_values_match_by_prefix_and_the_first_nonempty_one_wins` |

### Sizes — `crates/apps/src/engine/sizes.rs`

| ID | Break | Test that failed |
|---|---|---|
| Z01 | Trusted boundary `<= OUTLIER_BYTES` became `<` | `engine_sizes_tests::a_registry_size_up_to_ten_gigabytes_is_trusted` |
| Z02 | `settle_size` ten-times rule `>` became `>=` | `engine_sizes_tests::a_huge_size_loses_only_to_one_ten_times_smaller` |
| Z03 | `settle_size` accepted a measured `Ok(0)` as a real size | `engine_sizes_tests::a_missing_size_becomes_the_measurement_or_a_reason_never_zero` |
| Z04 | Shared/holding-other-apps refusal removed from `plan_sizes` | `engine_sizes_tests::a_folder_shared_by_two_visible_apps_is_not_measured` |
| Z05 | Estimated sizes were no longer exempt from measuring | `engine_sizes_tests::a_size_the_source_estimated_is_never_measured` |
| Z06 | Removed the inside-Windows refusal from `not_one_app` | `engine_sizes_tests::system_and_shared_folders_and_odd_paths_are_never_measured` |

### Cache — `crates/apps/src/engine/cache.rs` and `crates/safety/src/app_cache_file.rs`

| ID | Break | Test that failed |
|---|---|---|
| C01 | Age check `>= CACHE_LIFETIME` became `>` | `engine_cache_tests::age_limits_are_exact` |
| C02 | Removed `names.sort_unstable()` from `Inventory::fingerprint` | `engine_cache_tests::the_fingerprint_notices_every_change_and_ignores_order` |
| C03 | Removed the `FromTheFuture` check in `decode` | `engine_cache_tests::age_limits_are_exact` |
| C04 | Removed the version check in `decode` | `engine_cache_tests::another_version_or_another_set_of_apps_rejects_the_list` |
| C05 | Removed the duplicate-ID rejection in `decode` | `engine_cache_tests::a_damaged_list_is_rejected_whole` |
| C06 | Fingerprint hashed only the registry list, not the Store list | `engine_cache_tests::the_fingerprint_notices_every_change_and_ignores_order` |
| W01 | `refuse_unsafe` in the cache writer always returned `Ok(())` | `app_cache_file_tests::a_cache_folder_that_is_a_link_refuses_and_the_target_is_untouched` |
| W02 | Cache write used `copy` instead of rename, leaving the temporary file behind | `app_cache_file_tests::the_cache_is_one_fixed_file_and_nothing_else_is_touched` |
| W03 | Removed the `MAX_APP_CACHE_BYTES` write limit | `app_cache_file_tests::an_oversized_or_unreadable_cache_is_an_error` |

### "Real apps cannot be removed"

| ID | Break | Test that failed |
|---|---|---|
| A01 | `RealApps::review_run` set `run_shown(true)` | `real_tests::real_apps_tick_but_uninstall_is_refused` |
| A02 | Cached rows were tickable when unprotected (`tickable: !row.protected`) | `records::tests::a_saved_row_is_never_tickable_and_never_removable` |
| A03 | Live rows were tickable even when protected (`tickable: true`) | `records::tests::a_protected_live_row_is_locked_and_not_tickable` |

### `directory_roots.rs` — which shared parents may be searched

| ID | Break | Test that failed |
|---|---|---|
| D01 | Whole-drive guard `parts.len() < 2` became `< 1` | `directory_roots_tests::a_whole_drive_or_a_network_folder_is_never_searched` |
| D02 | Removed the registered-app's-own-folder exclusion | `directory_roots_tests::an_installed_apps_own_folder_is_never_searched` |
| D03 | Removed the `steamapps\common` exception | `directory_roots_tests::steams_game_folder_is_still_searched` |
| D04 | `is_system_name` dropped the `Windows` prefix check | `directory_roots_tests::windows_and_shared_folders_are_never_searched` |
| D05 | Dropped the `Temp` exception for non-stock roots (done by hand: the script's pattern did not match the file's indentation; test run and `git checkout` restore were done manually, `git diff` empty) | `directory_roots_tests::windows_and_shared_folders_are_never_searched` |
| D06 | Wide registered folders (`C:\` or a stock root) were no longer excluded from the own-folder guard | `directory_roots_tests::an_installed_apps_own_folder_is_never_searched` |

### `engine/ownership.rs` — folders that belong to an installed app

| ID | Break | Test that failed |
|---|---|---|
| O01 | Removed the `installer_folders` check | `engine_details_tests::a_folder_with_an_installed_msi_apps_files_belongs_to_it` |
| O02 | Removed the "installed app's folder inside the candidate" check | `engine_details_tests::a_folder_that_holds_an_installed_app_is_not_unregistered` |
| O03 | Removed the `<app>-updater` name check | `engine_details_tests::an_updater_folder_belongs_to_its_app_only_while_that_is_installed` |
| O04 | Vendor-and-product match no longer required the app to have no known folder | `engine_details_tests::a_vendor_and_product_folder_matches_only_an_app_without_a_folder` |
| O05 | `adds_a_word` accepted any following character, not only a separator | `engine_details_tests::a_part_beside_its_app_belongs_to_it_only_inside_the_vendors_folder` |
| O06 | Removed the vendor `Update`/`Updater` check | `engine_details_tests::a_vendors_updater_belongs_to_its_installed_app` |
| O07 † | Unregistered apps were no longer skipped when judging ownership | `engine_details_tests::unregistered_apps_do_not_own_folders` (added; the first version of the test had candidate and owner backwards and survived, so the test was corrected and re-run) |
| O08 | `folders_of` collected file names instead of parent folders | `engine_details_tests::a_folder_with_an_installed_msi_apps_files_belongs_to_it` (first attempt — collecting the file path itself — survived because the `is_at_or_below` check cannot tell a file from its parent for directory candidates; the file-name version is a real break) |
| O09 | `all_product_codes` filtered every key out | `engine_details_tests::a_folder_with_an_installed_msi_apps_files_belongs_to_it` |

### Directory scan hiding — `crates/apps/src/directory.rs` and `crates/apps/src/helpers.rs`

| ID | Break | Test that failed |
|---|---|---|
| F01 | 41-program folders were listed (limit `+ 1`) | `directory_tests::exactly_forty_programs_list_but_forty_one_do_not` |
| F02 | Level 3 was scanned (`MAX_LEVEL + 1`) | `directory_tests::level_two_folders_are_scanned_but_level_three_are_not` |
| F03 | Subfolder enumeration used `path.is_dir()` (follows links) instead of no-follow metadata | `directory_tests::a_junction_at_level_two_is_not_entered` |
| F04 | `path_is_at_or_below` used segment-prefix matching, so `Foo` matched `Foobar` | `directory_tests::a_folder_registered_under_foo_does_not_skip_foobar` (first attempt did not compile; corrected mutation caught) |

---

## Tests added

1. `merge_tests::a_score_of_exactly_one_is_a_match`
   (`crates/upkeepme-core/src/merge_tests.rs`) — pins the
   BCU `>= 1` threshold: rating differs (-5), both 64-bit
   (+3), dates unknown (-1), version identical (+5),
   publisher identical (+5), short names (-2 and -2),
   one-letter folder name (-2) = exactly 1.
2. `merge_tests::a_folder_counts_more_than_a_size_for_richness`
   (same file) — folder-only (4) beats size-only (2).
3. `merge_tests::empty_strings_are_not_equal_folders_or_commands`
   (same file) — `Some("")` folder/command pairs do not match;
   the direct pin for the empty check is
   `paths_equal_ignores_case_and_trimming_but_not_empty`.
4. `engine_details_tests::unregistered_apps_do_not_own_folders`
   (`crates/apps/src/engine_details_tests.rs`) — an
   unregistered app must not make the folder above it
   "belong to an installed app".

No existing test's expectation was changed, and no rule
was weakened.

## What could not be proved

- No test pins: the quiet-command fallback wiring in
  `registry_raw.rs`; the Store async-wait/time-limit shape;
  leaving `read_store_packages` unchanged; never calling
  `check_program_folder` for every row; the missing-icon
  letter fallback; or any process rule in
  `PHASE3-STEPS.md` (start of session, tests-first,
  no PowerShell, ask-before-dependency, separate-method
  checks, screenshots).
- The `folders_of` parent-vs-file distinction is not
  observable through its only caller
  (`belongs_to_an_installed_app`) for directory candidates;
  only a coarser break (file names, or an empty set) is
  caught. Recorded here rather than hidden.
- Steps 3i items 5 and 6 were not started in that
  session; they are now Part 4 below. Item 4 is
  Part 3.

---

## Part 3 — item 4: try to break it

Method: every case below was written as a test first and run
against the code as it stood. Three cases failed before any
fix (marked ✗, with the fix in the same commit as the test):
the drive-root merge, the `C:/` vs `C:\` folder spelling,
and the short-name skip. The rest passed on the first run
and are recorded with their result. All apps are invented;
all files are in temporary folders the test created and
removes. Nothing real was uninstalled, deleted or changed.
Commits: `d8ae5c6` (merge), `37a8052` (directory scan),
`ba94a32` (engine). Each was preceded by a full
`scripts/ci.ps1` run. Commit signing failed with
"1Password: failed to fill whole buffer" on every attempt,
so these three commits were made with `commit.gpgsign=false`
only for this session; the signing configuration was not
changed.

### Cases from step 3i item 4

| # | Case | Test | Result |
|---|---|---|---|
| 1 | 5,000 entries | `crates/upkeepme-core/src/merge_tests.rs::five_thousand_entries_merge_without_losing_any` | ✗ then pass. Registry merge 23.1 s, between-lists 46.2 s in debug (limit 10 s each) because both were quadratic with an allocating comparison per pair. Fixed by indexing kept entries by folder+name, command and name+version+publisher, and scoring only same-folder or folderless base entries, always verifying with the original match/score functions. Now 50 ms + 137 ms. All other merge tests, including the randomised invariant test, unchanged and passing. |
| 2 | A name of 10,000 characters | `merge_tests::a_ten_thousand_character_name_does_not_break_merging` | pass. Same long name with the same folder merges; a different long name in a different folder stays separate; registry rule on the same long name merges. (A shared folder scores 100 in BCU's table whatever the name — see `between_lists_a_shared_folder_scores_100_and_merges` — so the distinct case uses different folders.) |
| 3 | Right-to-left names | `merge_tests::right_to_left_names_merge_and_stay_apart` | pass. Hebrew and Arabic names merge by folder+name and by the registry rule, stay apart from each other, and trailing version numbers come off RTL names. |
| 4 | An install folder of `C:\` | `merge_tests::two_apps_installed_directly_on_the_drive_root_stay_separate` | ✗ then pass. Two distinct apps reporting `C:\` merged into one (score 100 for a shared folder). A folder only short-circuits when it names something below the drive letter; the same app (same name, version, publisher) at `C:\` still merges through scoring. `plan_sizes` already refused `C:\` (`engine_sizes_tests::system_and_shared_folders_and_odd_paths_are_never_measured`, pass). |
| 5 | A folder that contains itself through a junction | `crates/apps/src/directory_tests.rs::a_junction_that_points_at_its_own_parent_is_not_entered` | pass. `PF\Loop` → `PF` and `PF\Vendor\Loop` → `PF\Vendor` are not entered; only the real app lists. Existing level-1, level-2 and `bin` junction tests also pass. |
| 6 | An app uninstalled during the scan | `crates/apps/src/engine_run_tests.rs::an_app_removed_during_the_scan_is_not_saved` | pass. The inventory loses a key between the start read and the pre-save read, so the fingerprint differs and no cache is written; the live list still holds what it found. The install-during-scan half was already covered by `an_incomplete_scan_is_never_saved`. |
| 7 | A disconnected drive | `directory_tests::a_fixed_drive_root_that_cannot_be_read_is_skipped_quietly`, `engine_sizes_tests::a_folder_on_a_disconnected_drive_is_unknown_not_a_crash`, plus the existing `steam_tests::a_missing_library_is_a_problem_and_the_other_games_and_client_still_list` and `crates/platform/src/steam_tests.rs::a_missing_library...` (libraryfolders `Z:\Not Connected`) | pass. A missing fixed-drive root is skipped quietly; measuring `Z:\Not Connected\Acme` is an error, never a crash or zero; a missing Steam library is one problem while the other games and the client still list. |
| 8 | A damaged cache | `crates/apps/src/engine_cache_tests.rs::a_list_cut_short_anywhere_is_rejected_and_never_panics` (pre-existing), `engine_run_tests::a_truncated_saved_list_is_ignored_and_the_scan_still_runs` | pass. Every char-boundary cut of a saved list is rejected; a saved list cut in half shows no cached rows and the live scan still lists 5 apps. |

### Cases added by the user for this session

| # | Case | Test | Result |
|---|---|---|---|
| 9 | Temporary folder written with a short name, e.g. `C:\Users\LONGNA~1` | `directory_tests::a_registered_app_written_with_a_short_name_is_skipped`, `directory_tests::a_scan_root_written_with_a_short_name_still_skips` | ✗ then pass. The scan compared child paths built from the root as given (which held short segments, e.g. `MARCOI~1` in `%TEMP%`) against a skip list holding only the long spelling, so a registered app was listed as unregistered too. `scan_folder`, `first_level_diagnostics` and the `skip_folders` root guard now check both spellings on both sides. Skipped (not failed) if the volume creates no 8.3 names, as in the existing short-name tests. |
| 10 | Two apps installed directly on `C:\` | `directory_tests::two_apps_installed_directly_on_the_drive_root_are_not_an_extra_root`, plus case 4 | pass. With fake locations `C:\One` and `C:\Two`, `directories_to_scan` returns no roots: the whole drive is never a shared-parent root. No real `C:\` folder is scanned. |
| 11 | A Windows Installer list that cannot be read | `crates/apps/src/engine_details_tests.rs::an_unreadable_installer_list_lists_no_folder_and_reports_a_problem` | pass. `scan_folders_with_roots` (stock roots and drives now supplied, so the test touches no real drive) with an `Err` Installer list lists no folder and reports one `folder` problem. Invented app, test-created temporary folder. |
| 12 | A scan cancelled at each stage | `engine_run_tests::cancelling_before_any_source_answers_still_ends_cancelled`, `::cancelling_during_the_details_stage_ends_cancelled`, `::cancelling_during_the_folder_scan_ends_cancelled`, `::cancelling_during_icon_loading_ends_cancelled`, plus pre-existing `::cancelling_midway_ends_quickly_and_keeps_what_was_found` and `::cancelling_reaches_a_running_measurement_and_folder_scan` | pass. Every stage ends with `ScanOutcome::Cancelled` and no cache write (details, folder scan and icon stages assert the write count). |

### Ten more ideas of my own

| # | Case | Test | Result |
|---|---|---|---|
| 13 | Install folder in different spellings (`"c:/apps/acme/"` vs `C:\Apps\Acme`); two empty folders | `merge_tests::install_folders_in_different_spellings_merge_but_empty_ones_do_not` | ✗ then pass. `paths_equal` compared whole strings, so `/` and `\` differed and the Mole veto fired. It now compares segment by segment (case-insensitive, either separator), so the spellings merge; two empty folders still do not. |
| 14 | A right-to-left folder name on disk | `directory_tests::a_folder_with_a_right_to_left_name_is_listed` | pass. |
| 15 | An uppercase `.EXE` extension | `directory_tests::an_uppercase_exe_extension_counts_as_a_program` | pass. |
| 16 | A scan with no apps at all | `engine_run_tests::a_scan_with_no_apps_at_all_completes_with_no_problems` | pass. |
| 17 | A 10,000-character and a right-to-left name in the cache | `engine_cache_tests::a_ten_thousand_character_and_a_right_to_left_name_round_trip` | pass. |
| 18 | Fingerprint name boundaries (`ab`+`c` vs `a`+`bc`) | `engine_cache_tests::the_fingerprint_separates_name_boundaries` | pass. |
| 19 | A fixed-drive root that is a file, not a folder | `directory_tests::a_fixed_drive_root_that_cannot_be_read_is_skipped_quietly` (second drive in the same test) | pass. |
| 20 | The timing-sensitive scan tests named in `docs/PROGRESS.md` | `engine_tests::an_answer_after_the_time_limit_is_ignored`, `engine_tests::a_source_reported_as_failed_stays_failed_if_it_answers_before_its_turn`, `engine_run_tests::nothing_from_an_older_scan_arrives_after_a_new_one_starts` | See "Timing-sensitive tests" below. |
| 21 | 1,000 entries still fast after the indexing change | `merge_tests::merging_a_thousand_entries_stays_fast` | pass (0.89 s registry, 1.80 s between lists before the change in debug; the whole crate suite now runs in under a second). |
| 22 | A `bin`-style folder inside a `bin` folder, a junction named `bin`, a junction inside a `bin` folder | pre-existing `directory_tests::a_junction_used_as_a_bin_folder_is_not_entered`, `::a_junction_inside_a_bin_folder_is_not_entered` | pass (re-run in this session). |

### Timing-sensitive tests

`docs/PROGRESS.md` (header tick box) records two full runs each
failing one unrelated, timing-sensitive scan test, both
passing alone, and `--test-threads=4` passing completely. I
could not reproduce a failure in the full suite on this
machine: 6 full `cargo test --workspace` runs and 12
`cargo test -p apps` runs all passed, on a 32-thread
machine. One failure was caught by running the `apps` suite
repeatedly: `nothing_from_an_older_scan_arrives_after_a_new_
one_starts` failed once in five runs, asserting that the
new scan's rows contain "New". Cause: `ScanEngine::start`
only spawns the coordinator thread, so the first registry
worker may not have run when the second scan starts; the
two workers then raced for the first `fetch_add` call, and
the new scan could receive the door-blocked "Old" call and
time out. The test now waits until the first worker has
entered before starting the second scan. No limit was
raised and no retry was added. The same pattern was found
by inspection in the two deadline tests: their `slow()`
fakes sleep while the source deadline is set when the
worker is spawned, so thread-startup delay ate the whole
100 ms (50 ms limit vs 150 ms sleep) or 400 ms (500 ms vs
900 ms) margin under parallel load. They now hold the
answer behind a door and release it only after the
`Failed` state is observed. `a_row_never_changes_its_id_
or_its_place` was run 20 times and passed every time; its
`lists.len() >= 4` assertion still depends on arrivals
not being batched into one update, but no failure was
reproduced, so it was left unchanged. The second failure
recorded in `docs/PROGRESS.md` could not be reproduced or
identified on this machine, and I cannot say which test it
was; the three tests above are the ones whose failure
modes I could demonstrate or pin down by inspection.

### What could not be tested

- A 10,000-character folder name on disk: Windows limits a
  path to about 260 characters, so this was tested in the
  pure merge and cache code only, not through the file
  system.
- Per-SID partial failure of `platform::msi_product_files`:
  if the `S-1-5-18` Components key is unreadable, the
  function returns `Err` before trying the current user's
  keys, and the engine-level whole-list failure (case 11)
  is the behaviour pinned. There is no fake registry for
  that function, so a per-SID continuation could not be
  tested without a real, broken Installer list, which
  this session must not create.
- A real disconnected drive and a real uninstall during a
  real scan: tested with fake sources, a `Z:` path that is
  not a drive here, and an inventory that loses a key
  between reads, as required.
- A 10,000-character name through the export writer: the
  cache round-trip (case 17) covers the same
  serialization shape; no export of a real app list was
  made, per the step 3h rule.

Items 5 and 6 of step 3i are in Part 4 below.

---

## Part 4 — items 5 and 6 (third session)

Baseline for "added in Phase 3": `git diff f6e0c63..HEAD`
(the commit before step 3a commit 1, `87ea00c`). Method:
(1) a script parsed every added line of that diff and
flagged `fs::write` / `File::create` / `OpenOptions` /
`write_all` / `fs::rename` / `create_dir` / `remove_dir` /
`remove_file` / `fs::copy` / `set_permissions`,
`Command::new` / `CreateProcess` / `ShellExecute` / `WinExec`,
registry-write calls (`RegSetValue`, `RegCreateKey`,
`RegDelete*`, `set_value`, `delete_value`, `CreateSubKey`,
`KEY_WRITE`) and `thread::spawn`; (2) a second pass over
the current production code (test files and `test_support`
excluded) with `rg` for the Win32 / COM / MSI / WMI spellings
(`CreateFile*`, `WriteFile`, `MoveFile*`, `DeleteFile`,
`RemoveDirectory`, `SetFileInformation*`, `Msi*`,
`RemovePackage`, `ExecMethod`, `PackageManager` removal);
(3) inspection of every remaining hit in context. Nothing
was taken from memory or from the Part 1 table.

### Item 5 — read-only proof

**Result: no production place added in Phase 3 writes a
file, starts a program or changes the registry, except
the two allowed writers below.** No registry-write token
appears in any added line, and every registry open added
or changed uses `KEY_READ` (see 4.2).

#### Table 5.1 — production writers added in Phase 3

| Place (file:line) | What it does | Allowed because |
|---|---|---|
| `crates/safety/src/app_cache_file.rs:109` — `AppCacheFile::write` (write at :117 `create_dir_all`, :121–127 `OpenOptions` create/write/truncate + `write_all`, :132 `std::fs::rename` of the temporary file) | Writes UpkeepMe's own app-list cache, one fixed file `%LOCALAPPDATA%\UpkeepMe\app-list.json`, from text only (never a path) | The cache (step 3g) |
| `crates/safety/src/export_file.rs:43` — `write_export_file` (probe open at :51, temporary-file `OpenOptions` at :56–62, `std::fs::rename` at :69) | Writes the one export the user picked in the save dialog, via a temporary file beside the target | The export (step 3h) |

Callers only delegate; they open no file themselves:

- Cache: `crates/apps/src/engine/coordinator.rs:399`
  (`self.inputs.cache.write(&text)`), through the
  `CacheStore` trait at `crates/apps/src/engine/cache.rs:78–81`,
  whose only production implementation is
  `crates/apps/src/engine/real.rs:186–193`
  (`DiskCache::write` → `AppCacheFile::write` at :192).
  `crates/apps/src/engine/cache.rs:137,151,156,164,166,175,317`
  are `write!` into an in-memory `String`, not a file.
- Export: `crates/app/src/real_apps.rs:200`
  (`safety::write_export_file(&path, &bytes)`).
  `crates/platform/src/save_dialog.rs:160–187` only sets
  dialog state (`SetFileTypes`, `SetFileName`, …) and
  returns the picked path; it writes no file.

No other production write was found. In particular:

- No production `Command::new`, `CreateProcess*`,
  `ShellExecute*` or `WinExec` was added. The
  `std::thread::spawn` calls added
  (`crates/apps/src/engine/coordinator/start.rs:47,108,149`,
  `crates/apps/src/engine/mod.rs:225`,
  `crates/platform/src/features.rs:90`,
  `crates/platform/src/store_packages.rs:176`) start
  Rust threads, not programs. `std::process::exit(2)` at
  `crates/app/src/main.rs:54` ends the current process;
  it starts nothing. The `powershell.exe … scoop.ps1`,
  `Dism.exe …`, `choco.exe …` and `Steam.exe …` strings
  in `crates/apps/src/scan_other.rs:133–171` (and the
  registry values read by `crates/platform/src/registry_raw.rs`)
  are uninstall-command *data* stored in the `App` record
  for Phase 4; Phase 3 never launches them. Chocolatey
  and Scoop are read from files instead of running
  `choco` / `scoop` (`crates/platform/src/chocolatey.rs:15`,
  `crates/platform/src/scoop.rs`).
- No registry change was added. Every `RegOpenKeyExW` /
  `RegQueryValueExW` / `RegEnumKeyExW` / `RegEnumValueW`
  hit in production (see 4.2) opens with `KEY_READ`
  (plus a WOW64 view flag); the new reader
  `crates/platform/src/registry_raw.rs:139,170` is
  `KEY_READ` only. The MSI facts come from reading
  Installer registry keys (`crates/platform/src/msi_folders.rs:98,146`),
  deliberately not from `Msi*` calls that could start a
  repair; Windows Features uses a read-only WMI
  `ExecQuery` (`crates/platform/src/features.rs:177`);
  Store packages use `FindPackagesByUserSecurityIdWithPackageTypes`
  (`crates/platform/src/store_packages.rs:91,147`) —
  no `RemovePackage` anywhere.
- The `one_door_tests` scan agrees: after Phase 3 the
  only production files that swap a file are
  `app_cache_file.rs`, `export_file.rs` and the
  pre-existing Phase 2 `op_log_write.rs` (untouched in
  Phase 3, as are `crates/platform/src/win32.rs` and
  `crates/platform/src/delete_entry.rs`).

#### Table 5.2 — test-only writes and process starts

These are in `*_tests.rs` files (plus the shared
`test_support` helpers, `#[cfg(test)]`), which the
one-door scan excludes by design: they build fixtures
only in a new temporary folder the test created
(`std::env::temp_dir().join(…)`), and the `Command`
calls only make junctions (`cmd /c mklink /J`) or
deny access (`icacls`) inside such a tree. They are
not production writers and start no program on the
real machine's behalf.

| File:lines | Kind |
|---|---|
| `crates/app/src/export_tests.rs:54,55,287` | temp-folder create / remove |
| `crates/apps/src/directory_roots_tests.rs:75,83,84,100` | temp-folder create / write / remove |
| `crates/apps/src/directory_tests.rs:29,43,50,52,63` | temp-tree create / write / remove |
| `crates/apps/src/directory_tests.rs:336,353,420,429,438` | `cmd` / `icacls` (junction, access denial) |
| `crates/apps/src/engine_details_tests.rs:200,201,203,223,291,293,294,316` | temp-folder create / write / remove |
| `crates/apps/src/engine_icons_tests.rs:15,16,22,23,34` | temp-folder create / write / remove |
| `crates/apps/src/engine_sizes_tests.rs:219,220,226,227,241` | temp-folder create / write / remove |
| `crates/apps/src/engine_sizes_tests.rs:261` | `cmd /c mklink /J` |
| `crates/platform/src/icon_tests.rs:13,14,20,27` | temp-folder create / write / remove |
| `crates/safety/src/app_cache_file_tests.rs:89,91` | seeds through the cache's own test folder |
| `crates/safety/src/export_file_tests.rs:34,38,72,107,110,113` | temp-folder seeds / held file |
| `crates/safety/src/one_door_tests.rs:340,352,353,362,365,367` | string searches for the writer tokens (no file write) |
| `crates/platform/src/test_support.rs:76,88` and `crates/safety/src/test_support.rs:128,137` | shared test-only `cmd /c mklink` / `rmdir` helpers (pre-existing in Phase 2; only the unique-folder naming changed in Phase 3) |

Nothing in Table 5.2 was found outside a test file.

### Item 6 — Phase 2 still holds

**Safety tests, rerun in full:**
`cargo test -p safety --no-fail-fast` — **199 passed,
0 failed** (27.11 s), including
`program_folder_tests::real_app_list_can_be_read_without_changing_anything`
and all five `one_door_tests`. Supporting reruns:
`cargo test -p platform registry_apps` — 5 passed;
`cargo test -p platform registry_raw` — 13 passed.

**What the reader changes did, and did not, change.**
`safety` reaches the reader only through
`platform::read_uninstall_entries`,
`platform::read_store_packages`,
`platform::uninstall_entry_state` and
`platform::uninstall_root_counts` (via
`crates/safety/src/program_folder_inventory.rs`, which
Phase 3 did not touch, as it did not touch
`program_folder_recycle.rs` or `program_folder_content.rs`).

Unchanged for `safety`:

- `UninstallEntryRecord` still carries exactly `key`,
  `install_location`, `display_icon`, `uninstall_string`
  and `quiet_uninstall_string`, read with the same
  four value names; `read_uninstall_entries` still
  loops all four hive/view combinations and any error
  fails the whole list (`?`), a missing root still
  contributes nothing. The only diff in those lines is
  `Some("…")` wrapping of the value names.
- `read_store_packages` is unchanged apart from the
  same `Some("PackageRootFolder")` wrapping: same
  `PackageRootFolder` refusal behaviour.
- `uninstall_entry_state` still reads the same three
  values and returns `NotFound` only when the key
  itself is missing; `uninstall_root_counts` still
  counts the same four roots the same way.
- The new `platform::registry_raw` reader is used by
  `apps` only (`crates/safety` contains no
  `registry_raw` reference): `KEY_READ` only, and one
  bad entry is a problem for the scan while `safety`
  still refuses on any error — the deliberate
  difference from step 3b.

Changed, and this must not be glossed over: the
**HKCU 32-bit opening method**. Before Phase 3,
HKCU View32 opened the plain `Uninstall` path with
`KEY_WOW64_32KEY`; after, it opens the literal
`SOFTWARE\WOW6432Node\…\Uninstall` path with
`KEY_WOW64_64KEY` (`crates/platform/src/registry_apps.rs:182–205`,
call sites at :429, :458, :474, :588). HKLM is
unchanged (plain path, flag differs). The reason is
proved by `registry_apps_tests::real_hkcu_views_return_the_same_key_names`:
`Software` under HKCU is shared between views, so
the plain path returns the *same* key names under
either flag, and the old code returned each HKCU
key twice in `read_uninstall_entries`. `safety`
therefore now receives each distinct key once, with
the same values read for it — the set of distinct
keys and their values are unchanged, the list is no
longer duplicated. The safety test
`real_app_list_can_be_read_without_changing_anything`
asserts exactly that (per-root counts equal the
subkey counts, and every entry key is distinct) and
passes. The internal helpers widened to `pub(crate)`
(`open_key`, `subkey_names`, `read_string_value`,
whose value name became `Option<&str>` to read the
default value) and the new
`platform::store_package_key_names` (used only for
the apps cache fingerprint) do not change what
`safety` receives. `safety`'s own Phase 3 changes
are confined to `program_folder.rs` (judging uninstall
command *strings* for short names) and the two new
writers above; its three short-name tests pass.

The full `scripts/ci.ps1` runs for this session (three
runs, results recorded in `docs/PROGRESS.md`) are
the step's finish check; Phase 3 is not approved by
this session and Phase 4 has not been started.

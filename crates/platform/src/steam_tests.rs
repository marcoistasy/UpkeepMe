//! Tests for the Steam file reading: `libraryfolders.vdf`,
//! `appmanifest_*.acf`, multi-library and missing-library
//! handling. All inside a temporary folder tree the test
//! creates; the registry lookup is covered by the
//! read-only `real_steam_counts` test in `apps`.

use crate::steam::{
    InstallPathChoice, enumerate_steam_games, is_single_folder_name, parse_appmanifest,
    parse_libraryfolders_vdf, shell_open_subpath,
};
use crate::test_support::TempTree;
use std::path::PathBuf;

fn joined(tree: &TempTree, parts: &str) -> PathBuf {
    std::path::Path::new(tree.root()).join(parts)
}

fn steam_root(tree: &TempTree) -> String {
    joined(tree, "Steam")
        .to_str()
        .expect("temp path")
        .to_owned()
}

const MANIFEST: &str = "\"AppState\"\n{\n\t\"appid\"\t\t\"10\"\n\t\"name\"\t\t\"Counter-Strike\"\n\t\"installdir\"\t\t\"Counter-Strike\"\n\t\"SizeOnDisk\"\t\t\"123456789\"\n}\n";

fn manifest_with(name: &str, installdir: &str, size: &str) -> String {
    format!(
        "\"AppState\"\n{{\n\t\"appid\"\t\t\"42\"\n\t\"name\"\t\t\"{name}\"\n\t\"installdir\"\t\t\"{installdir}\"\n\t\"SizeOnDisk\"\t\t\"{size}\"\n}}\n"
    )
}

#[test]
fn the_shell_open_fallback_opens_a_subpath_not_a_hive_name() {
    assert_eq!(
        shell_open_subpath(),
        r"SOFTWARE\Classes\steam\Shell\Open\Command"
    );
    assert!(
        !shell_open_subpath().contains("HKEY"),
        "open_key already takes the hive; a hive name in the subpath never opens"
    );
}

#[test]
fn a_missing_install_folder_is_a_problem_only_when_its_drive_is_missing_too() {
    // Uninstalling Steam can leave `InstallPath` behind. With
    // the drive there and the folder gone, Steam is not
    // installed. With the drive gone, nobody can tell.
    let exists = |path: &str| path == r"C:\Steam" || path == r"C:\";
    let choose = |path: &str| crate::steam::choose_install_path(&[Some(path.to_owned())], &exists);
    assert_eq!(choose(r"C:\Missing\Steam"), InstallPathChoice::NotFound);
    for unreachable in [r"E:\Games\Steam", "Steam", r"\\nas\share\Steam"] {
        assert_eq!(
            choose(unreachable),
            InstallPathChoice::MissingFolder(unreachable.to_owned())
        );
    }
    assert_eq!(
        crate::steam::choose_install_path(
            &[
                Some(r"C:\Missing\Steam".to_owned()),
                Some(r"E:\Games\Steam".to_owned())
            ],
            &exists
        ),
        InstallPathChoice::MissingFolder(r"E:\Games\Steam".to_owned()),
        "one value nobody can check is enough to say so"
    );
    assert_eq!(
        crate::steam::choose_install_path(
            &[
                Some(r"C:\Missing\Steam".to_owned()),
                Some(r"C:\Steam".to_owned())
            ],
            &exists
        ),
        InstallPathChoice::Found(r"C:\Steam".to_owned()),
        "a later key with an existing folder wins"
    );
    assert_eq!(
        crate::steam::choose_install_path(&[None, Some("  ".to_owned())], &exists),
        InstallPathChoice::NotFound
    );
}

#[test]
fn installdir_must_be_a_single_folder_name() {
    assert!(is_single_folder_name("Counter-Strike"));
    assert!(is_single_folder_name("Game 1"));
    assert!(!is_single_folder_name(".."));
    assert!(!is_single_folder_name("."));
    assert!(!is_single_folder_name(""));
    assert!(!is_single_folder_name(r"..\evil"));
    assert!(!is_single_folder_name(r"a\b"));
    assert!(!is_single_folder_name("a/b"));
    assert!(!is_single_folder_name(r"C:\evil"));
    assert!(!is_single_folder_name("C:evil"));
}

#[test]
fn a_traversal_installdir_is_not_joined_under_common() {
    let tree = TempTree::new();
    tree.file(
        r"Steam\steamapps\appmanifest_5.acf",
        "\"AppState\"\n{\n\t\"name\"\t\t\"Escape\"\n\t\"installdir\"\t\t\"..\\..\\outside\"\n\t\"SizeOnDisk\"\t\t\"5\"\n}\n",
    );
    let result = enumerate_steam_games(&steam_root(&tree));
    assert_eq!(result.games.len(), 1);
    assert_eq!(result.games[0].install_dir, None);
    assert_eq!(result.problems.len(), 1);
    assert!(
        result.problems[0].target.contains("appmanifest_5.acf"),
        "an unsafe installdir is a problem: {:?}",
        result.problems
    );
}

#[test]
fn libraryfolders_parses_only_path_entries_and_unescapes_double_backslashes() {
    let text = "\"libraryfolders\"\n{\n\t\"0\"\n\t{\n\t\t\"path\"\t\t\"C:\\\\Games\\\\SteamLibrary\"\n\t\t\"label\"\t\t\"\"\n\t}\n\t\"1\"\n\t{\n\t\t\"path\"\t\t\"D:\\\\Steam\"\n\t}\n}\n";
    assert_eq!(
        parse_libraryfolders_vdf(text),
        vec!["C:\\Games\\SteamLibrary", "D:\\Steam"]
    );
    // Lines that do not split into exactly two quoted
    // pieces, and other keys, are ignored.
    assert!(parse_libraryfolders_vdf("\"libraryfolders\"").is_empty());
    assert!(parse_libraryfolders_vdf("\"label\"\t\t\"C:\\\\Nope\"").is_empty());
}

#[test]
fn appmanifest_reads_name_size_and_installdir_case_insensitively() {
    let manifest = parse_appmanifest(MANIFEST);
    assert_eq!(manifest.name.as_deref(), Some("Counter-Strike"));
    assert_eq!(manifest.size_on_disk.as_deref(), Some("123456789"));
    assert_eq!(manifest.installdir.as_deref(), Some("Counter-Strike"));
    // The first matching line wins, and an empty value is
    // not a value.
    let text = "\"NAME\"\t\t\"First\"\n\"name\"\t\t\"Second\"\n\"SizeOnDisk\"\t\t\"\"\n\"installdir\"\t\t\"Dir\"\n";
    let manifest = parse_appmanifest(text);
    assert_eq!(manifest.name.as_deref(), Some("First"));
    assert_eq!(manifest.size_on_disk, None);
    assert_eq!(manifest.installdir.as_deref(), Some("Dir"));
}

#[test]
fn enumeration_reads_games_from_the_main_library_and_the_client_folder() {
    let tree = TempTree::new();
    tree.file(r"Steam\steamapps\appmanifest_10.acf", MANIFEST);
    tree.dir(r"Steam\steamapps\common\Counter-Strike");
    let result = enumerate_steam_games(&steam_root(&tree));
    assert!(result.problems.is_empty(), "{:?}", result.problems);
    assert_eq!(result.games.len(), 1);
    assert_eq!(result.games[0].app_id, 10);
    assert_eq!(result.games[0].name.as_deref(), Some("Counter-Strike"));
    assert_eq!(result.games[0].size_on_disk, Some(123_456_789));
    assert_eq!(
        result.games[0].install_dir.as_deref(),
        Some(
            joined(&tree, r"Steam\steamapps\common\Counter-Strike")
                .to_str()
                .expect("temp path")
        )
    );
}

#[test]
fn enumeration_finds_a_second_library_from_libraryfolders() {
    let tree = TempTree::new();
    let second = joined(&tree, r"Second Library")
        .to_str()
        .expect("temp path")
        .to_owned();
    let vdf = format!(
        "\"libraryfolders\"\n{{\n\t\"0\"\n\t{{\n\t\t\"path\"\t\t\"{second}\"\n\t}}\n}}\n",
        second = second.replace('\\', r"\\")
    );
    tree.file(r"Steam\config\libraryfolders.vdf", &vdf);
    tree.file(
        r"Second Library\steamapps\appmanifest_42.acf",
        &manifest_with("Acme Game", "Acme Game", "999"),
    );
    tree.dir(r"Second Library\steamapps\common\Acme Game");
    let result = enumerate_steam_games(&steam_root(&tree));
    assert!(result.problems.is_empty(), "{:?}", result.problems);
    assert_eq!(result.games.len(), 1);
    assert_eq!(result.games[0].app_id, 42);
    assert_eq!(result.games[0].name.as_deref(), Some("Acme Game"));
    assert_eq!(result.games[0].size_on_disk, Some(999));
}

#[test]
fn a_missing_library_is_a_problem_and_the_other_games_still_list() {
    let tree = TempTree::new();
    tree.file(r"Steam\steamapps\appmanifest_10.acf", MANIFEST);
    let vdf =
        "\"libraryfolders\"\n{\n\t\"0\"\n\t{\n\t\t\"path\"\t\t\"Z:\\\\Not Connected\"\n\t}\n}\n";
    tree.file(r"Steam\SteamApps\libraryfolders.vdf", vdf);
    let result = enumerate_steam_games(&steam_root(&tree));
    assert_eq!(result.games.len(), 1, "the present library still lists");
    assert_eq!(result.games[0].app_id, 10);
    assert_eq!(result.problems.len(), 1);
    assert!(result.problems[0].target.contains("Z:\\Not Connected"));
}

#[test]
fn a_game_without_a_name_falls_back_to_its_install_directory() {
    let tree = TempTree::new();
    tree.file(
        r"Steam\steamapps\appmanifest_7.acf",
        "\"AppState\"\n{\n\t\"name\"\t\t\"\"\n\t\"installdir\"\t\t\"No Name Game\"\n\t\"SizeOnDisk\"\t\t\"5\"\n}\n",
    );
    let result = enumerate_steam_games(&steam_root(&tree));
    assert!(result.problems.is_empty());
    assert_eq!(result.games.len(), 1);
    assert_eq!(result.games[0].name.as_deref(), Some("No Name Game"));
    // The install folder is only set when it exists.
    assert_eq!(result.games[0].install_dir, None);
}

#[test]
fn a_bad_size_is_a_problem_but_the_game_still_lists() {
    let tree = TempTree::new();
    tree.file(
        r"Steam\steamapps\appmanifest_9.acf",
        &manifest_with("Bad Size", "Bad Size", "not-a-number"),
    );
    let result = enumerate_steam_games(&steam_root(&tree));
    assert_eq!(result.games.len(), 1);
    assert_eq!(result.games[0].size_on_disk, None);
    assert_eq!(result.problems.len(), 1);
    assert!(result.problems[0].target.contains("appmanifest_9.acf"));
}

#[test]
fn non_manifest_files_are_skipped_without_a_problem() {
    let tree = TempTree::new();
    tree.file(r"Steam\steamapps\appmanifest_abc.acf", MANIFEST);
    tree.file(r"Steam\steamapps\notes.txt", "hello");
    tree.file(r"Steam\steamapps\appmanifest_11.acf", MANIFEST);
    let result = enumerate_steam_games(&steam_root(&tree));
    assert!(result.problems.is_empty());
    assert_eq!(result.games.len(), 1);
    assert_eq!(result.games[0].app_id, 11);
}

//! Tests for the one app-list cache file. Each test uses its
//! own temporary folder as Local AppData.

use crate::app_cache_file::{AppCacheFile, MAX_APP_CACHE_BYTES};
use crate::test_support::{TempTree, make_junction, remove_junction};
use std::path::Path;

#[test]
fn no_cache_yet_is_none_and_a_written_cache_reads_back() {
    let tree = TempTree::new();
    let cache = AppCacheFile::for_test(&tree.root);
    assert_eq!(cache.read(), Ok(None));
    cache
        .write("first \u{65e5}\u{672c}\u{8a9e}")
        .expect("write");
    assert_eq!(
        cache.read(),
        Ok(Some("first \u{65e5}\u{672c}\u{8a9e}".into()))
    );
    cache.write("second").expect("replace");
    assert_eq!(cache.read(), Ok(Some("second".into())));
}

#[test]
fn the_cache_is_one_fixed_file_and_nothing_else_is_touched() {
    let tree = TempTree::new();
    let neighbour = tree.file(r"UpkeepMe\settings.json", "keep me");
    let cache = AppCacheFile::for_test(&tree.root);
    cache.write("rows").expect("write");
    assert!(cache.path().ends_with(r"UpkeepMe\app-list.json"));
    assert_eq!(std::fs::read_to_string(neighbour).expect("kept"), "keep me");
    let mut names: Vec<String> = std::fs::read_dir(tree.path("UpkeepMe"))
        .expect("list")
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    assert_eq!(names, ["app-list.json", "settings.json"]);
}

#[test]
fn a_temporary_file_left_by_a_crash_is_replaced() {
    let tree = TempTree::new();
    tree.file(
        r"UpkeepMe\app-list.json.new",
        "a longer half-written leftover",
    );
    let cache = AppCacheFile::for_test(&tree.root);
    assert_eq!(cache.read(), Ok(None), "a leftover is never read");
    cache.write("ok").expect("write");
    assert_eq!(cache.read(), Ok(Some("ok".into())));
}

#[test]
fn a_folder_in_the_way_or_a_relative_path_refuses() {
    let tree = TempTree::new();
    tree.dir(r"UpkeepMe\app-list.json");
    let cache = AppCacheFile::for_test(&tree.root);
    assert!(cache.write("x").is_err());
    assert!(cache.read().is_err());
    let relative = AppCacheFile::for_test(Path::new("relative"));
    assert!(relative.write("x").is_err());
    assert!(!Path::new("relative").exists());
}

#[test]
fn a_cache_folder_that_is_a_link_refuses_and_the_target_is_untouched() {
    let tree = TempTree::new();
    let target = tree.dir("elsewhere");
    let link = tree.path("UpkeepMe");
    if !make_junction(&link, &target) {
        eprintln!("SKIPPED: mklink refused junction creation");
        return;
    }
    let cache = AppCacheFile::for_test(&tree.root);
    assert!(cache.write("x").is_err());
    assert!(cache.read().is_err());
    assert_eq!(std::fs::read_dir(&target).expect("list").count(), 0);
    remove_junction(&link);
}

#[test]
fn an_oversized_or_unreadable_cache_is_an_error() {
    let tree = TempTree::new();
    let cache = AppCacheFile::for_test(&tree.root);
    cache.write("good").expect("write");
    assert!(cache.write(&"x".repeat(MAX_APP_CACHE_BYTES + 1)).is_err());
    assert_eq!(cache.read(), Ok(Some("good".into())), "old copy kept");
    std::fs::write(cache.path(), vec![b'x'; MAX_APP_CACHE_BYTES + 1]).expect("write big");
    assert!(cache.read().is_err());
    std::fs::write(cache.path(), [0xff, 0xfe]).expect("write bad text");
    assert!(cache.read().is_err());
}

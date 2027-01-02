//! Tests for the step 5m ownership marking in
//! `leftovers::ownership`. The `safety` check itself is
//! a fake here; `safety`'s own tests prove it.

use crate::leftovers::ownership::apply_folder_ownership;
use std::sync::Mutex;
use upkeepme_core::leftovers::{ConfidenceReason, Leftover, LeftoverKind};

fn leftover(kind: LeftoverKind, location: &str) -> Leftover {
    Leftover::new(
        kind,
        location,
        "one",
        [ConfidenceReason::ProductNamePerfectMatch],
    )
}

#[test]
fn a_folder_that_fails_is_untickable_with_the_reason() {
    let mut leftovers = vec![leftover(LeftoverKind::Folder, r"C:\Apps\Acme")];
    apply_folder_ownership(&mut leftovers, &|_| Err("owned by another app".to_owned()));
    assert!(!leftovers[0].tickable);
    assert_eq!(
        leftovers[0].untickable_reason.as_deref(),
        Some("owned by another app")
    );
    // The rating is untouched: it is not a permission.
    assert_eq!(leftovers[0].raw_score(), 2);
}

#[test]
fn a_folder_that_passes_is_left_as_found() {
    let mut leftovers = vec![leftover(LeftoverKind::Folder, r"C:\Apps\Acme")];
    apply_folder_ownership(&mut leftovers, &|_| Ok(()));
    assert!(leftovers[0].tickable);
    assert_eq!(leftovers[0].untickable_reason, None);
}

#[test]
fn a_file_is_not_ownership_checked() {
    let mut leftovers = vec![leftover(LeftoverKind::File, r"C:\Apps\Acme\tool.exe")];
    let calls = Mutex::new(Vec::new());
    apply_folder_ownership(&mut leftovers, &|path| {
        calls.lock().expect("lock calls").push(path.to_owned());
        Err("owned by another app".to_owned())
    });
    assert!(leftovers[0].tickable);
    assert_eq!(calls.lock().expect("lock calls").len(), 0);
}

#[test]
fn an_already_untickable_folder_still_gets_the_reason() {
    let mut folder = leftover(LeftoverKind::Folder, r"C:\Apps\Acme");
    folder.set_tickable(false);
    let mut leftovers = vec![folder];
    apply_folder_ownership(&mut leftovers, &|_| Err("Steam library folder".to_owned()));
    assert!(!leftovers[0].tickable);
    assert_eq!(
        leftovers[0].untickable_reason.as_deref(),
        Some("Steam library folder")
    );
}

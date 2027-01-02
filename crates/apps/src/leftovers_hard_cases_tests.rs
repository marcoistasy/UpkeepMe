//! Tests for step 5t: the hard cases, from the list
//! of apps to the ticked items.
//!
//! Every test starts from the same shape as a real run:
//! a list of apps (`AppSnapshot`s), one or more of them
//! removed (the targets), a pretend file system holding
//! the folders that stayed behind, and then the real
//! searches, the merge in `find_leftovers`'s clean-up
//! (`cleanup_rules_for` + `merge_leftovers`), and the
//! ownership marking (`apply_folder_ownership`). An
//! item is "ticked beforehand" here exactly when
//! `FinishedLeftovers::pre_ticked` ticks it in the
//! window: `tickable` and rated Good or better. That
//! rule itself is tested in `finished_leftovers.rs`;
//! here the question is what the searches and the
//! ownership marking hand it.
//!
//! The ownership check handed to
//! `apply_folder_ownership` is the test stand-in for
//! `safety::check_leftover_folder`: a folder that is at,
//! above or below another installed app's install folder
//! (whole path segments, case-insensitively), or a Steam
//! library / `steamapps` folder that is not a single
//! game under `steamapps\common`, is refused. Safety's
//! own tests prove the real gate, including that a
//! Program Files folder needs its uninstall entry
//! proved gone, which no fake registry here can show;
//! the Program Files case below therefore proves the
//! ownership overlap, not the entry check.
//!
//! The last test makes 2,000 random lists of apps and
//! folders with a fixed-seed generator, so a failure
//! repeats exactly. Nothing ticked beforehand may belong
//! to an app that is still installed.

use crate::DirectoryEntry;
use crate::EntryKind;
use crate::LeftoverFileSystem;
use crate::fakes::FakeLeftoverFileSystem;
use crate::leftovers::manager::{cleanup_rules_for, merge_leftovers};
use crate::leftovers::ownership::apply_folder_ownership;
use crate::leftovers::{
    AppSnapshot, DriveFolderExclusions, find_drive_folders, find_install_location,
};
use crate::path_is_at_or_below;
use upkeepme_core::app::{App, KnownOrUnknown, RegistryHive, RegistryKeyRef, RegistryView};
use upkeepme_core::leftovers::{ConfidenceLevel, Leftover};

const ROOT: &str = r"C:\Roaming";
const PROGRAM_FILES: &str = r"C:\Program Files";

fn key(subkey: &str) -> RegistryKeyRef {
    RegistryKeyRef {
        hive: RegistryHive::LocalMachine,
        view: RegistryView::View64,
        subkey: subkey.to_owned(),
    }
}

fn snap(id: &str, name: &str, publisher: &str, install: Option<&str>) -> AppSnapshot {
    let mut app = App::from_registry_key(key(id), KnownOrUnknown::known(name.to_owned()));
    app.publisher = KnownOrUnknown::known(publisher.to_owned());
    let install_folder = match install {
        Some(folder) => KnownOrUnknown::known(folder.to_owned()),
        None => KnownOrUnknown::unknown("install folder not read"),
    };
    app.install_folder = install_folder.clone();
    AppSnapshot {
        app,
        registry_keys: vec![key(id)],
        package_names: Vec::new(),
        install_folder,
        uninstaller_path: KnownOrUnknown::unknown("not read"),
        executables: KnownOrUnknown::unknown("not read"),
    }
}

fn entry(path: &str) -> DirectoryEntry {
    DirectoryEntry {
        name: path.rsplit(['\\', '/']).next().unwrap_or(path).to_owned(),
        path: path.to_owned(),
        kind: EntryKind::Directory,
        system: false,
    }
}

fn add_folder(
    fs: FakeLeftoverFileSystem,
    path: &str,
    children: Vec<DirectoryEntry>,
) -> FakeLeftoverFileSystem {
    fs.entry(path, EntryKind::Directory)
        .children(path, children)
}

/// A file system with `root` and its direct children;
/// subfolders are added with [`add_folder`].
fn base_fs(root: &str, children: Vec<DirectoryEntry>) -> FakeLeftoverFileSystem {
    FakeLeftoverFileSystem::new()
        .entry(root, EntryKind::Directory)
        .children(root, children)
}

/// The searches, the merge and the ownership marking,
/// as a run hands them to the window.
fn run_pipeline(
    targets: &[AppSnapshot],
    all: &[AppSnapshot],
    fs: &FakeLeftoverFileSystem,
    roots: &[String],
) -> Vec<Leftover> {
    let mut raw = Vec::new();
    for target in targets {
        raw.extend(
            find_drive_folders(
                fs,
                roots,
                &target.app,
                &all.iter().map(|app| app.app.clone()).collect::<Vec<_>>(),
                &DriveFolderExclusions::default(),
            )
            .leftovers,
        );
        raw.extend(
            find_install_location(
                fs,
                target,
                all,
                &[PROGRAM_FILES.to_owned()],
                Some(r"C:\Windows"),
            )
            .leftovers,
        );
    }
    let rules = cleanup_rules_for(targets, all, Vec::new(), None);
    let mut merged = merge_leftovers(&raw, &rules);
    let target_ids: Vec<String> = targets.iter().map(|target| target.app.id.clone()).collect();
    apply_folder_ownership(&mut merged, &ownership_check(all, &target_ids, fs));
    merged
}

fn ownership_check<'a>(
    all: &'a [AppSnapshot],
    target_ids: &'a [String],
    fs: &'a FakeLeftoverFileSystem,
) -> impl Fn(&str) -> Result<(), String> + 'a {
    move |path| {
        if steam_library(fs, path) {
            return Err(format!("steam library folder: {path}"));
        }
        for other in all.iter().filter(|app| !target_ids.contains(&app.app.id)) {
            if let Some(install) = other.app.install_folder.as_known()
                && !install.trim().is_empty()
                && (path_is_at_or_below(path, install) || path_is_at_or_below(install, path))
            {
                return Err(format!("owned by another app: {install}"));
            }
        }
        Ok(())
    }
}

/// A `steamapps` segment is allowed only as
/// `steamapps\common\<one game and below>`; a folder
/// holding a `steamapps` child is a Steam library root.
fn steam_library(fs: &FakeLeftoverFileSystem, path: &str) -> bool {
    let segments: Vec<&str> = path
        .trim_matches(['\\', '/', '"', ' '])
        .split(['\\', '/'])
        .filter(|segment| !segment.is_empty())
        .collect();
    if let Some(index) = segments
        .iter()
        .position(|segment| segment.eq_ignore_ascii_case("steamapps"))
    {
        return !(segments.len() > index + 2 && segments[index + 1].eq_ignore_ascii_case("common"));
    }
    match fs.list_folder(path) {
        crate::ReadOutcome::Found(entries) => entries
            .iter()
            .any(|entry| entry.name.eq_ignore_ascii_case("steamapps")),
        _ => false,
    }
}

/// The locations ticked beforehand: `tickable` and
/// Good or better, as `FinishedLeftovers::pre_ticked`.
fn ticked_beforehand(found: &[Leftover]) -> Vec<&str> {
    found
        .iter()
        .filter(|item| {
            item.tickable
                && matches!(
                    item.confidence(),
                    ConfidenceLevel::Good | ConfidenceLevel::VeryGood
                )
        })
        .map(|item| item.location.as_str())
        .collect()
}

fn by_location<'a>(found: &'a [Leftover], location: &str) -> Option<&'a Leftover> {
    found.iter().find(|item| item.location == location)
}

#[test]
fn two_apps_from_one_publisher() {
    // Positive: the removed app's own folder, under the
    // publisher folder the other app also uses, is ticked.
    let target = snap("pad", "Acme Pad", "Globex", None);
    let other = snap(
        "suite",
        "Acme Suite",
        "Globex",
        Some(r"C:\Roaming\Globex\Acme Suite"),
    );
    let fs = add_folder(
        add_folder(
            base_fs(ROOT, vec![entry(r"C:\Roaming\Globex")]),
            r"C:\Roaming\Globex",
            vec![
                entry(r"C:\Roaming\Globex\Acme Pad"),
                entry(r"C:\Roaming\Globex\Acme Suite"),
            ],
        ),
        r"C:\Roaming\Globex\Acme Pad",
        Vec::new(),
    )
    .entry(r"C:\Roaming\Globex\Acme Suite", EntryKind::Directory)
    .children(r"C:\Roaming\Globex\Acme Suite", Vec::new());
    let found = run_pipeline(
        std::slice::from_ref(&target),
        &[target.clone(), other],
        &fs,
        &[ROOT.to_owned()],
    );
    assert_eq!(
        ticked_beforehand(&found),
        vec![r"C:\Roaming\Globex\Acme Pad"],
        "the removed app's folder is ticked, the other app's is not: {found:?}"
    );
    assert!(
        by_location(&found, r"C:\Roaming\Globex\Acme Suite").is_none_or(|item| !item.tickable),
        "the still-installed app's folder must never be ticked"
    );

    // Refusal: when the other app is installed in the
    // publisher folder itself, the removed app's folder
    // below it is Very good by rating, but belongs to
    // the other app and must not be ticked.
    let other = snap("globex", "Globex", "Globex", Some(r"C:\Roaming\Globex"));
    let fs = add_folder(
        base_fs(ROOT, vec![entry(r"C:\Roaming\Globex")]),
        r"C:\Roaming\Globex",
        vec![entry(r"C:\Roaming\Globex\Acme Pad")],
    )
    .entry(r"C:\Roaming\Globex\Acme Pad", EntryKind::Directory)
    .children(r"C:\Roaming\Globex\Acme Pad", Vec::new());
    let found = run_pipeline(
        std::slice::from_ref(&target),
        &[target.clone(), other],
        &fs,
        &[ROOT.to_owned()],
    );
    let item =
        by_location(&found, r"C:\Roaming\Globex\Acme Pad").expect("the folder is still listed");
    assert!(
        matches!(
            item.confidence(),
            ConfidenceLevel::Good | ConfidenceLevel::VeryGood
        ),
        "the rating alone would tick it: {item:?}"
    );
    assert!(!item.tickable, "a folder below another app is untickable");
    assert!(ticked_beforehand(&found).is_empty());
}

#[test]
fn an_app_whose_name_is_part_of_anothers() {
    // Sibling: the other app's folder only shares a text
    // prefix with the candidate's name. Whole segments
    // keep the candidate ticked.
    let target = snap("pad", "Acme Pad", "Globex", None);
    let other = snap(
        "pro",
        "Acme Pad Pro",
        "Globex",
        Some(r"C:\Roaming\Acme Pad Pro"),
    );
    let fs = base_fs(
        ROOT,
        vec![
            entry(r"C:\Roaming\Acme Pad"),
            entry(r"C:\Roaming\Acme Pad Pro"),
        ],
    )
    .entry(r"C:\Roaming\Acme Pad", EntryKind::Directory)
    .children(r"C:\Roaming\Acme Pad", Vec::new())
    .entry(r"C:\Roaming\Acme Pad Pro", EntryKind::Directory)
    .children(r"C:\Roaming\Acme Pad Pro", Vec::new());
    let found = run_pipeline(
        std::slice::from_ref(&target),
        &[target.clone(), other],
        &fs,
        &[ROOT.to_owned()],
    );
    assert_eq!(ticked_beforehand(&found), vec![r"C:\Roaming\Acme Pad"]);

    // Below: the other app is installed inside the
    // candidate. The merge drops a folder that holds
    // another installed app (step 5l), so it never
    // reaches the window at all, let alone a tick.
    let other = snap(
        "pro",
        "Acme Pad Pro",
        "Globex",
        Some(r"C:\Roaming\Acme Pad\Pro"),
    );
    let fs = add_folder(
        base_fs(ROOT, vec![entry(r"C:\Roaming\Acme Pad")]),
        r"C:\Roaming\Acme Pad",
        vec![entry(r"C:\Roaming\Acme Pad\Pro")],
    )
    .entry(r"C:\Roaming\Acme Pad\Pro", EntryKind::Directory)
    .children(r"C:\Roaming\Acme Pad\Pro", Vec::new());
    let found = run_pipeline(
        std::slice::from_ref(&target),
        &[target.clone(), other],
        &fs,
        &[ROOT.to_owned()],
    );
    assert!(
        by_location(&found, r"C:\Roaming\Acme Pad").is_none_or(|item| !item.tickable),
        "a folder above another app is never ticked"
    );
    assert!(ticked_beforehand(&found).is_empty());
}

#[test]
fn a_shared_folder() {
    // The candidate sits below the other app's install
    // folder, under a parent named for its publisher:
    // the rating is Very good, but the folder belongs
    // to the other app.
    let target = snap("pad", "Acme Pad", "Vendor", None);
    let other = snap(
        "vendor",
        "Vendor Tool",
        "Vendor",
        Some(r"C:\Roaming\Vendor"),
    );
    let fs = add_folder(
        base_fs(ROOT, vec![entry(r"C:\Roaming\Vendor")]),
        r"C:\Roaming\Vendor",
        vec![entry(r"C:\Roaming\Vendor\Acme Pad")],
    )
    .entry(r"C:\Roaming\Vendor\Acme Pad", EntryKind::Directory)
    .children(r"C:\Roaming\Vendor\Acme Pad", Vec::new());
    let found = run_pipeline(
        std::slice::from_ref(&target),
        &[target.clone(), other],
        &fs,
        &[ROOT.to_owned()],
    );
    let item = by_location(&found, r"C:\Roaming\Vendor\Acme Pad").expect("the folder is listed");
    assert!(
        matches!(
            item.confidence(),
            ConfidenceLevel::Good | ConfidenceLevel::VeryGood
        ),
        "the rating alone would tick it: {item:?}"
    );
    assert!(!item.tickable, "a shared folder is untickable");
    assert!(ticked_beforehand(&found).is_empty());

    // Positive control: the same folder, with no app
    // installed above it, is ticked.
    let other = snap(
        "elsewhere",
        "Elsewhere",
        "Vendor",
        Some(r"C:\Roaming\Elsewhere\Tool"),
    );
    let found = run_pipeline(
        std::slice::from_ref(&target),
        &[target.clone(), other],
        &fs,
        &[ROOT.to_owned()],
    );
    assert_eq!(
        ticked_beforehand(&found),
        vec![r"C:\Roaming\Vendor\Acme Pad"]
    );
}

#[test]
fn a_steam_library() {
    // A single game under steamapps\common is ticked.
    let target = snap(
        "game",
        "Acme Game",
        "Globex",
        Some(r"C:\Steam\steamapps\common\Acme Game"),
    );
    let fs = FakeLeftoverFileSystem::new()
        .entry(r"C:\Steam\steamapps\common\Acme Game", EntryKind::Directory);
    let found = run_pipeline(
        std::slice::from_ref(&target),
        std::slice::from_ref(&target),
        &fs,
        &[],
    );
    assert_eq!(
        ticked_beforehand(&found),
        vec![r"C:\Steam\steamapps\common\Acme Game"]
    );

    // The library root, holding steamapps, is not ticked.
    let target = snap("steam", "Steam", "Valve", Some(r"C:\Steam"));
    let fs = FakeLeftoverFileSystem::new()
        .entry(r"C:\Steam", EntryKind::Directory)
        .children(r"C:\Steam", vec![entry(r"C:\Steam\steamapps")]);
    let found = run_pipeline(
        std::slice::from_ref(&target),
        std::slice::from_ref(&target),
        &fs,
        &[],
    );
    let item = by_location(&found, r"C:\Steam").expect("the library root is still listed");
    assert!(
        matches!(
            item.confidence(),
            ConfidenceLevel::Good | ConfidenceLevel::VeryGood
        ),
        "the rating alone would tick it: {item:?}"
    );
    assert!(!item.tickable, "a Steam library root is untickable");
    assert!(ticked_beforehand(&found).is_empty());

    // Neither is the steamapps folder itself.
    let target = snap("apps", "SteamApps", "Valve", Some(r"C:\Steam\steamapps"));
    let fs = FakeLeftoverFileSystem::new().entry(r"C:\Steam\steamapps", EntryKind::Directory);
    let found = run_pipeline(
        std::slice::from_ref(&target),
        std::slice::from_ref(&target),
        &fs,
        &[],
    );
    let item = by_location(&found, r"C:\Steam\steamapps").expect("steamapps is still listed");
    assert!(!item.tickable, "steamapps is untickable");
    assert!(ticked_beforehand(&found).is_empty());
}

#[test]
fn an_app_installed_directly_into_program_files() {
    let target = snap(
        "pad",
        "Acme Pad",
        "Globex",
        Some(r"C:\Program Files\Acme Pad"),
    );
    let fs =
        FakeLeftoverFileSystem::new().entry(r"C:\Program Files\Acme Pad", EntryKind::Directory);

    // Alone, it is ticked.
    let found = run_pipeline(
        std::slice::from_ref(&target),
        std::slice::from_ref(&target),
        &fs,
        &[],
    );
    assert_eq!(
        ticked_beforehand(&found),
        vec![r"C:\Program Files\Acme Pad"]
    );

    // A sibling whose name only shares a text prefix
    // does not stop it.
    let other = snap(
        "pro",
        "Acme Pad Pro",
        "Globex",
        Some(r"C:\Program Files\Acme Pad Pro"),
    );
    let found = run_pipeline(
        std::slice::from_ref(&target),
        &[target.clone(), other],
        &fs,
        &[],
    );
    assert_eq!(
        ticked_beforehand(&found),
        vec![r"C:\Program Files\Acme Pad"]
    );

    // An app installed inside it drops the folder
    // from the list (step 5l), so it is never ticked.
    let other = snap(
        "inside",
        "Inside Tool",
        "Globex",
        Some(r"C:\Program Files\Acme Pad\Inside Tool"),
    );
    let found = run_pipeline(
        std::slice::from_ref(&target),
        &[target.clone(), other],
        &fs,
        &[],
    );
    assert!(
        by_location(&found, r"C:\Program Files\Acme Pad").is_none_or(|item| !item.tickable),
        "a Program Files folder holding another app is never ticked"
    );
    assert!(ticked_beforehand(&found).is_empty());
}

#[test]
fn a_four_letter_app_name() {
    // A name of 4 characters never matches a folder
    // name, so nothing is found for it at all.
    let fs = base_fs(
        ROOT,
        vec![entry(r"C:\Roaming\Acme"), entry(r"C:\Roaming\AcmePad")],
    )
    .entry(r"C:\Roaming\Acme", EntryKind::Directory)
    .children(r"C:\Roaming\Acme", Vec::new())
    .entry(r"C:\Roaming\AcmePad", EntryKind::Directory)
    .children(r"C:\Roaming\AcmePad", Vec::new());
    let target = snap("acme", "Acme", "Globex", None);
    let found = run_pipeline(
        std::slice::from_ref(&target),
        std::slice::from_ref(&target),
        &fs,
        &[ROOT.to_owned()],
    );
    assert!(
        found.is_empty(),
        "no folder matches a 4-letter name: {found:?}"
    );

    // Positive control: the same folders, for a
    // 7-letter name, find and tick the matching one.
    let target = snap("pad", "AcmePad", "Globex", None);
    let found = run_pipeline(
        std::slice::from_ref(&target),
        std::slice::from_ref(&target),
        &fs,
        &[ROOT.to_owned()],
    );
    assert_eq!(ticked_beforehand(&found), vec![r"C:\Roaming\AcmePad"]);
}

// ---- 2,000 random lists ----------------------------------------------

/// A tiny deterministic generator, so a failing
/// iteration repeats with the same seed.
struct Rng(u64);

impl Rng {
    fn next(&mut self) -> u64 {
        let mut value = self.0;
        value ^= value << 13;
        value ^= value >> 7;
        value ^= value << 17;
        self.0 = value;
        value
    }

    fn below(&mut self, count: usize) -> usize {
        (self.next() % count as u64) as usize
    }
}

const NAMES: &[&str] = &[
    "Acme",
    "Acme Pad",
    "AcmePad",
    "Acme Pad Pro",
    "Globex",
    "Globex Tool",
    "Vendor",
    "Vendor App",
    "Kite",
    "Kite Pro",
    "Nova",
    "Nova Suite",
    "Acme Pad X",
    "Shared",
    "Data",
    "Settings",
];

const PUBLISHERS: &[&str] = &["Globex", "Vendor", "Acme", "Nova", ""];

const SEGMENTS: &[&str] = &[
    "Acme",
    "Acme Pad",
    "Globex",
    "Vendor",
    "Shared",
    "Acme Pad Pro",
    "Kite",
    "Nova",
    "Pro",
    "Suite",
    "common",
    "steamapps",
];

const BASES: &[&str] = &[
    r"C:\Roaming",
    r"C:\Apps",
    r"C:\Program Files",
    r"C:\Steam\steamapps\common",
];

fn random_install(rng: &mut Rng, known: &[String]) -> Option<String> {
    if rng.below(4) == 0 {
        // Unknown install folder, or a shared one: reuse
        // a known install folder so apps end up at,
        // above or below each other.
        if known.is_empty() || rng.below(2) == 0 {
            return None;
        }
        return Some(known[rng.below(known.len())].clone());
    }
    let mut path = BASES[rng.below(BASES.len())].to_owned();
    for _ in 0..rng.below(3) {
        path.push('\\');
        path.push_str(SEGMENTS[rng.below(SEGMENTS.len())]);
    }
    Some(path)
}

fn random_tree(rng: &mut Rng) -> FakeLeftoverFileSystem {
    let mut roots_children: Vec<DirectoryEntry> = Vec::new();
    let mut built: Vec<(String, Vec<DirectoryEntry>)> = Vec::new();
    for _ in 0..1 + rng.below(5) {
        let name = NAMES[rng.below(NAMES.len())];
        let path = format!(r"{ROOT}\{name}");
        if roots_children
            .iter()
            .any(|child: &DirectoryEntry| child.path.eq_ignore_ascii_case(&path))
        {
            continue;
        }
        let mut children: Vec<DirectoryEntry> = Vec::new();
        for _ in 0..rng.below(3) {
            let sub = NAMES[rng.below(NAMES.len())];
            let sub_path = format!(r"{path}\{sub}");
            children.push(entry(&sub_path));
            built.push((sub_path, Vec::new()));
        }
        roots_children.push(entry(&path));
        built.push((path, children));
    }
    // The builder consumes, so set the root first,
    // then each folder.
    let mut fs = FakeLeftoverFileSystem::new()
        .entry(ROOT, EntryKind::Directory)
        .children(ROOT, roots_children);
    for (path, children) in built {
        fs = add_folder(fs, &path, children);
    }
    fs
}

#[test]
fn two_thousand_random_lists_tick_nothing_belonging_to_an_installed_app() {
    let mut rng = Rng(0x9E37_79B9_7F4A_7C15);
    let mut ticked_seen = 0usize;
    let mut untickable_seen = 0usize;
    let mut found_seen = 0usize;
    for iteration in 0..2_000 {
        let app_count = 2 + rng.below(4);
        let mut known: Vec<String> = Vec::new();
        let mut all: Vec<AppSnapshot> = Vec::new();
        for index in 0..app_count {
            let install = random_install(&mut rng, &known);
            if let Some(folder) = &install
                && !known.iter().any(|kept| kept.eq_ignore_ascii_case(folder))
            {
                known.push(folder.clone());
            }
            all.push(snap(
                &format!("app-{index}"),
                NAMES[rng.below(NAMES.len())],
                PUBLISHERS[rng.below(PUBLISHERS.len())],
                install.as_deref(),
            ));
        }
        let target_index = rng.below(all.len());
        let targets = vec![all[target_index].clone()];
        let fs = random_tree(&mut rng);
        let found = run_pipeline(&targets, &all, &fs, &[ROOT.to_owned()]);
        found_seen += found.len();
        untickable_seen += found.iter().filter(|item| !item.tickable).count();
        ticked_seen += ticked_beforehand(&found).len();
        for item in &found {
            assert_eq!(
                item.app_id, targets[0].app.id,
                "iteration {iteration}: a search only reports for its target"
            );
            if item.kind != upkeepme_core::leftovers::LeftoverKind::Folder {
                continue;
            }
            // The strong form: no tickable folder at
            // all, however good its rating, may be at,
            // above or below a still-installed app.
            if item.tickable {
                for other in all.iter().filter(|app| app.app.id != targets[0].app.id) {
                    if let Some(install) = other.app.install_folder.as_known()
                        && !install.trim().is_empty()
                        && (path_is_at_or_below(&item.location, install)
                            || path_is_at_or_below(install, &item.location))
                    {
                        panic!(
                            "iteration {iteration}: tickable folder {} belongs to installed app {} at {}",
                            item.location, other.app.id, install
                        );
                    }
                }
                assert!(
                    !steam_library(&fs, &item.location),
                    "iteration {iteration}: tickable Steam library folder {}",
                    item.location
                );
            }
        }
    }
    assert!(found_seen > 0, "the fuzz found nothing at all");
    assert!(ticked_seen > 0, "the fuzz ticked nothing at all");
    assert!(untickable_seen > 0, "the fuzz unticked nothing at all");
}

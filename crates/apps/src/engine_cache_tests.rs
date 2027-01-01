//! Tests for the saved app list's format and rules.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use upkeepme_core::app::{
    App, AppSource, KnownOrUnknown, RegistryHive, RegistryKeyRef, RegistryView, SizeSource,
    SizeValue,
};

use crate::engine::cache::{CACHE_LIFETIME, CacheRejection, CachedApp, Inventory, decode, encode};

fn now() -> SystemTime {
    UNIX_EPOCH + Duration::from_secs(1_800_000_000)
}

fn apps() -> Vec<App> {
    let mut full = App::from_registry_key(
        RegistryKeyRef {
            hive: RegistryHive::LocalMachine,
            view: RegistryView::View64,
            subkey: "{A-1}".to_owned(),
        },
        KnownOrUnknown::known("Quote \" slash \\ tab\t 日本語 \u{1F600}".to_owned()),
    );
    full.publisher = KnownOrUnknown::known("Zoé & Co".to_owned());
    full.version = KnownOrUnknown::known("1.2.3".to_owned());
    full.size = KnownOrUnknown::known(SizeValue {
        bytes: u64::MAX,
        source: SizeSource::Measured,
    });
    full.install_date = KnownOrUnknown::known(UNIX_EPOCH - Duration::from_secs(86_400));
    full.install_folder = KnownOrUnknown::known(r"C:\Program Files\Acme".to_owned());
    full.uninstall_command = KnownOrUnknown::known("SECRET-COMMAND".to_owned());
    full.quiet_command = KnownOrUnknown::known("SECRET-QUIET".to_owned());
    full.protected = true;
    full.protected_never_unlock = true;
    full.system_component = true;
    full.is_update = true;
    let mut folder = App::from_source(
        AppSource::Unregistered,
        r"D:\Games\Thing",
        KnownOrUnknown::unknown("no name"),
    );
    folder.not_registered = true;
    vec![full, folder]
}

#[test]
fn a_list_reads_back_exactly_for_every_source() {
    let mut list = apps();
    for (index, source) in [
        AppSource::Store,
        AppSource::Steam,
        AppSource::Scoop,
        AppSource::Chocolatey,
        AppSource::WindowsFeature,
    ]
    .into_iter()
    .enumerate()
    {
        list.push(App::from_source(
            source,
            &format!("id {index}"),
            KnownOrUnknown::known("Name".to_owned()),
        ));
    }
    let expected: Vec<CachedApp> = list.iter().map(CachedApp::from).collect();
    let text = encode(&list, "print", now());
    assert_eq!(decode(&text, "print", now()), Ok(expected));
    assert_eq!(
        decode(&encode(&[], "print", now()), "print", now()),
        Ok(Vec::new())
    );
}

#[test]
fn a_saved_row_holds_nothing_that_could_remove_an_app() {
    let text = encode(&apps(), "print", now());
    assert!(!text.contains("SECRET"), "no command may be saved");
    assert!(!text.to_lowercase().contains("command"));
}

#[test]
fn age_limits_are_exact() {
    let text = encode(&apps(), "print", now());
    let at = |time| decode(&text, "print", time).map(|rows| rows.len());
    assert_eq!(at(now()), Ok(2));
    assert_eq!(at(now() + CACHE_LIFETIME - Duration::from_secs(1)), Ok(2));
    assert_eq!(at(now() + CACHE_LIFETIME), Err(CacheRejection::TooOld));
    assert_eq!(
        at(now() - Duration::from_secs(1)),
        Err(CacheRejection::FromTheFuture)
    );
}

#[test]
fn another_version_or_another_set_of_apps_rejects_the_list() {
    let text = encode(&apps(), "print", now());
    assert_eq!(
        decode(&text, "other", now()),
        Err(CacheRejection::AppsChanged)
    );
    let older = text.replacen("\"version\":\"1/", "\"version\":\"0/", 1);
    assert_ne!(older, text);
    assert_eq!(
        decode(&older, "print", now()),
        Err(CacheRejection::OtherVersion)
    );
}

#[test]
fn a_damaged_list_is_rejected_whole() {
    let text = encode(&apps(), "print", now());
    let damaged = |text: &str| {
        matches!(
            decode(text, "print", now()),
            Err(CacheRejection::Damaged(_))
        )
    };
    for (find, put) in [
        ("\"source\":\"folder\"", "\"source\":\"nonsense\""),
        ("\"source\":\"folder\"", "\"other\":\"folder\""),
        ("\"protected\":true", "\"protected\":\"yes\""),
        ("\"measured\":\"folder\"", "\"measured\":\"guess\""),
        (",\"measured\":\"folder\"", ""),
        ("\"publisher\":\"Zoé & Co\"", "\"publisher\":7"),
        ("\"installed\":-86400", "\"installed\":\"soon\""),
        ("\"bytes\":18446744073709551615", "\"bytes\":-1"),
        ("\"saved\":1800000000", "\"saved\":null"),
    ] {
        let changed = text.replacen(find, put, 1);
        assert_ne!(changed, text, "{find} must be in the text");
        assert!(damaged(&changed), "{find} -> {put}");
    }
    let mut twice = apps();
    twice[1].id = twice[0].id.clone();
    assert!(damaged(&encode(&twice, "print", now())), "repeated id");
    for junk in ["", "null", "[]", "{}", "not json", "\u{feff}"] {
        assert!(decode(junk, "print", now()).is_err(), "{junk:?}");
    }
}

#[test]
fn a_list_cut_short_anywhere_is_rejected_and_never_panics() {
    let text = encode(&apps(), "print", now());
    let end = text.trim_end().len();
    for cut in (0..end).filter(|cut| text.is_char_boundary(*cut)) {
        assert!(decode(&text[..cut], "print", now()).is_err(), "cut {cut}");
    }
}

#[test]
fn the_fingerprint_notices_every_change_and_ignores_order() {
    let names = |names: &[&str]| Some(names.iter().map(|name| (*name).to_owned()).collect());
    let print = |registry: &[&str], store: &[&str]| {
        Inventory {
            registry: names(registry),
            store: names(store),
        }
        .fingerprint()
        .expect("complete")
    };
    let base = print(&["a", "b"], &["x"]);
    assert_eq!(base, print(&["B", "a"], &["X"]));
    for (registry, store) in [
        (&["a"][..], &["x"][..]),
        (&["a", "b", "c"], &["x"]),
        (&["a", "b"], &["y"]),
        (&["a", "b"], &[]),
        (&["ab"], &["x"]),
        (&["a", "b", "x"], &[]),
    ] {
        assert_ne!(base, print(registry, store), "{registry:?} {store:?}");
    }
}

#[test]
fn a_ten_thousand_character_and_a_right_to_left_name_round_trip() {
    let mut list = apps();
    let mut long = App::from_source(
        AppSource::Steam,
        "long",
        KnownOrUnknown::known(format!("{} A", "A".repeat(9_999))),
    );
    long.publisher = KnownOrUnknown::known("تطبيق".to_owned());
    list.push(long);
    let expected: Vec<CachedApp> = list.iter().map(CachedApp::from).collect();
    let text = encode(&list, "print", now());
    assert_eq!(decode(&text, "print", now()), Ok(expected));
}

#[test]
fn the_fingerprint_separates_name_boundaries() {
    let print = |registry: &[&str], store: &[&str]| {
        Inventory {
            registry: Some(registry.iter().map(|name| (*name).to_owned()).collect()),
            store: Some(store.iter().map(|name| (*name).to_owned()).collect()),
        }
        .fingerprint()
        .expect("complete")
    };
    assert_ne!(print(&["ab", "c"], &["x"]), print(&["a", "bc"], &["x"]));
}

#[test]
fn an_incomplete_inventory_has_no_fingerprint() {
    let some = || Some(vec!["a".to_owned()]);
    for (registry, store) in [(None, some()), (some(), None), (None, None)] {
        assert_eq!(Inventory { registry, store }.fingerprint(), None);
    }
}

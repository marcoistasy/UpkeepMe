//! Store package names and the lookup. Nothing is removed: the
//! one call that could is made only with names it must refuse.

use crate::store_removal::{is_full_package_name, look_up_store_package, start_store_removal};

#[test]
fn only_a_full_package_name_is_accepted() {
    for name in [
        "Acme.Player_1.2.3.0_x64__8wekyb3d8bbwe",
        "Acme.Player_1.2.3.0_neutral_split.scale-100_8wekyb3d8bbwe",
        "Acme-Player_1.0.0.0_neutral_~_8wekyb3d8bbwe",
    ] {
        assert!(is_full_package_name(name), "{name}");
    }
    for name in [
        "",
        "Acme.Player",
        "Acme.Player_8wekyb3d8bbwe",
        "Acme.*_1.2.3.0_x64__8wekyb3d8bbwe",
        "Acme Player_1.2.3.0_x64__8wekyb3d8bbwe",
        "_1.2.3.0_x64__8wekyb3d8bbwe",
        "Acme.Player_1.2.3.0_x64__",
        "Acme.Player_1.2.3.0_x64__8wekyb3d8bbwe_more",
        "Acme.Player_1.2.3.0_x64__8wekyb3d8bbwe\0",
    ] {
        assert!(!is_full_package_name(name), "{name:?}");
        assert!(start_store_removal(name).is_err(), "{name:?}");
    }
}

#[test]
fn real_lookup_finds_a_package_that_is_there_and_not_one_that_is_not() {
    let invented = "Acme.NoSuchApp_1.0.0.0_x64__8wekyb3d8bbwe";
    let nothing = look_up_store_package(invented).expect("list packages");
    assert!(nothing.package.is_none());
    println!("real packages: {}", nothing.names.len());
    let odd = nothing
        .names
        .iter()
        .filter(|name| !is_full_package_name(name));
    println!("real names we would refuse: {}", odd.count());
    if let Some(name) = nothing.names.first() {
        let found = look_up_store_package(name).expect("read a package");
        assert_eq!(
            found.package.map(|package| package.package_name).as_ref(),
            Some(name)
        );
    }
}

use crate::arguments::{Arguments, is_our_app};

const PIPE: &str = "upkeepme-0123456789abcdef0123456789abcdef";

fn read(given: &[&str]) -> Option<Arguments> {
    Arguments::read(given.iter().map(|word| (*word).to_owned()))
}

#[test]
fn only_the_apps_own_way_of_starting_it_is_understood() {
    assert_eq!(
        read(&["--pipe", PIPE, "--app", "4242"]),
        Some(Arguments {
            pipe: PIPE.to_owned(),
            app: 4242
        })
    );
    for given in [
        &[][..],
        &["--pipe", PIPE],
        &["--app", "4242", "--pipe", PIPE],
        &["--pipe", PIPE, "--app", "4242", "--more"],
        &["--pipe", "other", "--app", "4242"],
        &["--pipe", PIPE, "--app", "0"],
        &["--pipe", PIPE, "--app", "-1"],
        &["--pipe", PIPE, "--app", ""],
        &[r"C:\Acme\un.exe", "/S", "--app", "1"],
    ] {
        assert_eq!(read(given), None, "{given:?}");
    }
}

#[test]
fn only_the_app_beside_it_is_ours() {
    let helper = r"C:\Program Files\UpkeepMe\upkeepme-helper.exe";
    assert!(is_our_app(
        r"c:\program files\upkeepme\UpkeepMe.exe",
        helper
    ));
    for other in [
        r"C:\Program Files\UpkeepMe\other.exe",
        r"C:\Users\Sam\upkeepme.exe",
        r"C:\Program Files\UpkeepMe\sub\upkeepme.exe",
        "upkeepme.exe",
        "",
    ] {
        assert!(!is_our_app(other, helper), "{other}");
    }
    assert!(!is_our_app("upkeepme.exe", "upkeepme-helper.exe"));
}

#[test]
fn a_release_helper_runs_only_from_program_files() {
    // `in_an_admin_folder` is the shared `platform` check in a
    // release build.
    for path in [
        r"C:\Program Files\UpkeepMe\upkeepme-helper.exe",
        r"C:\Program Files (x86)\UpkeepMe\upkeepme-helper.exe",
        r"c:\program files\upkeepme-helper.exe",
    ] {
        assert!(platform::in_program_files(path), "{path}");
    }
    for path in [
        r"C:\Users\Sam\upkeepme-helper.exe",
        r"C:\Program Files",
        r"C:\Program Files Extra\upkeepme-helper.exe",
        r"D:\Program Files\upkeepme-helper.exe",
    ] {
        assert!(!platform::in_program_files(path), "{path}");
    }
}

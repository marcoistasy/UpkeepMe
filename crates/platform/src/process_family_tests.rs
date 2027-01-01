//! Real processes, started and followed. Every program here is
//! this test program itself, asked to play a harmless part: the
//! `part_...` tests below. They are ignored in a normal run.

use std::time::{Duration, Instant};

use crate::process_family::{ProcessFamily, mutex_exists, start_family, system_folder};

/// Starts this test program as one of the parts below.
fn play(part: &str) -> ProcessFamily {
    let program = std::env::current_exe().expect("own path");
    let arguments = format!("process_family_tests::{part} --exact --ignored --nocapture");
    start_family(program.to_str().expect("a text path"), &arguments).expect("start a part")
}

fn wait_until(what: &str, mut done: impl FnMut() -> bool) {
    let started = Instant::now();
    while !done() {
        assert!(started.elapsed() < Duration::from_secs(20), "{what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// Only when `play` asked for it, so that running every ignored
/// test does no harm.
fn asked_for() -> bool {
    let arguments: Vec<String> = std::env::args().collect();
    arguments.iter().any(|argument| argument == "--exact")
        && arguments
            .iter()
            .any(|argument| argument.contains("::part_"))
}

#[test]
#[ignore = "a part played for another test"]
fn part_exits_with_seven() {
    if asked_for() {
        std::process::exit(7);
    }
}

#[test]
#[ignore = "a part played for another test"]
fn part_exits_with_still_active() {
    if asked_for() {
        std::process::exit(259);
    }
}

#[test]
#[ignore = "a part played for another test"]
fn part_sleeps() {
    if asked_for() {
        std::thread::sleep(Duration::from_secs(60));
    }
}

#[test]
#[ignore = "a part played for another test"]
fn part_sleeps_briefly() {
    if asked_for() {
        // Long enough to be seen on a busy PC.
        std::thread::sleep(Duration::from_secs(4));
    }
}

#[test]
#[ignore = "a part played for another test"]
#[allow(clippy::disallowed_methods)]
fn part_leaves_a_child_behind() {
    // What an NSIS uninstaller does.
    if asked_for() {
        std::process::Command::new(std::env::current_exe().expect("own path"))
            .args([
                "process_family_tests::part_sleeps_briefly",
                "--exact",
                "--ignored",
            ])
            .spawn()
            .expect("start a child");
        std::process::exit(0);
    }
}

#[test]
#[ignore = "a part played for another test"]
fn part_keeps_busy() {
    if asked_for() {
        let started = Instant::now();
        let mut number = 1u64;
        while started.elapsed() < Duration::from_secs(5) {
            number = std::hint::black_box(number.wrapping_mul(31).wrapping_add(7));
        }
    }
}

#[test]
fn a_programs_exit_code_is_read() {
    let family = play("part_exits_with_seven");
    wait_until("it ends", || family.members().expect("members").is_empty());
    assert_eq!(family.exit_code().expect("exit code"), Some(7));
}

#[test]
fn the_exit_code_that_means_still_running_is_read_as_an_end() {
    let family = play("part_exits_with_still_active");
    wait_until("it ends", || {
        family.exit_code().expect("exit code") == Some(259)
    });
}

#[test]
fn a_child_that_outlives_its_parent_is_still_followed() {
    let family = play("part_leaves_a_child_behind");
    // Windows can list the first one for a moment after it gave
    // its exit code, so the two are waited for together.
    let mut left = Vec::new();
    wait_until("the first one ends and only its child is left", || {
        left = family.members().expect("members");
        family.exit_code().expect("exit code").is_some() && left.len() == 1
    });
    let own = std::env::current_exe().expect("own path");
    let own = own.file_name().and_then(|name| name.to_str());
    assert_eq!(left[0].name.as_deref(), own);
    wait_until("the child ends too", || {
        family.members().expect("members").is_empty()
    });
}

#[test]
fn ending_a_family_ends_every_member() {
    let family = play("part_sleeps");
    wait_until("it runs", || family.members().expect("members").len() == 1);
    assert_eq!(family.exit_code().expect("exit code"), None);
    family.end().expect("end it");
    wait_until("it is gone", || {
        family.members().expect("members").is_empty()
    });
    assert!(family.exit_code().expect("exit code").is_some());
}

#[test]
fn letting_go_does_not_end_the_program() {
    let family = play("part_sleeps_briefly");
    let id = family.members().expect("members")[0].id;
    drop(family);
    // Still running, so Windows still knows its name.
    assert!(super::process_family::process_name(id).is_some());
}

#[test]
fn a_busy_program_and_an_idle_one_can_be_told_apart() {
    let measure = |part: &str| {
        let family = play(part);
        // Starting up is work too, so let that pass.
        std::thread::sleep(Duration::from_millis(700));
        let before = family.usage().expect("usage").processor;
        std::thread::sleep(Duration::from_millis(1000));
        let used = family.usage().expect("usage").processor - before;
        family.end().expect("end it");
        used
    };
    let (busy, idle) = (measure("part_keeps_busy"), measure("part_sleeps"));
    assert!(busy > Duration::from_millis(100), "{busy:?}");
    assert!(idle < Duration::from_millis(50), "{idle:?}");
}

#[test]
fn only_a_full_path_to_a_program_is_started() {
    for program in [
        "",
        "cmd.exe",
        r"..\tool.exe",
        r"\\server\share\tool.exe",
        r"C:\Acme\run.bat",
        r"C:\Acme\run",
        "C:\\Acme\\a\"b.exe",
        "C:\\Acme\\a\0b.exe",
    ] {
        assert!(start_family(program, "").is_err(), "{program}");
    }
    let missing = start_family(r"C:\No Such Folder\tool.exe", "/S");
    assert!(missing.is_err_and(|err| err.code().is_some()));
    let own = std::env::current_exe().expect("own path");
    let own = own.to_str().expect("a text path");
    assert!(start_family(own, "a\0b").is_err());
    assert!(start_family(own, &"x".repeat(40_000)).is_err());
}

#[test]
fn a_mutex_nobody_made_does_not_exist() {
    assert!(!mutex_exists(r"Local\upkeepme-no-such-mutex"));
}

#[test]
fn a_mutex_made_by_this_test_exists_until_it_is_let_go() {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::CreateMutexW;
    use windows::core::PCWSTR;
    let name = crate::wide(r"Local\upkeepme-test-mutex");
    // unsafe: `name` is NUL-terminated and outlives the call.
    let mutex = unsafe { CreateMutexW(None, false, PCWSTR::from_raw(name.as_ptr())) }
        .expect("make a test mutex");
    assert!(mutex_exists(r"Local\upkeepme-test-mutex"));
    // unsafe: this test owns the handle and closes it once.
    unsafe { CloseHandle(mutex) }.expect("close the test mutex");
    assert!(!mutex_exists(r"Local\upkeepme-test-mutex"));
}

#[test]
fn the_system_folder_is_real() {
    let folder = system_folder().expect("system folder");
    assert!(std::path::Path::new(&folder).is_dir(), "{folder}");
}

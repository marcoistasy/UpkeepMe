//! The channel between the app and its helper, with both ends in
//! this test program.

use std::io::Write;
use std::time::{Duration, Instant};

use crate::elevation::{is_elevated, known_places, start_elevated};
use crate::pipe::{LONGEST, Pipe, PipeServer, Received, is_pipe_name};

const SOON: Duration = Duration::from_millis(100);
const LATER: Duration = Duration::from_secs(10);

fn own_id() -> u32 {
    std::process::id()
}

/// The app's end and the helper's end.
fn pair() -> (Pipe, Pipe) {
    let server = PipeServer::new().expect("make the pipe");
    let name = server.name().to_owned();
    std::thread::scope(|scope| {
        let helper = scope.spawn(move || Pipe::connect(&name, own_id()).expect("connect"));
        let app = server.accept(own_id(), LATER).expect("accept");
        let (helper, program) = helper.join().expect("the other end");
        let own = std::env::current_exe().expect("own path");
        let own = own
            .file_name()
            .and_then(|name| name.to_str())
            .expect("name");
        assert!(program.ends_with(own), "{program}");
        (app, helper)
    })
}

fn said(text: &str) -> Received {
    Received::Message(text.to_owned())
}

#[test]
fn messages_arrive_whole_and_in_order_both_ways() {
    let (app, helper) = pair();
    app.send("one").expect("send");
    app.send("two \u{65e5}\u{672c}\n\t").expect("send");
    helper.send("three").expect("send");
    assert_eq!(helper.receive(Some(LATER)), said("one"));
    assert_eq!(
        helper.receive(Some(LATER)),
        said("two \u{65e5}\u{672c}\n\t")
    );
    assert_eq!(app.receive(Some(LATER)), said("three"));
}

#[test]
fn a_side_can_send_while_it_waits_for_a_message() {
    // With an ordinary handle, this would wait forever.
    let (app, helper) = pair();
    std::thread::scope(|scope| {
        let waiting = scope.spawn(|| helper.receive(None));
        std::thread::sleep(SOON);
        helper.send("still here").expect("send while waiting");
        assert_eq!(app.receive(Some(LATER)), said("still here"));
        app.send("good").expect("send");
        assert_eq!(waiting.join().expect("the reader"), said("good"));
    });
}

#[test]
fn nothing_yet_is_not_the_end() {
    let (app, helper) = pair();
    let started = Instant::now();
    assert_eq!(app.receive(Some(SOON)), Received::Nothing);
    assert!(started.elapsed() < LATER);
    helper.send("late").expect("send");
    assert_eq!(app.receive(Some(LATER)), said("late"));
}

#[test]
fn a_closed_end_is_noticed_by_a_waiting_reader() {
    let (app, helper) = pair();
    std::thread::scope(|scope| {
        let waiting = scope.spawn(|| helper.receive(None));
        std::thread::sleep(SOON);
        drop(app);
        assert_eq!(waiting.join().expect("the reader"), Received::Closed);
    });
    assert_eq!(helper.receive(Some(SOON)), Received::Closed);
    assert!(helper.send("anyone?").is_err());
}

#[test]
fn a_long_message_arrives_and_a_longer_one_is_not_sent() {
    let (app, helper) = pair();
    let long = "x".repeat(LONGEST);
    std::thread::scope(|scope| {
        scope.spawn(|| app.send(&long).expect("send"));
        assert_eq!(helper.receive(Some(LATER)), said(&long));
    });
    assert!(app.send(&"x".repeat(LONGEST + 1)).is_err());
    assert!(app.send("").is_err());
}

#[test]
fn only_the_expected_process_may_connect() {
    let server = PipeServer::new().expect("make the pipe");
    let name = server.name().to_owned();
    assert!(
        Pipe::connect(&name, own_id() + 4).is_err(),
        "the helper checks whose pipe it is"
    );
    let server = PipeServer::new().expect("make the pipe");
    let name = server.name().to_owned();
    std::thread::scope(|scope| {
        let _helper = scope.spawn(move || Pipe::connect(&name, own_id()));
        assert!(
            server.accept(own_id() + 4, LATER).is_err(),
            "the app checks who connected"
        );
    });
}

#[test]
fn a_helper_that_never_comes_is_given_up_on() {
    let server = PipeServer::new().expect("make the pipe");
    let started = Instant::now();
    assert!(server.accept(own_id(), SOON).is_err());
    assert!(started.elapsed() < LATER);
}

#[test]
fn names_are_random_and_nothing_else_is_opened() {
    let (one, two) = (PipeServer::new(), PipeServer::new());
    let (one, two) = (one.expect("make"), two.expect("make"));
    assert_ne!(one.name(), two.name());
    assert!(is_pipe_name(one.name()));
    for name in [
        "",
        "upkeepme-",
        "upkeepme-0123456789abcdef0123456789abcde",
        "upkeepme-0123456789ABCDEF0123456789ABCDEF",
        "upkeepme-0123456789abcdef0123456789abcde/",
        "other-0123456789abcdef0123456789abcdef",
        r"..\upkeepme-0123456789abcdef0123456789abcdef",
    ] {
        assert!(!is_pipe_name(name), "{name}");
        assert!(Pipe::connect(name, own_id()).is_err(), "{name}");
    }
}

#[test]
fn bytes_that_are_not_a_message_close_the_channel() {
    for bytes in [
        // A length of zero, one that is far too long, and text
        // that is not UTF-8.
        &[0u8, 0, 0, 0][..],
        &[255, 255, 255, 255],
        &[2, 0, 0, 0, 0xff, 0xfe],
    ] {
        let server = PipeServer::new().expect("make the pipe");
        let path = format!(r"\\.\pipe\{}", server.name());
        std::thread::scope(|scope| {
            scope.spawn(move || {
                let mut raw = std::fs::File::options()
                    .read(true)
                    .write(true)
                    .open(path)
                    .expect("open");
                raw.write_all(bytes).expect("write");
                std::thread::sleep(SOON * 5);
            });
            let app = server.accept(own_id(), LATER).expect("accept");
            assert_eq!(app.receive(Some(LATER)), Received::Closed, "{bytes:?}");
            assert_eq!(app.receive(Some(LATER)), Received::Closed);
        });
    }
}

#[test]
fn real_rights_and_places_can_be_read() {
    println!("real elevated: {}", is_elevated().expect("our rights"));
    let places = known_places().expect("the folders");
    assert!(std::path::Path::new(&places.windows).is_dir());
    for folder in &places.program_files {
        assert!(std::path::Path::new(folder).is_dir(), "{folder}");
    }
}

#[test]
fn only_a_full_path_to_a_program_reaches_the_prompt() {
    // Every one of these is refused before Windows is asked, so
    // no prompt can appear.
    for program in ["", "cmd.exe", r"..\a.exe", r"\\server\a.exe", r"C:\a.bat"] {
        assert!(start_elevated(program, "", 0).is_err(), "{program}");
    }
    assert!(start_elevated(r"C:\a.exe", "a\0b", 0).is_err());
}

#[test]
fn a_command_line_too_long_for_windows_is_refused_before_the_prompt() {
    // `start_family` refuses a line over 32,767 characters
    // before starting anything. `start_elevated` must do the
    // same: a command that Windows would truncate must never
    // reach the prompt.
    let too_long = " ".repeat(32_768);
    assert!(start_elevated(r"C:\a.exe", &too_long, 0).is_err());
    assert!(start_elevated(r"C:\a.exe", &format!("x{too_long}"), 0).is_err());
}

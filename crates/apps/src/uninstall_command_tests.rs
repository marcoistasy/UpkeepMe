//! What would be started for an uninstall entry. Every app and
//! path here is invented; nothing is started.

use std::cell::Cell;
use std::collections::{HashMap, HashSet};

use crate::uninstall::command::{
    Files, How, Installer, Launch, NoLaunch, Registered, Style, plan_launch,
};

const CODE: &str = "{12345678-9ABC-DEF0-1234-56789ABCDEF0}";
const MSIEXEC: &str = r"C:\Windows\System32\msiexec.exe";

#[derive(Default)]
pub(crate) struct FakeFiles {
    files: HashSet<String>,
    nsis: HashSet<String>,
    variables: HashMap<String, String>,
    /// Pretend the system folder cannot be read.
    pub(crate) windows_unknown: Cell<bool>,
}

impl FakeFiles {
    pub(crate) fn with(files: &[&str]) -> Self {
        let mut all: HashSet<String> = files.iter().map(|file| file.to_lowercase()).collect();
        all.insert(MSIEXEC.to_lowercase());
        Self {
            files: all,
            ..Self::default()
        }
    }

    fn nsis(mut self, file: &str) -> Self {
        self.files.insert(file.to_lowercase());
        self.nsis.insert(file.to_lowercase());
        self
    }

    fn with_variable(mut self, name: &str, value: &str) -> Self {
        self.variables.insert(name.to_owned(), value.to_owned());
        self
    }
}

impl Files for FakeFiles {
    fn is_file(&self, path: &str) -> bool {
        self.files.contains(&path.to_lowercase())
    }
    fn has_nsis_mark(&self, path: &str) -> bool {
        self.nsis.contains(&path.to_lowercase())
    }
    fn variable(&self, name: &str) -> Option<String> {
        self.variables.get(name).cloned()
    }
    fn system_folder(&self) -> Option<String> {
        (!self.windows_unknown.get()).then(|| r"C:\Windows\System32".to_owned())
    }
}

pub(crate) fn entry(uninstall: &str) -> Registered {
    Registered {
        key_name: "Acme".to_owned(),
        name: Some("Acme".to_owned()),
        uninstall: Some(uninstall.to_owned()),
        ..Registered::default()
    }
}

fn quiet(uninstall: &str, files: &FakeFiles) -> Result<Launch, NoLaunch> {
    plan_launch(&entry(uninstall), Style::Quiet, files)
}

fn parts(launch: Result<Launch, NoLaunch>) -> (String, String, Installer, How) {
    let launch = launch.expect("a launch");
    (
        launch.program,
        launch.arguments,
        launch.installer,
        launch.how,
    )
}

fn is_refused(launch: Result<Launch, NoLaunch>) -> bool {
    matches!(launch, Err(NoLaunch::Refused { .. }))
}

fn is_missing(launch: Result<Launch, NoLaunch>) -> bool {
    matches!(launch, Err(NoLaunch::ProgramMissing { .. }))
}

#[test]
fn an_msi_entry_always_becomes_one_fixed_command() {
    let files = FakeFiles::default_with_msiexec();
    let expected = format!("/x {CODE} /passive REBOOT=ReallySuppress /norestart");
    // `/I` would open repair or change instead of removing.
    for command in [
        format!("MsiExec.exe /I{CODE}"),
        format!("MsiExec.exe /X{CODE}"),
        format!("msiexec /i {} EXTRA=1", CODE.to_lowercase()),
    ] {
        let mut app = entry(&command);
        for key_name in [CODE, "Acme"] {
            app.key_name = key_name.to_owned();
            assert_eq!(
                parts(plan_launch(&app, Style::Quiet, &files)),
                (
                    MSIEXEC.to_owned(),
                    expected.clone(),
                    Installer::Msi,
                    How::Quietly
                ),
                "{command}"
            );
        }
    }
}

impl FakeFiles {
    fn default_with_msiexec() -> Self {
        Self::with(&[])
    }
}

#[test]
fn an_msi_entry_is_told_by_its_flag_or_its_command_never_by_its_name_alone() {
    let files = FakeFiles::with(&[r"C:\Acme\setup.exe"]);
    let mut app = entry(r"C:\Acme\setup.exe /remove");
    app.key_name = CODE.to_owned();
    assert_eq!(
        parts(plan_launch(&app, Style::Quiet, &files)).2,
        Installer::Other,
        "a bundle also has a code for its key's name"
    );
    app.windows_installer = true;
    assert_eq!(
        parts(plan_launch(&app, Style::Quiet, &files)).2,
        Installer::Msi
    );
    // The flag without a code in the key's name: which product it
    // is is not known, so the entry's own command is used.
    app.key_name = "Acme".to_owned();
    app.uninstall = Some(format!(r"C:\Acme\setup.exe {CODE}"));
    assert_eq!(
        parts(plan_launch(&app, Style::Quiet, &files)).2,
        Installer::Other
    );
}

#[test]
fn an_unquoted_path_with_spaces_never_runs_a_shorter_one() {
    let real = r"C:\Program Files\Acme App\un.exe";
    let planted = r"C:\Program.exe";
    let command = format!("{real} /remove now");
    let both = FakeFiles::with(&[real, planted]);
    let (program, arguments, ..) = parts(quiet(&command, &both));
    assert_eq!(
        (program.as_str(), arguments.as_str()),
        (real, "/remove now")
    );
    // Even with the real one gone, the planted one must not run.
    assert!(is_missing(quiet(&command, &FakeFiles::with(&[planted]))));
}

#[test]
fn the_longest_beginning_that_is_a_program_wins() {
    // A folder may be named like a program.
    let (short, long) = (r"C:\Acme\tool.exe", r"C:\Acme\tool.exe files\un.exe");
    let files = FakeFiles::with(&[short, long]);
    let found = parts(quiet(&format!("{long} /x"), &files));
    assert_eq!((found.0.as_str(), found.1.as_str()), (long, "/x"));
    let found = parts(quiet(&format!("{short} files"), &files));
    assert_eq!((found.0.as_str(), found.1.as_str()), (short, "files"));
}

#[test]
fn a_quoted_path_is_taken_exactly() {
    let program = r"C:\Program Files\Acme\un.exe";
    let files = FakeFiles::with(&[program, r"C:\Program Files\Acme\un.exe x.exe"]);
    for (command, arguments) in [
        (format!("\"{program}\""), ""),
        (format!("\"{program}\" /a \"b c\""), "/a \"b c\""),
        (format!("\"{program}\"/a"), "/a"),
        (format!("  \"{program}\"   /a  "), "/a"),
    ] {
        let found = parts(quiet(&command, &files));
        assert_eq!((found.0.as_str(), found.1.as_str()), (program, arguments));
    }
    assert!(is_refused(quiet(&format!("\"{program}"), &files)));
    assert!(is_missing(quiet("\"C:\\Gone\\un.exe\" /S", &files)));
}

#[test]
fn quotes_in_the_wrong_place_never_start_the_wrong_program() {
    let program = r"C:\Program Files\Acme\un.exe";
    let files = FakeFiles::with(&[program]);
    // A quote that opens but never closes, a quote around the
    // arguments instead of the program, and a doubled quote
    // before the program: none may start the program, and none
    // may panic. Each ends in a refusal or a missing program,
    // with words, never a launch of something else.
    for command in [
        format!("\"{program} /S"),
        format!("{program} \"/S\""),
        format!("\"\"{program}\" /S"),
        format!("{program}\"/S"),
        format!("\"{program}\"\" /S"),
    ] {
        assert!(
            plan_launch(&entry(&command), Style::Quiet, &files).is_err(),
            "{command}"
        );
        assert!(
            plan_launch(&entry(&command), Style::OwnWindow, &files).is_err(),
            "{command}"
        );
    }
    // The one placement that is right still launches.
    let found = parts(quiet(&format!("\"{program}\" /S"), &files));
    assert_eq!((found.0.as_str(), found.1.as_str()), (program, "/S"));
}

#[test]
fn variables_are_filled_in_first() {
    let files =
        FakeFiles::with(&[r"C:\Apps\Acme One\un.exe"]).with_variable("ACME", r"C:\Apps\Acme One");
    let found = parts(quiet(r"%ACME%\un.exe /x", &files));
    assert_eq!(
        (found.0.as_str(), found.1.as_str()),
        (r"C:\Apps\Acme One\un.exe", "/x")
    );
    assert!(quiet(r"%NOBODY%\un.exe /x", &files).is_err());
}

#[test]
fn a_program_without_a_folder_is_only_looked_for_in_windows() {
    let files = FakeFiles::with(&[
        r"C:\Windows\System32\rundll32.exe",
        r"C:\Windows\helper.exe",
    ])
    .with_variable("PATH", r"C:\Tools");
    let found = parts(quiet(r"RunDll32 C:\Acme\a.dll,Uninstall", &files));
    assert_eq!(found.0, r"C:\Windows\System32\RunDll32.exe");
    assert_eq!(found.1, r"C:\Acme\a.dll,Uninstall");
    assert_eq!(
        parts(quiet("helper.exe", &files)).0,
        r"C:\Windows\helper.exe"
    );
    assert!(is_missing(quiet("tool.exe /S", &files)));
}

#[test]
fn winget_is_found_in_its_one_place() {
    let place = r"C:\Users\Sam\AppData\Local\Microsoft\WindowsApps\winget.exe";
    let files =
        FakeFiles::with(&[place]).with_variable("LOCALAPPDATA", r"C:\Users\Sam\AppData\Local");
    let found = parts(quiet("winget uninstall --product-code Acme.Tool", &files));
    assert_eq!(found.0, place);
    assert_eq!(found.1, "uninstall --product-code Acme.Tool");
}

#[test]
fn anything_that_is_not_a_plain_local_program_is_refused() {
    let files = FakeFiles::with(&[
        r"C:\Acme\remove.bat",
        r"C:\Acme\remove now.cmd",
        r"\\server\share\un.exe",
        r"Acme\un.exe",
    ]);
    for command in [
        r"C:\Acme\remove.bat",
        r"C:\Acme\remove now.cmd /x",
        "\"C:\\Acme\\remove.bat\" /x",
        r"\\server\share\un.exe /S",
        r"Acme\un.exe",
        r"..\un.exe",
        "C:un.exe",
        "C:\\Acme\\un.exe\0 /S",
    ] {
        assert!(is_refused(quiet(command, &files)), "{command:?}");
    }
}

#[test]
fn an_entry_without_a_command_says_so() {
    let files = FakeFiles::default_with_msiexec();
    for command in ["", "   "] {
        assert_eq!(quiet(command, &files), Err(NoLaunch::NoCommand));
    }
    let none = Registered::default();
    assert_eq!(
        plan_launch(&none, Style::Quiet, &files),
        Err(NoLaunch::NoCommand)
    );
    assert_eq!(
        plan_launch(&none, Style::OwnWindow, &files),
        Err(NoLaunch::NoCommand)
    );
}

#[test]
fn the_registered_quiet_command_is_used_as_it_is() {
    let files = FakeFiles::with(&[r"C:\Acme\un.exe"]).nsis(r"C:\Acme\q.exe");
    let mut app = entry(r"C:\Acme\un.exe");
    app.quiet = Some(r"C:\Acme\q.exe --hush".to_owned());
    assert_eq!(
        parts(plan_launch(&app, Style::Quiet, &files)),
        (
            r"C:\Acme\q.exe".to_owned(),
            "--hush".to_owned(),
            Installer::Nsis,
            How::Quietly
        )
    );
    // Broken, so the normal one is used.
    app.quiet = Some(r"C:\Gone\q.exe --hush".to_owned());
    let found = parts(plan_launch(&app, Style::Quiet, &files));
    assert_eq!(
        (found.0.as_str(), found.3),
        (r"C:\Acme\un.exe", How::OwnWindow)
    );
}

#[test]
fn inno_setup_gets_its_switches_only_with_its_data_file() {
    let program = r"C:\Acme\unins000.exe";
    let with_data = FakeFiles::with(&[program, r"C:\Acme\unins000.dat"]);
    let found = parts(quiet(&format!("\"{program}\""), &with_data));
    assert_eq!(found.1, "/SILENT /SUPPRESSMSGBOXES /NORESTART");
    assert_eq!((found.2, found.3), (Installer::Inno, How::Quietly));
    // Not added a second time.
    let found = parts(quiet(&format!("\"{program}\" /VerySilent"), &with_data));
    assert_eq!((found.1.as_str(), found.3), ("/VerySilent", How::Quietly));
    let without = FakeFiles::with(&[program]);
    let found = parts(quiet(program, &without));
    assert_eq!((found.1.as_str(), found.2), ("", Installer::Other));
    for name in ["unins00.exe", "unins0000.exe", "uninsabc.exe"] {
        let program = format!(r"C:\Acme\{name}");
        let data = program.replace(".exe", ".dat");
        let files = FakeFiles::with(&[&program, &data]);
        assert_eq!(parts(quiet(&program, &files)).2, Installer::Other, "{name}");
    }
}

#[test]
fn nsis_gets_its_switch_only_when_the_file_says_it_is_nsis() {
    let program = r"C:\Acme\uninstall.exe";
    let nsis = FakeFiles::default_with_msiexec().nsis(program);
    let found = parts(quiet(program, &nsis));
    assert_eq!(
        (found.1.as_str(), found.2, found.3),
        ("/S", Installer::Nsis, How::Quietly)
    );
    let found = parts(quiet(&format!("{program} /allusers"), &nsis));
    assert_eq!(found.1, "/allusers /S");
    for given in ["/S", "-s", "/quiet", "--x /Q"] {
        let found = parts(quiet(&format!("{program} {given}"), &nsis));
        assert_eq!((found.1.as_str(), found.3), (given, How::Quietly));
    }
    let other = FakeFiles::with(&[program]);
    let found = parts(quiet(program, &other));
    assert_eq!((found.1.as_str(), found.3), ("", How::OwnWindow));
}

#[test]
fn the_steam_client_keeps_its_warning() {
    let program = r"C:\Steam\uninstall.exe";
    let files = FakeFiles::with(&[r"C:\Steam\steam.exe"]).nsis(program);
    let mut app = entry(program);
    app.name = Some("Steam".to_owned());
    let found = parts(plan_launch(&app, Style::Quiet, &files));
    assert_eq!((found.1.as_str(), found.3), ("", How::OwnWindow));
    // Another app beside it is not Steam.
    app.name = Some("Acme".to_owned());
    assert_eq!(parts(plan_launch(&app, Style::Quiet, &files)).1, "/S");
}

#[test]
fn a_steam_game_is_handed_to_steam() {
    let files = FakeFiles::with(&[r"C:\Steam\steam.exe"]);
    let game = |arguments: &str| {
        parts(quiet(
            &format!("\"C:\\Steam\\steam.exe\" {arguments}"),
            &files,
        ))
    };
    assert_eq!(game("steam://uninstall/440").3, How::HandledBySteam);
    for other in [
        "steam://uninstall/",
        "steam://uninstall/4x",
        "steam://run/440",
        "",
    ] {
        assert_eq!(game(other).2, Installer::Other, "{other}");
    }
}

#[test]
fn its_own_window_means_no_added_switch() {
    let program = r"C:\Acme\uninstall.exe";
    let files = FakeFiles::default_with_msiexec().nsis(program);
    let mut app = entry(program);
    app.quiet = Some(format!("{program} /S"));
    let found = parts(plan_launch(&app, Style::OwnWindow, &files));
    assert_eq!((found.1.as_str(), found.3), ("", How::OwnWindow));
    let mut msi = entry(&format!("MsiExec.exe /I{CODE}"));
    msi.key_name = CODE.to_owned();
    let found = parts(plan_launch(&msi, Style::OwnWindow, &files));
    assert_eq!(
        found.1,
        format!("/x {CODE} REBOOT=ReallySuppress /norestart")
    );
    assert_eq!(found.3, How::OwnWindow);
}

#[test]
fn an_entry_with_only_a_quiet_command_is_used_for_its_own_window_too() {
    let files = FakeFiles::with(&[r"C:\Acme\un.exe"]);
    let mut app = entry(r"C:\Acme\un.exe");
    app.uninstall = None;
    app.quiet = Some(r"C:\Acme\un.exe /S".to_owned());
    assert_eq!(
        parts(plan_launch(&app, Style::OwnWindow, &files)),
        (
            r"C:\Acme\un.exe".to_owned(),
            "/S".to_owned(),
            Installer::Other,
            How::OwnWindow
        )
    );
    assert_eq!(
        parts(plan_launch(&app, Style::Quiet, &files)).3,
        How::Quietly
    );
}

#[test]
fn only_the_one_known_broken_quiet_command_is_replaced() {
    let program = r"C:\Acme\Update.exe";
    let files = FakeFiles::with(&[program]);
    let mut app = entry(&format!("\"{program}\" --uninstall"));
    app.name = Some("Proton Pass".to_owned());
    app.publisher = Some("Proton AG".to_owned());
    app.version = Some("1.37.0".to_owned());
    app.quiet = Some(format!("\"{program}\" --uninstall -s"));
    let arguments = |app: &Registered| parts(plan_launch(app, Style::Quiet, &files)).1;
    assert_eq!(arguments(&app), "--uninstall");
    app.version = Some("1.37.1".to_owned());
    assert_eq!(arguments(&app), "--uninstall -s");
}

#[test]
fn odd_text_never_panics() {
    let files = FakeFiles::default_with_msiexec();
    for command in [
        "\"",
        "\"\"",
        "%",
        "%%",
        "{",
        "é",
        "C:\\",
        "C:\\é",
        "\u{202e}exe.x",
        "/",
        "msiexec {",
        "msiexec {日本語日本語日本語日本語日本語日本語}",
    ] {
        let mut app = entry(command);
        app.quiet = Some(command.to_owned());
        app.key_name = command.to_owned();
        for windows_installer in [false, true] {
            app.windows_installer = windows_installer;
            for style in [Style::Quiet, Style::OwnWindow] {
                // Only `msiexec` is there to be started.
                if let Ok(launch) = plan_launch(&app, style, &files) {
                    assert_eq!(launch.program, MSIEXEC, "{command}");
                    assert_eq!(launch.installer, Installer::Msi);
                }
            }
        }
    }
    let long = format!(r"C:\{}", "a b ".repeat(10_000));
    assert!(is_missing(quiet(&long, &files)));
}

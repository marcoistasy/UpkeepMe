//! What to start to remove an app.
//!
//! Port of `Split-UninstallCommand`, `Get-MsiProductCode`,
//! `Test-InnoUninstaller`, `Test-NsisUninstaller`,
//! `Test-SteamClientUninstaller`, `Test-MoleSteamHandOff` and
//! `Get-UninstallLaunch` in `ref/mole/bin/uninstall.ps1` (Mole,
//! GPL-3.0; a behaviour port). PLAN.md section 5 chose Mole's
//! switches over BCU's.
//!
//! Stricter than Mole: a program named without a folder is
//! looked for only in Windows' own folder, never in `PATH`; a
//! network path is refused; and only an `.exe` is started, so no
//! shell ever reads a registry value.

use std::borrow::Cow;

use crate::directory::expand_icon_variables;

/// What this module asks about the PC.
pub trait Files {
    fn is_file(&self, path: &str) -> bool;
    /// Whether "Nullsoft" is in the first 1 MiB of the file.
    fn has_nsis_mark(&self, path: &str) -> bool;
    /// An environment variable.
    fn variable(&self, name: &str) -> Option<String>;
    /// `C:\Windows\System32`, not from an environment variable.
    fn system_folder(&self) -> Option<String>;
}

/// The values of one uninstall entry that decide the command.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Registered {
    pub key_name: String,
    pub name: Option<String>,
    pub publisher: Option<String>,
    pub version: Option<String>,
    pub windows_installer: bool,
    pub uninstall: Option<String>,
    pub quiet: Option<String>,
    pub protected: bool,
}

/// What made the uninstaller, which decides what its exit codes
/// mean.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Installer {
    Msi,
    Inno,
    Nsis,
    Steam,
    /// A Store package, removed by Windows itself.
    Store,
    /// A Windows feature, turned off with `Dism.exe`.
    Feature,
    Other,
}

impl Installer {
    /// A Windows service does the work, so the program that was
    /// started, if any, is idle all the while.
    pub fn works_in_a_service(self) -> bool {
        matches!(self, Self::Msi | Self::Store | Self::Feature)
    }
}

/// What the user will see, for the Review sheet.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum How {
    Quietly,
    OwnWindow,
    HandledBySteam,
}

/// How the user wants it to go.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Style {
    /// Quietly where the uninstaller is known to allow it.
    Quiet,
    /// "Try with its own window": the registered command as it is.
    OwnWindow,
}

/// One program to start, with its arguments. Never a line for a
/// shell.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Launch {
    /// A full path to an `.exe` that exists.
    pub program: String,
    pub arguments: String,
    pub installer: Installer,
    pub how: How,
}

impl Launch {
    /// The same program and arguments. Windows ignores the case
    /// of a path; a program may not ignore that of an argument.
    pub fn is_same_command(&self, other: &Self) -> bool {
        self.program.to_lowercase() == other.program.to_lowercase()
            && self.arguments == other.arguments
    }
}

/// What removes an app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    Start(Launch),
    /// A full package name.
    RemovePackage(String),
}

impl Action {
    pub fn installer(&self) -> Installer {
        match self {
            Self::Start(launch) => launch.installer,
            Self::RemovePackage(_) => Installer::Store,
        }
    }

    pub fn how(&self) -> How {
        match self {
            Self::Start(launch) => launch.how,
            Self::RemovePackage(_) => How::Quietly,
        }
    }

    pub fn is_same(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Start(a), Self::Start(b)) => a.is_same_command(b),
            (Self::RemovePackage(a), Self::RemovePackage(b)) => a == b,
            _ => false,
        }
    }
}

/// Why nothing can be started.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NoLaunch {
    /// The entry holds no command.
    NoCommand,
    /// The command names a program that is not there.
    ProgramMissing { command: String },
    /// The command cannot be started safely.
    Refused {
        command: String,
        reason: Cow<'static, str>,
    },
}

/// The command for one entry.
pub fn plan_launch(
    entry: &Registered,
    style: Style,
    files: &dyn Files,
) -> Result<Launch, NoLaunch> {
    if let Some(code) = msi_product_code(entry) {
        return msi_launch(&code, style, files);
    }
    let normal = || split(entry.uninstall.as_deref(), files);
    if style == Style::OwnWindow {
        // An entry may hold only a quiet command.
        let (program, arguments) =
            normal().or_else(|err| split(entry.quiet.as_deref(), files).map_err(|_| err))?;
        return Ok(finish(program, arguments, false, files));
    }
    if let Ok((program, arguments)) = split(entry.quiet.as_deref(), files) {
        if is_broken_quiet_command(entry, &program, &arguments)
            && let Ok((normal_program, normal_arguments)) = normal()
            && normal_program.eq_ignore_ascii_case(&program)
            && normal_arguments == "--uninstall"
        {
            return Ok(finish(normal_program, normal_arguments, false, files));
        }
        return Ok(finish(program, arguments, true, files));
    }
    let (program, mut arguments) = normal()?;
    let mut quiet = has_quiet_switch(&arguments);
    if is_inno(&program, files) {
        if !arguments.to_ascii_uppercase().contains("SILENT") {
            add(&mut arguments, "/SILENT /SUPPRESSMSGBOXES /NORESTART");
        }
        quiet = true;
    } else if !quiet && files.has_nsis_mark(&program) && !is_steam_client(entry, &program, files) {
        add(&mut arguments, "/S");
        quiet = true;
    }
    Ok(finish(program, arguments, quiet, files))
}

/// Turns one Windows feature off. BCU's `DismTools`
/// (`ref/bcu/source/KlocTools/IO/DismTools.cs`, Apache-2.0), with
/// the `:` that Microsoft documents. Its files stay on the PC, so
/// the feature can be turned on again.
pub fn plan_feature(name: &str, style: Style, files: &dyn Files) -> Result<Launch, NoLaunch> {
    let plain = |letter: char| letter.is_ascii_alphanumeric() || matches!(letter, '-' | '_' | '.');
    if name.is_empty() || !name.chars().all(plain) {
        return Err(NoLaunch::Refused {
            command: name.to_owned(),
            reason: "its name holds a character no feature's name holds".into(),
        });
    }
    let program = system_program("Dism.exe", files)?;
    let (quiet, how) = match style {
        Style::Quiet => (" /quiet", How::Quietly),
        Style::OwnWindow => ("", How::OwnWindow),
    };
    Ok(Launch {
        program,
        arguments: format!("/online /disable-feature /featurename:{name} /norestart{quiet}"),
        installer: Installer::Feature,
        how,
    })
}

fn system_program(name: &str, files: &dyn Files) -> Result<String, NoLaunch> {
    files
        .system_folder()
        .map(|folder| format!(r"{folder}\{name}"))
        .filter(|program| files.is_file(program))
        .ok_or_else(|| NoLaunch::ProgramMissing {
            command: name.to_owned(),
        })
}

fn finish(program: String, arguments: String, quiet: bool, files: &dyn Files) -> Launch {
    let installer = if is_steam_hand_off(&program, &arguments) {
        Installer::Steam
    } else if file_name(&program).eq_ignore_ascii_case("msiexec.exe") {
        // Without a product code, such as `msiexec /x a.msi`.
        Installer::Msi
    } else if is_inno(&program, files) {
        Installer::Inno
    } else if files.has_nsis_mark(&program) {
        Installer::Nsis
    } else {
        Installer::Other
    };
    let how = match (installer, quiet) {
        (Installer::Steam, _) => How::HandledBySteam,
        (_, true) => How::Quietly,
        (_, false) => How::OwnWindow,
    };
    Launch {
        program,
        arguments,
        installer,
        how,
    }
}

fn add(arguments: &mut String, switches: &str) {
    if !arguments.is_empty() {
        arguments.push(' ');
    }
    arguments.push_str(switches);
}

fn msi_launch(code: &str, style: Style, files: &dyn Files) -> Result<Launch, NoLaunch> {
    let program = system_program("msiexec.exe", files)?;
    let (passive, how) = match style {
        Style::Quiet => ("/passive ", How::Quietly),
        Style::OwnWindow => ("", How::OwnWindow),
    };
    Ok(Launch {
        program,
        arguments: format!("/x {code} {passive}REBOOT=ReallySuppress /norestart"),
        installer: Installer::Msi,
        how,
    })
}

/// The product code when Windows Installer owns the entry: from
/// the key's name first, or else from the command.
fn msi_product_code(entry: &Registered) -> Option<String> {
    let command = entry.uninstall.as_deref().unwrap_or("");
    let names_msiexec = command.to_ascii_lowercase().contains("msiexec");
    if !entry.windows_installer && !names_msiexec {
        return None;
    }
    find_code(&entry.key_name).or_else(|| {
        (!entry.windows_installer)
            .then(|| find_code(command))
            .flatten()
    })
}

/// The first `{8-4-4-4-12}` code in `text`, in capitals.
fn find_code(text: &str) -> Option<String> {
    const LENGTH: usize = 38;
    text.match_indices('{').find_map(|(start, _)| {
        let code = text.get(start..start + LENGTH)?;
        platform::packed_product_code(code).map(|_| code.to_ascii_uppercase())
    })
}

/// Splits a command into a program that exists and its
/// arguments. An unquoted path may hold spaces: the longest
/// beginning that is a file wins, so `C:\Program Files\...` never
/// runs a planted `C:\Program.exe`.
fn split(command: Option<&str>, files: &dyn Files) -> Result<(String, String), NoLaunch> {
    let command = command
        .map(str::trim)
        .filter(|command| !command.is_empty())
        .ok_or(NoLaunch::NoCommand)?;
    let text = expand_icon_variables(command, &|name| files.variable(name));
    let text = text.trim();
    let refused = |reason: &'static str| NoLaunch::Refused {
        command: command.to_owned(),
        reason: reason.into(),
    };
    if text.contains('\0') {
        return Err(refused("it holds a character no command may hold"));
    }
    // A quotation mark only belongs around the program, at the
    // start. One anywhere else, around the arguments or
    // doubled, makes the program's end doubtful, so nothing is
    // started rather than guessing.
    if !text.starts_with('"') && text.contains('"') {
        return Err(refused("a quotation mark is in the wrong place"));
    }
    if let Some(rest) = text.strip_prefix('"') {
        let (program, arguments) = rest
            .split_once('"')
            .ok_or_else(|| refused("a quotation mark is missing"))?;
        // The closing quote ends the program. A second quote
        // glued to it would make the program's end doubtful.
        // An argument glued to it, such as `"/a`, is kept.
        if arguments.starts_with('"') {
            return Err(refused("a quotation mark is in the wrong place"));
        }
        return existing(program.trim(), arguments.trim(), command, files);
    }
    if !starts_with_drive(text) {
        let (program, arguments) = text.split_once(' ').unwrap_or((text, ""));
        return existing(program, arguments.trim(), command, files);
    }
    let ends = std::iter::once(text.len()).chain(text.rmatch_indices(' ').map(|(at, _)| at));
    for end in ends {
        let program = text[..end].trim_end();
        if is_exe(program) && files.is_file(program) {
            return Ok((program.to_owned(), text[end..].trim().to_owned()));
        }
    }
    // Say why: a script that exists is not a missing program.
    let script = std::iter::once(text.len())
        .chain(text.rmatch_indices(' ').map(|(at, _)| at))
        .any(|end| files.is_file(text[..end].trim_end()));
    if script {
        return Err(refused("it is not a program"));
    }
    Err(NoLaunch::ProgramMissing {
        command: command.to_owned(),
    })
}

fn existing(
    program: &str,
    arguments: &str,
    command: &str,
    files: &dyn Files,
) -> Result<(String, String), NoLaunch> {
    let refused = |reason: &'static str| NoLaunch::Refused {
        command: command.to_owned(),
        reason: reason.into(),
    };
    let missing = || NoLaunch::ProgramMissing {
        command: command.to_owned(),
    };
    let program = if starts_with_drive(program) {
        program.to_owned()
    } else if program.starts_with(r"\\") {
        return Err(refused("it is on the network"));
    } else if program.contains(['\\', '/', ':']) {
        return Err(refused("its folder is incomplete"));
    } else {
        find_by_name(program, files).ok_or_else(missing)?
    };
    if !files.is_file(&program) {
        return Err(missing());
    }
    if !is_exe(&program) {
        return Err(refused("it is not a program"));
    }
    Ok((program, arguments.to_owned()))
}

/// A program named without a folder. `winget` is the one that
/// does not live in Windows' own folder: portable apps installed
/// with it are registered as `winget uninstall ...`.
fn find_by_name(name: &str, files: &dyn Files) -> Option<String> {
    let name = if is_exe(name) {
        name.to_owned()
    } else {
        format!("{name}.exe")
    };
    let system = files.system_folder()?;
    let mut places = vec![format!(r"{system}\{name}")];
    if let Some((windows, _)) = system.rsplit_once('\\') {
        places.push(format!(r"{windows}\{name}"));
    }
    if name.eq_ignore_ascii_case("winget.exe")
        && let Some(local) = files.variable("LOCALAPPDATA")
    {
        places.push(format!(r"{local}\Microsoft\WindowsApps\{name}"));
    }
    places.into_iter().find(|place| files.is_file(place))
}

fn starts_with_drive(text: &str) -> bool {
    let bytes = text.as_bytes();
    bytes.len() > 3 && bytes[0].is_ascii_alphabetic() && &bytes[1..3] == br":\"
}

fn is_exe(path: &str) -> bool {
    path.len() > 4
        && path
            .get(path.len() - 4..)
            .is_some_and(|end| end.eq_ignore_ascii_case(".exe"))
}

fn file_name(path: &str) -> &str {
    path.rsplit('\\').next().unwrap_or(path)
}

/// Inno Setup: `unins000.exe` with its `unins000.dat` beside it.
fn is_inno(program: &str, files: &dyn Files) -> bool {
    let name = file_name(program).to_ascii_lowercase();
    let number = name
        .strip_prefix("unins")
        .and_then(|rest| rest.strip_suffix(".exe"));
    number.is_some_and(|digits| {
        digits.len() == 3 && digits.bytes().all(|digit| digit.is_ascii_digit())
    }) && files.is_file(&format!("{}.dat", &program[..program.len() - 4]))
}

fn has_quiet_switch(arguments: &str) -> bool {
    arguments.split_whitespace().any(|word| {
        word.strip_prefix(['/', '-']).is_some_and(|switch| {
            ["quiet", "passive", "silent", "q", "s"]
                .iter()
                .any(|known| known.eq_ignore_ascii_case(switch))
        })
    })
}

/// The Steam client's own uninstaller keeps its window, where
/// Valve warns that every game goes too.
fn is_steam_client(entry: &Registered, program: &str, files: &dyn Files) -> bool {
    entry
        .name
        .as_deref()
        .is_some_and(|name| name.eq_ignore_ascii_case("Steam"))
        && program
            .rsplit_once('\\')
            .is_some_and(|(folder, _)| files.is_file(&format!(r"{folder}\steam.exe")))
}

/// `steam.exe steam://uninstall/<id>` only hands a request to the
/// Steam client.
fn is_steam_hand_off(program: &str, arguments: &str) -> bool {
    file_name(program).eq_ignore_ascii_case("steam.exe")
        && arguments
            .trim()
            .trim_matches('"')
            .strip_prefix("steam://uninstall/")
            .is_some_and(|id| !id.is_empty() && id.bytes().all(|digit| digit.is_ascii_digit()))
}

/// Mole's one named exception: this exact release registered a
/// quiet command that does not work.
fn is_broken_quiet_command(entry: &Registered, program: &str, arguments: &str) -> bool {
    entry.name.as_deref() == Some("Proton Pass")
        && entry.publisher.as_deref() == Some("Proton AG")
        && entry.version.as_deref() == Some("1.37.0")
        && arguments == "--uninstall -s"
        && file_name(program).eq_ignore_ascii_case("Update.exe")
}

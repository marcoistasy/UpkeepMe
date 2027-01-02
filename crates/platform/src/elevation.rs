//! Administrator rights: whether this program has them, and
//! starting one that gets them from Windows' own prompt.
//!
//! [`start_elevated`] is the only way UpkeepMe asks for
//! administrator rights. Windows shows the program to the user
//! and the user decides; nothing here can answer for them.
//!
//! Function names, flags and structures come from the `windows`
//! 0.62.2 crate: `Win32/UI/Shell`, `Win32/Security` and
//! `Win32/System/Threading`.

use windows::Win32::Foundation::{ERROR_CANCELLED, HANDLE, HWND, WAIT_OBJECT_0};
use windows::Win32::Security::{GetTokenInformation, TOKEN_ELEVATION, TOKEN_QUERY, TokenElevation};
use windows::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoTaskMemFree, CoUninitialize,
};
use windows::Win32::System::Threading::{
    GetCurrentProcess, GetExitCodeProcess, GetProcessId, OpenProcessToken, WaitForSingleObject,
};
use windows::Win32::UI::Shell::{
    FOLDERID_CommonPrograms, FOLDERID_Desktop, FOLDERID_Downloads, FOLDERID_ProgramData,
    FOLDERID_ProgramFiles, FOLDERID_ProgramFilesX86, FOLDERID_Programs, FOLDERID_PublicDesktop,
    FOLDERID_Windows, KF_FLAG_DEFAULT, SEE_MASK_FLAG_NO_UI, SEE_MASK_NOASYNC,
    SEE_MASK_NOCLOSEPROCESS, SHELLEXECUTEINFOW, SHGetKnownFolderPath, ShellExecuteExW,
};
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{GUID, PCWSTR};

use crate::error::PlatformError;
use crate::process_family::{MAX_COMMAND_LINE, Owned, failed, system_folder};
use crate::wide;

/// The user said no at Windows' prompt. Nothing was started.
pub const PROMPT_DECLINED: u32 = ERROR_CANCELLED.0;

/// Whether this program runs with administrator rights.
pub fn is_elevated() -> Result<bool, PlatformError> {
    const READ: &str = "read our own rights";
    let mut token = HANDLE::default();
    // unsafe: writes one handle, owned below.
    unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }
        .map_err(|err| failed(READ, "this program", &err))?;
    let token = Owned(token);
    let mut elevation = TOKEN_ELEVATION::default();
    let mut length = 0;
    // unsafe: `elevation` outlives the call and its size is given.
    unsafe {
        GetTokenInformation(
            token.0,
            TokenElevation,
            Some(std::ptr::from_mut(&mut elevation).cast()),
            size_of::<TOKEN_ELEVATION>() as u32,
            &mut length,
        )
    }
    .map_err(|err| failed(READ, "this program", &err))?;
    Ok(elevation.TokenIsElevated != 0)
}

/// Folders that only administrators can change, from Windows
/// itself. An environment variable could have been changed by any
/// program.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct KnownPlaces {
    pub windows: String,
    /// One or two folders.
    pub program_files: Vec<String>,
    pub program_data: String,
}

/// Whether a path is inside one of the standard Program
/// Files folders, where only administrators can change the
/// files. The folder itself is not inside itself. The two
/// folders are the usual `C:\` locations: a Windows with a
/// different system drive is not installed this way, and the
/// check has to be the same for the app and the helper, so
/// it stays this one function.
pub fn in_program_files(path: &str) -> bool {
    ["c:\\program files", "c:\\program files (x86)"]
        .iter()
        .any(|folder| {
            path.to_lowercase()
                .strip_prefix(folder)
                .is_some_and(|rest| rest.starts_with('\\'))
        })
}

pub fn known_places() -> Result<KnownPlaces, PlatformError> {
    let mut program_files = vec![known_folder(&FOLDERID_ProgramFiles, "Program Files")?];
    // A 32-bit Windows has no second one.
    if let Ok(other) = known_folder(&FOLDERID_ProgramFilesX86, "Program Files (x86)")
        && !program_files.contains(&other)
    {
        program_files.push(other);
    }
    Ok(KnownPlaces {
        windows: known_folder(&FOLDERID_Windows, "Windows")?,
        program_files,
        program_data: known_folder(&FOLDERID_ProgramData, "ProgramData")?,
    })
}

/// The user's Start Menu `Programs` folder, or `None` when
/// Windows does not answer. Read-only: the folder is only
/// named, never opened.
pub fn programs_folder() -> Option<String> {
    known_folder(&FOLDERID_Programs, "Programs").ok()
}

/// The common (all-users) Start Menu `Programs` folder, or
/// `None` when Windows does not answer.
pub fn common_programs_folder() -> Option<String> {
    known_folder(&FOLDERID_CommonPrograms, "Common Programs").ok()
}

/// The user's Desktop folder, or `None` when Windows does
/// not answer.
pub fn desktop_folder() -> Option<String> {
    known_folder(&FOLDERID_Desktop, "Desktop").ok()
}

/// The common (all-users) Desktop folder, or `None` when
/// Windows does not answer.
pub fn common_desktop_folder() -> Option<String> {
    // `FOLDERID_PublicDesktop` is the common Desktop folder
    // (CSIDL_COMMON_DESKTOPDIRECTORY).
    known_folder(&FOLDERID_PublicDesktop, "Common Desktop").ok()
}

/// The user's Downloads folder, or `None` when Windows does
/// not answer.
pub fn downloads_folder() -> Option<String> {
    known_folder(&FOLDERID_Downloads, "Downloads").ok()
}

fn known_folder(id: &GUID, name: &str) -> Result<String, PlatformError> {
    // unsafe: returns text that we free below.
    let path = unsafe { SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None) }
        .map_err(|err| failed("find a folder", name, &err))?;
    // unsafe: the text is NUL-terminated and live.
    let text = unsafe { path.to_string() };
    // unsafe: Windows made it with the COM allocator for us.
    unsafe { CoTaskMemFree(Some(path.as_ptr().cast())) };
    text.ok()
        .filter(|text| !text.is_empty())
        .ok_or_else(|| PlatformError::new("find a folder", name))
}

/// A program started through Windows' prompt. It has more rights
/// than we do, so it cannot be put in a job, its children cannot
/// be followed, and it cannot be ended.
pub struct PromptedProgram {
    process: Owned,
    program: String,
}

impl PromptedProgram {
    /// The process ID.
    pub fn id(&self) -> u32 {
        // unsafe: the handle is live.
        unsafe { GetProcessId(self.process.0) }
    }

    /// Its exit code, or `None` while it runs.
    pub fn exit_code(&self) -> Result<Option<u32>, PlatformError> {
        // unsafe: the handle is live; zero means do not wait.
        if unsafe { WaitForSingleObject(self.process.0, 0) } != WAIT_OBJECT_0 {
            return Ok(None);
        }
        let mut code = 0;
        // unsafe: the handle is live and `code` outlives the call.
        unsafe { GetExitCodeProcess(self.process.0, &mut code) }
            .map_err(|err| failed("read exit code", &self.program, &err))?;
        Ok(Some(code))
    }
}

/// Starts `program`, a full path to an `.exe`, with administrator
/// rights. Waits for the user's answer, so never call it on the
/// window's own thread. `window` is the window the prompt belongs
/// to, or zero. [`PROMPT_DECLINED`] means the user said no.
pub fn start_elevated(
    program: &str,
    arguments: &str,
    window: isize,
) -> Result<PromptedProgram, PlatformError> {
    const START: &str = "start program as administrator";
    let bytes = program.as_bytes();
    let full_path = bytes.len() > 3 && bytes[0].is_ascii_alphabetic() && &bytes[1..3] == br":\";
    if !full_path
        || program.contains(['"', '\0'])
        || arguments.contains('\0')
        || !program.to_ascii_lowercase().ends_with(".exe")
    {
        return Err(PlatformError::new(START, program));
    }
    // As in `process_family`: a line over Windows' limit would
    // be truncated by the prompt, so it never reaches it.
    if program.len() + arguments.len() > MAX_COMMAND_LINE {
        return Err(PlatformError::new(START, program));
    }
    let (file, parameters, verb) = (wide(program), wide(arguments), wide("runas"));
    // As in `process_family`: a program locks its current folder.
    let folder = wide(&system_folder()?);
    let mut info = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_NOCLOSEPROCESS | SEE_MASK_NOASYNC | SEE_MASK_FLAG_NO_UI,
        hwnd: HWND(window as *mut std::ffi::c_void),
        lpVerb: PCWSTR::from_raw(verb.as_ptr()),
        lpFile: PCWSTR::from_raw(file.as_ptr()),
        lpParameters: PCWSTR::from_raw(parameters.as_ptr()),
        lpDirectory: PCWSTR::from_raw(folder.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    // unsafe: the shell wants COM on the calling thread. A thread
    // that already has it is fine, and is not undone below.
    let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
    // unsafe: every string is NUL-terminated and outlives the call.
    let started = unsafe { ShellExecuteExW(&mut info) };
    if com.is_ok() {
        // unsafe: balances the successful call above.
        unsafe { CoUninitialize() };
    }
    started.map_err(|err| failed(START, program, &err))?;
    if info.hProcess.is_invalid() {
        // It was handed to a program that was already running.
        return Err(PlatformError::new(START, program));
    }
    Ok(PromptedProgram {
        process: Owned(info.hProcess),
        program: program.to_owned(),
    })
}

//! Starting one program and following every process it starts.
//!
//! This is the only production code in UpkeepMe that starts a
//! program. An uninstaller often copies itself to a temporary
//! folder, starts the copy and exits at once, so its own end
//! proves nothing. The program is therefore started paused, put
//! in a Windows job object, and only then allowed to run: every
//! process it starts lands in the same job.
//!
//! BCU follows children by asking for each process's parent
//! (`BulkUninstallEntry.cs`, Apache-2.0), which loses a child
//! whose parent has already ended. A job does not.
//!
//! What a job cannot see: work handed to something already
//! running, such as the Windows Installer service, a scheduled
//! task or Explorer. That is why the caller must also check the
//! app's registry entry.
//!
//! Letting go of a [`ProcessFamily`] never ends a process. Only
//! [`ProcessFamily::end`] does.
//!
//! Function names, flags and structures come from the `windows`
//! 0.62.2 crate: `Win32/System/JobObjects`,
//! `Win32/System/Threading` and `Win32/System/SystemInformation`.

use std::time::Duration;

use windows::Win32::Foundation::{
    CloseHandle, ERROR_ELEVATION_REQUIRED, ERROR_FILE_NOT_FOUND, ERROR_MORE_DATA, HANDLE,
    STILL_ACTIVE, WAIT_OBJECT_0, WIN32_ERROR,
};
use windows::Win32::System::JobObjects::{
    AssignProcessToJobObject, CreateJobObjectW, JOBOBJECT_BASIC_AND_IO_ACCOUNTING_INFORMATION,
    JobObjectBasicAndIoAccountingInformation, JobObjectBasicProcessIdList,
    QueryInformationJobObject, TerminateJobObject,
};
use windows::Win32::System::SystemInformation::GetSystemDirectoryW;
use windows::Win32::System::Threading::{
    CREATE_SUSPENDED, CreateProcessW, GetExitCodeProcess, OpenMutexW, OpenProcess,
    PROCESS_INFORMATION, PROCESS_NAME_WIN32, PROCESS_QUERY_LIMITED_INFORMATION,
    QueryFullProcessImageNameW, ResumeThread, STARTUPINFOW, SYNCHRONIZATION_SYNCHRONIZE,
    TerminateProcess, WaitForSingleObject,
};
use windows::core::{Error, PCWSTR, PWSTR};

use crate::error::PlatformError;
use crate::wide;

/// Windows' answer when a program needs administrator rights and
/// the caller has none. Nothing was started.
pub const ELEVATION_REQUIRED: u32 = ERROR_ELEVATION_REQUIRED.0;

/// Windows' limit for a whole command line, closing NUL included.
pub(crate) const MAX_COMMAND_LINE: usize = 32_767;

/// Closed on drop. Closing a handle never ends what it refers to.
pub(crate) struct Owned(pub(crate) HANDLE);

// A handle is a number that any thread of this process may use.
unsafe impl Send for Owned {}
unsafe impl Sync for Owned {}

impl Drop for Owned {
    fn drop(&mut self) {
        // unsafe: this type owns the handle and drops it once.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

/// A started program and everything it has started since.
pub struct ProcessFamily {
    job: Owned,
    first: Owned,
    program: String,
}

/// One process that is still running.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FamilyMember {
    pub id: u32,
    /// The file name, such as `setup.exe`. `None` when Windows
    /// does not say.
    pub name: Option<String>,
}

/// What the family has used since it started, ended members
/// included, so neither number ever goes down.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct FamilyUsage {
    pub processor: Duration,
    /// Bytes read and written.
    pub bytes: u64,
}

pub(crate) fn failed(operation: &'static str, target: &str, error: &Error) -> PlatformError {
    let code = WIN32_ERROR::from_error(error).map_or(error.code().0 as u32, |code| code.0);
    PlatformError::with_code(operation, target, code)
}

/// Starts `program`, a full path to an `.exe`, with `arguments`
/// exactly as given. No shell reads them, and nothing is looked
/// up in the current folder or `PATH`.
///
/// If anything fails, nothing has run: the program is still
/// paused when it is put in its job.
pub fn start_family(program: &str, arguments: &str) -> Result<ProcessFamily, PlatformError> {
    const START: &str = "start program";
    let bytes = program.as_bytes();
    let full_path = bytes.len() > 3 && bytes[0].is_ascii_alphabetic() && &bytes[1..3] == br":\";
    if !full_path
        || program.contains(['"', '\0'])
        || arguments.contains('\0')
        || !program.to_ascii_lowercase().ends_with(".exe")
    {
        return Err(PlatformError::new(START, program));
    }
    let line = format!("\"{program}\" {arguments}");
    let mut line = wide(line.trim_end());
    if line.len() > MAX_COMMAND_LINE {
        return Err(PlatformError::new(START, program));
    }
    // A running program locks its current folder. In the app's own
    // folder, the uninstaller could not remove that folder.
    let folder = wide(&system_folder()?);
    let name = wide(program);

    // unsafe: no attributes and no name; the handle is owned below.
    let job = unsafe { CreateJobObjectW(None, PCWSTR::null()) }
        .map(Owned)
        .map_err(|err| failed("create process job", program, &err))?;
    let startup = STARTUPINFOW {
        cb: size_of::<STARTUPINFOW>() as u32,
        ..Default::default()
    };
    let mut started = PROCESS_INFORMATION::default();
    // unsafe: every string is NUL-terminated and outlives the call,
    // `line` is writable as the call requires, no handle is
    // inherited, and `started` receives two handles we then own.
    unsafe {
        CreateProcessW(
            PCWSTR::from_raw(name.as_ptr()),
            Some(PWSTR::from_raw(line.as_mut_ptr())),
            None,
            None,
            false,
            CREATE_SUSPENDED,
            None,
            PCWSTR::from_raw(folder.as_ptr()),
            &startup,
            &mut started,
        )
    }
    .map_err(|err| failed(START, program, &err))?;
    let first = Owned(started.hProcess);
    let thread = Owned(started.hThread);

    // unsafe: both handles are live and owned above.
    let joined = unsafe { AssignProcessToJobObject(job.0, first.0) }
        .map_err(|err| failed("put program in its job", program, &err));
    let resumed = joined.and_then(|()| {
        // unsafe: the thread is live and was created paused.
        if unsafe { ResumeThread(thread.0) } == u32::MAX {
            Err(failed("let program run", program, &Error::from_thread()))
        } else {
            Ok(())
        }
    });
    if let Err(err) = resumed {
        // It has not run a single instruction and must not stay
        // behind paused.
        // unsafe: the handle is live and is our own new process.
        let _ = unsafe { TerminateProcess(first.0, 1) };
        return Err(err);
    }
    Ok(ProcessFamily {
        job,
        first,
        program: program.to_owned(),
    })
}

impl ProcessFamily {
    /// The first process's exit code, or `None` while it runs.
    pub fn exit_code(&self) -> Result<Option<u32>, PlatformError> {
        let mut code = 0;
        // unsafe: the handle is live and `code` outlives the call.
        unsafe { GetExitCodeProcess(self.first.0, &mut code) }
            .map_err(|err| failed("read exit code", &self.program, &err))?;
        // A program may itself exit with the number that means
        // "still running", so ask again in a way that cannot lie.
        // unsafe: the handle is live; zero means do not wait.
        let ended = code != STILL_ACTIVE.0 as u32
            || unsafe { WaitForSingleObject(self.first.0, 0) } == WAIT_OBJECT_0;
        Ok(ended.then_some(code))
    }

    /// Every member that is still running.
    pub fn members(&self) -> Result<Vec<FamilyMember>, PlatformError> {
        let ids = self.member_ids()?;
        Ok(ids
            .into_iter()
            .map(|id| FamilyMember {
                id,
                name: process_name(id),
            })
            .collect())
    }

    fn member_ids(&self) -> Result<Vec<u32>, PlatformError> {
        // `JOBOBJECT_BASIC_PROCESS_ID_LIST`: two 32-bit counts,
        // then one pointer-sized ID each. A buffer of `usize`
        // keeps the alignment.
        let header = 8 / size_of::<usize>();
        let mut room = 64;
        loop {
            let mut buffer = vec![0usize; header + room];
            // unsafe: the buffer is live, aligned and as long as
            // the length given.
            let read = unsafe {
                QueryInformationJobObject(
                    Some(self.job.0),
                    JobObjectBasicProcessIdList,
                    buffer.as_mut_ptr().cast(),
                    size_of_val(buffer.as_slice()) as u32,
                    None,
                )
            };
            match read {
                Ok(()) => {}
                Err(err)
                    if WIN32_ERROR::from_error(&err) == Some(ERROR_MORE_DATA) && room < 65_536 =>
                {
                    room *= 4;
                    continue;
                }
                Err(err) => return Err(failed("list started programs", &self.program, &err)),
            }
            // unsafe: the buffer starts with two `u32` counts.
            let counts = unsafe { buffer.as_ptr().cast::<[u32; 2]>().read() };
            let listed = counts[1] as usize;
            if listed < counts[0] as usize && room < 65_536 {
                room *= 4;
                continue;
            }
            return Ok(buffer[header..]
                .iter()
                .take(listed)
                .filter_map(|id| u32::try_from(*id).ok())
                .collect());
        }
    }

    /// Processor time and disk traffic so far.
    pub fn usage(&self) -> Result<FamilyUsage, PlatformError> {
        let mut info = JOBOBJECT_BASIC_AND_IO_ACCOUNTING_INFORMATION::default();
        // unsafe: `info` outlives the call and its size is given.
        unsafe {
            QueryInformationJobObject(
                Some(self.job.0),
                JobObjectBasicAndIoAccountingInformation,
                std::ptr::from_mut(&mut info).cast(),
                size_of_val(&info) as u32,
                None,
            )
        }
        .map_err(|err| failed("read program activity", &self.program, &err))?;
        // Both times are in units of 100 nanoseconds.
        let ticks = info
            .BasicInfo
            .TotalUserTime
            .saturating_add(info.BasicInfo.TotalKernelTime);
        Ok(FamilyUsage {
            processor: Duration::from_nanos(u64::try_from(ticks).unwrap_or(0).saturating_mul(100)),
            bytes: info
                .IoInfo
                .ReadTransferCount
                .saturating_add(info.IoInfo.WriteTransferCount),
        })
    }

    /// Ends every member at once. Only ever because the user asked.
    pub fn end(&self) -> Result<(), PlatformError> {
        // unsafe: the job is live and holds only what we started.
        unsafe { TerminateJobObject(self.job.0, 1) }
            .map_err(|err| failed("end program", &self.program, &err))
    }
}

pub(crate) fn process_name(id: u32) -> Option<String> {
    let path = process_path(id)?;
    path.rsplit('\\').next().map(str::to_owned)
}

/// The full path of a running program.
pub(crate) fn process_path(id: u32) -> Option<String> {
    // unsafe: read-only access; the handle is owned at once.
    let process = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, id) }
        .map(Owned)
        .ok()?;
    let mut buffer = vec![0u16; 1024];
    let mut length = buffer.len() as u32;
    // unsafe: `length` is the buffer's own length, and both
    // outlive the call.
    unsafe {
        QueryFullProcessImageNameW(
            process.0,
            PROCESS_NAME_WIN32,
            PWSTR::from_raw(buffer.as_mut_ptr()),
            &mut length,
        )
    }
    .ok()?;
    Some(String::from_utf16_lossy(buffer.get(..length as usize)?))
}

/// Whether a named mutex exists, such as `Global\_MSIExecute`,
/// which Windows Installer holds while it works. One that exists
/// but may not be opened counts as existing.
pub fn mutex_exists(name: &str) -> bool {
    let name = wide(name);
    // unsafe: the name is NUL-terminated and outlives the call.
    match unsafe {
        OpenMutexW(
            SYNCHRONIZATION_SYNCHRONIZE,
            false,
            PCWSTR::from_raw(name.as_ptr()),
        )
    } {
        Ok(mutex) => {
            drop(Owned(mutex));
            true
        }
        Err(err) => WIN32_ERROR::from_error(&err) != Some(ERROR_FILE_NOT_FOUND),
    }
}

/// `C:\Windows\System32`, from Windows itself. An environment
/// variable could have been changed by any program.
pub fn system_folder() -> Result<String, PlatformError> {
    let mut buffer = [0u16; 512];
    // unsafe: the call writes at most the length of the slice.
    let length = unsafe { GetSystemDirectoryW(Some(&mut buffer)) } as usize;
    match buffer.get(..length) {
        Some(text) if length > 0 => Ok(String::from_utf16_lossy(text)),
        _ => Err(PlatformError::new("find the system folder", "System32")),
    }
}

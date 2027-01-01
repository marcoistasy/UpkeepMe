//! The private channel between the app and its elevated helper.
//!
//! The app makes a named pipe with a random name and starts the
//! helper, which connects to it. Each side then asks Windows
//! which process is at the other end.
//!
//! - One connection, ever, and never from another computer.
//! - Only the current user and administrators may open it.
//! - The helper lets the app see who it is, never act as it
//!   (`SECURITY_IDENTIFICATION`). Without that, the owner of a
//!   pipe may borrow the rights of whoever connects.
//!
//! Function names, flags and structures come from the `windows`
//! 0.62.2 crate: `Win32/System/Pipes`, `Win32/System/IO`,
//! `Win32/Storage/FileSystem` and `Win32/Security`.

use std::time::Duration;

use windows::Win32::Foundation::{
    ERROR_BROKEN_PIPE, ERROR_IO_PENDING, ERROR_NO_DATA, ERROR_PIPE_CONNECTED,
    ERROR_PIPE_NOT_CONNECTED, GENERIC_READ, GENERIC_WRITE, HANDLE, HLOCAL, LocalFree,
    WAIT_OBJECT_0, WIN32_ERROR,
};
use windows::Win32::Security::Authorization::{
    ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1,
};
use windows::Win32::Security::Cryptography::{BCRYPT_USE_SYSTEM_PREFERRED_RNG, BCryptGenRandom};
use windows::Win32::Security::{PSECURITY_DESCRIPTOR, SECURITY_ATTRIBUTES};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, FILE_FLAG_FIRST_PIPE_INSTANCE, FILE_FLAG_OVERLAPPED, FILE_SHARE_NONE,
    OPEN_EXISTING, PIPE_ACCESS_DUPLEX, ReadFile, SECURITY_IDENTIFICATION, SECURITY_SQOS_PRESENT,
    WriteFile,
};
use windows::Win32::System::IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED};
use windows::Win32::System::Pipes::{
    ConnectNamedPipe, CreateNamedPipeW, GetNamedPipeClientProcessId, GetNamedPipeServerProcessId,
    PIPE_READMODE_BYTE, PIPE_REJECT_REMOTE_CLIENTS, PIPE_TYPE_BYTE, PIPE_WAIT,
};
use windows::Win32::System::Threading::{CreateEventW, INFINITE, WaitForSingleObject};
use windows::core::{Error, PCWSTR};

use crate::error::PlatformError;
use crate::process_family::{Owned, failed, process_path};
use crate::store_packages::current_user_sid;
use crate::wide;

const PREFIX: &str = "upkeepme-";
const RANDOM_BYTES: usize = 16;
/// The longest message. Two commands fit in it.
pub(crate) const LONGEST: usize = 256 * 1024;
const WRITE_LIMIT: Duration = Duration::from_secs(10);

/// What came out of a pipe.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Received {
    Message(String),
    /// Nothing yet.
    Nothing,
    /// The other side is gone, or sent something that is not a
    /// message. Nothing more can be read.
    Closed,
}

/// The app's end, before the helper has connected.
pub struct PipeServer {
    handle: Owned,
    name: String,
}

/// A connected pipe, for either side.
pub struct Pipe {
    handle: Owned,
    /// One reader and one writer at a time.
    reading: std::sync::Mutex<Option<Partial>>,
    writing: std::sync::Mutex<()>,
}

/// A message of which only a part has arrived.
#[derive(Default)]
struct Partial {
    /// Four bytes of length, lowest first, then the text.
    bytes: Vec<u8>,
}

impl Partial {
    /// How many bytes are needed before the next look, or `None`
    /// for a length no message has.
    fn wanted(&self) -> Option<usize> {
        let Some(&[a, b, c, d]) = self.bytes.get(..4) else {
            return Some(4);
        };
        let length = u32::from_le_bytes([a, b, c, d]) as usize;
        (1..=LONGEST).contains(&length).then_some(4 + length)
    }
}

/// `upkeepme-` and 32 hexadecimal digits.
pub fn is_pipe_name(name: &str) -> bool {
    name.strip_prefix(PREFIX).is_some_and(|random| {
        random.len() == RANDOM_BYTES * 2
            && random
                .bytes()
                .all(|digit| digit.is_ascii_digit() || (b'a'..=b'f').contains(&digit))
    })
}

fn full_name(name: &str) -> String {
    format!(r"\\.\pipe\{name}")
}

struct Descriptor(PSECURITY_DESCRIPTOR);

impl Drop for Descriptor {
    fn drop(&mut self) {
        // unsafe: Windows made it with `LocalAlloc` for us.
        unsafe { LocalFree(Some(HLOCAL(self.0.0))) };
    }
}

impl PipeServer {
    /// Makes the pipe. Nobody else can have made it first: the
    /// name is random, and Windows refuses a name in use.
    pub fn new() -> Result<Self, PlatformError> {
        let mut random = [0u8; RANDOM_BYTES];
        // unsafe: fills the slice it is given.
        let status = unsafe { BCryptGenRandom(None, &mut random, BCRYPT_USE_SYSTEM_PREFERRED_RNG) };
        if status.is_err() {
            return Err(PlatformError::with_code(
                "make a random name",
                "pipe",
                status.0 as u32,
            ));
        }
        let random: String = random.iter().map(|byte| format!("{byte:02x}")).collect();
        let name = format!("{PREFIX}{random}");

        // No network logons. Full access for this user, and for
        // administrators: with another person's administrator
        // account at the prompt, the helper is that person.
        let rules = format!(
            "D:P(D;;GA;;;NU)(A;;GA;;;{})(A;;GA;;;BA)",
            current_user_sid()?
        );
        let rules = wide(&rules);
        let mut descriptor = PSECURITY_DESCRIPTOR::default();
        // unsafe: the text is NUL-terminated; the result is owned
        // below.
        unsafe {
            ConvertStringSecurityDescriptorToSecurityDescriptorW(
                PCWSTR::from_raw(rules.as_ptr()),
                SDDL_REVISION_1,
                &mut descriptor,
                None,
            )
        }
        .map_err(|err| failed("set who may open the pipe", &name, &err))?;
        let descriptor = Descriptor(descriptor);
        let attributes = SECURITY_ATTRIBUTES {
            nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
            lpSecurityDescriptor: descriptor.0.0,
            bInheritHandle: false.into(),
        };
        let path = wide(&full_name(&name));
        // unsafe: the name and the attributes outlive the call.
        let handle = unsafe {
            CreateNamedPipeW(
                PCWSTR::from_raw(path.as_ptr()),
                PIPE_ACCESS_DUPLEX | FILE_FLAG_OVERLAPPED | FILE_FLAG_FIRST_PIPE_INSTANCE,
                PIPE_TYPE_BYTE | PIPE_READMODE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
                1,
                64 * 1024,
                64 * 1024,
                0,
                Some(&attributes),
            )
        };
        if handle.is_invalid() {
            return Err(failed("make the pipe", &name, &Error::from_thread()));
        }
        Ok(Self {
            handle: Owned(handle),
            name,
        })
    }

    pub fn name(&self) -> &str {
        &self.name
    }

    /// Waits for a connection from exactly this process. Anyone
    /// else ends the pipe.
    pub fn accept(self, process: u32, limit: Duration) -> Result<Pipe, PlatformError> {
        const WAIT: &str = "wait for the helper";
        let handle = self.handle.0;
        // unsafe: `waiting` lives until the call has ended, which
        // `transfer` makes sure of.
        transfer(handle, Some(limit), |waiting| unsafe {
            ConnectNamedPipe(handle, Some(waiting))
        })
        .or_else(|err| match err {
            // It was quicker than we were.
            Broken::Other(code) if code == ERROR_PIPE_CONNECTED => Ok(0),
            err => Err(err),
        })
        .map_err(|err| err.named(WAIT, &self.name))?;
        let mut connected = 0;
        // unsafe: the handle is live and the number outlives the call.
        unsafe { GetNamedPipeClientProcessId(handle, &mut connected) }
            .map_err(|err| failed("ask who connected", &self.name, &err))?;
        if connected != process {
            return Err(PlatformError::new("check who connected", self.name));
        }
        Ok(Pipe::from_handle(self.handle))
    }
}

impl Pipe {
    fn from_handle(handle: Owned) -> Self {
        Self {
            handle,
            reading: std::sync::Mutex::new(Some(Partial::default())),
            writing: std::sync::Mutex::new(()),
        }
    }

    /// The helper's side. Returns the pipe and the full path of
    /// the program that made it, which must be process `process`.
    pub fn connect(name: &str, process: u32) -> Result<(Self, String), PlatformError> {
        if !is_pipe_name(name) {
            return Err(PlatformError::new("open the pipe", name));
        }
        let path = wide(&full_name(name));
        // unsafe: the path is NUL-terminated and outlives the call.
        let handle = unsafe {
            CreateFileW(
                PCWSTR::from_raw(path.as_ptr()),
                GENERIC_READ.0 | GENERIC_WRITE.0,
                FILE_SHARE_NONE,
                None,
                OPEN_EXISTING,
                FILE_FLAG_OVERLAPPED | SECURITY_SQOS_PRESENT | SECURITY_IDENTIFICATION,
                None,
            )
        }
        .map(Owned)
        .map_err(|err| failed("open the pipe", name, &err))?;
        let mut owner = 0;
        // unsafe: the handle is live and the number outlives the call.
        unsafe { GetNamedPipeServerProcessId(handle.0, &mut owner) }
            .map_err(|err| failed("ask whose pipe it is", name, &err))?;
        if owner != process {
            return Err(PlatformError::new("check whose pipe it is", name));
        }
        let program =
            process_path(owner).ok_or_else(|| PlatformError::new("read whose pipe it is", name))?;
        Ok((Self::from_handle(handle), program))
    }

    /// Sends one message, whole.
    pub fn send(&self, message: &str) -> Result<(), PlatformError> {
        const SEND: &str = "send a message";
        if message.is_empty() || message.len() > LONGEST {
            return Err(PlatformError::new(SEND, "a message of that length"));
        }
        let _turn = self
            .writing
            .lock()
            .map_err(|_| PlatformError::new(SEND, "pipe"))?;
        let mut bytes = (message.len() as u32).to_le_bytes().to_vec();
        bytes.extend_from_slice(message.as_bytes());
        let mut sent = 0;
        while sent < bytes.len() {
            let handle = self.handle.0;
            let rest = &bytes[sent..];
            // unsafe: `rest` and `waiting` live until the call has
            // ended, which `transfer` makes sure of.
            let now = transfer(handle, Some(WRITE_LIMIT), |waiting| unsafe {
                WriteFile(handle, Some(rest), None, Some(waiting))
            })
            .map_err(|err| err.named(SEND, "pipe"))?;
            if now == 0 {
                return Err(PlatformError::new(SEND, "pipe"));
            }
            sent += now;
        }
        Ok(())
    }

    /// Waits up to `limit` for one whole message, or as long as
    /// it takes when `limit` is `None`.
    pub fn receive(&self, limit: Option<Duration>) -> Received {
        let Ok(mut slot) = self.reading.lock() else {
            return Received::Closed;
        };
        // Taken out, so that any early way out leaves it closed.
        let Some(mut partial) = slot.take() else {
            return Received::Closed;
        };
        let handle = self.handle.0;
        loop {
            let Some(wanted) = partial.wanted() else {
                return Received::Closed;
            };
            // Never true while only the length is there: a message
            // has at least one byte.
            if partial.bytes.len() == wanted {
                let Ok(text) = String::from_utf8(partial.bytes.split_off(4)) else {
                    return Received::Closed;
                };
                *slot = Some(Partial::default());
                return Received::Message(text);
            }
            let mut buffer = vec![0u8; (wanted - partial.bytes.len()).min(64 * 1024)];
            let space = buffer.as_mut_slice();
            // unsafe: `space` and `waiting` live until the call has
            // ended, which `transfer` makes sure of.
            match transfer(handle, limit, |waiting| unsafe {
                ReadFile(handle, Some(space), None, Some(waiting))
            }) {
                Ok(0) => return Received::Closed,
                Ok(count) => partial.bytes.extend_from_slice(&buffer[..count]),
                Err(Broken::TooSlow) => {
                    *slot = Some(partial);
                    return Received::Nothing;
                }
                Err(Broken::Gone | Broken::Other(_)) => return Received::Closed,
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Broken {
    TooSlow,
    Gone,
    Other(WIN32_ERROR),
}

impl Broken {
    fn from_error(error: &Error) -> Self {
        match WIN32_ERROR::from_error(error) {
            Some(ERROR_BROKEN_PIPE | ERROR_NO_DATA | ERROR_PIPE_NOT_CONNECTED) => Self::Gone,
            Some(code) => Self::Other(code),
            None => Self::Other(WIN32_ERROR(error.code().0 as u32)),
        }
    }

    fn named(self, operation: &'static str, target: &str) -> PlatformError {
        match self {
            Self::TooSlow => PlatformError::new(operation, format!("{target} (took too long)")),
            Self::Gone => PlatformError::new(operation, format!("{target} (closed)")),
            Self::Other(code) => PlatformError::with_code(operation, target, code.0),
        }
    }
}

/// Runs one overlapped call and waits for it. It has always ended
/// when this returns, whatever the result, so Windows no longer
/// uses the memory it was given.
///
/// Reading and writing at once needs this: on an ordinary handle,
/// a write waits until the read before it is done.
fn transfer(
    handle: HANDLE,
    limit: Option<Duration>,
    call: impl FnOnce(*mut OVERLAPPED) -> windows::core::Result<()>,
) -> Result<usize, Broken> {
    // unsafe: a new event, owned here.
    let event = unsafe { CreateEventW(None, true, false, PCWSTR::null()) }
        .map(Owned)
        .map_err(|err| Broken::from_error(&err))?;
    let mut waiting = OVERLAPPED {
        hEvent: event.0,
        ..Default::default()
    };
    if let Err(err) = call(&mut waiting)
        && WIN32_ERROR::from_error(&err) != Some(ERROR_IO_PENDING)
    {
        return Err(Broken::from_error(&err));
    }
    let limit = limit.map_or(INFINITE, |limit| {
        u32::try_from(limit.as_millis()).unwrap_or(INFINITE - 1)
    });
    // unsafe: the event is live.
    let in_time = unsafe { WaitForSingleObject(event.0, limit) } == WAIT_OBJECT_0;
    if !in_time {
        // unsafe: cancels only this call. It may have ended just
        // now, which the result below tells.
        let _ = unsafe { CancelIoEx(handle, Some(&waiting)) };
    }
    let mut count = 0;
    // unsafe: waits until Windows is done with `waiting`.
    match unsafe { GetOverlappedResult(handle, &waiting, &mut count, true) } {
        Ok(()) => Ok(count as usize),
        Err(_) if !in_time => Err(Broken::TooSlow),
        Err(err) => Err(Broken::from_error(&err)),
    }
}

//! The Windows save dialog for an export: `IFileSaveDialog`
//! (CLSID `{C0B4E2F3-BA21-4773-8DBA-335EC946EB8B}` in the
//! `windows` 0.62 bindings, `Win32\UI\Shell\mod.rs`).
//!
//! The dialog is shown on the calling (UI) thread with the
//! `FOS_OVERWRITEPROMPT` option, so Windows asks before an
//! existing file is replaced. The caller writes the file
//! through `safety::write_export_file`; this module only
//! asks where and in which format. Cancelling returns
//! `SaveDialogResult::Cancelled`, never an error.

use std::path::{Path, PathBuf};

use crate::error::PlatformError;
use crate::win32::wide;
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize,
};
use windows::Win32::UI::Shell::{
    Common, FOS_FORCEFILESYSTEM, FOS_OVERWRITEPROMPT, FileSaveDialog, IFileSaveDialog,
    SIGDN_FILESYSPATH,
};
use windows::core::{HRESULT, PCWSTR, PWSTR};

/// One of the two export formats the dialog offers.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExportFormat {
    /// CSV, first in the filter list.
    Csv,
    /// JSON.
    Json,
}

impl ExportFormat {
    pub fn extension(self) -> &'static str {
        match self {
            ExportFormat::Csv => "csv",
            ExportFormat::Json => "json",
        }
    }

    /// The one-based index `SetFileTypeIndex` takes.
    pub fn type_index(self) -> u32 {
        match self {
            ExportFormat::Csv => 1,
            ExportFormat::Json => 2,
        }
    }
}

/// The filter entries the dialog shows, in order.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FilterSpec {
    pub name: &'static str,
    pub spec: &'static str,
}

pub fn filters() -> [FilterSpec; 2] {
    [
        FilterSpec {
            name: "CSV file",
            spec: "*.csv",
        },
        FilterSpec {
            name: "JSON file",
            spec: "*.json",
        },
    ]
}

/// The format for a one-based file type index, or `None` for
/// an index the dialog was not offered.
pub fn format_from_type_index(index: u32) -> Option<ExportFormat> {
    match index {
        1 => Some(ExportFormat::Csv),
        2 => Some(ExportFormat::Json),
        _ => None,
    }
}

/// The format to write: the one the file name says, so a
/// `.json` file never holds CSV, or the chosen file type for
/// any other name.
pub fn format_for(path: &Path, type_index: u32) -> Option<ExportFormat> {
    let extension = path.extension().and_then(|extension| extension.to_str());
    [ExportFormat::Csv, ExportFormat::Json]
        .into_iter()
        .find(|format| {
            extension.is_some_and(|extension| extension.eq_ignore_ascii_case(format.extension()))
        })
        .or_else(|| format_from_type_index(type_index))
}

/// Whether an `HRESULT` from `Show` means the user
/// cancelled: `HRESULT_FROM_WIN32(ERROR_CANCELLED)`.
pub fn is_cancel(code: u32) -> bool {
    code == 0x8007_04C7
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SaveDialogResult {
    Chosen { path: PathBuf, format: ExportFormat },
    Cancelled,
}

/// Show the save dialog owned by `hwnd`, starting with
/// `default_file_name` (for example `apps.csv`).
pub fn show_save_dialog(
    hwnd: HWND,
    default_file_name: &str,
) -> Result<SaveDialogResult, PlatformError> {
    // unsafe: CoInitializeEx sets up the STA apartment for this
    // thread. `S_FALSE` (1) means it was already initialised as
    // an STA, which is fine; anything else fails the dialog.
    let init =
        unsafe { CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED) };
    if init != HRESULT(0) && init != HRESULT(1) {
        return Err(PlatformError::with_code(
            "show save dialog",
            default_file_name,
            init.0 as u32,
        ));
    }
    let result = show_save_dialog_inner(hwnd, default_file_name);
    // unsafe: balances the CoInitializeEx above. `S_FALSE` also
    // counts as a successful call and must be balanced.
    unsafe { CoUninitialize() };
    result
}

fn show_save_dialog_inner(
    hwnd: HWND,
    default_file_name: &str,
) -> Result<SaveDialogResult, PlatformError> {
    // unsafe: CoCreateInstance creates the dialog object; the
    // GUID and the interface ID are read-only constants.
    let dialog: IFileSaveDialog = unsafe {
        CoCreateInstance(&FileSaveDialog, None, CLSCTX_INPROC_SERVER).map_err(|err| {
            PlatformError::with_code("create save dialog", default_file_name, err.code().0 as u32)
        })?
    };
    // The UTF-16 buffers stay alive until the dialog closes,
    // so the shell can read the filter strings at any point.
    let filter_buffers: Vec<[Vec<u16>; 2]> = filters()
        .iter()
        .map(|filter| [wide(filter.name), wide(filter.spec)])
        .collect();
    let specs: Vec<Common::COMDLG_FILTERSPEC> = filter_buffers
        .iter()
        .map(|buffers| Common::COMDLG_FILTERSPEC {
            pszName: PCWSTR::from_raw(buffers[0].as_ptr()),
            pszSpec: PCWSTR::from_raw(buffers[1].as_ptr()),
        })
        .collect();
    // unsafe: the calls below pass pointers into `specs` and
    // the buffers kept alive above.
    unsafe {
        dialog
            .SetFileTypes(&specs)
            .map_err(|err| failed("set save dialog file types", default_file_name, err))?;
        dialog
            .SetFileTypeIndex(ExportFormat::Csv.type_index())
            .map_err(|err| failed("set save dialog file type", default_file_name, err))?;
        // With a default extension set, Windows adds it to a name
        // typed without one, and changes it when the user picks
        // the other file type. It does so before it asks about
        // replacing a file, so it asks about the right one.
        let extension = wide(ExportFormat::Csv.extension());
        dialog
            .SetDefaultExtension(PCWSTR::from_raw(extension.as_ptr()))
            .map_err(|err| failed("set save dialog extension", default_file_name, err))?;
        // Added to the options Windows starts with, which include
        // refusing folders that do not exist and read-only files.
        let options = dialog
            .GetOptions()
            .map_err(|err| failed("read save dialog options", default_file_name, err))?;
        dialog
            .SetOptions(options | FOS_OVERWRITEPROMPT | FOS_FORCEFILESYSTEM)
            .map_err(|err| failed("set save dialog options", default_file_name, err))?;
        let title = wide("Save app list");
        dialog
            .SetTitle(PCWSTR::from_raw(title.as_ptr()))
            .map_err(|err| failed("set save dialog title", default_file_name, err))?;
        let name = wide(default_file_name);
        dialog
            .SetFileName(PCWSTR::from_raw(name.as_ptr()))
            .map_err(|err| failed("set save dialog file name", default_file_name, err))?;
        if let Err(err) = dialog.Show(Some(hwnd)) {
            if is_cancel(err.code().0 as u32) {
                return Ok(SaveDialogResult::Cancelled);
            }
            return Err(failed("show save dialog", default_file_name, err));
        }
        let index = dialog
            .GetFileTypeIndex()
            .map_err(|err| failed("read save dialog file type", default_file_name, err))?;
        let item = dialog
            .GetResult()
            .map_err(|err| failed("read save dialog result", default_file_name, err))?;
        let name: PWSTR = item
            .GetDisplayName(SIGDN_FILESYSPATH)
            .map_err(|err| failed("read save dialog path", default_file_name, err))?;
        let path = read_and_free(name).map_err(|err| {
            PlatformError::with_code("read save dialog path", default_file_name, err)
        })?;
        let format = format_for(&path, index)
            .ok_or_else(|| PlatformError::new("read save dialog file type", default_file_name))?;
        Ok(SaveDialogResult::Chosen { path, format })
    }
}

fn failed(operation: &'static str, target: &str, err: windows::core::Error) -> PlatformError {
    PlatformError::with_code(operation, target, err.code().0 as u32)
}

fn read_and_free(name: PWSTR) -> Result<PathBuf, u32> {
    // unsafe: `name` points at a NUL-terminated UTF-16 string
    // allocated by the shell; copy it out, then free it with
    // `CoTaskMemFree`, as in `recycle.rs`.
    let units: Vec<u16> = unsafe {
        let mut units = Vec::new();
        let mut cursor = name.as_ptr();
        while !cursor.is_null() && *cursor != 0 {
            units.push(*cursor);
            cursor = cursor.add(1);
        }
        if cursor.is_null() { Vec::new() } else { units }
    };
    unsafe { CoTaskMemFree(Some(name.as_ptr().cast())) };
    String::from_utf16(&units).map(PathBuf::from).map_err(|_| 0)
}

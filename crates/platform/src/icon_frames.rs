//! Reading an icon's own pictures, for the icons that
//! `PrivateExtractIconsW` gives nothing for.
//!
//! An icon holds one picture ("frame") per size. An `.ico` file
//! and a program's icon group list them the same way, except
//! that a file gives each frame's place and a group its number.
//! A frame is either a PNG or an old-style bitmap. Installer
//! also stores icons under names that do not say what is
//! inside, so the content decides, never the name.
//!
//! A program is opened as data only. None of its code runs.

use windows::Win32::Foundation::{FreeLibrary, HMODULE};
use windows::Win32::System::LibraryLoader::{
    EnumResourceNamesW, FindResourceW, LOAD_LIBRARY_AS_DATAFILE, LOAD_LIBRARY_AS_IMAGE_RESOURCE,
    LoadLibraryExW, LoadResource, LockResource, SizeofResource,
};
use windows::Win32::UI::WindowsAndMessaging::{
    CreateIconFromResourceEx, DestroyIcon, LR_DEFAULTCOLOR, RT_GROUP_ICON, RT_ICON,
};
use windows::core::{BOOL, PCWSTR};

use crate::icon::{IconImage, decode_bytes, icon_pixels};

/// Far larger than any icon, and small enough to read whole.
const MAX_ICON_FILE: u64 = 4 * 1024 * 1024;
const PNG_START: &[u8] = b"\x89PNG\r\n\x1a\n";

/// One picture in an icon.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Frame {
    pub side: u32,
    pub bits: u16,
    pub length: u32,
    /// Its offset in an `.ico` file, or its resource number in a
    /// program.
    pub place: u32,
}

/// The frames an icon lists. `entry` is 16 bytes in a file and
/// 14 in a program. `None` when this is not an icon.
pub(crate) fn frames(bytes: &[u8], entry: usize) -> Option<Vec<Frame>> {
    let word = |at: usize| Some(u16::from_le_bytes(bytes.get(at..at + 2)?.try_into().ok()?));
    let long = |at: usize| Some(u32::from_le_bytes(bytes.get(at..at + 4)?.try_into().ok()?));
    if word(0)? != 0 || word(2)? != 1 {
        return None;
    }
    let mut found = Vec::new();
    for index in 0..usize::from(word(4)?) {
        let at = 6 + index * entry;
        // Zero stands for 256.
        let side = |value: u8| if value == 0 { 256 } else { u32::from(value) };
        found.push(Frame {
            side: side(*bytes.get(at)?).max(side(*bytes.get(at + 1)?)),
            bits: word(at + 6)?,
            length: long(at + 8)?,
            place: if entry == 16 {
                long(at + 12)?
            } else {
                u32::from(word(at + 12)?)
            },
        });
    }
    Some(found)
}

/// The best frame for `size`: the smallest that is large
/// enough, or else the largest, with the most colours.
pub(crate) fn best_frame(frames: &[Frame], size: u32) -> Option<Frame> {
    frames.iter().copied().min_by_key(|frame| {
        let distance = if frame.side >= size {
            frame.side - size
        } else {
            10_000 - frame.side
        };
        (distance, u16::MAX - frame.bits)
    })
}

/// The icon in `path`, whatever its name says it is.
pub(crate) fn frame_icon(path: &str, index: i32, size: u32) -> Option<IconImage> {
    let length = std::fs::metadata(path).ok()?.len();
    if length <= MAX_ICON_FILE
        && let Ok(bytes) = std::fs::read(path)
        && let Some(listed) = frames(&bytes, 16)
    {
        let frame = best_frame(&listed, size)?;
        let start = usize::try_from(frame.place).ok()?;
        let end = start.checked_add(usize::try_from(frame.length).ok()?)?;
        return frame_image(bytes.get(start..end)?, size);
    }
    program_icon(path, index, size)
}

fn frame_image(bytes: &[u8], size: u32) -> Option<IconImage> {
    if bytes.starts_with(PNG_START) {
        return decode_bytes(bytes, size);
    }
    let side = i32::try_from(size).ok()?;
    // unsafe: reads only `bytes`. 0x00030000 is the one icon
    // version there is.
    let icon =
        unsafe { CreateIconFromResourceEx(bytes, true, 0x0003_0000, side, side, LR_DEFAULTCOLOR) }
            .ok()?;
    let image = icon_pixels(icon);
    // unsafe: the handle was made above and is not used again.
    let _ = unsafe { DestroyIcon(icon) };
    image
}

/// A program opened as data. Closes on drop.
struct Program(HMODULE);

impl Drop for Program {
    fn drop(&mut self) {
        // unsafe: the handle is ours and not used again.
        let _ = unsafe { FreeLibrary(self.0) };
    }
}

impl Program {
    fn open(path: &str) -> Option<Self> {
        let wide = crate::win32::wide(path);
        // unsafe: `wide` ends with a NUL and outlives the call.
        // Opened as data, so nothing in it is started.
        unsafe {
            LoadLibraryExW(
                PCWSTR::from_raw(wide.as_ptr()),
                None,
                LOAD_LIBRARY_AS_DATAFILE | LOAD_LIBRARY_AS_IMAGE_RESOURCE,
            )
        }
        .ok()
        .map(Self)
    }

    fn resource(&self, name: PCWSTR, kind: PCWSTR) -> Option<&[u8]> {
        // unsafe: the bytes stay valid until the program is
        // closed, and the result cannot outlive `self`. The
        // length is the one Windows gives for them.
        unsafe {
            let found = FindResourceW(Some(self.0), name, kind);
            if found.is_invalid() {
                return None;
            }
            let length = usize::try_from(SizeofResource(Some(self.0), found)).ok()?;
            let loaded = LoadResource(Some(self.0), found).ok()?;
            let start = LockResource(loaded).cast::<u8>();
            (!start.is_null() && length > 0).then(|| std::slice::from_raw_parts(start, length))
        }
    }
}

/// Where the search for a program's icon group stands.
struct Search {
    left: u32,
    group: Option<Vec<u8>>,
}

fn program_icon(path: &str, index: i32, size: u32) -> Option<IconImage> {
    let program = Program::open(path)?;
    let group = match u16::try_from(-i64::from(index)) {
        // A negative index is the group's own number.
        Ok(number) if index < 0 => program.resource(numbered(number), RT_GROUP_ICON)?.to_vec(),
        _ => {
            let mut search = Search {
                left: u32::try_from(index).ok()?,
                group: None,
            };
            // unsafe: `search` outlives the call, which runs the
            // callback before it returns. It reports an error
            // when the callback stops it early, so the result
            // says nothing.
            let _ = unsafe {
                EnumResourceNamesW(
                    Some(program.0),
                    RT_GROUP_ICON,
                    Some(next_group),
                    std::ptr::from_mut(&mut search) as isize,
                )
            };
            search.group?
        }
    };
    let frame = best_frame(&frames(&group, 14)?, size)?;
    let bytes = program.resource(numbered(u16::try_from(frame.place).ok()?), RT_ICON)?;
    frame_image(bytes, size)
}

/// A resource number, in the form Windows takes in place of a
/// name.
fn numbered(number: u16) -> PCWSTR {
    PCWSTR::from_raw(std::ptr::without_provenance(usize::from(number)))
}

unsafe extern "system" fn next_group(
    module: HMODULE,
    kind: PCWSTR,
    name: PCWSTR,
    search: isize,
) -> BOOL {
    // unsafe: the pointer `program_icon` passed, used only while
    // its call runs.
    let search = unsafe { &mut *(search as *mut Search) };
    if search.left > 0 {
        search.left -= 1;
        return true.into();
    }
    // Borrowed from the caller, so it must not be closed here.
    let program = std::mem::ManuallyDrop::new(Program(module));
    search.group = program.resource(name, kind).map(<[u8]>::to_vec);
    false.into()
}

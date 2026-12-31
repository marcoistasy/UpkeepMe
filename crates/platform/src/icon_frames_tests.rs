//! Tests for reading an icon's own pictures.

use windows::Win32::System::LibraryLoader::{
    BeginUpdateResourceW, EndUpdateResourceW, UpdateResourceW,
};
use windows::Win32::UI::WindowsAndMessaging::{RT_GROUP_ICON, RT_ICON};
use windows::core::PCWSTR;

use crate::icon::{IconImage, extract_icon, with_com};
use crate::icon_frames::{Frame, best_frame, frames};

/// A 64 by 64 PNG of one colour: 10, 150, 250.
const PNG: &[u8] = &[
    137, 80, 78, 71, 13, 10, 26, 10, 0, 0, 0, 13, 73, 72, 68, 82, 0, 0, 0, 64, 0, 0, 0, 64, 8, 6,
    0, 0, 0, 170, 105, 113, 222, 0, 0, 0, 101, 73, 68, 65, 84, 120, 218, 237, 208, 177, 13, 0, 0,
    4, 0, 48, 179, 255, 227, 88, 11, 119, 136, 14, 125, 160, 145, 213, 243, 89, 8, 16, 32, 64, 128,
    0, 1, 2, 4, 8, 16, 32, 64, 128, 0, 1, 2, 4, 8, 16, 32, 64, 128, 0, 1, 2, 4, 8, 16, 32, 64, 128,
    0, 1, 2, 4, 8, 16, 32, 64, 128, 0, 1, 2, 4, 8, 16, 32, 64, 128, 0, 1, 2, 4, 8, 16, 32, 64, 128,
    0, 1, 2, 4, 8, 16, 32, 64, 128, 0, 1, 247, 45, 103, 58, 146, 104, 171, 147, 197, 77, 0, 0, 0,
    0, 73, 69, 78, 68, 174, 66, 96, 130,
];

fn frame_icon(path: &str, index: i32, size: u32) -> Option<IconImage> {
    with_com(|| crate::icon_frames::frame_icon(path, index, size))
}

/// One 64 by 64 frame, listed as in a file or in a program.
fn listing(place: u32, in_file: bool) -> Vec<u8> {
    let mut out = vec![0, 0, 1, 0, 1, 0, 64, 64, 0, 0, 1, 0, 32, 0];
    out.extend(u32::try_from(PNG.len()).expect("small").to_le_bytes());
    if in_file {
        out.extend(place.to_le_bytes());
    } else {
        out.extend(u16::try_from(place).expect("small").to_le_bytes());
    }
    out
}

struct Folder(std::path::PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("upkeepme-frames-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("make the test folder");
        Self(path)
    }

    fn file(&self, name: &str, bytes: &[u8]) -> String {
        let path = self.0.join(name);
        std::fs::write(&path, bytes).expect("write a file");
        path.to_string_lossy().into_owned()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn assert_blue(image: Option<IconImage>) {
    let image = image.expect("an icon");
    assert_eq!((image.width, image.height), (48, 48));
    let middle = (24 * 48 + 24) * 4;
    let found = &image.rgba[middle..middle + 4];
    assert!(
        found
            .iter()
            .zip([10u8, 150, 250, 255])
            .all(|(found, expected)| found.abs_diff(expected) <= 3),
        "{found:?}"
    );
}

#[test]
fn a_png_icon_is_read_whatever_its_name_says() {
    let folder = Folder::new("names");
    let mut icon = listing(22, true);
    icon.extend(PNG);
    // Installer uses all three kinds of name for the same thing.
    for name in ["App.ico", "AppIcon.exe", "AppIcon"] {
        let path = folder.file(name, &icon);
        assert_blue(frame_icon(&path, 0, 48));
        assert_blue(extract_icon(&path, 0, 48));
    }
}

#[test]
fn a_png_icon_inside_a_program_is_read() {
    let folder = Folder::new("program");
    let own = std::env::current_exe().expect("this program");
    let copy = folder.0.join("copy.exe");
    std::fs::copy(own, &copy).expect("copy this program");
    let path = copy.to_string_lossy().into_owned();
    let wide = crate::win32::wide(&path);
    let number = |value: usize| PCWSTR::from_raw(std::ptr::without_provenance(value));
    let group = listing(7, false);
    // unsafe: changes only the copy made above.
    unsafe {
        let update = BeginUpdateResourceW(PCWSTR::from_raw(wide.as_ptr()), false).expect("begin");
        for (kind, name, bytes) in [(RT_ICON, 7, PNG), (RT_GROUP_ICON, 3, &group)] {
            let length = u32::try_from(bytes.len()).expect("small");
            UpdateResourceW(
                update,
                kind,
                number(name),
                1033,
                Some(bytes.as_ptr().cast()),
                length,
            )
            .expect("add");
        }
        EndUpdateResourceW(update, false).expect("write");
    }
    assert_blue(frame_icon(&path, 0, 48));
    assert_blue(frame_icon(&path, -3, 48));
    assert_eq!(frame_icon(&path, 1, 48), None, "there is only one");
    assert_eq!(frame_icon(&path, -4, 48), None);
}

#[test]
fn the_smallest_large_enough_frame_wins() {
    let frame = |side, bits| Frame {
        side,
        bits,
        length: 0,
        place: 0,
    };
    let best = |frames: &[Frame]| best_frame(frames, 48).map(|frame| (frame.side, frame.bits));
    let all = [frame(16, 32), frame(256, 32), frame(64, 8), frame(64, 32)];
    assert_eq!(best(&all), Some((64, 32)));
    assert_eq!(best(&[frame(16, 32), frame(32, 8)]), Some((32, 8)));
    assert_eq!(best(&[]), None);
}

#[test]
fn a_damaged_icon_is_no_icon_and_never_a_panic() {
    let folder = Folder::new("damaged");
    let mut icon = listing(22, true);
    icon.extend(PNG);
    for cut in 0..icon.len() - 1 {
        let _ = frames(&icon[..cut], 16);
        let _ = frames(&icon[..cut], 14);
    }
    let path = folder.file("cut.ico", &icon[..40]);
    assert_eq!(frame_icon(&path, 0, 48), None);
    // A frame that claims to be far outside the file.
    let path = folder.file("far.ico", &listing(u32::MAX, true));
    assert_eq!(frame_icon(&path, 0, 48), None);
    for other in ["", "text", "MZ, but no program"] {
        let path = folder.file("other.exe", other.as_bytes());
        assert_eq!(frame_icon(&path, 0, 48), None, "{other}");
    }
}

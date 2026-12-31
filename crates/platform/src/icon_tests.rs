//! Icon tests: the pure pixel rules, then real decoding of
//! files each test writes into its own temporary folder.

use crate::icon::{bgra_to_rgba, extract_icon, fit, load_image};
use std::path::PathBuf;

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path =
            std::env::temp_dir().join(format!("upkeepme-icon-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).expect("make the test folder");
        Self(path)
    }

    fn file(&self, name: &str, bytes: &[u8]) -> String {
        let path = self.0.join(name);
        std::fs::write(&path, bytes).expect("write the test file");
        path.to_string_lossy().into_owned()
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

/// A 32-bit `.ico` holding one `side` by `side` picture of a
/// single colour, given as red, green, blue and alpha.
fn ico(side: u8, [red, green, blue, alpha]: [u8; 4]) -> Vec<u8> {
    let count = usize::from(side) * usize::from(side);
    let mask_row = usize::from(side).div_ceil(32) * 4;
    let image_len = 40 + count * 4 + mask_row * usize::from(side);
    let mut out = vec![0, 0, 1, 0, 1, 0, side, side, 0, 0, 1, 0, 32, 0];
    out.extend(u32::try_from(image_len).expect("small").to_le_bytes());
    out.extend(22u32.to_le_bytes());
    out.extend(40u32.to_le_bytes());
    out.extend(i32::from(side).to_le_bytes());
    out.extend((i32::from(side) * 2).to_le_bytes());
    out.extend([1, 0, 32, 0]);
    out.extend([0; 24]);
    for _ in 0..count {
        out.extend([blue, green, red, alpha]);
    }
    out.extend(std::iter::repeat_n(0, mask_row * usize::from(side)));
    out
}

/// A 24-bit `.bmp` of one colour. WIC reads it like a logo.
fn bmp(width: u32, height: u32, [red, green, blue]: [u8; 3]) -> Vec<u8> {
    let row = (width as usize * 3).div_ceil(4) * 4;
    let size = 54 + row * height as usize;
    let mut out = b"BM".to_vec();
    out.extend(u32::try_from(size).expect("small").to_le_bytes());
    out.extend([0; 4]);
    out.extend(54u32.to_le_bytes());
    out.extend(40u32.to_le_bytes());
    out.extend(width.to_le_bytes());
    out.extend(height.to_le_bytes());
    out.extend([1, 0, 24, 0]);
    out.extend([0; 24]);
    for _ in 0..height {
        let mut line = Vec::new();
        for _ in 0..width {
            line.extend([blue, green, red]);
        }
        line.resize(row, 0);
        out.extend(line);
    }
    out
}

/// Windows may round a colour by one when it scales or
/// converts a picture, so near enough is right.
fn assert_near(found: &[u8], expected: [u8; 4]) {
    assert!(
        found.len() == 4
            && found
                .iter()
                .zip(expected)
                .all(|(found, expected)| found.abs_diff(expected) <= 3),
        "{found:?} is not near {expected:?}"
    );
}

#[test]
fn blue_and_red_are_swapped_and_real_alpha_is_kept() {
    assert_eq!(
        bgra_to_rgba(vec![1, 2, 3, 128, 4, 5, 6, 0], None),
        vec![3, 2, 1, 128, 6, 5, 4, 0]
    );
}

#[test]
fn an_icon_without_alpha_uses_its_mask() {
    let mask = [0, 0, 0, 0, 255, 255, 255, 0];
    assert_eq!(
        bgra_to_rgba(vec![1, 2, 3, 0, 4, 5, 6, 0], Some(&mask)),
        vec![3, 2, 1, 255, 6, 5, 4, 0]
    );
}

#[test]
fn a_picture_keeps_its_shape_when_scaled() {
    assert_eq!(fit(100, 50, 48), Some((48, 24)));
    assert_eq!(fit(16, 16, 48), Some((48, 48)));
    assert_eq!(fit(4000, 1, 48), Some((48, 1)));
    assert_eq!(fit(0, 10, 48), None);
    assert_eq!(fit(5000, 10, 48), None);
}

#[test]
fn an_ico_file_gives_its_pixels() {
    let folder = Folder::new("ico");
    let path = folder.file("red é.ico", &ico(32, [200, 10, 20, 255]));
    let image = extract_icon(&path, 0, 32).expect("the icon must load");
    assert_eq!((image.width, image.height), (32, 32));
    assert_eq!(image.rgba.len(), 32 * 32 * 4);
    assert_near(&image.rgba[..4], [200, 10, 20, 255]);
}

#[test]
fn a_picture_file_is_scaled_and_converted() {
    let folder = Folder::new("logo");
    let path = folder.file("logo.bmp", &bmp(96, 48, [10, 150, 250]));
    let image = load_image(&path, 48).expect("the picture must load");
    assert_eq!((image.width, image.height), (48, 24));
    let middle = (12 * 48 + 24) * 4;
    assert_near(&image.rgba[middle..middle + 4], [10, 150, 250, 255]);
}

#[test]
fn a_missing_or_broken_file_is_simply_no_icon() {
    let folder = Folder::new("broken");
    let broken = folder.file("broken.png", b"not a picture");
    assert_eq!(load_image(&broken, 48), None);
    assert_eq!(extract_icon(&broken, 0, 48), None);
    let missing = folder.0.join("missing.exe").to_string_lossy().into_owned();
    assert_eq!(extract_icon(&missing, 0, 48), None);
    assert_eq!(load_image(&missing, 48), None);
    assert_eq!(extract_icon("", 0, 48), None);
    assert_eq!(extract_icon(&"C:\\long".repeat(60), 0, 48), None);
}

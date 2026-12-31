//! Read-only icon loading: one picture from a program or
//! `.ico` file, or a scaled `.png` logo, as plain RGBA
//! pixels.
//!
//! BCU's `BasicIconGetter` and `FileIconGetter` in
//! `ref/bcu/source/UninstallTools/Factory/InfoAdders/`
//! (Apache-2.0) use .NET's `Icon` class. This asks Windows
//! for the size the list needs instead. A program file is
//! read for its pictures and is never started.
//!
//! Every function name, flag and GUID here comes from the
//! `windows` 0.62.2 crate: `Win32/UI/WindowsAndMessaging`,
//! `Win32/Graphics/Gdi` and `Win32/Graphics/Imaging`.

use windows::Win32::Foundation::GENERIC_READ;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAP, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC,
    DeleteObject, GetDIBits, GetObjectW, HBITMAP, HDC,
};
use windows::Win32::Graphics::Imaging::{
    CLSID_WICImagingFactory, GUID_WICPixelFormat32bppRGBA, IWICBitmapDecoder, IWICImagingFactory,
    WICBitmapDitherTypeNone, WICBitmapInterpolationModeFant, WICBitmapPaletteTypeCustom,
    WICDecodeMetadataCacheOnDemand,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
};
use windows::Win32::UI::WindowsAndMessaging::{
    DestroyIcon, GetIconInfo, HICON, ICONINFO, PrivateExtractIconsW,
};
use windows::core::PCWSTR;

/// The largest side a source picture may have. A logo is
/// far smaller; anything larger is not worth decoding.
const MAX_SOURCE_SIDE: u32 = 4096;

/// One picture: 8-bit RGBA, straight alpha, top row first.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct IconImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

/// The icon at `index` in a program, library or `.ico`
/// file, at `size` by `size` pixels. A negative index is a
/// resource number, as in a `DisplayIcon` value. `None` when
/// the file has no such icon or cannot be read: a missing
/// icon is normal and is not an error.
///
/// Windows' own function is asked first. It gives nothing for
/// some icons that Windows shows elsewhere, so those are read
/// by [`crate::icon_frames`].
pub fn extract_icon(path: &str, index: i32, size: u32) -> Option<IconImage> {
    if size == 0 || path.is_empty() || path.contains('\0') {
        return None;
    }
    // Reading a PNG inside an icon needs COM.
    with_com(|| {
        extract_with_windows(path, index, size)
            .or_else(|| crate::icon_frames::frame_icon(path, index, size))
    })
}

pub(crate) fn extract_with_windows(path: &str, index: i32, size: u32) -> Option<IconImage> {
    // The API takes a fixed 260-unit buffer that includes the
    // closing NUL, so a longer path has no icon here.
    let units: Vec<u16> = path.encode_utf16().collect();
    if units.is_empty() || units.len() >= 260 || units.contains(&0) || size == 0 {
        return None;
    }
    let mut buffer = [0u16; 260];
    buffer[..units.len()].copy_from_slice(&units);
    let side = i32::try_from(size).ok()?;
    let mut handles = [HICON::default(); 1];
    // unsafe: `buffer` is NUL-terminated and `handles` has room
    // for the one icon asked for; both outlive the call.
    let found =
        unsafe { PrivateExtractIconsW(&buffer, index, side, side, Some(&mut handles), None, 0) };
    if found == 0 || found == u32::MAX || handles[0].is_invalid() {
        return None;
    }
    let image = icon_pixels(handles[0]);
    // unsafe: the handle was created by the call above and is
    // not used again.
    let _ = unsafe { DestroyIcon(handles[0]) };
    image
}

/// The pixels behind an icon handle.
pub(crate) fn icon_pixels(icon: HICON) -> Option<IconImage> {
    let mut info = ICONINFO::default();
    // unsafe: `icon` is a live handle and `info` outlives the
    // call. Windows creates the two bitmaps for us to free.
    unsafe { GetIconInfo(icon, &mut info) }.ok()?;
    let image = bitmap_pair_pixels(info.hbmColor, info.hbmMask);
    // unsafe: both bitmaps belong to us and are not used
    // again. Deleting a null handle does nothing.
    unsafe {
        let _ = DeleteObject(info.hbmColor.into());
        let _ = DeleteObject(info.hbmMask.into());
    }
    image
}

fn bitmap_pair_pixels(color: HBITMAP, mask: HBITMAP) -> Option<IconImage> {
    if color.is_invalid() {
        // A black-and-white icon has only a mask.
        return None;
    }
    let mut shape = BITMAP::default();
    let shape_size = i32::try_from(std::mem::size_of::<BITMAP>()).ok()?;
    // unsafe: GetObjectW writes at most `shape_size` bytes
    // into `shape`, which is exactly that large.
    let written = unsafe {
        GetObjectW(
            color.into(),
            shape_size,
            Some(std::ptr::from_mut(&mut shape).cast()),
        )
    };
    let width = u32::try_from(shape.bmWidth).ok()?;
    let height = u32::try_from(shape.bmHeight).ok()?;
    if written == 0
        || width == 0
        || height == 0
        || width > MAX_SOURCE_SIDE
        || height > MAX_SOURCE_SIDE
    {
        return None;
    }
    // unsafe: a memory device context, deleted below.
    let dc = unsafe { CreateCompatibleDC(None) };
    if dc.is_invalid() {
        return None;
    }
    let color_pixels = bitmap_bgra(dc, color, width, height);
    let mask_pixels = bitmap_bgra(dc, mask, width, height);
    // unsafe: the context was created above.
    let _ = unsafe { DeleteDC(dc) };
    Some(IconImage {
        width,
        height,
        rgba: bgra_to_rgba(color_pixels?, mask_pixels.as_deref()),
    })
}

/// A bitmap as 32-bit BGRA, top row first.
fn bitmap_bgra(dc: HDC, bitmap: HBITMAP, width: u32, height: u32) -> Option<Vec<u8>> {
    if bitmap.is_invalid() {
        return None;
    }
    let mut info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: u32::try_from(std::mem::size_of::<BITMAPINFOHEADER>()).ok()?,
            biWidth: i32::try_from(width).ok()?,
            // A negative height asks for the top row first.
            biHeight: -i32::try_from(height).ok()?,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    let mut pixels = vec![0u8; width as usize * height as usize * 4];
    // unsafe: `pixels` holds `height` rows of `width` 4-byte
    // pixels, the exact shape described by `info`.
    let rows = unsafe {
        GetDIBits(
            dc,
            bitmap,
            0,
            height,
            Some(pixels.as_mut_ptr().cast()),
            &mut info,
            DIB_RGB_COLORS,
        )
    };
    (rows != 0).then_some(pixels)
}

/// Swap blue and red. An old icon has no alpha at all, so
/// its mask decides: black in the mask is a visible pixel.
pub(crate) fn bgra_to_rgba(mut pixels: Vec<u8>, mask: Option<&[u8]>) -> Vec<u8> {
    let has_alpha = pixels.as_chunks::<4>().0.iter().any(|pixel| pixel[3] != 0);
    for (index, pixel) in pixels.as_chunks_mut::<4>().0.iter_mut().enumerate() {
        pixel.swap(0, 2);
        if !has_alpha {
            let hidden = mask
                .and_then(|mask| mask.get(index * 4))
                .is_some_and(|value| *value != 0);
            pixel[3] = if hidden { 0 } else { 255 };
        }
    }
    pixels
}

/// A picture file, such as a Store app's `.png` logo, scaled
/// to fit inside `size` by `size` with its shape kept. `None`
/// when it cannot be read or is not a picture.
pub fn load_image(path: &str, size: u32) -> Option<IconImage> {
    if size == 0 || path.is_empty() || path.contains('\0') {
        return None;
    }
    with_com(|| decode_image(path, size).ok().flatten())
}

pub(crate) fn with_com<T>(work: impl FnOnce() -> Option<T>) -> Option<T> {
    // unsafe: sets up COM for this thread. An error means the
    // thread already uses another COM mode, which works too,
    // but then it must not be undone here.
    let started = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok();
    let result = work();
    if started {
        // unsafe: balances the successful call above. `work`
        // released its COM objects when it returned.
        unsafe { CoUninitialize() };
    }
    result
}

/// A picture already in memory. COM must be set up.
pub(crate) fn decode_bytes(bytes: &[u8], size: u32) -> Option<IconImage> {
    let decode = || -> windows::core::Result<Option<IconImage>> {
        // unsafe: ordinary COM calls. The stream reads `bytes`,
        // which outlives everything made here.
        unsafe {
            let factory: IWICImagingFactory =
                CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
            let stream = factory.CreateStream()?;
            stream.InitializeFromMemory(bytes)?;
            let decoder = factory.CreateDecoderFromStream(
                &stream,
                std::ptr::null(),
                WICDecodeMetadataCacheOnDemand,
            )?;
            scaled(&factory, &decoder, size)
        }
    };
    decode().ok().flatten()
}

fn decode_image(path: &str, size: u32) -> windows::core::Result<Option<IconImage>> {
    let wide: Vec<u16> = path.encode_utf16().chain(std::iter::once(0)).collect();
    // unsafe: ordinary COM calls. `wide` and `pixels` outlive
    // the calls that use them, and CopyPixels is told the exact
    // size of `pixels`.
    unsafe {
        let factory: IWICImagingFactory =
            CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER)?;
        let decoder = factory.CreateDecoderFromFilename(
            PCWSTR::from_raw(wide.as_ptr()),
            None,
            GENERIC_READ,
            WICDecodeMetadataCacheOnDemand,
        )?;
        scaled(&factory, &decoder, size)
    }
}

/// The first picture in `decoder`, scaled to fit.
///
/// # Safety
///
/// COM must be set up on this thread.
unsafe fn scaled(
    factory: &IWICImagingFactory,
    decoder: &IWICBitmapDecoder,
    size: u32,
) -> windows::core::Result<Option<IconImage>> {
    // unsafe: ordinary COM calls. CopyPixels is told the exact
    // size of `rgba`.
    unsafe {
        let frame = decoder.GetFrame(0)?;
        let (mut source_width, mut source_height) = (0u32, 0u32);
        frame.GetSize(&mut source_width, &mut source_height)?;
        let Some((width, height)) = fit(source_width, source_height, size) else {
            return Ok(None);
        };
        let scaler = factory.CreateBitmapScaler()?;
        scaler.Initialize(&frame, width, height, WICBitmapInterpolationModeFant)?;
        let converter = factory.CreateFormatConverter()?;
        converter.Initialize(
            &scaler,
            &GUID_WICPixelFormat32bppRGBA,
            WICBitmapDitherTypeNone,
            None,
            0.0,
            WICBitmapPaletteTypeCustom,
        )?;
        let mut rgba = vec![0u8; width as usize * height as usize * 4];
        converter.CopyPixels(std::ptr::null(), width * 4, &mut rgba)?;
        Ok(Some(IconImage {
            width,
            height,
            rgba,
        }))
    }
}

/// The largest size inside `limit` by `limit` with the same
/// shape. `None` for an empty or absurdly large picture.
pub(crate) fn fit(width: u32, height: u32, limit: u32) -> Option<(u32, u32)> {
    if width == 0 || height == 0 || width > MAX_SOURCE_SIDE || height > MAX_SOURCE_SIDE {
        return None;
    }
    let longest = width.max(height);
    // Both factors are at most 4,096, so this cannot overflow.
    let scale = |side: u32| (side * limit.min(MAX_SOURCE_SIDE) / longest).max(1);
    Some((scale(width), scale(height)))
}

//! (Windows) A file's or a type's icon, the shell's: `SHGetFileInfoW` of the file (a program's own icon, a shortcut's
//! target's) or of the type's extension alone (`SHGFI_USEFILEATTRIBUTES`: no file read), its index in the system image
//! list, the icon taken from the list of the size nearest to the pixels wanted (`SHGetImageList`: 16, 32, 48 or 256)
//! and drawn in pixels. A MIME type's extension is the registry's (`HKEY_CLASSES_ROOT\MIME\Database\Content Type`),
//! else kompoz-mime's. COM is started on the calling thread for the call (the shell's image lists want it).
//!
//! An FFI module: each `unsafe` block says why it holds.

#![allow(unsafe_code)]

use crate::IconImage;
use kompoz_platform_sys::windows::sys::{narrow, wide};
use std::path::Path;
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDIBits,
    HGDIOBJ,
};
use windows::Win32::Storage::FileSystem::{FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL, FILE_FLAGS_AND_ATTRIBUTES};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize};
use windows::Win32::System::Registry::{HKEY_CLASSES_ROOT, RRF_RT_REG_SZ, RegGetValueW};
use windows::Win32::UI::Controls::{IImageList, ILD_TRANSPARENT};
use windows::Win32::UI::Shell::{
    SHFILEINFOW, SHGFI_SYSICONINDEX, SHGFI_USEFILEATTRIBUTES, SHGetFileInfoW, SHGetImageList, SHIL_EXTRALARGE,
    SHIL_JUMBO, SHIL_LARGE, SHIL_SMALL,
};
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, HICON, ICONINFO};
use windows::core::PCWSTR;

/// COM, started on this thread for as long as it lives.
struct Com;

impl Com {
    fn start() -> Com {
        // SAFETY: COM started on this thread; matched by the guard's CoUninitialize (a thread that has COM already
        // counts one more start, as COM wants).
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
        Com
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        // SAFETY: COM was started on this thread by `start`.
        unsafe { CoUninitialize() };
    }
}

/// The system image list nearest to `pixels`.
fn list_for(pixels: u32) -> i32 {
    match pixels {
        0..=16 => SHIL_SMALL as i32,
        17..=32 => SHIL_LARGE as i32,
        33..=48 => SHIL_EXTRALARGE as i32,
        _ => SHIL_JUMBO as i32,
    }
}

/// The icon of `name` (a file's path, or with `attributes` a name alone: `.pdf`) at about `pixels`.
fn icon_of(name: &str, attributes: Option<FILE_FLAGS_AND_ATTRIBUTES>, pixels: u32) -> Option<IconImage> {
    let _com = Com::start();
    let name = wide(name);
    let mut info = SHFILEINFOW::default();
    let mut flags = SHGFI_SYSICONINDEX;
    if attributes.is_some() {
        flags |= SHGFI_USEFILEATTRIBUTES;
    }
    // SAFETY: `name` is NUL-terminated; `info` is written by the call (only its icon index: no icon handle asked).
    let got = unsafe {
        SHGetFileInfoW(
            PCWSTR(name.as_ptr()),
            attributes.unwrap_or_default(),
            Some(&mut info),
            std::mem::size_of::<SHFILEINFOW>() as u32,
            flags,
        )
    };
    if got == 0 {
        return None;
    }
    // SAFETY: the system image list of that size (the shell's, shared: not ours to free).
    let list: IImageList = unsafe { SHGetImageList(list_for(pixels)) }.ok()?;
    // SAFETY: an index the shell gave for this list's system; the icon made is ours to destroy.
    let icon = unsafe { list.GetIcon(info.iIcon, ILD_TRANSPARENT.0) }.ok()?;
    let image = icon_pixels(icon);
    // SAFETY: the icon GetIcon made.
    let _ = unsafe { DestroyIcon(icon) };
    image
}

/// An icon's pixels (RGBA, not premultiplied: the icon's own alpha, or its mask's where it has none).
fn icon_pixels(icon: HICON) -> Option<IconImage> {
    let mut info = ICONINFO::default();
    // SAFETY: `icon` is a valid icon; `info` is written by the call (its bitmaps ours to delete).
    unsafe { GetIconInfo(icon, &mut info) }.ok()?;
    let read = |bitmap| -> Option<(u32, u32, Vec<u8>)> {
        // SAFETY: a memory DC compatible with the screen, deleted below.
        let dc = unsafe { CreateCompatibleDC(None) };
        let mut bmi = BITMAPINFO::default();
        bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        // SAFETY: a first call with no buffer fills the header with the bitmap's size.
        let got = unsafe { GetDIBits(dc, bitmap, 0, 0, None, &mut bmi, DIB_RGB_COLORS) };
        let (w, h) = (bmi.bmiHeader.biWidth.unsigned_abs(), bmi.bmiHeader.biHeight.unsigned_abs());
        let mut out = None;
        if got != 0 && w > 0 && h > 0 && w <= 1024 && h <= 1024 {
            bmi.bmiHeader.biBitCount = 32;
            bmi.bmiHeader.biCompression = BI_RGB.0;
            bmi.bmiHeader.biHeight = -(h as i32);
            let mut bgra = vec![0u8; (w * h * 4) as usize];
            // SAFETY: `bgra` has room for `h` rows of `w` 32-bit pixels, as the header asks.
            let rows = unsafe { GetDIBits(dc, bitmap, 0, h, Some(bgra.as_mut_ptr().cast()), &mut bmi, DIB_RGB_COLORS) };
            if rows as u32 == h {
                out = Some((w, h, bgra));
            }
        }
        // SAFETY: the DC made above.
        let _ = unsafe { DeleteDC(dc) };
        out
    };
    let colour = read(info.hbmColor);
    let mask = read(info.hbmMask);
    // SAFETY: the bitmaps GetIconInfo made, ours to delete.
    unsafe {
        let _ = DeleteObject(HGDIOBJ(info.hbmColor.0));
        let _ = DeleteObject(HGDIOBJ(info.hbmMask.0));
    }
    let (w, h, bgra) = colour?;
    let has_alpha = bgra.as_chunks::<4>().0.iter().any(|p| p[3] != 0);
    let mut rgba = Vec::with_capacity(bgra.len());
    for (i, p) in bgra.as_chunks::<4>().0.iter().enumerate() {
        let alpha = if has_alpha {
            p[3]
        } else {
            // (no alpha: the mask's black pixels are the icon's)
            match &mask {
                Some((_, _, m)) if m.len() == bgra.len() && m[i * 4] != 0 => 0,
                _ => 255,
            }
        };
        rgba.extend_from_slice(&[p[2], p[1], p[0], alpha]);
    }
    Some(IconImage::Pixels { width: w, height: h, rgba })
}

/// The icon of the file at `path`: its own (a program's, a shortcut's), its type's.
pub(crate) fn file_icon(path: &Path, pixels: u32) -> Option<IconImage> {
    let full = std::path::absolute(path).ok()?;
    if full.exists() {
        return icon_of(&full.to_string_lossy(), None, pixels);
    }
    let attributes = if full.extension().is_none() { FILE_ATTRIBUTE_DIRECTORY } else { FILE_ATTRIBUTE_NORMAL };
    let name = full.file_name()?.to_string_lossy().into_owned();
    icon_of(&name, Some(attributes), pixels)
}

/// The extension of `mime_type` as the registry has it (`.pdf`).
fn registered_extension(mime_type: &str) -> Option<String> {
    let key = wide(&format!("MIME\\Database\\Content Type\\{mime_type}"));
    let value = wide("Extension");
    let mut buf = vec![0u16; 260];
    let mut size = (buf.len() * 2) as u32;
    // SAFETY: the key and value names are NUL-terminated; `buf` has `size` bytes for the string.
    let status = unsafe {
        RegGetValueW(
            HKEY_CLASSES_ROOT,
            PCWSTR(key.as_ptr()),
            PCWSTR(value.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    status.is_ok().then(|| narrow(&buf)).filter(|e| e.starts_with('.'))
}

/// The icon of files of `mime_type` (a folder's of `inode/directory`).
pub(crate) fn type_icon(mime_type: &str, pixels: u32) -> Option<IconImage> {
    if mime_type == "inode/directory" {
        return icon_of("folder", Some(FILE_ATTRIBUTE_DIRECTORY), pixels);
    }
    let extension = registered_extension(mime_type).or_else(|| {
        kompoz_mime::MimeTypeMap::get_singleton().get_extension_from_mime_type(mime_type).map(|e| format!(".{e}"))
    })?;
    icon_of(&format!("file{extension}"), Some(FILE_ATTRIBUTE_NORMAL), pixels)
}

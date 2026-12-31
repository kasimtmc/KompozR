//! (macOS) A file's or a type's icon, NSWorkspace's: `iconForFile:` (a file's own: an app's, a folder's custom one),
//! `iconForContentType:` of the type's `UTType` (`typeWithMIMEType:`; macOS 11 and later, as KompozR's), drawn in
//! pixels at the size wanted.
//!
//! An FFI module: each `unsafe` block says why it holds.

#![allow(unsafe_code)]

use crate::IconImage;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject};
use objc2::{AllocAnyThread, msg_send};
use objc2_app_kit::{NSBitmapImageRep, NSGraphicsContext, NSImage, NSWorkspace};
use objc2_foundation::{NSPoint, NSRect, NSSize, NSString};
use std::path::Path;

/// `image` drawn `pixels` square: its RGBA pixels, not premultiplied.
fn pixels_of(image: &NSImage, pixels: u32) -> Option<IconImage> {
    let size = pixels.clamp(1, 1024) as isize;
    let rgb = NSString::from_str("NSDeviceRGBColorSpace");
    // SAFETY: NSBitmapImageRep's initializer of a bitmap it allocates itself (no planes given), 8-bit RGBA,
    // premultiplied (what a graphics context draws into).
    let rep = unsafe {
        NSBitmapImageRep::initWithBitmapDataPlanes_pixelsWide_pixelsHigh_bitsPerSample_samplesPerPixel_hasAlpha_isPlanar_colorSpaceName_bytesPerRow_bitsPerPixel(
            NSBitmapImageRep::alloc(),
            std::ptr::null_mut(),
            size,
            size,
            8,
            4,
            true,
            false,
            &rgb,
            size * 4,
            32,
        )
    }?;
    let context = NSGraphicsContext::graphicsContextWithBitmapImageRep(&rep)?;
    NSGraphicsContext::saveGraphicsState_class();
    NSGraphicsContext::setCurrentContext(Some(&context));
    image.drawInRect(NSRect::new(NSPoint::new(0.0, 0.0), NSSize::new(size as f64, size as f64)));
    context.flushGraphics();
    NSGraphicsContext::restoreGraphicsState_class();
    let data = rep.bitmapData();
    if data.is_null() {
        return None;
    }
    let n = size as usize;
    // SAFETY: the bitmap's data: `n` rows of `n * 4` bytes, alive as long as `rep`.
    let premultiplied = unsafe { std::slice::from_raw_parts(data, n * n * 4) };
    let mut rgba = Vec::with_capacity(premultiplied.len());
    for p in premultiplied.as_chunks::<4>().0.iter() {
        let a = p[3] as u32;
        let un = |c: u8| (c as u32 * 255 + a / 2).checked_div(a).map_or(0, |v| v.min(255) as u8);
        rgba.extend_from_slice(&[un(p[0]), un(p[1]), un(p[2]), p[3]]);
    }
    Some(IconImage::Pixels { width: n as u32, height: n as u32, rgba })
}

/// The icon of the file at `path` (its type's where it isn't there: NSWorkspace's of a path that isn't is a
/// document's).
pub(crate) fn file_icon(path: &Path, pixels: u32) -> Option<IconImage> {
    let full = std::path::absolute(path).ok()?;
    if !full.exists() {
        let mime = kompoz_mime::guess_content_type_from_name(&full.file_name()?.to_string_lossy())?;
        return type_icon(mime, pixels);
    }
    let image = NSWorkspace::sharedWorkspace().iconForFile(&NSString::from_str(&full.to_string_lossy()));
    pixels_of(&image, pixels)
}

/// The icon of files of `mime_type` (a folder's of `inode/directory`).
pub(crate) fn type_icon(mime_type: &str, pixels: u32) -> Option<IconImage> {
    let class = AnyClass::get(c"UTType")?;
    let ty: Option<Retained<AnyObject>> = if mime_type == "inode/directory" {
        // SAFETY: UTType's class method, taking an NSString identifier, answering a UTType or nil.
        unsafe { msg_send![class, typeWithIdentifier: &*NSString::from_str("public.folder")] }
    } else {
        // SAFETY: UTType's class method, taking an NSString, answering a UTType or nil.
        unsafe { msg_send![class, typeWithMIMEType: &*NSString::from_str(mime_type)] }
    };
    let ty = ty?;
    let workspace = NSWorkspace::sharedWorkspace();
    // SAFETY: NSWorkspace's `iconForContentType:` (macOS 11), taking a UTType, answering an NSImage (never nil).
    let image: Retained<NSImage> = unsafe { msg_send![&*workspace, iconForContentType: &*ty] };
    pixels_of(&image, pixels)
}

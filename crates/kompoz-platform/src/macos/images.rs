//! (stage 19) Pictures of the formats KompozR's own decoders lack decoded by ImageIO (the image loader's fallback
//! decoder, as BitmapFactory is Android's): HEIF and AVIF (macOS 13 on), TIFF, ICO, JPEG 2000, OpenEXR and the
//! cameras' raw files — whatever ImageIO reads.
//!
//! Decoded smaller where a smaller size is asked for, never whole first: by the power of two KompozR's decoders and
//! Android's take ([`image_sample_size`]), as ImageIO's thumbnail of the picture itself
//! (`CGImageSourceCreateThumbnailAtIndex`, made from the image, never a thumbnail the file holds: the image loader
//! picks a HEIF's own), which decodes at a reduced size where the codec can (JPEG's DCT scaling, a HEIF's tiles'
//! reduced resolutions); its few rounding pixels then drawn to the size exactly. The pixels as stored (an EXIF
//! orientation, a HEIF's `irot` and `imir` not applied: ImageIO turns them only where asked, the image loader does)
//! as straight RGBA in sRGB (Core Graphics matches the picture's colors to it as it draws).
//!
//! An FFI module: what ImageIO passes is raw; each `unsafe` block says why it holds.

#![allow(unsafe_code)]

use kompoz_graphics::{ImageBitmap, image_sample_size};
use kompoz_ui::platform::ImageRequestSize;
use std::ffi::c_void;
use std::ptr::null;

#[repr(C)]
#[derive(Clone, Copy)]
struct CGRect {
    x: f64,
    y: f64,
    width: f64,
    height: f64,
}

/// `CGImage`, opaque.
#[repr(C)]
struct CGImage {
    _opaque: [u8; 0],
}

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFAllocatorNull: *const c_void;
    static kCFBooleanTrue: *const c_void;
    static kCFBooleanFalse: *const c_void;
    // (their structs: only their addresses are passed)
    static kCFTypeDictionaryKeyCallBacks: u8;
    static kCFTypeDictionaryValueCallBacks: u8;
    fn CFDataCreateWithBytesNoCopy(
        allocator: *const c_void,
        bytes: *const u8,
        length: isize,
        deallocator: *const c_void,
    ) -> *const c_void;
    fn CFDictionaryCreate(
        allocator: *const c_void,
        keys: *const *const c_void,
        values: *const *const c_void,
        count: isize,
        key_callbacks: *const c_void,
        value_callbacks: *const c_void,
    ) -> *const c_void;
    fn CFDictionaryGetValue(dictionary: *const c_void, key: *const c_void) -> *const c_void;
    fn CFNumberCreate(allocator: *const c_void, kind: isize, value: *const c_void) -> *const c_void;
    fn CFNumberGetValue(number: *const c_void, kind: isize, value: *mut c_void) -> u8;
    fn CFRelease(object: *const c_void);
}

/// `kCFNumberSInt64Type`.
const NUMBER_I64: isize = 4;

#[link(name = "ImageIO", kind = "framework")]
unsafe extern "C" {
    static kCGImagePropertyPixelWidth: *const c_void;
    static kCGImagePropertyPixelHeight: *const c_void;
    static kCGImageSourceCreateThumbnailFromImageAlways: *const c_void;
    static kCGImageSourceThumbnailMaxPixelSize: *const c_void;
    static kCGImageSourceCreateThumbnailWithTransform: *const c_void;
    static kCGImageSourceShouldCacheImmediately: *const c_void;
    fn CGImageSourceCreateWithData(data: *const c_void, options: *const c_void) -> *const c_void;
    fn CGImageSourceGetType(source: *const c_void) -> *const c_void;
    fn CGImageSourceGetCount(source: *const c_void) -> usize;
    fn CGImageSourceCopyPropertiesAtIndex(source: *const c_void, index: usize, options: *const c_void)
    -> *const c_void;
    fn CGImageSourceCreateImageAtIndex(source: *const c_void, index: usize, options: *const c_void) -> *mut CGImage;
    fn CGImageSourceCreateThumbnailAtIndex(source: *const c_void, index: usize, options: *const c_void)
    -> *mut CGImage;
}

#[link(name = "CoreGraphics", kind = "framework")]
unsafe extern "C" {
    static kCGColorSpaceSRGB: *const c_void;
    fn CGImageGetWidth(image: *mut CGImage) -> usize;
    fn CGImageGetHeight(image: *mut CGImage) -> usize;
    fn CGImageRelease(image: *mut CGImage);
    fn CGColorSpaceCreateWithName(name: *const c_void) -> *mut c_void;
    fn CGColorSpaceRelease(space: *mut c_void);
    fn CGBitmapContextCreate(
        data: *mut c_void,
        width: usize,
        height: usize,
        bits_per_component: usize,
        bytes_per_row: usize,
        space: *mut c_void,
        bitmap_info: u32,
    ) -> *mut c_void;
    fn CGContextSetInterpolationQuality(context: *mut c_void, quality: i32);
    fn CGContextDrawImage(context: *mut c_void, rect: CGRect, image: *mut CGImage);
    fn CGContextRelease(context: *mut c_void);
}

/// `kCGImageAlphaPremultipliedLast | kCGBitmapByteOrder32Big`: R, G, B, A bytes in memory.
const RGBA_BITMAP: u32 = 1 | (4 << 12);
/// `kCGInterpolationHigh`.
const INTERPOLATION_HIGH: i32 = 3;

/// (Tests: each call to ImageIO and Core Graphics said as it is made, where CI's macOS traps.)
#[cfg(test)]
use tests::step as trace;
#[cfg(not(test))]
fn trace(_: &str) {}

/// A Core Foundation object of ours (a +1 reference), released as it goes.
struct Cf(*const c_void);

impl Cf {
    fn made(object: *const c_void) -> Option<Cf> {
        (!object.is_null()).then_some(Cf(object))
    }
}

impl Drop for Cf {
    fn drop(&mut self) {
        // SAFETY: our own reference, released once.
        unsafe { CFRelease(self.0) };
    }
}

/// A CGImage of ours (a +1 reference), released as it goes.
struct Image(*mut CGImage);

impl Drop for Image {
    fn drop(&mut self) {
        // SAFETY: our own reference, released once.
        unsafe { CGImageRelease(self.0) };
    }
}

/// A picture of a format KompozR's decoders lack decoded by ImageIO for `size` (the image loader's
/// [`FallbackDecoder`](crate::image_loader::FallbackDecoder)): its stored pixels as straight RGBA, by the power of two
/// [`image_sample_size`] gives (each side rounded up), and its full width and height. None for what ImageIO doesn't
/// read.
pub(super) fn decode(bytes: &[u8], size: ImageRequestSize) -> Option<(ImageBitmap, (i32, i32))> {
    objc2::rc::autoreleasepool(|_| decode_in_pool(bytes, size))
}

fn decode_in_pool(bytes: &[u8], size: ImageRequestSize) -> Option<(ImageBitmap, (i32, i32))> {
    let length = isize::try_from(bytes.len()).ok().filter(|&n| n > 0)?;
    // SAFETY: CFData over `bytes` without a copy (kCFAllocatorNull: never freed by it), alive until the source and
    // every image of it are released at this function's end.
    let data = Cf::made(unsafe { CFDataCreateWithBytesNoCopy(null(), bytes.as_ptr(), length, kCFAllocatorNull) })?;
    trace("CGImageSourceCreateWithData");
    // SAFETY: a source of the data (no options).
    let source = Cf::made(unsafe { CGImageSourceCreateWithData(data.0, null()) })?;
    // (Asked of a source of no format it knows, an image's properties trap in ImageIO: its type and its images first.)
    // SAFETY: the source's type (a borrowed UTI, null for none it reads) and how many images it has.
    if unsafe { CGImageSourceGetType(source.0).is_null() || CGImageSourceGetCount(source.0) == 0 } {
        return None;
    }
    trace("CGImageSourceCopyPropertiesAtIndex");
    // SAFETY: the first image's properties (a +1 dictionary or null).
    let properties = Cf::made(unsafe { CGImageSourceCopyPropertiesAtIndex(source.0, 0, null()) })?;
    let side = |key: *const c_void| -> Option<i32> {
        let mut value = 0i64;
        // SAFETY: the dictionary's value (borrowed; a CFNumber for these keys) read into `value` where it is there.
        let read = unsafe {
            let number = CFDictionaryGetValue(properties.0, key);
            !number.is_null() && CFNumberGetValue(number, NUMBER_I64, (&raw mut value).cast()) != 0
        };
        read.then(|| i32::try_from(value).ok()).flatten().filter(|&v| v > 0)
    };
    // SAFETY: ImageIO's constant keys.
    let (mut full_width, mut full_height) =
        (side(unsafe { kCGImagePropertyPixelWidth })?, side(unsafe { kCGImagePropertyPixelHeight })?);
    let target = |w: i32, h: i32| {
        let sample = image_sample_size(w, h, size.decode_size());
        ((w + sample - 1) / sample, (h + sample - 1) / sample)
    };
    let (mut width, mut height) = target(full_width, full_height);
    trace(&format!("{full_width} x {full_height} to {width} x {height}"));
    let image = if (width, height) == (full_width, full_height) {
        // SAFETY: the first image as stored (a +1 CGImage or null).
        unsafe { CGImageSourceCreateImageAtIndex(source.0, 0, null()) }
    } else {
        let max = i64::from(width.max(height));
        // SAFETY: a CFNumber of `max`.
        let max = Cf::made(unsafe { CFNumberCreate(null(), NUMBER_I64, (&raw const max).cast()) })?;
        // SAFETY: ImageIO's and Core Foundation's constants; the dictionary retains its keys and values.
        let options = unsafe {
            let keys = [
                kCGImageSourceCreateThumbnailFromImageAlways,
                kCGImageSourceThumbnailMaxPixelSize,
                kCGImageSourceCreateThumbnailWithTransform,
                kCGImageSourceShouldCacheImmediately,
            ];
            let values = [kCFBooleanTrue, max.0, kCFBooleanFalse, kCFBooleanTrue];
            CFDictionaryCreate(
                null(),
                keys.as_ptr(),
                values.as_ptr(),
                keys.len() as isize,
                (&raw const kCFTypeDictionaryKeyCallBacks).cast(),
                (&raw const kCFTypeDictionaryValueCallBacks).cast(),
            )
        };
        let options = Cf::made(options)?;
        // SAFETY: the first image scaled down, as stored (no transform), decoded now (a +1 CGImage or null).
        unsafe { CGImageSourceCreateThumbnailAtIndex(source.0, 0, options.0) }
    };
    trace(if image.is_null() { "no image" } else { "an image" });
    if image.is_null() {
        return None;
    }
    let image = Image(image);
    // SAFETY: the image's own size.
    let (got_width, got_height) = unsafe { (CGImageGetWidth(image.0), CGImageGetHeight(image.0)) };
    // (a picture whose properties give its shown size where it is turned: the image's own sides the stored ones)
    if full_width != full_height && (got_width > got_height) != (full_width > full_height) && got_width != got_height {
        (full_width, full_height) = (full_height, full_width);
        (width, height) = target(full_width, full_height);
    }
    let rgba = drawn(&image, width as usize, height as usize)?;
    trace("drawn");
    Some((ImageBitmap::from_pixels(width, height, rgba)?, (full_width, full_height)))
}

/// `image` drawn at `width` x `height` (Core Graphics' high-quality interpolation where those aren't its own) as
/// straight RGBA in sRGB.
fn drawn(image: &Image, width: usize, height: usize) -> Option<Vec<u8>> {
    let stride = width.checked_mul(4)?;
    let mut pixels = vec![0u8; stride.checked_mul(height)?];
    // SAFETY: a bitmap context over `pixels` (which outlives it: released below), the image drawn into it whole.
    unsafe {
        let space = CGColorSpaceCreateWithName(kCGColorSpaceSRGB);
        if space.is_null() {
            return None;
        }
        let context = CGBitmapContextCreate(pixels.as_mut_ptr().cast(), width, height, 8, stride, space, RGBA_BITMAP);
        CGColorSpaceRelease(space);
        if context.is_null() {
            return None;
        }
        CGContextSetInterpolationQuality(context, INTERPOLATION_HIGH);
        trace("CGContextDrawImage");
        CGContextDrawImage(context, CGRect { x: 0.0, y: 0.0, width: width as f64, height: height as f64 }, image.0);
        CGContextRelease(context);
    }
    // (premultiplied as drawn: made straight)
    for px in pixels.as_chunks_mut::<4>().0 {
        let a = u32::from(px[3]);
        if a != 0 && a != 255 {
            for c in &mut px[..3] {
                *c = ((u32::from(*c) * 255 + a / 2) / a).min(255) as u8;
            }
        }
    }
    Some(pixels)
}

#[cfg(test)]
mod tests {
    use super::*;

    const TURNED_HEIC: &[u8] = include_bytes!("../../tests/data/images/turned.heic");
    const TURNED_AVIF: &[u8] = include_bytes!("../../tests/data/images/turned.avif");
    const THUMB_HEIC: &[u8] = include_bytes!("../../../kompoz-graphics/tests/data/heif/thumb.heic");
    const THUMB_AVIF: &[u8] = include_bytes!("../../../kompoz-graphics/tests/data/heif/thumb.avif");
    const GRADIENT: &[u8] = include_bytes!("../../tests/data/images/gradient.tiff");

    /// What a test is doing, written to the process's stderr itself (not libtest's capture, lost where the process
    /// ends at a trap: an assertion of ImageIO's, a panic that can't unwind), with any panic, so the log says where.
    pub(super) fn step(text: &str) {
        use std::io::Write;
        static HOOK: std::sync::Once = std::sync::Once::new();
        HOOK.call_once(|| {
            let previous = std::panic::take_hook();
            std::panic::set_hook(Box::new(move |info| {
                let _ = writeln!(std::io::stderr().lock(), "macos::images: panic: {info}");
                previous(info);
            }));
        });
        let _ = writeln!(std::io::stderr().lock(), "macos::images: {text}");
    }

    /// (One test at a time: the log's steps in order.)
    static ONE: std::sync::Mutex<()> = std::sync::Mutex::new(());

    fn box_size(side: i32) -> ImageRequestSize {
        ImageRequestSize { width: side, height: side, ..Default::default() }
    }

    /// An 800 x 600 HEIF and AVIF (with a 200 x 150 thumbnail: not what is decoded) and a 301 x 203 TIFF decoded
    /// whole and smaller, each side rounded up.
    #[test]
    fn pictures_are_decoded_smaller() {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let heif_sizes = [(0, (800, 600)), (400, (400, 300)), (300, (400, 300)), (100, (100, 75))];
        let tiff_sizes = [(0, (301, 203)), (150, (151, 102)), (75, (76, 51))];
        for (name, bytes, full, sizes) in [
            ("gradient.tiff", GRADIENT, (301, 203), &tiff_sizes[..]),
            ("thumb.avif", THUMB_AVIF, (800, 600), &heif_sizes[..]),
            ("thumb.heic", THUMB_HEIC, (800, 600), &heif_sizes[..]),
        ] {
            for &(side, expected) in sizes {
                step(&format!("{name} box {side}"));
                let (image, got_full) = decode(bytes, box_size(side)).unwrap_or_else(|| panic!("{name}"));
                assert_eq!(got_full, full, "{name}");
                assert_eq!((image.width(), image.height()), expected, "{name} box {side}");
            }
        }
    }

    /// A HEIF's and an AVIF's pixels as stored, however its `irot` or `imir` shows them: a 120 x 80 picture, its blue
    /// corner top left; and decoded smaller.
    #[test]
    fn a_turned_heif_is_decoded_as_stored() {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        for (name, file) in [("turned.avif", TURNED_AVIF), ("turned.heic", TURNED_HEIC)] {
            let variants = [(b"irot", 0), (b"irot", 1), (b"irot", 2), (b"irot", 3), (b"imir", 0), (b"imir", 1)];
            for (kind, value) in variants {
                let mut bytes = file.to_vec();
                let at = bytes.windows(4).position(|w| w == b"irot").expect("an irot");
                bytes[at..at + 4].copy_from_slice(kind);
                bytes[at + 4] = value;
                let kind = std::str::from_utf8(kind).unwrap();
                for (side, expected) in [(0, (120, 80)), (60, (60, 40)), (30, (30, 20))] {
                    step(&format!("{name} {kind} {value} box {side}"));
                    let (image, full) = decode(&bytes, box_size(side)).unwrap_or_else(|| panic!("{name}"));
                    assert_eq!(full, (120, 80), "{name} {kind} {value}: the stored size");
                    assert_eq!((image.width(), image.height()), expected, "{name} {kind} {value} box {side}");
                    let pixels = image.cpu_copy().1.as_ref().clone();
                    let (w, h) = (image.width() as usize, image.height() as usize);
                    let at = |x: usize, y: usize| &pixels[(y * w + x) * 4..][..3];
                    // (blue top left, red on the right, green at the bottom: the picture as it was made)
                    let corners = [at(1, 1), at(w - 2, 1), at(1, h - 2)];
                    assert!(corners[0][2] > 200 && corners[0][0] < 60, "{name} {kind} {value}: {corners:?}");
                    assert!(corners[1][0] > 200 && corners[1][1] < 80, "{name} {kind} {value}: {corners:?}");
                    assert!(corners[2][1] > 180 && corners[2][0] < 60, "{name} {kind} {value}: {corners:?}");
                }
            }
        }
    }

    /// What nothing decodes is none.
    #[test]
    fn what_imageio_doesnt_read_is_none() {
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        step("not a picture");
        assert!(decode(b"not a picture at all", box_size(10)).is_none());
        step("no bytes");
        assert!(decode(&[], ImageRequestSize::default()).is_none());
        step("none: done");
    }
}

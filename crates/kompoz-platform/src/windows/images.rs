//! (stage 19) Pictures of the formats KompozR's own decoders lack decoded by WIC, the Windows Imaging Component (the
//! image loader's fallback decoder, as BitmapFactory is Android's): HEIF and AVIF where the Store's HEIF Image and
//! AV1 Video Extensions are installed, TIFF, ICO, JPEG XR, DDS and the cameras' raw files — whatever codecs Windows
//! has.
//!
//! Decoded smaller where a smaller size is asked for, never whole first: by the power of two KompozR's decoders and
//! Android's take ([`image_sample_size`]), the decoder's own scaling first where it has one
//! (`IWICBitmapSourceTransform`: JPEG's DCT scaling, a codec's reduced resolutions), the rest by WIC's Fant scaler
//! (an area average) pulling the rows it needs. The pixels as stored (an EXIF orientation, a HEIF's `irot` and `imir`
//! not applied: the image loader turns them) as straight RGBA, in the file's color values as they are (no color
//! management: WIC has none of its own on the way).
//!
//! WIC's interfaces declared here with windows-core's `#[interface]` (the `windows` crate's imaging bindings are a
//! feature this crate doesn't take): each in its vtable's order, with its IID, as the SDK's `wincodec.h` declares it
//! — every method up to the last one used, those not used kept for their slots —, their interface pointers as raw
//! pointers. Called on the loader's threads, each in COM's multithreaded apartment for the decode (entered if it
//! was in none).
//!
//! An FFI module: what WIC passes is raw; each `unsafe` block says why it holds.

#![allow(unsafe_code, non_snake_case, clippy::too_many_arguments)]

use ::windows::Win32::Foundation::{E_INVALIDARG, E_POINTER};
use ::windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize, IStream,
    IStream_Impl, IStream_Vtbl,
};
use ::windows_core::{BOOL, GUID, HRESULT, IUnknown, IUnknown_Vtbl, Interface, Result, interface};
use kompoz_graphics::{
    ExifOrientation, ImageBitmap, RgbaImage, apply_exif_orientation, heif_transformation, image_sample_size,
};
use kompoz_ui::platform::ImageRequestSize;
use std::ffi::c_void;
use std::ptr::{null, null_mut};

/// `CLSID_WICImagingFactory`.
const CLSID_WIC_IMAGING_FACTORY: GUID = GUID::from_u128(0xcacaf262_9370_4615_a13b_9f5539da4c0a);
/// `GUID_WICPixelFormat32bppRGBA`: straight alpha.
const FORMAT_RGBA: GUID = GUID::from_u128(0xf5c7ad2d_6a8d_43dd_a7a8_a29935261ae9);
/// `GUID_WICPixelFormat32bppPRGBA`: premultiplied, what the scaler averages.
const FORMAT_PRGBA: GUID = GUID::from_u128(0x3cc4a650_a527_4d37_a916_3142c7ebedba);
/// `WICDecodeMetadataCacheOnDemand`.
const METADATA_CACHE_ON_DEMAND: i32 = 0;
/// `WICBitmapDitherTypeNone`.
const DITHER_NONE: i32 = 0;
/// `WICBitmapPaletteTypeCustom`.
const PALETTE_CUSTOM: i32 = 0;
/// `WICBitmapInterpolationModeFant`.
const INTERPOLATION_FANT: i32 = 3;
/// `WICBitmapTransformRotate0`.
const TRANSFORM_NONE: i32 = 0;

/// The pixel formats a decoder's own scaling may give (`IWICBitmapSourceTransform::GetClosestPixelFormat`) whose
/// bytes a pixel this reads (others: the Fant scaler alone).
const TRANSFORM_FORMATS: [(GUID, u32); 9] = [
    (FORMAT_RGBA, 4),
    (FORMAT_PRGBA, 4),
    // (GUID_WICPixelFormat32bppBGRA, 32bppPBGRA, 32bppBGR)
    (GUID::from_u128(0x6fddc324_4e03_4bfe_b185_3d77768dc90f), 4),
    (GUID::from_u128(0x6fddc324_4e03_4bfe_b185_3d77768dc910), 4),
    (GUID::from_u128(0x6fddc324_4e03_4bfe_b185_3d77768dc90e), 4),
    // (24bppBGR, 24bppRGB)
    (GUID::from_u128(0x6fddc324_4e03_4bfe_b185_3d77768dc90c), 3),
    (GUID::from_u128(0x6fddc324_4e03_4bfe_b185_3d77768dc90d), 3),
    // (8bppGray, 32bppCMYK)
    (GUID::from_u128(0x6fddc324_4e03_4bfe_b185_3d77768dc908), 1),
    (GUID::from_u128(0x6fddc324_4e03_4bfe_b185_3d77768dc91c), 4),
];

/// `WICRect`.
#[repr(C)]
struct WicRect {
    x: i32,
    y: i32,
    width: i32,
    height: i32,
}

#[interface("ec5ec8a9-c395-4314-9c77-54d7a935ff70")]
unsafe trait IWICImagingFactory: IUnknown {
    fn CreateDecoderFromFilename(
        &self,
        filename: *const u16,
        vendor: *const GUID,
        access: u32,
        options: i32,
        decoder: *mut *mut c_void,
    ) -> HRESULT;
    fn CreateDecoderFromStream(
        &self,
        stream: *mut c_void,
        vendor: *const GUID,
        options: i32,
        decoder: *mut *mut c_void,
    ) -> HRESULT;
    fn CreateDecoderFromFileHandle(
        &self,
        file: usize,
        vendor: *const GUID,
        options: i32,
        decoder: *mut *mut c_void,
    ) -> HRESULT;
    fn CreateComponentInfo(&self, clsid: *const GUID, info: *mut *mut c_void) -> HRESULT;
    fn CreateDecoder(&self, format: *const GUID, vendor: *const GUID, decoder: *mut *mut c_void) -> HRESULT;
    fn CreateEncoder(&self, format: *const GUID, vendor: *const GUID, encoder: *mut *mut c_void) -> HRESULT;
    fn CreatePalette(&self, palette: *mut *mut c_void) -> HRESULT;
    fn CreateFormatConverter(&self, converter: *mut *mut c_void) -> HRESULT;
    fn CreateBitmapScaler(&self, scaler: *mut *mut c_void) -> HRESULT;
    fn CreateBitmapClipper(&self, clipper: *mut *mut c_void) -> HRESULT;
    fn CreateBitmapFlipRotator(&self, rotator: *mut *mut c_void) -> HRESULT;
    fn CreateStream(&self, stream: *mut *mut c_void) -> HRESULT;
    fn CreateColorContext(&self, context: *mut *mut c_void) -> HRESULT;
    fn CreateColorTransformer(&self, transformer: *mut *mut c_void) -> HRESULT;
    fn CreateBitmap(
        &self,
        width: u32,
        height: u32,
        format: *const GUID,
        option: i32,
        bitmap: *mut *mut c_void,
    ) -> HRESULT;
    fn CreateBitmapFromSource(&self, source: *mut c_void, option: i32, bitmap: *mut *mut c_void) -> HRESULT;
    fn CreateBitmapFromSourceRect(
        &self,
        source: *mut c_void,
        x: u32,
        y: u32,
        width: u32,
        height: u32,
        bitmap: *mut *mut c_void,
    ) -> HRESULT;
    fn CreateBitmapFromMemory(
        &self,
        width: u32,
        height: u32,
        format: *const GUID,
        stride: u32,
        size: u32,
        pixels: *const u8,
        bitmap: *mut *mut c_void,
    ) -> HRESULT;
}

#[interface("135ff860-22b7-4ddf-b0f6-218f4f299a43")]
unsafe trait IWICStream: IStream {
    fn InitializeFromIStream(&self, stream: *mut c_void) -> HRESULT;
    fn InitializeFromFilename(&self, filename: *const u16, access: u32) -> HRESULT;
    fn InitializeFromMemory(&self, buffer: *const u8, size: u32) -> HRESULT;
}

#[interface("9edde9e7-8dee-47ea-99df-e6faf2ed44bf")]
unsafe trait IWICBitmapDecoder: IUnknown {
    fn QueryCapability(&self, stream: *mut c_void, capability: *mut u32) -> HRESULT;
    fn Initialize(&self, stream: *mut c_void, options: i32) -> HRESULT;
    fn GetContainerFormat(&self, format: *mut GUID) -> HRESULT;
    fn GetDecoderInfo(&self, info: *mut *mut c_void) -> HRESULT;
    fn CopyPalette(&self, palette: *mut c_void) -> HRESULT;
    fn GetMetadataQueryReader(&self, reader: *mut *mut c_void) -> HRESULT;
    fn GetPreview(&self, preview: *mut *mut c_void) -> HRESULT;
    fn GetColorContexts(&self, count: u32, contexts: *mut *mut c_void, actual: *mut u32) -> HRESULT;
    fn GetThumbnail(&self, thumbnail: *mut *mut c_void) -> HRESULT;
    fn GetFrameCount(&self, count: *mut u32) -> HRESULT;
    fn GetFrame(&self, index: u32, frame: *mut *mut c_void) -> HRESULT;
}

/// What every stage of a picture is (a frame, a converter, a scaler, a bitmap).
#[interface("00000120-a8f2-4877-ba0a-fd2b6645fb94")]
unsafe trait IWICBitmapSource: IUnknown {
    fn GetSize(&self, width: *mut u32, height: *mut u32) -> HRESULT;
    fn GetPixelFormat(&self, format: *mut GUID) -> HRESULT;
    fn GetResolution(&self, x: *mut f64, y: *mut f64) -> HRESULT;
    fn CopyPalette(&self, palette: *mut c_void) -> HRESULT;
    fn CopyPixels(&self, rect: *const WicRect, stride: u32, size: u32, pixels: *mut u8) -> HRESULT;
}

#[interface("00000301-a8f2-4877-ba0a-fd2b6645fb94")]
unsafe trait IWICFormatConverter: IWICBitmapSource {
    fn Initialize(
        &self,
        source: *mut c_void,
        format: *const GUID,
        dither: i32,
        palette: *mut c_void,
        alpha_threshold_percent: f64,
        palette_type: i32,
    ) -> HRESULT;
}

#[interface("00000302-a8f2-4877-ba0a-fd2b6645fb94")]
unsafe trait IWICBitmapScaler: IWICBitmapSource {
    fn Initialize(&self, source: *mut c_void, width: u32, height: u32, mode: i32) -> HRESULT;
}

/// A frame's own scaling (and turning) as it decodes.
#[interface("3b16811b-6a43-4ec9-b713-3d5a0c13b940")]
unsafe trait IWICBitmapSourceTransform: IUnknown {
    fn CopyPixels(
        &self,
        rect: *const WicRect,
        width: u32,
        height: u32,
        format: *const GUID,
        transform: i32,
        stride: u32,
        size: u32,
        pixels: *mut u8,
    ) -> HRESULT;
    fn GetClosestSize(&self, width: *mut u32, height: *mut u32) -> HRESULT;
    fn GetClosestPixelFormat(&self, format: *mut GUID) -> HRESULT;
    fn DoesSupportTransform(&self, transform: i32, supported: *mut BOOL) -> HRESULT;
}

/// The interface a WIC method handed over through `out` (its reference ours), after `call` succeeded.
fn made<T: Interface>(call: impl FnOnce(*mut *mut c_void) -> HRESULT) -> Result<T> {
    let mut out = null_mut();
    call(&mut out).ok()?;
    if out.is_null() {
        return Err(E_POINTER.into());
    }
    // SAFETY: a successful WIC method put an interface pointer of T's in `out`, its reference handed over.
    Ok(unsafe { T::from_raw(out) })
}

/// COM's multithreaded apartment for this thread while it is held (left where it was entered here; a thread already
/// in an apartment of either kind keeps its own: WIC's objects work in both).
struct Apartment(bool);

impl Apartment {
    fn enter() -> Apartment {
        // SAFETY: no reserved pointer; balanced by Drop where it succeeded (S_FALSE too: already in the MTA).
        Apartment(unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) }.is_ok())
    }
}

impl Drop for Apartment {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: balances this thread's CoInitializeEx above; the decode's objects are released by now.
            unsafe { CoUninitialize() };
        }
    }
}

/// A picture of a format KompozR's decoders lack decoded by WIC for `size` (the image loader's
/// [`FallbackDecoder`](crate::image_loader::FallbackDecoder)): its stored pixels as straight RGBA, by the power of two
/// [`image_sample_size`] gives (each side rounded up), and its full width and height. None for what no codec of
/// Windows' decodes.
pub(super) fn decode(bytes: &[u8], size: ImageRequestSize) -> Option<(ImageBitmap, (i32, i32))> {
    let _apartment = Apartment::enter();
    decode_wic(bytes, size).ok().flatten()
}

/// [`decode`]'s work in the apartment: WIC's error where WIC failed (`WINCODEC_ERR_COMPONENTNOTFOUND`: no codec of
/// the format), none for a picture of no size or too big a one.
fn decode_wic(bytes: &[u8], size: ImageRequestSize) -> Result<Option<(ImageBitmap, (i32, i32))>> {
    let Ok(length) = u32::try_from(bytes.len()) else { return Ok(None) };
    // SAFETY: the factory made in this thread's apartment (entered by the caller).
    let factory: IWICImagingFactory =
        unsafe { CoCreateInstance(&CLSID_WIC_IMAGING_FACTORY, None, CLSCTX_INPROC_SERVER) }?;
    // SAFETY: the factory's method with its out pointer.
    let stream: IWICStream = made(|out| unsafe { factory.CreateStream(out) })?;
    // SAFETY: the stream reads `bytes`, alive and unmoved until the decoder, the frame and everything made from them
    // are released at this function's end.
    unsafe { stream.InitializeFromMemory(bytes.as_ptr(), length) }.ok()?;
    // SAFETY: the factory's method on a live stream (the decoder holds its own reference), with its out pointer.
    let decoder: IWICBitmapDecoder =
        made(|out| unsafe { factory.CreateDecoderFromStream(stream.as_raw(), null(), METADATA_CACHE_ON_DEMAND, out) })?;
    // SAFETY: the decoder's method with its out pointer.
    let frame: IWICBitmapSource = made(|out| unsafe { decoder.GetFrame(0, out) })?;
    let (mut shown_width, mut shown_height) = (0u32, 0u32);
    // SAFETY: the frame's method with its out pointers.
    unsafe { frame.GetSize(&mut shown_width, &mut shown_height) }.ok()?;
    // (WIC's HEIF decoder gives the picture as shown, its `irot` and `imir` applied: the stored one is turned back)
    let turn = heif_transformation(bytes).unwrap_or(ExifOrientation::NORMAL);
    let (Ok(sw), Ok(sh)) = (i32::try_from(shown_width), i32::try_from(shown_height)) else { return Ok(None) };
    let (full_width, full_height) = turn.shown_size(sw, sh);
    if full_width == 0 || full_height == 0 {
        return Ok(None);
    }
    let sample = image_sample_size(full_width, full_height, size.decode_size());
    let (width, height) = ((full_width + sample - 1) / sample, (full_height + sample - 1) / sample);
    let (shown_width, shown_height) = turn.shown_size(width, height);
    let (shown_width, shown_height) = (shown_width as u32, shown_height as u32);
    // (the decoder's own scaling where it has one, the rest by the scaler)
    let source = match decoders_own(&factory, &frame, shown_width, shown_height)? {
        Some(smaller) => smaller,
        None => frame,
    };
    let rgba = pixels(&factory, &source, shown_width, shown_height)?;
    let shown = RgbaImage { width: shown_width as i32, height: shown_height as i32, rgba };
    let stored = apply_exif_orientation(shown, undone(turn));
    Ok(ImageBitmap::from_pixels(stored.width, stored.height, stored.rgba)
        .map(|image| (image, (full_width, full_height))))
}

/// The orientation that undoes `turn` (a quarter turn the other way; the others their own undoing).
fn undone(turn: ExifOrientation) -> ExifOrientation {
    match turn.0 {
        6 => ExifOrientation(8),
        8 => ExifOrientation(6),
        _ => turn,
    }
}

/// The frame decoded smaller by its decoder (`IWICBitmapSourceTransform`) where it scales down to no less than
/// `width` x `height` (but less than the whole) in a format read here; none where it doesn't.
fn decoders_own(
    factory: &IWICImagingFactory,
    frame: &IWICBitmapSource,
    width: u32,
    height: u32,
) -> Result<Option<IWICBitmapSource>> {
    let Ok(transform) = frame.cast::<IWICBitmapSourceTransform>() else { return Ok(None) };
    let (mut full_width, mut full_height) = (0u32, 0u32);
    let (mut closest_width, mut closest_height) = (width, height);
    let mut format = FORMAT_RGBA;
    let mut unturned = BOOL(0);
    // SAFETY: the frame's and its transform's methods with their out pointers.
    unsafe {
        frame.GetSize(&mut full_width, &mut full_height).ok()?;
        transform.GetClosestSize(&mut closest_width, &mut closest_height).ok()?;
        transform.GetClosestPixelFormat(&mut format).ok()?;
        transform.DoesSupportTransform(TRANSFORM_NONE, &mut unturned).ok()?;
    }
    let smaller = closest_width < full_width || closest_height < full_height;
    let enough = closest_width >= width && closest_height >= height;
    let bytes_per_pixel = TRANSFORM_FORMATS.iter().find(|(f, _)| *f == format).map(|(_, b)| *b);
    let (true, true, true, Some(bytes_per_pixel)) = (unturned.as_bool(), smaller, enough, bytes_per_pixel) else {
        return Ok(None);
    };
    let stride = closest_width * bytes_per_pixel;
    let Some(length) = stride.checked_mul(closest_height) else { return Ok(None) };
    let mut buffer = vec![0u8; length as usize];
    // SAFETY: `buffer` holds `closest_height` rows of `stride` bytes; the bitmap made from it copies them.
    unsafe {
        transform
            .CopyPixels(
                null(),
                closest_width,
                closest_height,
                &format,
                TRANSFORM_NONE,
                stride,
                length,
                buffer.as_mut_ptr(),
            )
            .ok()?;
    }
    // SAFETY: `buffer`'s `length` bytes read (copied) by the factory's method, with its out pointer.
    let bitmap: IWICBitmapSource = made(|out| unsafe {
        factory.CreateBitmapFromMemory(closest_width, closest_height, &format, stride, length, buffer.as_ptr(), out)
    })?;
    Ok(Some(bitmap))
}

/// `source`'s pixels at `width` x `height` (scaled by the Fant scaler, averaging premultiplied pixels, where it is
/// bigger) as straight RGBA.
fn pixels(factory: &IWICImagingFactory, source: &IWICBitmapSource, width: u32, height: u32) -> Result<Vec<u8>> {
    let (mut source_width, mut source_height) = (0u32, 0u32);
    // SAFETY: the source's method with its out pointers.
    unsafe { source.GetSize(&mut source_width, &mut source_height) }.ok()?;
    let converted = |source: &IWICBitmapSource, format: &GUID| -> Result<IWICBitmapSource> {
        // SAFETY: the factory's method with its out pointer.
        let converter: IWICFormatConverter = made(|out| unsafe { factory.CreateFormatConverter(out) })?;
        // SAFETY: the converter's method on a live source (the converter holds its own reference).
        unsafe {
            converter.Initialize(source.as_raw(), format, DITHER_NONE, null_mut(), 0.0, PALETTE_CUSTOM).ok()?;
        }
        converter.cast()
    };
    let sized = if (source_width, source_height) == (width, height) {
        source.clone()
    } else {
        let premultiplied = converted(source, &FORMAT_PRGBA)?;
        // SAFETY: the factory's method with its out pointer.
        let scaler: IWICBitmapScaler = made(|out| unsafe { factory.CreateBitmapScaler(out) })?;
        // SAFETY: the scaler's method on a live source (the scaler holds its own reference).
        unsafe { scaler.Initialize(premultiplied.as_raw(), width, height, INTERPOLATION_FANT) }.ok()?;
        scaler.cast()?
    };
    let rgba = converted(&sized, &FORMAT_RGBA)?;
    let stride = width * 4;
    let Some(length) = stride.checked_mul(height) else { return Err(E_INVALIDARG.into()) };
    let mut out = vec![0u8; length as usize];
    // SAFETY: `out` holds `height` rows of `stride` bytes; the whole picture asked for (a null rectangle).
    unsafe { rgba.CopyPixels(null(), stride, length, out.as_mut_ptr()) }.ok()?;
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ::windows::Win32::Foundation::{WINCODEC_ERR_COMPONENTINITIALIZEFAILURE, WINCODEC_ERR_COMPONENTNOTFOUND};

    const GRADIENT: &[u8] = include_bytes!("../../tests/data/images/gradient.tiff");
    const TURNED_HEIC: &[u8] = include_bytes!("../../tests/data/images/turned.heic");
    const TURNED_AVIF: &[u8] = include_bytes!("../../tests/data/images/turned.avif");
    const THUMB_HEIC: &[u8] = include_bytes!("../../../kompoz-graphics/tests/data/heif/thumb.heic");
    const THUMB_AVIF: &[u8] = include_bytes!("../../../kompoz-graphics/tests/data/heif/thumb.avif");

    fn box_size(side: i32) -> ImageRequestSize {
        ImageRequestSize { width: side, height: side, ..Default::default() }
    }

    /// `bytes` decoded for `size` in an apartment of the test thread's; none (said so) where Windows has no codec
    /// of it that works.
    fn decoded(name: &str, bytes: &[u8], size: ImageRequestSize) -> Option<(ImageBitmap, (i32, i32))> {
        let _apartment = Apartment::enter();
        match decode_wic(bytes, size) {
            Ok(decoded) => Some(decoded.expect("a picture")),
            // (none, or one whose own decoder is missing: Windows' HEIF codec without the HEVC extension, as on CI)
            Err(e) if [WINCODEC_ERR_COMPONENTNOTFOUND, WINCODEC_ERR_COMPONENTINITIALIZEFAILURE].contains(&e.code()) => {
                println!("{name}: no codec of it on this Windows ({e:?}): skipped");
                None
            }
            Err(e) => panic!("{name}: {e:?}"),
        }
    }

    fn rgba(image: &ImageBitmap) -> Vec<u8> {
        image.cpu_copy().1.as_ref().clone()
    }

    /// The gradient's pixel at (x, y) of its 301 x 203 (as the test data was made).
    fn gradient(x: f64, y: f64) -> [f64; 4] {
        let (x, y) = (x.clamp(0.0, 300.0), y.clamp(0.0, 202.0));
        [x * 255.0 / 300.0, y * 255.0 / 202.0, (x + y) * 255.0 / 502.0, 128.0 + y * 127.0 / 202.0]
    }

    /// A TIFF (WIC's own codec, no scaling of its own: the Fant scaler's) decoded whole, halved and quartered, each
    /// side rounded up; each pixel within 4 of the gradient's value at its center.
    #[test]
    fn a_tiff_is_decoded_smaller() {
        for (side, expected) in [(0, (301, 203)), (1000, (301, 203)), (150, (151, 102)), (75, (76, 51))] {
            let (image, full) = decoded("gradient.tiff", GRADIENT, box_size(side)).expect("WIC's TIFF codec");
            assert_eq!(full, (301, 203));
            let (w, h) = (image.width(), image.height());
            assert_eq!((w, h), expected, "box {side}");
            let pixels = rgba(&image);
            let mut worst = 0.0f64;
            for y in 0..h {
                for x in 0..w {
                    // (the pixel's center in the whole picture's pixels; the last ones' as covered)
                    let fx = ((x as f64 + 0.5) * 301.0 / w as f64 - 0.5).min(300.0);
                    let fy = ((y as f64 + 0.5) * 203.0 / h as f64 - 0.5).min(202.0);
                    let want = gradient(fx, fy);
                    let i = ((y * w + x) * 4) as usize;
                    for c in 0..4 {
                        worst = worst.max((pixels[i + c] as f64 - want[c]).abs());
                    }
                }
            }
            println!("gradient.tiff box {side}: {w} x {h}, worst difference {worst:.1}");
            assert!(worst <= 6.0, "box {side}: a pixel {worst} away");
        }
    }

    /// `bytes` with its `irot` property (one byte) made `kind` with `value`: the same stored picture turned or
    /// mirrored otherwise.
    fn retransformed(bytes: &[u8], kind: &[u8; 4], value: u8) -> Vec<u8> {
        let mut bytes = bytes.to_vec();
        let at = bytes.windows(4).position(|w| w == b"irot").expect("an irot");
        bytes[at..at + 4].copy_from_slice(kind);
        bytes[at + 4] = value;
        bytes
    }

    /// A HEIF's and an AVIF's pixels as stored, however its `irot` or `imir` shows them (WIC's decoder applies them:
    /// turned back here): a 120 x 80 picture, its blue corner top left; and decoded smaller.
    #[test]
    fn a_turned_heif_is_decoded_as_stored() {
        for (name, file) in [("turned.heic", TURNED_HEIC), ("turned.avif", TURNED_AVIF)] {
            let variants = [(b"irot", 0), (b"irot", 1), (b"irot", 2), (b"irot", 3), (b"imir", 0), (b"imir", 1)];
            for (kind, value) in variants {
                let bytes = retransformed(file, kind, value);
                let kind = std::str::from_utf8(kind).unwrap();
                for (side, expected) in [(0, (120, 80)), (60, (60, 40)), (30, (30, 20))] {
                    let Some((image, full)) = decoded(name, &bytes, box_size(side)) else { return };
                    assert_eq!(full, (120, 80), "{name} {kind} {value}: the stored size");
                    assert_eq!((image.width(), image.height()), expected, "{name} {kind} {value} box {side}");
                    let pixels = rgba(&image);
                    let (w, h) = (image.width() as usize, image.height() as usize);
                    let at = |x: usize, y: usize| &pixels[(y * w + x) * 4..][..3];
                    // (blue top left, red on the right, green at the bottom: the picture as it was made)
                    let corners = [at(1, 1), at(w - 2, 1), at(1, h - 2)];
                    println!("{name} {kind} {value} box {side}: {w} x {h}, corners {corners:?}");
                    assert!(corners[0][2] > 200 && corners[0][0] < 60, "{name} {kind} {value}: {corners:?}");
                    assert!(corners[1][0] > 200 && corners[1][1] < 80, "{name} {kind} {value}: {corners:?}");
                    assert!(corners[2][1] > 180 && corners[2][0] < 60, "{name} {kind} {value}: {corners:?}");
                }
            }
        }
    }

    /// An 800 x 600 HEIF and AVIF (with a 200 x 150 thumbnail: not what is decoded) decoded whole and smaller.
    #[test]
    fn heifs_are_decoded_smaller() {
        for (name, bytes) in [("thumb.heic", THUMB_HEIC), ("thumb.avif", THUMB_AVIF)] {
            for (side, expected) in [(0, (800, 600)), (400, (400, 300)), (300, (400, 300)), (100, (100, 75))] {
                let Some((image, full)) = decoded(name, bytes, box_size(side)) else { break };
                assert_eq!(full, (800, 600), "{name}");
                assert_eq!((image.width(), image.height()), expected, "{name} box {side}");
            }
        }
    }

    /// What nothing decodes is none.
    #[test]
    fn what_no_codec_decodes_is_none() {
        assert!(decode(b"not a picture at all", box_size(10)).is_none());
        assert!(decode(&[], ImageRequestSize::default()).is_none());
    }
}

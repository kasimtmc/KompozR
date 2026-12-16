//! Requests and results (Coil's `coil3.request` and `coil3.size`, what the compose layer uses of them): what to
//! load (a path, a `file:`/`http(s):` URI, bytes), at what size and scale, cross-faded or not, with which
//! placeholder, error and fallback images; what came of it.

use crate::animated::{AnimatedImagePainter, AnimationListener};
use crate::compose::ConstraintsSizeResolver;
use kompoz_graphics::{FilterQuality, ImageBitmap};
use kompoz_ui::draw::{BitmapPainter, Painter};
use std::fmt;
use std::rc::Rc;
use std::sync::Arc;

/// What a request loads (Coil's `data: Any?`): what KompozR's platform image loader takes — a path (an asset, a
/// file next to the program), a `file:` or `http(s):` URI — or an image file's bytes; none (Coil's
/// `NullRequestData`: an error, the fallback shown).
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default)]
pub enum ImageData {
    #[default]
    Null,
    Uri(Arc<str>),
    Bytes(Arc<[u8]>),
}

impl ImageData {
    /// The key it is kept by in the memory cache (Coil's memory cache key's data): its text, or its bytes' hash.
    pub(crate) fn key(&self) -> String {
        match self {
            ImageData::Null => String::new(),
            ImageData::Uri(s) => s.to_string(),
            ImageData::Bytes(b) => {
                format!("bytes:{:016x}:{}", hash(b), b.len())
            }
        }
    }
}

/// The bytes' hash, 32 at a time with xxHash64's rounds (made on the UI thread: a photo's tens of MB in a few ms).
fn hash(bytes: &[u8]) -> u64 {
    const P1: u64 = 0x9E37_79B1_85EB_CA87;
    const P2: u64 = 0xC2B2_AE3D_27D4_EB4F;
    let mix = |h: u64, word: u64| h.wrapping_add(word.wrapping_mul(P2)).rotate_left(31).wrapping_mul(P1);
    let (blocks, rest) = bytes.as_chunks::<32>();
    let mut lanes = [1u64, 2, 3, 4].map(|n| n.wrapping_mul(P1));
    for block in blocks {
        for (lane, word) in lanes.iter_mut().zip(block.as_chunks::<8>().0) {
            *lane = mix(*lane, u64::from_le_bytes(*word));
        }
    }
    let h = lanes.into_iter().fold(bytes.len() as u64, mix);
    let h = rest.iter().fold(h, |h, b| mix(h, u64::from(*b)));
    // (xxHash64's last steps: every bit of it depends on all of them)
    let h = (h ^ (h >> 33)).wrapping_mul(P2);
    let h = (h ^ (h >> 29)).wrapping_mul(0x1656_67B1_9E37_79F9);
    h ^ (h >> 32)
}

impl From<&str> for ImageData {
    fn from(s: &str) -> Self {
        ImageData::Uri(s.into())
    }
}

impl From<String> for ImageData {
    fn from(s: String) -> Self {
        ImageData::Uri(s.into())
    }
}

impl From<&String> for ImageData {
    fn from(s: &String) -> Self {
        ImageData::Uri(s.as_str().into())
    }
}

impl From<Vec<u8>> for ImageData {
    fn from(b: Vec<u8>) -> Self {
        ImageData::Bytes(b.into())
    }
}

impl<T: Into<ImageData>> From<Option<T>> for ImageData {
    fn from(o: Option<T>) -> Self {
        o.map_or(ImageData::Null, Into::into)
    }
}

/// A side of a size (Coil's `Dimension`): pixels, or undefined (as big as it is).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Dimension {
    Pixels(i32),
    Undefined,
}

/// The size an image is wanted at (Coil's `coil3.size.Size`); `ORIGINAL`: both undefined, the whole image.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct CoilSize {
    pub width: Dimension,
    pub height: Dimension,
}

impl CoilSize {
    /// Kotlin: `Size.ORIGINAL`
    pub const ORIGINAL: CoilSize = CoilSize { width: Dimension::Undefined, height: Dimension::Undefined };

    pub fn new(width: i32, height: i32) -> CoilSize {
        CoilSize { width: Dimension::Pixels(width), height: Dimension::Pixels(height) }
    }
}

/// How an image is fitted to the size asked (Coil's `Scale`): to fill it (cropped) or to fit in it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Scale {
    /// Kotlin: `FILL`
    Fill,
    /// Kotlin: `FIT`
    Fit,
}

/// Whether the size must be met exactly (Coil's `Precision`; `Exact` unless the request or its loader says, but
/// for `AsyncImage`'s and the painter's requests of no precision of their own, which are `Inexact`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Precision {
    /// The image exactly the size resolved: fitted in it, or covering it, to the pixel (Coil's `computeDstSize`),
    /// scaled down or up (a picture decoded smaller by a power of two first, then resampled).
    /// Kotlin: `EXACT`
    Exact,
    /// A bigger or smaller image may do (the painter scales it as it draws): a picture decoded smaller by the power of
    /// two that keeps it at least that big; one smaller than the size as it is.
    /// Kotlin: `INEXACT`
    Inexact,
}

/// Where a request's size comes from (Coil's `SizeResolver`): a size, or the layout's constraints once it is
/// measured (Coil compose's `ConstraintsSizeResolver`).
#[derive(Clone)]
pub enum SizeResolver {
    Size(CoilSize),
    Constraints(Rc<ConstraintsSizeResolver>),
}

impl SizeResolver {
    /// Kotlin: `SizeResolver.ORIGINAL`
    pub const ORIGINAL: SizeResolver = SizeResolver::Size(CoilSize::ORIGINAL);

    /// The size, once known (a constraints resolver waits for its layout's first measure).
    pub async fn size(&self) -> CoilSize {
        match self {
            SizeResolver::Size(s) => *s,
            SizeResolver::Constraints(c) => c.size().await,
        }
    }
}

impl PartialEq for SizeResolver {
    fn eq(&self, other: &SizeResolver) -> bool {
        match (self, other) {
            (SizeResolver::Size(a), SizeResolver::Size(b)) => a == b,
            (SizeResolver::Constraints(a), SizeResolver::Constraints(b)) => Rc::ptr_eq(a, b),
            _ => false,
        }
    }
}

impl fmt::Debug for SizeResolver {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            SizeResolver::Size(s) => write!(f, "SizeResolver({s:?})"),
            SizeResolver::Constraints(_) => f.write_str("ConstraintsSizeResolver"),
        }
    }
}

/// What [`ImageRequestBuilder::memory_cache_key`] takes (Kotlin's `String?`): a text, or none.
pub trait MemoryCacheKey {
    fn key(self) -> Option<String>;
}

impl MemoryCacheKey for &str {
    fn key(self) -> Option<String> {
        Some(self.to_string())
    }
}

impl MemoryCacheKey for String {
    fn key(self) -> Option<String> {
        Some(self)
    }
}

impl MemoryCacheKey for &String {
    fn key(self) -> Option<String> {
        Some(self.clone())
    }
}

impl<K: MemoryCacheKey> MemoryCacheKey for Option<K> {
    fn key(self) -> Option<String> {
        self.and_then(K::key)
    }
}

/// An image a request gives (Coil's `Image`): a bitmap here, an animated picture's with its animation
/// ([`ImageBitmap::animation`]).
#[derive(Clone, PartialEq, Debug)]
pub struct Image {
    pub bitmap: ImageBitmap,
}

impl Image {
    pub fn new(bitmap: ImageBitmap) -> Image {
        Image { bitmap }
    }
    pub fn width(&self) -> i32 {
        self.bitmap.width()
    }
    pub fn height(&self) -> i32 {
        self.bitmap.height()
    }
    /// Its painter (Coil compose's `Image.asPainter(context, filterQuality)`): an animated picture's plays it, as many
    /// times as its file says.
    pub fn as_painter(&self, filter_quality: FilterQuality) -> Rc<dyn Painter> {
        self.painter(filter_quality, None)
    }
    /// Its painter as `request` has an animated picture played.
    pub(crate) fn painter(&self, filter_quality: FilterQuality, request: Option<&ImageRequest>) -> Rc<dyn Painter> {
        let (repeat_count, on_start, on_end) = request.map_or_else(Default::default, |r| {
            let repeat_count = r.repeat_count.filter(|n| *n != ImageRequest::ENCODED_LOOP_COUNT);
            (repeat_count, r.on_animation_start.clone(), r.on_animation_end.clone())
        });
        match AnimatedImagePainter::new(&self.bitmap, filter_quality, repeat_count, on_start, on_end) {
            Some(painter) => Rc::new(painter),
            None => self.still_painter(filter_quality),
        }
    }
    /// The painter of its bitmap alone (an animated picture's first frame).
    pub(crate) fn still_painter(&self, filter_quality: FilterQuality) -> Rc<dyn Painter> {
        Rc::new(BitmapPainter::with_quality(self.bitmap.clone(), filter_quality))
    }
}

impl From<ImageBitmap> for Image {
    fn from(bitmap: ImageBitmap) -> Image {
        Image::new(bitmap)
    }
}

/// A request (Coil's `ImageRequest`): its data, its size resolver, scale and precision (none: the loader's),
/// its cross-fade (ms; 0: none), its placeholder, error and fallback images. Equal by all of it (Coil's `@Poko`) but
/// what its animation's start and end are told to.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct ImageRequest {
    pub data: ImageData,
    pub size_resolver: Option<SizeResolver>,
    pub scale: Option<Scale>,
    pub precision: Option<Precision>,
    pub crossfade_millis: i32,
    pub placeholder: Option<Image>,
    pub error: Option<Image>,
    pub fallback: Option<Image>,
    pub use_existing_image_as_placeholder: bool,
    pub prefer_end_first_intrinsic_size: bool,
    /// Which files' EXIF orientation is applied (none: the loader's).
    pub exif_orientation_strategy: Option<ExifOrientationStrategy>,
    /// The most the image is decoded to each way (none: the loader's, 4096 x 4096 by default; see
    /// [`ImageRequestBuilder::max_bitmap_size`]).
    pub max_bitmap_size: Option<CoilSize>,
    /// Whether a JPEG is scaled down as it is decoded (none: the loader's, false by default; see
    /// [`ImageRequestBuilder::allow_jpeg_dct_scaling`]).
    pub allow_jpeg_dct_scaling: Option<bool>,
    /// Whether an Ultra HDR picture is shown in HDR (none: the loader's, false by default; see
    /// [`ImageRequestBuilder::allow_hdr`]).
    pub allow_hdr: Option<bool>,
    /// What the image is kept by in the memory cache (none: its data; see [`ImageRequestBuilder::memory_cache_key`]).
    pub memory_cache_key: Option<String>,
    /// Whether an animated picture is played (none: the loader's, true by default; see
    /// [`ImageRequestBuilder::allow_animation`]).
    pub allow_animation: Option<bool>,
    /// How many times it is played again (none: as its file says; see [`ImageRequestBuilder::repeat_count`]).
    pub repeat_count: Option<i32>,
    pub on_animation_start: AnimationListener,
    pub on_animation_end: AnimationListener,
}

/// Which image files' EXIF orientation is applied as they are decoded (Coil's `ExifOrientationStrategy`): the
/// picture turned and mirrored upright, its intrinsic size the upright one, and a smaller decode chosen by that size.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ExifOrientationStrategy(pub kompoz_graphics::ExifOrientationPolicy);

impl ExifOrientationStrategy {
    /// None applied: the pixels as stored.
    pub const IGNORE: ExifOrientationStrategy = ExifOrientationStrategy(kompoz_graphics::ExifOrientationPolicy::Ignore);
    /// JPEG's, WebP's and HEIF's (AVIF's too): the formats cameras write it in (Coil's default).
    pub const RESPECT_PERFORMANT: ExifOrientationStrategy =
        ExifOrientationStrategy(kompoz_graphics::ExifOrientationPolicy::RespectPerformant);
    /// Every format's that holds one, PNG's `eXIf` too.
    pub const RESPECT_ALL: ExifOrientationStrategy =
        ExifOrientationStrategy(kompoz_graphics::ExifOrientationPolicy::RespectAll);
}

impl Default for ExifOrientationStrategy {
    fn default() -> ExifOrientationStrategy {
        ExifOrientationStrategy::RESPECT_PERFORMANT
    }
}

impl ImageRequest {
    /// [`ImageRequestBuilder::repeat_count`]'s forever (coil-gif's `MovieDrawable.REPEAT_INFINITE`).
    pub const REPEAT_INFINITE: i32 = -1;
    /// [`ImageRequestBuilder::repeat_count`]'s as the file says (coil-gif's `AnimatedImageDecoder.ENCODED_LOOP_COUNT`).
    pub const ENCODED_LOOP_COUNT: i32 = -2;

    /// A builder (Coil's `ImageRequest.Builder(context)`).
    #[allow(non_snake_case)]
    pub fn Builder(context: &PlatformContext) -> ImageRequestBuilder {
        let _ = context;
        ImageRequestBuilder { request: ImageRequest::default() }
    }
    /// A builder of the same request (Coil's `newBuilder()`).
    pub fn new_builder(&self) -> ImageRequestBuilder {
        ImageRequestBuilder { request: self.clone() }
    }
    /// The size resolver, the original size where none was set (Coil's `sizeResolver`).
    pub fn size_resolver(&self) -> SizeResolver {
        self.size_resolver.clone().unwrap_or(SizeResolver::ORIGINAL)
    }
}

macro_rules! request_of {
    ($($t:ty),*) => {$(
        impl From<$t> for ImageRequest {
            fn from(data: $t) -> ImageRequest {
                ImageRequest { data: data.into(), ..ImageRequest::default() }
            }
        }
    )*};
}

request_of!(ImageData, &str, String, &String, Vec<u8>, Option<&str>, Option<String>);

/// Coil's `ImageRequest.Builder`.
pub struct ImageRequestBuilder {
    request: ImageRequest,
}

impl ImageRequestBuilder {
    pub fn data(mut self, data: impl Into<ImageData>) -> Self {
        self.request.data = data.into();
        self
    }
    /// Cross-faded over Coil's default 200 ms, or not (Coil's `crossfade(enable)`).
    pub fn crossfade(mut self, enable: bool) -> Self {
        self.request.crossfade_millis = if enable { 200 } else { 0 };
        self
    }
    /// Cross-faded over `duration_millis` (Coil's `crossfade(durationMillis)`).
    ///
    /// Kotlin: `crossfade(durationMillis: Int)`
    pub fn crossfade_millis(mut self, duration_millis: i32) -> Self {
        self.request.crossfade_millis = duration_millis.max(0);
        self
    }
    /// Kotlin: `size(width: Int, height: Int)`
    pub fn size(mut self, width: i32, height: i32) -> Self {
        self.request.size_resolver = Some(SizeResolver::Size(CoilSize::new(width, height)));
        self
    }
    /// Kotlin: `size(resolver: SizeResolver)`
    pub fn size_resolver(mut self, resolver: SizeResolver) -> Self {
        self.request.size_resolver = Some(resolver);
        self
    }
    pub fn scale(mut self, scale: Scale) -> Self {
        self.request.scale = Some(scale);
        self
    }
    pub fn precision(mut self, precision: Precision) -> Self {
        self.request.precision = Some(precision);
        self
    }
    pub fn placeholder(mut self, image: Option<Image>) -> Self {
        self.request.placeholder = image;
        self
    }
    pub fn error(mut self, image: Option<Image>) -> Self {
        self.request.error = image;
        self
    }
    pub fn fallback(mut self, image: Option<Image>) -> Self {
        self.request.fallback = image;
        self
    }
    /// Coil compose's `useExistingImageAsPlaceholder(enable)`.
    pub fn use_existing_image_as_placeholder(mut self, enable: bool) -> Self {
        self.request.use_existing_image_as_placeholder = enable;
        self
    }
    /// Coil compose's `preferEndFirstIntrinsicSize(enable)`.
    pub fn prefer_end_first_intrinsic_size(mut self, enable: bool) -> Self {
        self.request.prefer_end_first_intrinsic_size = enable;
        self
    }
    /// Which files' EXIF orientation this request applies (Coil's `bitmapFactoryExifOrientationStrategy`; by
    /// default the loader's).
    pub fn bitmap_factory_exif_orientation_strategy(mut self, strategy: ExifOrientationStrategy) -> Self {
        self.request.exif_orientation_strategy = Some(strategy);
        self
    }
    /// The most the image is decoded to each way (Coil's `maxBitmapSize(size)`; by default the loader's, 4096 x
    /// 4096): a bigger one is decoded smaller to fit it, whatever size is asked for. `Size.ORIGINAL` (or an
    /// undefined side): no limit that way — a photo at its full size (BitmapFactory's `inSampleSize = 1`), to edit
    /// or save; a bitmap bigger than the GPU's textures is still drawn (in tiles).
    pub fn max_bitmap_size(mut self, size: CoilSize) -> Self {
        self.request.max_bitmap_size = Some(size);
        self
    }
    /// Whether a JPEG decoded smaller than it is gets there as it is decoded (by default the loader's: no, it is decoded
    /// whole and its pixels averaged). To 1/2, 1/4 or 1/8 with smaller inverse DCTs, as libjpeg's `scale_denom` and
    /// BitmapFactory's `inSampleSize`: a big photo is there several times as fast, with a fraction of the memory. The
    /// image is as big either way, its pixels a little different; each way has its own in the memory cache. Nothing
    /// to other formats, nor on the web to http(s) URLs (the browser decodes those).
    pub fn allow_jpeg_dct_scaling(mut self, enable: bool) -> Self {
        self.request.allow_jpeg_dct_scaling = Some(enable);
        self
    }
    /// Whether an Ultra HDR JPEG (one with a gain map) is shown in HDR: brighter than SDR white by as much as the
    /// display shows now, its window in HDR while it is there. By default the loader's: no, the SDR picture, as a
    /// grid of photos wants it; a viewer of one photo allows it. Where the display or the platform has no HDR it is
    /// the SDR picture too. Each way has its own in the memory cache (an SDR one there stands in until the HDR one
    /// is loaded).
    pub fn allow_hdr(mut self, enable: bool) -> Self {
        self.request.allow_hdr = Some(enable);
        self
    }
    /// What the image is kept by in the memory cache, in place of its data (Coil's `memoryCacheKey(key)`): requests of
    /// one key share an image, whatever they load, and a file isn't looked at for changes: another key for another
    /// version of it. (Without one, a local file changed since its image was cached is loaded again.) How the image is
    /// decoded (its EXIF orientation, `max_bitmap_size` and the like) still keeps images apart. None: by its data.
    pub fn memory_cache_key(mut self, key: impl MemoryCacheKey) -> Self {
        self.request.memory_cache_key = key.key();
        self
    }
    /// Whether an animated GIF or WebP is played (by default the loader's: yes) or only its first frame shown.
    pub fn allow_animation(mut self, enable: bool) -> Self {
        self.request.allow_animation = Some(enable);
        self
    }
    /// How many times an animated picture is played again after the first (coil-gif's `repeatCount`): 0, once;
    /// [`REPEAT_INFINITE`](ImageRequest::REPEAT_INFINITE), forever; by default, or
    /// [`ENCODED_LOOP_COUNT`](ImageRequest::ENCODED_LOOP_COUNT), as its file says, as browsers do. Panics, as Coil
    /// throws, for less.
    #[track_caller]
    pub fn repeat_count(mut self, repeat_count: i32) -> Self {
        assert!(repeat_count >= ImageRequest::ENCODED_LOOP_COUNT, "Invalid repeatCount: {repeat_count}");
        self.request.repeat_count = Some(repeat_count);
        self
    }
    /// Called as an animated picture starts playing: as it is first drawn (coil-gif's `onAnimationStart`).
    pub fn on_animation_start(mut self, callback: impl Fn() + 'static) -> Self {
        self.request.on_animation_start = AnimationListener(Some(Rc::new(callback)));
        self
    }
    /// Called once an animated picture has been played as many times as it is (coil-gif's `onAnimationEnd`); not where it
    /// goes before that.
    pub fn on_animation_end(mut self, callback: impl Fn() + 'static) -> Self {
        self.request.on_animation_end = AnimationListener(Some(Rc::new(callback)));
        self
    }
    pub fn build(self) -> ImageRequest {
        self.request
    }
}

/// Where an image came from (Coil's `DataSource`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum DataSource {
    /// Kotlin: `MEMORY_CACHE`
    MemoryCache,
    /// Kotlin: `MEMORY`
    Memory,
    /// Kotlin: `DISK`
    Disk,
    /// Kotlin: `NETWORK`
    Network,
}

/// A request that gave an image (Coil's `SuccessResult`).
#[derive(Clone, PartialEq, Debug)]
pub struct SuccessResult {
    pub image: Image,
    pub request: ImageRequest,
    pub data_source: DataSource,
    /// Whether the placeholder shown meanwhile came from the memory cache (Coil's `isPlaceholderCached`).
    pub is_placeholder_cached: bool,
}

/// Why a request gave no image (Coil's `throwable`): its data was none (`NullRequestDataException`), or it
/// couldn't be loaded or decoded.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ImageError {
    NullRequestData,
    LoadFailed(String),
}

impl fmt::Display for ImageError {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self {
            ImageError::NullRequestData => f.write_str("The request's data is null."),
            ImageError::LoadFailed(m) => write!(f, "Failed to load the image: {m}"),
        }
    }
}

impl std::error::Error for ImageError {}

/// A request that gave no image (Coil's `ErrorResult`): its error image, if it has one.
#[derive(Clone, PartialEq, Debug)]
pub struct ErrorResult {
    pub image: Option<Image>,
    pub request: ImageRequest,
    pub throwable: ImageError,
}

/// What came of a request (Coil's `ImageResult`).
#[derive(Clone, PartialEq, Debug)]
pub enum ImageResult {
    Success(SuccessResult),
    Error(ErrorResult),
}

impl ImageResult {
    pub fn image(&self) -> Option<&Image> {
        match self {
            ImageResult::Success(s) => Some(&s.image),
            ImageResult::Error(e) => e.image.as_ref(),
        }
    }
    pub fn request(&self) -> &ImageRequest {
        match self {
            ImageResult::Success(s) => &s.request,
            ImageResult::Error(e) => &e.request,
        }
    }
}

/// What requests are made in (Coil's `PlatformContext`: Android's Context, elsewhere nothing): here the platform
/// whose image loader loads them (the host's callbacks).
#[derive(Clone, PartialEq, Default)]
pub struct PlatformContext(pub kompoz_ui::platform::PlatformHandle);

impl fmt::Debug for PlatformContext {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        f.write_str("PlatformContext")
    }
}

#[cfg(test)]
mod tests {
    use super::hash;

    #[test]
    fn every_byte_is_in_the_hash() {
        // (zeros, then others: each length, one bit and every two bits changed)
        for start in [vec![0u8; 100], (0..100u8).collect()] {
            let mut seen = std::collections::HashSet::new();
            for n in 0..=start.len() {
                assert!(seen.insert(hash(&start[..n])), "{n} bytes");
            }
            let bits = start.len() * 8;
            for a in 0..bits {
                for b in a..bits {
                    let mut other = start.clone();
                    other[a / 8] ^= 1 << (a % 8);
                    if b != a {
                        other[b / 8] ^= 1 << (b % 8);
                    }
                    assert!(seen.insert(hash(&other)), "bits {a} and {b}");
                }
            }
        }
    }
}

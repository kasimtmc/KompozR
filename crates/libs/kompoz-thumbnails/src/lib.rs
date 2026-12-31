//! KompozR's shared thumbnail cache, a KompozR library (stage 21): the thumbnails the desktop's file managers and
//! image viewers keep of the user's files — one found for a file and checked that it is still of the file as it is
//! (GNOME's Files, KDE's Dolphin, Raf and every other app that keeps them share it), one written once an app made it,
//! a failure noted so that it isn't tried again, and the thumbnails kept in step as a file is moved or deleted: the
//! same API on every platform, with a query of whether this platform has it ([`is_thumbnail_cache_available`]).
//!
//! ```text
//! val thumbnail = findThumbnail(path, ThumbnailSize.Large)                 // another app's too
//! if (thumbnail == null && !hasThumbnailFailed(path, "raf-0.2")) {
//!     val picture = makeItSomehow(path)                                     // the app's own decoder
//!     if (picture != null) saveThumbnail(path, ThumbnailSize.Large, picture, ThumbnailDetails(mimeType = "image/jpeg"))
//!     else recordThumbnailFailure(path, "raf-0.2")
//! }
//! ```
//!
//! - **Linux**: the freedesktop.org Thumbnail Managing Standard ([`freedesktop`]: `~/.cache/thumbnails`, a PNG named
//!   by the MD5 of the file's URI, valid while its `Thumb::MTime` and `Thumb::Size` are the file's; written into a
//!   file of its own then renamed, readable by the user alone; a removable disk's `.sh_thumbnails` read too).
//! - Windows, macOS, Android, the web and the headless platform keep no cache an app can share (Windows' thumbcache
//!   and macOS's QuickLook cache are the system's own): none ([`ThumbnailError::Unsupported`]); an app keeps its own
//!   there. A test uses [`freedesktop::ThumbnailCache`] over a folder of its own (on any platform), or makes it
//!   the calls' with [`set_thumbnail_cache`].
//!
//! The calls read and write small files: an app looking up a folder's thumbnails does it off the UI thread (a
//! worker). See docs/limits.md.
//!
//! (stage 21) A KompozR library: the umbrella `kompoz` has it as `kompoz::thumbnails` (feature `thumbnails`).

#![deny(unsafe_code)]

pub mod freedesktop;
// (Kotlin's toString() of its enums: `cargo xtask kotlin-index`'s)
mod kotlin_names;
mod png_text;

use kompoz_runtime::KotlinProperties;
use std::fmt;
use std::path::{Path, PathBuf};

/// A thumbnail's size: the standard's folders, the longer side's pixels at most.
///
/// Kotlin: `ThumbnailSize`
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub enum ThumbnailSize {
    /// 128 pixels (`normal/`).
    Normal,
    /// 256 pixels (`large/`).
    Large,
    /// 512 pixels (`x-large/`).
    XLarge,
    /// 1024 pixels (`xx-large/`).
    XxLarge,
}

impl ThumbnailSize {
    /// Every size, the smallest first.
    pub const ALL: [ThumbnailSize; 4] =
        [ThumbnailSize::Normal, ThumbnailSize::Large, ThumbnailSize::XLarge, ThumbnailSize::XxLarge];

    /// Its longer side's pixels at most.
    ///
    /// Kotlin: `pixels`
    pub fn pixels(self) -> u32 {
        match self {
            ThumbnailSize::Normal => 128,
            ThumbnailSize::Large => 256,
            ThumbnailSize::XLarge => 512,
            ThumbnailSize::XxLarge => 1024,
        }
    }

    /// The smallest whose pixels are `pixels` at least (the biggest where none is so big): what a list of
    /// `pixels`-wide pictures asks for.
    ///
    /// Kotlin: `ThumbnailSize.forPixels(pixels: Int): ThumbnailSize`
    pub fn for_pixels(pixels: u32) -> ThumbnailSize {
        ThumbnailSize::ALL.into_iter().find(|s| s.pixels() >= pixels).unwrap_or(ThumbnailSize::XxLarge)
    }

    /// Its folder's name.
    pub(crate) fn folder(self) -> &'static str {
        match self {
            ThumbnailSize::Normal => "normal",
            ThumbnailSize::Large => "large",
            ThumbnailSize::XLarge => "x-large",
            ThumbnailSize::XxLarge => "xx-large",
        }
    }
}

/// A file's thumbnail, found or written.
#[derive(Clone, PartialEq, Eq, Hash, Debug, KotlinProperties)]
pub struct Thumbnail {
    /// Its PNG file (what an image loader reads: `AsyncImage(thumbnail.path)`).
    pub path: PathBuf,
    /// Its size (one bigger than asked for where there was none of that).
    pub size: ThumbnailSize,
    /// The URI of the file it is of (empty: a removable disk's shared thumbnail, named by the file's name alone).
    pub uri: String,
    /// The file's MIME type, where the thumbnail says it.
    pub mime_type: Option<String>,
    /// The picture's own size in pixels, where it says it (a photo's, a video's).
    pub image_width: Option<u32>,
    pub image_height: Option<u32>,
}

impl Thumbnail {
    /// Its pixels, decoded.
    ///
    /// Kotlin: `image(): Result<ThumbnailImage>`
    pub fn image(&self) -> Result<ThumbnailImage, ThumbnailError> {
        let bytes = std::fs::read(&self.path).map_err(|_| ThumbnailError::NotFound(self.path.clone()))?;
        ThumbnailImage::decode(&bytes)
    }
}

/// A picture: `width` × `height` pixels, 4 bytes each — red, green, blue and alpha, not premultiplied —, row by row
/// from the top.
#[derive(Clone, PartialEq, Eq, Hash, Debug, KotlinProperties)]
pub struct ThumbnailImage {
    pub width: u32,
    pub height: u32,
    pub rgba: Vec<u8>,
}

impl ThumbnailImage {
    /// Its size and pixels agree, and it has some.
    pub(crate) fn check(&self) -> Result<(), ThumbnailError> {
        let n = self.width as u64 * self.height as u64 * 4;
        if self.width == 0 || self.height == 0 || self.rgba.len() as u64 != n {
            return Err(ThumbnailError::InvalidImage);
        }
        Ok(())
    }

    /// A PNG file's pixels (any of PNG's colour types and depths, as RGBA 8 bits).
    pub(crate) fn decode(bytes: &[u8]) -> Result<ThumbnailImage, ThumbnailError> {
        let mut decoder = png::Decoder::new(std::io::Cursor::new(bytes));
        decoder.set_transformations(png::Transformations::EXPAND | png::Transformations::STRIP_16);
        let mut reader = decoder.read_info().map_err(|_| ThumbnailError::InvalidImage)?;
        let mut buf = vec![0; reader.output_buffer_size().ok_or(ThumbnailError::InvalidImage)?];
        let info = reader.next_frame(&mut buf).map_err(|_| ThumbnailError::InvalidImage)?;
        let pixels = &buf[..info.buffer_size()];
        let rgba = match info.color_type {
            png::ColorType::Rgba => pixels.to_vec(),
            png::ColorType::Rgb => pixels.as_chunks::<3>().0.iter().flat_map(|&[r, g, b]| [r, g, b, 255]).collect(),
            png::ColorType::GrayscaleAlpha => {
                pixels.as_chunks::<2>().0.iter().flat_map(|&[g, a]| [g, g, g, a]).collect()
            }
            png::ColorType::Grayscale => pixels.iter().flat_map(|&g| [g, g, g, 255]).collect(),
            png::ColorType::Indexed => return Err(ThumbnailError::InvalidImage),
        };
        let image = ThumbnailImage { width: info.width, height: info.height, rgba };
        image.check()?;
        Ok(image)
    }
}

/// What a thumbnail written says of its file besides its URI, time and size (each where the app knows it).
#[derive(Clone, PartialEq, Eq, Hash, Debug, Default, KotlinProperties)]
pub struct ThumbnailDetails {
    /// The file's MIME type (`Thumb::Mimetype`).
    pub mime_type: Option<String>,
    /// What made it (`Software`; "KompozR" where none is given).
    pub software: Option<String>,
    /// The picture's own size in pixels (`Thumb::Image::Width`, `Thumb::Image::Height`).
    pub image_width: Option<u32>,
    pub image_height: Option<u32>,
    /// A document's pages (`Thumb::Document::Pages`).
    pub pages: Option<u32>,
    /// A video's or a sound's length in seconds (`Thumb::Movie::Length`).
    pub movie_length: Option<u32>,
}

/// Why it couldn't be done.
///
/// Kotlin: `ThumbnailError`
#[derive(Clone, PartialEq, Eq, Hash, Debug)]
pub enum ThumbnailError {
    /// This platform has no shared thumbnail cache ([`is_thumbnail_cache_available`]).
    Unsupported,
    /// The file isn't there.
    NotFound(PathBuf),
    /// The pixels given aren't a picture (no pixels, or not as many as its size says), or a thumbnail's file isn't a
    /// PNG read.
    InvalidImage,
    /// What the system said went wrong otherwise, in its words.
    Failed(String),
}

impl fmt::Display for ThumbnailError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ThumbnailError::Unsupported => f.write_str("there is no shared thumbnail cache on this platform"),
            ThumbnailError::NotFound(p) => write!(f, "{} isn't there", p.display()),
            ThumbnailError::InvalidImage => f.write_str("not a picture"),
            ThumbnailError::Failed(why) => f.write_str(why),
        }
    }
}

impl std::error::Error for ThumbnailError {}

/// The cache set by [`set_thumbnail_cache`] (`None`: the platform's).
static CACHE: std::sync::RwLock<Option<freedesktop::ThumbnailCache>> = std::sync::RwLock::new(None);

/// The cache the calls use from now on: `Some` one of your own (a test's folder, a platform's), `None` the
/// platform's again (the user's on Linux, none elsewhere).
pub fn set_thumbnail_cache(cache: Option<freedesktop::ThumbnailCache>) {
    *CACHE.write().unwrap_or_else(|e| e.into_inner()) = cache;
}

/// The cache the calls use: the one set, else the user's where this platform shares one.
fn session() -> Option<freedesktop::ThumbnailCache> {
    if let Some(set) = CACHE.read().unwrap_or_else(|e| e.into_inner()).as_ref() {
        return Some(set.clone());
    }
    if cfg!(target_os = "linux") { freedesktop::ThumbnailCache::session() } else { None }
}

/// Whether this platform has a thumbnail cache the user's apps share: what an app uses it by (else a cache of its
/// own).
///
/// Kotlin: `isThumbnailCacheAvailable(): Boolean`
pub fn is_thumbnail_cache_available() -> bool {
    session().is_some()
}

/// The thumbnail of `size` of the file at `path` (made by any app), checked that it is still of the file as it is
/// now; a bigger one where there is none of that size. None where there is none (or no cache).
///
/// Kotlin: `findThumbnail(path: String, size: ThumbnailSize): Thumbnail?`
pub fn find_thumbnail(path: impl AsRef<Path>, size: ThumbnailSize) -> Option<Thumbnail> {
    session()?.find(path.as_ref(), size)
}

/// `image` written as the thumbnail of `size` of the file at `path` (made smaller to fit where it is bigger, its
/// aspect kept), with `details`; what is there replaced, every app sharing it from then on.
///
/// Kotlin: `saveThumbnail(path: String, size: ThumbnailSize, image: ThumbnailImage, details: ThumbnailDetails): Result<Thumbnail>`
pub fn save_thumbnail(
    path: impl AsRef<Path>,
    size: ThumbnailSize,
    image: &ThumbnailImage,
    details: &ThumbnailDetails,
) -> Result<Thumbnail, ThumbnailError> {
    session().ok_or(ThumbnailError::Unsupported)?.save(path.as_ref(), size, image, details)
}

/// The app `program` (its name and version: `raf-0.2`) couldn't make a thumbnail of the file at `path`: noted, so
/// that it doesn't try again until the file changes ([`has_thumbnail_failed`]).
///
/// Kotlin: `recordThumbnailFailure(path: String, program: String): Result<Unit>`
pub fn record_thumbnail_failure(path: impl AsRef<Path>, program: &str) -> Result<(), ThumbnailError> {
    session().ok_or(ThumbnailError::Unsupported)?.record_failure(path.as_ref(), program)
}

/// Whether the app `program` noted it couldn't make a thumbnail of the file at `path` as it is now.
///
/// Kotlin: `hasThumbnailFailed(path: String, program: String): Boolean`
pub fn has_thumbnail_failed(path: impl AsRef<Path>, program: &str) -> bool {
    session().is_some_and(|c| c.has_failed(path.as_ref(), program))
}

/// The thumbnails of the file that was at `path` deleted (it is gone: a file manager deleting it says so).
///
/// Kotlin: `deleteThumbnails(path: String)`
pub fn delete_thumbnails(path: impl AsRef<Path>) {
    if let Some(c) = session() {
        c.delete(path.as_ref());
    }
}

/// The thumbnails of the file that was at `from` made those of `to`, where it was moved or renamed (its time
/// kept), so that they needn't be made again.
///
/// Kotlin: `moveThumbnails(from: String, to: String): Result<Unit>`
pub fn move_thumbnails(from: impl AsRef<Path>, to: impl AsRef<Path>) -> Result<(), ThumbnailError> {
    session().ok_or(ThumbnailError::Unsupported)?.moved(from.as_ref(), to.as_ref())
}

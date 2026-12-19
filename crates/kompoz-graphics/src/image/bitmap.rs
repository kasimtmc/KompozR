//! Bitmaps (Compose's ImageBitmap) and pixels read from them (Compose's PixelMap).

use super::animation::ImageAnimation;
use super::colors::{Conversion, FileColors, ImageColors};
use super::gainmap::Gainmap;
use super::icc::profile_colors;
use super::sample::{MAX_BITMAP_DIMENSION, MAX_BITMAP_PIXELS};
use crate::color::Color;
use crate::colorspace::{ColorSpace, ColorSpaces, MIN_ID, Rgb};
use kompoz_runtime::named;
use std::fmt;
use std::hash::{Hash, Hasher};
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, RwLock, Weak};

/// How a bitmap keeps its pixels (Compose's ImageBitmapConfig, Android's Bitmap.Config): 8 bits a channel
/// (Argb8888; Gpu: the same, kept by the GPU), alpha alone (Alpha8: drawn in a paint's color as a mask), 5, 6 and 5
/// bits of red, green and blue and no alpha (Rgb565), half floats (F16: more than 8 bits, and past 0..1).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum ImageBitmapConfig {
    #[default]
    Argb8888,
    Alpha8,
    Rgb565,
    F16,
    Gpu,
}

/// A bitmap's color space: a built-in one, or its own copy of another.
enum BitmapColorSpace {
    BuiltIn(&'static Rgb),
    Own(Box<Rgb>),
}

/// What a bitmap holds now, and what its CPU copy holds.
struct Pixels {
    /// What it holds: another each time it is drawn into.
    version: u64,
    /// What `rgba` (and `floats`) hold.
    cpu_version: u64,
    /// Straight RGBA, 8 bits a channel, as its config keeps them (Alpha8: black; Rgb565: 5-6-5 values).
    rgba: Arc<Vec<u8>>,
    /// F16's, straight RGBA, at half floats' precision.
    floats: Arc<Vec<f32>>,
    /// The decoder's frame it holds, which only a renderer turns into pixels (see
    /// [`ImageBitmap::show_content`]).
    content: Option<Arc<dyn std::any::Any + Send + Sync>>,
    /// It holds what it was made with (clear), nothing drawn into it or stored since: a renderer clears its texture
    /// rather than uploading the pixels (a big one's hundreds of MB).
    blank: bool,
    /// The colors `rgba` is in, a decoded picture's, where not sRGB (see [`ImageColors`]): until something is stored
    /// or drawn into it.
    colors: Option<ImageColors>,
    /// Such a picture's pixels in sRGB, while what read them last holds them.
    converted: Weak<Vec<u8>>,
    /// Such a picture as a bitmap in sRGB, once a renderer asked for it.
    plain: Option<ImageBitmap>,
    /// What makes it HDR ([`ImageBitmap::set_gainmap`]).
    gainmap: Option<Box<Gainmap>>,
    /// The picture's other frames ([`ImageBitmap::animation`]).
    animation: Option<ImageAnimation>,
}

impl Pixels {
    /// Its pixels in sRGB.
    fn in_srgb(&mut self) -> Arc<Vec<u8>> {
        let Some(colors) = self.colors else { return self.rgba.clone() };
        if let Some(plain) = &self.plain {
            return plain.lock().rgba.clone();
        }
        if let Some(converted) = self.converted.upgrade() {
            return converted;
        }
        let mut rgba = (*self.rgba).clone();
        colors.convert(&mut rgba);
        let rgba = Arc::new(rgba);
        self.converted = Arc::downgrade(&rgba);
        rgba
    }

    /// Not a picture in its own colors any more: something else is stored or drawn into it.
    fn drop_colors(&mut self) {
        self.colors = None;
        self.converted = Weak::new();
        self.plain = None;
    }

    /// The same, the pixels it holds still made sRGB: what is drawn into it on a renderer goes over them.
    fn flatten(&mut self) {
        if self.colors.is_some() {
            self.rgba = self.in_srgb();
            self.drop_colors();
        }
    }
}

/// What pixels stored are: what it holds now, a new version drawn, or what it held as of a version.
#[derive(Clone, Copy)]
enum Stored {
    Current,
    Drawn,
    At(u64),
}

struct BitmapData {
    width: i32,
    height: i32,
    config: ImageBitmapConfig,
    has_alpha: bool,
    color_space: BitmapColorSpace,
    id: u64,
    pixels: Mutex<Pixels>,
}

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

/// What reads back the pixels of a bitmap that only a renderer has (set by kompoz-ui's
/// bitmap renderer): asked on the thread that reads them, where it reaches the renderer only on the one the renderer
/// is set on.
static READ_BACK: RwLock<Option<fn(&ImageBitmap)>> = RwLock::new(None);

/// Sets what reads back the pixels of a bitmap only a renderer has, when they are read
/// ([`ImageBitmap::pixels`], [`ImageBitmap::floats`] and what reads through them); none: nothing does (the CPU copy is
/// read as it is). kompoz-ui's bitmap renderer sets it.
#[doc(hidden)]
pub fn set_bitmap_read_back(read_back: Option<fn(&ImageBitmap)>) {
    *READ_BACK.write().unwrap_or_else(|e| e.into_inner()) = read_back;
}

/// A bitmap (Compose's ImageBitmap): decoded pixels ([`decode_image`](super::decode_image),
/// [`from_pixels`](ImageBitmap::from_pixels)), or pixels to draw into ([`ImageBitmap::new`], then a canvas over
/// it). Clones are the same bitmap: what is drawn into one shows in all; two are equal when they are the same one.
/// Its pixels are read in sRGB, whatever color space it says it is in; a decoded picture's whose file says wider colors
/// are kept, and drawn, in those.
#[derive(Clone)]
pub struct ImageBitmap {
    data: Arc<BitmapData>,
}

impl ImageBitmap {
    /// Its pixels clear (black and opaque where it has no alpha: Rgb565, or `has_alpha` false, as Android clears
    /// an opaque bitmap), `config` as it keeps them, in `color_space` (Compose's ImageBitmap(width, height, config,
    /// hasAlpha, colorSpace): an RGB one, as Android's bitmaps are). Any size up to [`MAX_BITMAP_DIMENSION`] each way
    /// and [`MAX_BITMAP_PIXELS`] in all, bigger than a GPU's texture too (as Android's Bitmap.createBitmap): a
    /// renderer draws into it, and draws it, in tiles. Panics, as Compose throws, for a width or height of 0 or less,
    /// and for a size past those (see [`try_new`](ImageBitmap::try_new)).
    #[track_caller]
    pub fn new(width: i32, height: i32, config: ImageBitmapConfig, has_alpha: bool, color_space: &Rgb) -> ImageBitmap {
        match ImageBitmap::try_new(width, height, config, has_alpha, color_space) {
            Some(bitmap) => bitmap,
            None => panic!(
                "an ImageBitmap's width and height must be 1 to {MAX_BITMAP_DIMENSION}, at most {MAX_BITMAP_PIXELS} \
                 pixels in all, not {width}x{height}"
            ),
        }
    }

    /// Whether a bitmap can be `width` x `height`: 1 to [`MAX_BITMAP_DIMENSION`] pixels each way, at most
    /// [`MAX_BITMAP_PIXELS`] in all.
    pub const fn size_ok(width: i32, height: i32) -> bool {
        width >= 1
            && height >= 1
            && width <= MAX_BITMAP_DIMENSION
            && height <= MAX_BITMAP_DIMENSION
            && width as i64 * height as i64 <= MAX_BITMAP_PIXELS
    }

    /// The same, none for a size [`size_ok`](ImageBitmap::size_ok) refuses.
    pub fn try_new(
        width: i32,
        height: i32,
        config: ImageBitmapConfig,
        has_alpha: bool,
        color_space: &Rgb,
    ) -> Option<ImageBitmap> {
        if !ImageBitmap::size_ok(width, height) {
            return None;
        }
        let has_alpha = config == ImageBitmapConfig::Alpha8 || (config != ImageBitmapConfig::Rgb565 && has_alpha);
        let n = width as usize * height as usize * 4;
        let mut rgba = vec![0u8; n];
        let mut floats = Vec::new();
        if !has_alpha {
            rgba.iter_mut().skip(3).step_by(4).for_each(|a| *a = 255);
        }
        if config == ImageBitmapConfig::F16 {
            floats = vec![0.0f32; n];
            if !has_alpha {
                floats.iter_mut().skip(3).step_by(4).for_each(|a| *a = 1.0);
            }
        }
        let bitmap = ImageBitmap::make(width, height, config, has_alpha, own_color_space(color_space), rgba, floats);
        bitmap.lock().blank = true;
        Some(bitmap)
    }

    /// A bitmap of these pixels (kept as they are, not copied): straight RGBA, 8 bits a channel, the top row first,
    /// Argb8888 in sRGB. None for a size [`size_ok`](ImageBitmap::size_ok) refuses, or too few pixels.
    pub fn from_pixels(width: i32, height: i32, rgba: Vec<u8>) -> Option<ImageBitmap> {
        ImageBitmap::from_pixels_in(width, height, rgba, None)
    }

    /// The same of pixels in `color_space` (Compose's `colorSpace`; an image editor's raw Display P3 ones): drawn in
    /// its colors, and read ([`pixels`](ImageBitmap::pixels), [`read_pixels`](ImageBitmap::read_pixels)) in sRGB. The
    /// bytes are kept as they are where the space's curve is sRGB's (Display P3's is), else given that curve; those of
    /// an HDR space (PQ, HLG) are tone mapped to sRGB.
    pub fn from_pixels_with_color_space(
        width: i32,
        height: i32,
        rgba: Vec<u8>,
        color_space: &Rgb,
    ) -> Option<ImageBitmap> {
        let space = own_color_space(color_space);
        ImageBitmap::from_file_colors(width, height, rgba, FileColors::of_space(color_space), Some(space))
    }

    /// The same of pixels in the colors an ICC profile says, read as an image file's is
    /// ([`decode_image`](super::decode_image)): sRGB where it can't be used.
    pub fn from_pixels_with_icc_profile(
        width: i32,
        height: i32,
        rgba: Vec<u8>,
        icc_profile: &[u8],
    ) -> Option<ImageBitmap> {
        ImageBitmap::from_file_colors(width, height, rgba, profile_colors(icc_profile, 3), None)
    }

    /// Pixels in `said` (none: sRGB), in `space` by name (none: the one their colors are).
    fn from_file_colors(
        width: i32,
        height: i32,
        mut rgba: Vec<u8>,
        said: Option<FileColors>,
        space: Option<BitmapColorSpace>,
    ) -> Option<ImageBitmap> {
        if !ImageBitmap::size_ok(width, height) || rgba.len() < width as usize * height as usize * 4 {
            return None;
        }
        let (conversion, colors) = said.map_or((Conversion::None, None), |c| c.conversion(256));
        conversion.convert(&mut rgba);
        let mut bitmap = ImageBitmap::from_pixels_in(width, height, rgba, colors)?;
        if let (Some(space), Some(data)) = (space, Arc::get_mut(&mut bitmap.data)) {
            data.color_space = space;
        }
        Some(bitmap)
    }

    /// For decoders: the same of pixels in `colors` (none: sRGB), kept as they are: what a renderer draws them from,
    /// what reads them getting sRGB.
    #[doc(hidden)]
    pub fn from_pixels_in(width: i32, height: i32, rgba: Vec<u8>, colors: Option<ImageColors>) -> Option<ImageBitmap> {
        if !ImageBitmap::size_ok(width, height) || rgba.len() < width as usize * height as usize * 4 {
            return None;
        }
        let mut rgba = rgba;
        rgba.truncate(width as usize * height as usize * 4);
        let space = match colors.map(|c| c.color_space()) {
            None => BitmapColorSpace::BuiltIn(&ColorSpaces::Srgb),
            Some(Ok(space)) => BitmapColorSpace::BuiltIn(space),
            Some(Err(own)) => BitmapColorSpace::Own(own),
        };
        let bitmap = ImageBitmap::make(width, height, ImageBitmapConfig::Argb8888, true, space, rgba, Vec::new());
        bitmap.lock().colors = colors;
        Some(bitmap)
    }

    fn make(
        width: i32,
        height: i32,
        config: ImageBitmapConfig,
        has_alpha: bool,
        color_space: BitmapColorSpace,
        rgba: Vec<u8>,
        floats: Vec<f32>,
    ) -> ImageBitmap {
        let pixels = Pixels {
            version: 1,
            cpu_version: 1,
            rgba: Arc::new(rgba),
            floats: Arc::new(floats),
            content: None,
            blank: false,
            colors: None,
            converted: Weak::new(),
            plain: None,
            gainmap: None,
            animation: None,
        };
        ImageBitmap {
            data: Arc::new(BitmapData {
                width,
                height,
                config,
                has_alpha,
                color_space,
                id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
                pixels: Mutex::new(pixels),
            }),
        }
    }

    pub fn width(&self) -> i32 {
        self.data.width
    }
    pub fn height(&self) -> i32 {
        self.data.height
    }
    pub fn config(&self) -> ImageBitmapConfig {
        self.data.config
    }
    /// Alpha8: yes; Rgb565: no.
    pub fn has_alpha(&self) -> bool {
        self.data.has_alpha
    }
    /// The color space it says it is in (sRGB unless made in another, or decoded from a file that says another).
    pub fn color_space(&self) -> &Rgb {
        match &self.data.color_space {
            BitmapColorSpace::BuiltIn(space) => space,
            BitmapColorSpace::Own(space) => space,
        }
    }

    /// Its own, for as long as it lives (no other bitmap's).
    pub fn id(&self) -> u64 {
        self.data.id
    }

    /// What it holds: another each time it is drawn into.
    pub fn version(&self) -> u64 {
        self.lock().version
    }

    /// It held without being kept alive (for what is made of it and kept while it lives: a filtered copy, draws
    /// waiting for a renderer).
    pub fn downgrade(&self) -> WeakImageBitmap {
        WeakImageBitmap(Arc::downgrade(&self.data))
    }

    fn lock(&self) -> MutexGuard<'_, Pixels> {
        // (A panic while it was held left the pixels whole: each change is made at once.)
        self.data.pixels.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// Its pixels in sRGB as straight RGBA, 8 bits a channel, the top row first (Alpha8's black; F16's kept to 0..1): read
    /// back first where only the renderer has what was drawn into it (see [`set_bitmap_read_back`]), else what its
    /// CPU copy holds ([`pixels_current`](ImageBitmap::pixels_current) says whether that is all that was drawn into
    /// it).
    pub fn pixels(&self) -> Arc<Vec<u8>> {
        self.read_back();
        self.lock().in_srgb()
    }

    /// For renderers: the colors its CPU copy is in, where not sRGB (a decoded picture's).
    #[doc(hidden)]
    pub fn colors(&self) -> Option<ImageColors> {
        self.lock().colors
    }

    /// Whether it has a gain map (Android's `Bitmap.hasGainmap`): drawn brighter than SDR white on a display that shows
    /// that, its window in HDR meanwhile.
    pub fn has_gainmap(&self) -> bool {
        self.lock().gainmap.is_some()
    }

    /// Its gain map (Android's `Bitmap.getGainmap`): an Ultra HDR picture's, decoded where HDR was allowed
    /// ([`ImageRequestSize::allow_hdr`](super::ImageRequestSize)), or what was set.
    pub fn gainmap(&self) -> Option<Gainmap> {
        self.lock().gainmap.as_deref().cloned()
    }

    /// Gives it a gain map, or none (Android's `Bitmap.setGainmap`): kept whatever is drawn into it, shown from when it
    /// is next drawn. Its pixels stay the SDR picture's, which is what reads and encodes them.
    pub fn set_gainmap(&self, gainmap: Option<Gainmap>) {
        self.lock().gainmap = gainmap.map(Box::new);
    }

    /// The animated picture it is the first frame of, decoded where animation was allowed
    /// ([`ImageRequestSize::allow_animation`](super::ImageRequestSize)); none for another. Drawn, the bitmap is that
    /// frame: what plays the others is Coil's painters, or [`ImageAnimation::frames`].
    pub fn animation(&self) -> Option<ImageAnimation> {
        self.lock().animation.clone()
    }

    /// For decoders: the animation it is the first frame of.
    #[doc(hidden)]
    pub fn set_animation(&self, animation: Option<ImageAnimation>) {
        self.lock().animation = animation;
    }

    /// For renderers, where they draw sRGB only (brushes, masks, meshes): it, or, a picture in other colors, a bitmap
    /// of it in sRGB (the same one each time, kept as long as it).
    #[doc(hidden)]
    pub fn plain(&self) -> ImageBitmap {
        let mut p = self.lock();
        if p.colors.is_none() {
            return self.clone();
        }
        if p.plain.is_none() {
            let space = BitmapColorSpace::BuiltIn(&ColorSpaces::Srgb);
            let (w, h) = (self.width(), self.height());
            let plain = ImageBitmap::make(w, h, self.config(), true, space, Vec::new(), Vec::new());
            plain.lock().rgba = p.in_srgb();
            p.plain = Some(plain);
        }
        p.plain.clone().unwrap_or_else(|| self.clone())
    }

    /// F16's pixels as straight RGBA at half floats' precision (another config's: none), read back first as
    /// [`pixels`](ImageBitmap::pixels) are.
    pub fn floats(&self) -> Arc<Vec<f32>> {
        self.read_back();
        self.lock().floats.clone()
    }

    /// Its pixels read back from the renderer where only it has them.
    fn read_back(&self) {
        if self.pixels_current() {
            return;
        }
        let read_back = *READ_BACK.read().unwrap_or_else(|e| e.into_inner());
        if let Some(read_back) = read_back {
            read_back(self);
        }
    }

    /// Android's hint to upload it now (Compose's prepareToDraw): the renderer uploads it when it is drawn.
    pub fn prepare_to_draw(&self) {}

    /// Its CPU copy holds what it holds (nothing drawn into it by a renderer since that was read back).
    pub fn pixels_current(&self) -> bool {
        let p = self.lock();
        p.cpu_version == p.version
    }

    /// For renderers: its CPU copy holds what it was made with ([`ImageBitmap::new`]: clear, or opaque black without
    /// alpha), nothing stored into it since: as long as no renderer drew into it either (its version the CPU copy's,
    /// or one past it for the draw handed over), its texture is cleared, not uploaded.
    #[doc(hidden)]
    pub fn is_blank(&self) -> bool {
        self.lock().blank
    }

    /// For renderers: what was drawn into it, premultiplied RGBA 8 bits a channel, kept as its config keeps it
    /// (straight; Alpha8 its alpha alone; Rgb565 over black, rounded to 5, 6 and 5 bits as Skia stores them; an
    /// opaque one's over black), and, if `drawn`, a new version. Too few pixels: nothing.
    pub fn store(&self, premultiplied: &[u8], drawn: bool) {
        let n = self.width() as usize * self.height() as usize * 4;
        if premultiplied.len() < n {
            return;
        }
        if self.config() == ImageBitmapConfig::Argb8888 {
            // (8 bits in, 8 bits kept: each channel a lookup, the same as the general path)
            let rgba = kept_argb8888(&premultiplied[..n], self.has_alpha());
            let writer = PixelWriter { bitmap: self.clone(), rgba, floats: Vec::new() };
            writer.finish_as(if drawn { Stored::Drawn } else { Stored::Current });
            return;
        }
        self.keep(|i, c| premultiplied[i * 4 + c] as f32 / 255.0, if drawn { Stored::Drawn } else { Stored::Current });
    }

    /// For frame sources on a thread of their own (a WebView's page, stage 18): premultiplied RGBA, 8 bits a
    /// channel, as an Argb8888 bitmap (with alpha: `has_alpha`) keeps them — exactly what [`store`](Self::store)
    /// would keep —, made on any thread, for [`replace_pixels`](Self::replace_pixels) to take on the UI thread
    /// without the per-pixel work there.
    #[doc(hidden)]
    pub fn kept_argb8888(premultiplied: &[u8], has_alpha: bool) -> Vec<u8> {
        kept_argb8888(premultiplied, has_alpha)
    }

    /// For renderers on another thread (the render thread): what was drawn into it as of `version` — the version
    /// [`drawn_on_renderer`](ImageBitmap::drawn_on_renderer) gave when the draw was handed over —, premultiplied, kept
    /// as [`store`](ImageBitmap::store) keeps it; its CPU copy holds that version from now (unless it holds a later
    /// one already), whatever was drawn into it since. Too few pixels: nothing.
    #[doc(hidden)]
    pub fn store_version(&self, premultiplied: &[u8], version: u64) {
        let n = self.width() as usize * self.height() as usize * 4;
        if premultiplied.len() < n {
            return;
        }
        if self.config() == ImageBitmapConfig::Argb8888 {
            let rgba = kept_argb8888(&premultiplied[..n], self.has_alpha());
            PixelWriter { bitmap: self.clone(), rgba, floats: Vec::new() }.finish_as(Stored::At(version));
            return;
        }
        self.keep(|i, c| premultiplied[i * 4 + c] as f32 / 255.0, Stored::At(version));
    }

    /// The same from floats.
    #[doc(hidden)]
    pub fn store_floats_version(&self, premultiplied: &[f32], version: u64) {
        if premultiplied.len() < self.width() as usize * self.height() as usize * 4 {
            return;
        }
        self.keep(|i, c| premultiplied[i * 4 + c], Stored::At(version));
    }

    /// For renderers: its CPU copy as it is, without reading anything back — the version it holds, its RGBA, its
    /// F16 floats, the colors the RGBA is in where not sRGB —: what a render thread uploads while a draw handed to it still has the newest pixels.
    #[doc(hidden)]
    pub fn cpu_copy(&self) -> (u64, Arc<Vec<u8>>, Arc<Vec<f32>>, Option<ImageColors>) {
        let p = self.lock();
        (p.cpu_version, p.rgba.clone(), p.floats.clone(), p.colors)
    }

    /// The same from floats (premultiplied RGBA, 0..1 and past it: an F16 one keeps what is past).
    pub fn store_floats(&self, premultiplied: &[f32], drawn: bool) {
        if premultiplied.len() < self.width() as usize * self.height() as usize * 4 {
            return;
        }
        self.keep(|i, c| premultiplied[i * 4 + c], if drawn { Stored::Drawn } else { Stored::Current });
    }

    /// For frame sources (a video's decoded frames, stage 17): its pixels replaced by `rgba` — straight RGBA, 8 bits
    /// a channel, its width × height, the top row first, kept as they are — as a new version (a renderer uploads it
    /// again), without the per-pixel conversion [`store`](ImageBitmap::store) makes: a frame a second's tens of
    /// these must cost no more than their copy. Only an Argb8888 bitmap takes them, and only as many as it has
    /// (false otherwise, nothing changed).
    #[doc(hidden)]
    pub fn replace_pixels(&self, rgba: Vec<u8>) -> bool {
        self.replace_pixels_in(rgba, None)
    }

    /// The same of pixels in `colors` (none: sRGB), as [`from_pixels_in`](ImageBitmap::from_pixels_in) keeps them (an
    /// animated picture's frames).
    #[doc(hidden)]
    pub fn replace_pixels_in(&self, rgba: Vec<u8>, colors: Option<ImageColors>) -> bool {
        if self.config() != ImageBitmapConfig::Argb8888
            || rgba.len() != self.width() as usize * self.height() as usize * 4
        {
            return false;
        }
        let mut p = self.lock();
        p.drop_colors();
        p.colors = colors;
        p.rgba = Arc::new(rgba);
        p.version += 1;
        p.cpu_version = p.version;
        p.content = None;
        p.blank = false;
        true
    }

    /// For a renderer's plug-ins (stage 20; a decoded video frame, kompoz-video's, stage 17 V7): it now holds
    /// `content`, something a renderer's plug-in for its type makes its texture of on the GPU (a decoder's buffer
    /// imported where it is, its YCbCr turned into RGB there) — its pixels never in the app's memory — as a new
    /// version whose pixels only the renderer has (read back when they are read, as a bitmap drawn into on the GPU).
    /// The renderer draws it when it next draws the bitmap, at the bitmap's size; a renderer without a plug-in for it,
    /// or that can't import it, draws nothing of it. Only an Argb8888 bitmap takes it (false otherwise, nothing
    /// changed).
    #[doc(hidden)]
    pub fn show_content(&self, content: Arc<dyn std::any::Any + Send + Sync>) -> bool {
        if self.config() != ImageBitmapConfig::Argb8888 {
            return false;
        }
        let mut p = self.lock();
        p.flatten();
        p.version += 1;
        p.content = Some(content);
        true
    }

    /// What [`show_content`](ImageBitmap::show_content) gave it, while it holds it (none once its pixels are
    /// replaced, stored or drawn into).
    #[doc(hidden)]
    pub fn content(&self) -> Option<Arc<dyn std::any::Any + Send + Sync>> {
        self.lock().content.clone()
    }

    /// For renderers: drawn into where only the renderer has its pixels (a new version, the CPU copy behind it);
    /// that version.
    pub fn drawn_on_renderer(&self) -> u64 {
        let mut p = self.lock();
        p.flatten();
        p.version += 1;
        p.content = None;
        p.version
    }

    /// Premultiplied RGBA (`at(i, channel)`) kept as its config keeps it, as `how` says.
    fn keep(&self, at: impl Fn(usize, usize) -> f32, how: Stored) {
        let mut writer = self.pixel_writer();
        writer.put_with(0, 0, self.width(), self.height(), at);
        writer.finish_as(how);
    }

    /// For renderers: its pixels stored a part at a time (a big bitmap's, read back from the GPU in bands or tiles, no
    /// copy of all of them made first), into a buffer of their own that takes the CPU copy's place as the writer
    /// finishes; what is read meanwhile is what it held before.
    #[doc(hidden)]
    pub fn pixel_writer(&self) -> PixelWriter {
        let n = self.width() as usize * self.height() as usize * 4;
        let f16 = self.config() == ImageBitmapConfig::F16;
        // (Zeroed by the allocator: untouched pages cost nothing until the parts are written.)
        PixelWriter { bitmap: self.clone(), rgba: vec![0u8; n], floats: if f16 { vec![0.0f32; n] } else { Vec::new() } }
    }
}

/// A bitmap's pixels stored a part at a time ([`ImageBitmap::pixel_writer`]): each part premultiplied, kept as the
/// bitmap's config keeps it (as [`ImageBitmap::store`] does), the CPU copy replaced as it finishes.
#[doc(hidden)]
pub struct PixelWriter {
    bitmap: ImageBitmap,
    rgba: Vec<u8>,
    floats: Vec<f32>,
}

impl PixelWriter {
    /// `width` x `height` premultiplied RGBA pixels, 8 bits a channel, rows `width` apart, at (x, y) (what is outside
    /// the bitmap left out; too few pixels: nothing).
    pub fn put(&mut self, x: i32, y: i32, width: i32, height: i32, premultiplied: &[u8]) {
        if premultiplied.len() < width.max(0) as usize * height.max(0) as usize * 4 {
            return;
        }
        self.put_with(x, y, width, height, |i, c| premultiplied[i * 4 + c] as f32 / 255.0);
    }

    /// The same from floats (0..1 and past it: an F16 bitmap keeps what is past).
    pub fn put_floats(&mut self, x: i32, y: i32, width: i32, height: i32, premultiplied: &[f32]) {
        if premultiplied.len() < width.max(0) as usize * height.max(0) as usize * 4 {
            return;
        }
        self.put_with(x, y, width, height, |i, c| premultiplied[i * 4 + c]);
    }

    /// The part's pixels from `at(i, channel)` (i: its pixel, row by row).
    fn put_with(&mut self, x: i32, y: i32, width: i32, height: i32, at: impl Fn(usize, usize) -> f32) {
        let b = &self.bitmap;
        let (bw, bh) = (b.width(), b.height());
        let config = b.config();
        let has_alpha = b.has_alpha();
        let f16 = config == ImageBitmapConfig::F16;
        for row in 0..height.max(0) {
            let by = y + row;
            if by < 0 || by >= bh {
                continue;
            }
            for col in 0..width.max(0) {
                let bx = x + col;
                if bx < 0 || bx >= bw {
                    continue;
                }
                let i = row as usize * width as usize + col as usize;
                let o = (by as usize * bw as usize + bx as usize) * 4;
                let px = [at(i, 0), at(i, 1), at(i, 2), at(i, 3)];
                let s = if f16 { self.floats.get_mut(o..o + 4) } else { None };
                kept_pixel(config, has_alpha, px, &mut self.rgba[o..o + 4], s);
            }
        }
    }

    /// Done: the bitmap's CPU copy is these pixels, a new version if `drawn` (else the version it holds).
    pub fn finish(self, drawn: bool) {
        self.finish_as(if drawn { Stored::Drawn } else { Stored::Current });
    }

    /// Done, for a renderer on another thread: these are the pixels as of `version` (see
    /// [`ImageBitmap::store_version`]).
    pub fn finish_version(self, version: u64) {
        self.finish_as(Stored::At(version));
    }

    fn finish_as(self, how: Stored) {
        let PixelWriter { bitmap, rgba, floats } = self;
        let f16 = bitmap.config() == ImageBitmapConfig::F16;
        let mut p = bitmap.lock();
        let version = match how {
            Stored::Current => p.version,
            Stored::Drawn => {
                p.version += 1;
                p.content = None;
                p.version
            }
            // (A later version's pixels kept already: these are older.)
            Stored::At(v) if v < p.cpu_version => return,
            Stored::At(v) => v,
        };
        p.drop_colors();
        p.rgba = Arc::new(rgba);
        if f16 {
            p.floats = Arc::new(floats);
        }
        p.cpu_version = version;
        p.blank = false;
    }
}

/// Premultiplied 8-bit RGBA as an Argb8888 bitmap keeps it (straight 8 bits; without alpha, opaque): each pixel
/// what [`kept_pixel`] makes of it, through a table of what it makes of every channel and alpha (a channel's kept
/// value depends only on it and the alpha), filled by `kept_pixel` itself.
fn kept_argb8888(premultiplied: &[u8], has_alpha: bool) -> Vec<u8> {
    static TABLE: std::sync::OnceLock<Box<[[u8; 256]; 256]>> = std::sync::OnceLock::new();
    let table = TABLE.get_or_init(|| {
        let mut t = Box::new([[0u8; 256]; 256]);
        for (a, row) in t.iter_mut().enumerate() {
            for (c, kept) in row.iter_mut().enumerate() {
                let (v, k) = (c as f32 / 255.0, a as f32 / 255.0);
                let mut q = [0u8; 4];
                kept_pixel(ImageBitmapConfig::Argb8888, true, [v, v, v, k], &mut q, None);
                *kept = q[0];
            }
        }
        t
    });
    let mut out = vec![0u8; premultiplied.len() / 4 * 4];
    for (o, p) in out.as_chunks_mut::<4>().0.iter_mut().zip(premultiplied.as_chunks::<4>().0) {
        let a = if has_alpha { p[3] } else { 255 };
        let row = &table[a as usize];
        *o = [row[p[0] as usize], row[p[1] as usize], row[p[2] as usize], a];
    }
    out
}

/// A premultiplied pixel (0..1) as `config` keeps it: into `q` (straight 8 bits; Alpha8 its alpha alone; Rgb565 over
/// black, rounded to 5, 6 and 5 bits as Skia stores them; an opaque one's over black) and, F16's, `s` (straight half
/// floats).
fn kept_pixel(config: ImageBitmapConfig, has_alpha: bool, px: [f32; 4], q: &mut [u8], s: Option<&mut [f32]>) {
    let [r, g, b, mut a] = px;
    match config {
        ImageBitmapConfig::Alpha8 => {
            q[..3].fill(0);
            q[3] = byte(a);
        }
        ImageBitmapConfig::Rgb565 => {
            // (Premultiplied, the alpha left out: over black; rounded to 5, 6 and 5 bits, as Skia stores them.)
            let r5 = (r.clamp(0.0, 1.0) * 31.0).round() as i32;
            let g6 = (g.clamp(0.0, 1.0) * 63.0).round() as i32;
            let b5 = (b.clamp(0.0, 1.0) * 31.0).round() as i32;
            q[0] = (r5 as f64 * 255.0 / 31.0).round() as u8;
            q[1] = (g6 as f64 * 255.0 / 63.0).round() as u8;
            q[2] = (b5 as f64 * 255.0 / 31.0).round() as u8;
            q[3] = 255;
        }
        _ => {
            if !has_alpha {
                a = 1.0; // (opaque: what was drawn over black)
            }
            let k = if a > 0.0 { 1.0 / a } else { 0.0 };
            if let Some(s) = s {
                s[0] = half(r * k);
                s[1] = half(g * k);
                s[2] = half(b * k);
                s[3] = half(a);
                q[0] = byte(s[0]);
                q[1] = byte(s[1]);
                q[2] = byte(s[2]);
                q[3] = byte(s[3]);
            } else {
                // (As the renderer's 8 bits divide back out.)
                let a8 = byte(a);
                let k8 = if a8 > 0 { 255.0 / a8 as f32 } else { 0.0 };
                q[0] = byte(byte(r) as f32 / 255.0 * k8);
                q[1] = byte(byte(g) as f32 / 255.0 * k8);
                q[2] = byte(byte(b) as f32 / 255.0 * k8);
                q[3] = a8;
            }
        }
    }
}

#[named]
#[allow(clippy::too_many_arguments)]
impl ImageBitmap {
    /// `width` x `height` of its pixels from (start_x, start_y) as non-premultiplied ARGB in sRGB (Compose's
    /// readPixels), into `buffer` from `buffer_offset`, rows `stride` apart (none: the width read). Where it reads
    /// outside the bitmap, or would write outside `buffer`, nothing (where Compose throws).
    pub fn read_pixels(
        &self,
        buffer: &mut [u32],
        #[default(0)] start_x: i32,
        #[default(0)] start_y: i32,
        #[default(self.width())] width: i32,
        #[default(self.height())] height: i32,
        #[default(0)] buffer_offset: usize,
        #[default(None)] stride: Option<i32>,
    ) {
        self.read_into(buffer, start_x, start_y, width, height, buffer_offset, stride.unwrap_or(width));
    }

    /// Its pixels read into a [`PixelMap`] (Compose's toPixelMap, into a buffer of its own).
    pub fn to_pixel_map(
        &self,
        #[default(0)] start_x: i32,
        #[default(0)] start_y: i32,
        #[default(self.width())] width: i32,
        #[default(self.height())] height: i32,
    ) -> PixelMap {
        let (w, h) = (width.max(0), height.max(0));
        let mut buffer = vec![0u32; w as usize * h as usize];
        self.read_into(&mut buffer, start_x, start_y, w, h, 0, w);
        PixelMap { buffer, width: w, height: h, buffer_offset: 0, stride: w }
    }
}

impl ImageBitmap {
    /// readPixels' work.
    #[allow(clippy::too_many_arguments)]
    fn read_into(
        &self,
        buffer: &mut [u32],
        start_x: i32,
        start_y: i32,
        width: i32,
        height: i32,
        buffer_offset: usize,
        stride: i32,
    ) {
        self.read_back();
        // (A picture in other colors: what is read of it converted, not all of it.)
        let (_, p, _, colors) = self.cpu_copy();
        let (bw, bh) = (self.width() as i64, self.height() as i64);
        let stride = stride.max(0) as usize;
        for y in 0..height.max(0) {
            for x in 0..width.max(0) {
                let (sx, sy) = (start_x as i64 + x as i64, start_y as i64 + y as i64);
                if sx < 0 || sy < 0 || sx >= bw || sy >= bh {
                    continue;
                }
                let at = (sy * bw + sx) as usize * 4;
                let mut q = [p[at], p[at + 1], p[at + 2], p[at + 3]];
                if let Some(colors) = colors {
                    colors.convert(&mut q);
                }
                let to = (y as usize).checked_mul(stride).and_then(|r| r.checked_add(buffer_offset + x as usize));
                if let Some(out) = to.and_then(|i| buffer.get_mut(i)) {
                    *out = (q[3] as u32) << 24 | (q[0] as u32) << 16 | (q[1] as u32) << 8 | q[2] as u32;
                }
            }
        }
    }
}

/// Compose's ImageBitmap(width, height, config, hasAlpha, colorSpace), with its defaults, in a `#[kompozable]` body:
/// `ImageBitmap(4, 3, config = ImageBitmapConfig::Rgb565)` (from plain code: [`ImageBitmap::new`]). Panics as that
/// does.
#[named(type)]
pub fn ImageBitmap(
    width: i32,
    height: i32,
    #[default(ImageBitmapConfig::Argb8888)] config: ImageBitmapConfig,
    #[default(true)] has_alpha: bool,
    #[default(&ColorSpaces::Srgb)] color_space: &Rgb,
) -> ImageBitmap {
    ImageBitmap::new(width, height, config, has_alpha, color_space)
}

impl PartialEq for ImageBitmap {
    /// The same bitmap.
    fn eq(&self, o: &ImageBitmap) -> bool {
        Arc::ptr_eq(&self.data, &o.data)
    }
}
impl Eq for ImageBitmap {}

impl Hash for ImageBitmap {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.data.id.hash(state);
    }
}

impl fmt::Debug for ImageBitmap {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        write!(f, "ImageBitmap(#{}, {}x{}, {:?})", self.id(), self.width(), self.height(), self.config())
    }
}

/// A bitmap held without being kept alive ([`ImageBitmap::downgrade`]). Equal when of the same bitmap.
#[derive(Clone)]
pub struct WeakImageBitmap(Weak<BitmapData>);

impl WeakImageBitmap {
    /// Whether the bitmap still lives.
    pub fn is_alive(&self) -> bool {
        self.0.strong_count() > 0
    }

    /// The bitmap, while it lives.
    pub fn upgrade(&self) -> Option<ImageBitmap> {
        self.0.upgrade().map(|data| ImageBitmap { data })
    }

    /// Whether it is `bitmap`'s.
    pub fn is_of(&self, bitmap: &ImageBitmap) -> bool {
        std::ptr::eq(self.0.as_ptr(), Arc::as_ptr(&bitmap.data))
    }
}

impl PartialEq for WeakImageBitmap {
    fn eq(&self, other: &Self) -> bool {
        self.0.ptr_eq(&other.0)
    }
}

impl fmt::Debug for WeakImageBitmap {
    fn fmt(&self, f: &mut fmt::Formatter) -> fmt::Result {
        match self.upgrade() {
            Some(bitmap) => write!(f, "WeakImageBitmap({bitmap:?})"),
            None => write!(f, "WeakImageBitmap(gone)"),
        }
    }
}

/// Pixels read from a bitmap (Compose's PixelMap): `get(x, y)` the color at (x, y).
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct PixelMap {
    /// ARGB.
    pub buffer: Vec<u32>,
    pub width: i32,
    pub height: i32,
    pub buffer_offset: usize,
    pub stride: i32,
}

impl PixelMap {
    /// The color at (x, y) (Compose's get); outside the buffer, transparent.
    pub fn get(&self, x: i32, y: i32) -> Color {
        let i = self.buffer_offset as i64 + y as i64 * self.stride as i64 + x as i64;
        let argb = usize::try_from(i).ok().and_then(|i| self.buffer.get(i)).copied().unwrap_or(0);
        Color::from_argb(argb)
    }
}

/// `space` kept by a bitmap: the built-in one where it is one, else a copy.
fn own_color_space(space: &Rgb) -> BitmapColorSpace {
    let id = space.id();
    if id != MIN_ID
        && let Some(built_in) = ColorSpaces::get_color_space(id).as_rgb()
        && built_in.equals(space)
    {
        return BitmapColorSpace::BuiltIn(built_in);
    }
    BitmapColorSpace::Own(Box::new(space.clone()))
}

/// Rounded to what a half float holds (11 significant bits, as far as it reaches).
fn half(v: f32) -> f32 {
    if !v.is_finite() || v == 0.0 {
        return v;
    }
    let a = v.abs().min(65504.0);
    // frexp's exponent (a = m 2^e, m in 0.5..1); subnormals below 2^-14: steps of 2^-24.
    let e = (((a.to_bits() >> 23) & 0xff) as i32 - 126).max(-13);
    let step = 2f32.powi(e - 11);
    ((a / step).round() * step).copysign(v)
}

fn byte(v: f32) -> u8 {
    (v.clamp(0.0, 1.0) * 255.0).round() as u8
}

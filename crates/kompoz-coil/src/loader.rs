//! The image loader (Coil's `ImageLoader`, `RealImageLoader`, `SingletonImageLoader`) on KompozR's platform image
//! loader (C++ Kompoz's `requestImage` and image cache, kompoz-platform's `image_loader`: decoded away from the UI
//! thread at the size asked, downloads in a disk cache): a memory cache of the images loaded, by their data (the
//! biggest one loaded so far, the least recently used going past 64 MB); one load of a data at a time, who waits
//! for a bigger image than it brought loading another; failures not kept (tried again next time).
//!
//! A local file's image is kept with the file's stamp (its modified time and size, the platform's
//! `image_stamp_async`), and loaded again once that is another. Coil 3 has the time in the key too
//! (`addLastModifiedToFileCacheKey`), but off by default: it reads it before it looks into the cache, on the main
//! thread or a frame late. Here the cached image is shown at once and its file looked at after, on a worker thread, so
//! it is always on. A file that can't be looked at (deleted meanwhile) leaves its image as it is.

use crate::request::{
    CoilSize, DataSource, Dimension, ErrorResult, ExifOrientationStrategy, Image, ImageData, ImageError, ImageRequest,
    ImageResult, PlatformContext, Precision, Scale, SuccessResult,
};
use kompoz_graphics::{
    ExifOrientationPolicy, ImageBitmap, MAX_IMAGE_DIMENSION, exact_image_size, image_covers, resize_exact,
};
use kompoz_ui::platform::ImageRequestSize;
use std::cell::RefCell;
use std::collections::HashMap;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};

// ---- The memory cache --------------------------------------------------------------------------------------------

struct Entry {
    image: ImageBitmap,
    bytes: usize,
    used: u64,
    /// Not decoded smaller: good for any size.
    whole: bool,
    /// Its file's as it was loaded.
    stamp: Option<String>,
}

/// Who waits for a load of the same data (on the UI thread): what it asked for, where the result goes.
struct Waiter {
    slot: Rc<RefCell<WaitSlot>>,
}

#[derive(Default)]
struct WaitSlot {
    /// The load's result, once it ended.
    result: Option<Ended>,
    waker: Option<Waker>,
}

/// How a load another request waits for ended.
#[derive(Clone)]
enum Ended {
    Loaded(ImageBitmap),
    Failed,
    /// Its request was cancelled (scrolled away, say): who waits loads it.
    Cancelled,
}

/// Images by their data's key, and the loads in flight (C++'s `ImageCache`; the UI thread's).
#[derive(Default)]
struct MemoryCache {
    entries: HashMap<String, Entry>,
    loading: HashMap<String, Vec<Waiter>>,
    total: usize,
    clock: u64,
}

/// Coil's memory cache's budget here (the C++ Kompoz's): 64 MB of pixels.
const MEMORY_CACHE_BYTES: usize = 64 << 20;

/// Coil's default `maxBitmapSize`: 4096 x 4096.
pub(crate) const DEFAULT_MAX_BITMAP_SIZE: CoilSize =
    CoilSize { width: Dimension::Pixels(MAX_IMAGE_DIMENSION), height: Dimension::Pixels(MAX_IMAGE_DIMENSION) };

/// How a request's image is decoded: its own choices, else its loader's.
#[derive(Clone, Copy)]
struct Decoding {
    exif: ExifOrientationStrategy,
    max: CoilSize,
    jpeg_dct_scaling: bool,
    precision: Precision,
    hdr: bool,
    animation: bool,
}

fn to_platform_size(size: CoilSize, scale: Scale, decoding: Decoding) -> ImageRequestSize {
    let px = |d: Dimension| match d {
        Dimension::Pixels(p) => p.max(0),
        Dimension::Undefined => 0,
    };
    let (width, height) = (px(size.width), px(size.height));
    ImageRequestSize {
        width,
        height,
        fill: scale == Scale::Fill && (width > 0 || height > 0),
        exif_orientation: decoding.exif.0,
        max_width: px(decoding.max.width),
        max_height: px(decoding.max.height),
        jpeg_dct_scaling: decoding.jpeg_dct_scaling,
        exact: decoding.precision == Precision::Exact && (width > 0 || height > 0),
        allow_hdr: decoding.hdr,
        allow_animation: decoding.animation,
    }
}

/// The memory cache's key of a data's image decoded as `size` says: with its EXIF orientation (the data's own key for
/// the default strategy: one picture each way it is shown), at most its `max_width` x `max_height` (one of its own past
/// Coil's default 4096 x 4096: a photo at its full size doesn't stand for the one shown, nor the other way), JPEGs
/// scaled down as they are decoded or not (their pixels differ), with or without their animation, or their gain map.
/// `own`: the request's `memory_cache_key`, in the data's place.
fn cache_key(data: &ImageData, own: Option<&str>, size: ImageRequestSize) -> String {
    let mut key = own.map_or_else(|| data.key(), |own| format!("key:{own}"));
    key += match size.exif_orientation {
        ExifOrientationPolicy::RespectPerformant => "",
        ExifOrientationPolicy::Ignore => "#exif-ignore",
        ExifOrientationPolicy::RespectAll => "#exif-all",
    };
    if (size.max_width, size.max_height) != (MAX_IMAGE_DIMENSION, MAX_IMAGE_DIMENSION) {
        key += &format!("#max-{}x{}", size.max_width, size.max_height);
    }
    if size.jpeg_dct_scaling {
        key += "#jpeg-dct";
    }
    if !size.allow_animation {
        key += "#still";
    }
    if size.allow_hdr {
        key += "#hdr";
    }
    key
}

fn graphics_size(s: ImageRequestSize) -> kompoz_graphics::ImageRequestSize {
    s.decode_size()
}

fn any(s: ImageRequestSize) -> bool {
    s.width <= 0 && s.height <= 0
}

/// `image` as an exact request takes it (Coil's `Precision.EXACT`): the size [`exact_image_size`] gives for it, within
/// a pixel each way as Coil's memory cache allows, else resampled to it (an image cached bigger, or whole and smaller,
/// made that size as a decoder would make it). Anything else as it is.
fn exactly(image: ImageBitmap, size: ImageRequestSize) -> ImageBitmap {
    if !size.exact {
        return image;
    }
    match exact_image_size(image.width(), image.height(), graphics_size(size)) {
        Some((w, h)) if (w - image.width()).abs() > 1 || (h - image.height()).abs() > 1 => resize_exact(&image, w, h),
        _ => image,
    }
}

impl MemoryCache {
    /// The data's image if one big enough for `size` is here (none: any), and its file's stamp.
    fn find(&mut self, key: &str, size: Option<ImageRequestSize>) -> Option<(ImageBitmap, Option<String>)> {
        self.clock += 1;
        let clock = self.clock;
        let e = self.entries.get_mut(key)?;
        if let Some(size) = size
            && !e.whole
            && !image_covers(e.image.width(), e.image.height(), graphics_size(size))
        {
            return None;
        }
        e.used = clock;
        Some((e.image.clone(), e.stamp.clone()))
    }

    /// Forgets the data's image of a file that was `stamp`.
    fn remove(&mut self, key: &str, stamp: &Option<String>) {
        if self.entries.get(key).is_some_and(|e| e.stamp == *stamp)
            && let Some(e) = self.entries.remove(key)
        {
            self.total -= e.bytes;
        }
    }

    fn put(&mut self, key: &str, image: &ImageBitmap, whole: bool, stamp: Option<String>) {
        self.clock += 1;
        let pixels = |i: &ImageBitmap| i.width() as usize * i.height() as usize * 4;
        let bytes = pixels(image)
            + image.gainmap().map_or(0, |g| pixels(&g.gainmap_contents))
            + image.animation().map_or(0, |a| a.byte_count());
        if bytes > MEMORY_CACHE_BYTES {
            return; // (bigger than all it keeps — a photo at its full size —: not kept, as Coil's LruCache does)
        }
        if let Some(old) = self.entries.get_mut(key) {
            let bigger = old.image.width() >= image.width() && old.image.height() >= image.height();
            if old.stamp == stamp && (old.whole || (!whole && bigger)) {
                old.used = self.clock; // (a smaller one than what is here)
                return;
            }
            self.total -= old.bytes;
        }
        self.entries.insert(key.to_string(), Entry { image: image.clone(), bytes, used: self.clock, whole, stamp });
        self.total += bytes;
        while self.total > MEMORY_CACHE_BYTES && self.entries.len() > 1 {
            let oldest = self.entries.iter().min_by_key(|(_, e)| e.used).map(|(k, _)| k.clone());
            if let Some(k) = oldest {
                let e = self.entries.remove(&k).expect("the oldest");
                self.total -= e.bytes;
            }
        }
    }
}

kompoz_runtime::tls::thread_local! {
    static MEMORY_CACHE: RefCell<MemoryCache> = RefCell::new(MemoryCache::default());
}

/// Empties the memory cache of images (the C++ Kompoz's `clearImageCache`; Coil's `imageLoader.memoryCache?.clear()`).
pub fn clear_image_cache() {
    MEMORY_CACHE.with(|c| {
        let mut c = c.borrow_mut();
        c.entries.clear();
        c.total = 0;
    });
}

/// How many bytes of images the memory cache holds (Coil's `MemoryCache.size`).
pub fn image_cache_size() -> usize {
    MEMORY_CACHE.with(|c| c.borrow().total)
}

// ---- A load's result from another thread --------------------------------------------------------------------------

struct Shared<T> {
    result: Option<T>,
    waker: Option<Waker>,
}

/// What the platform's `done` is given (from any thread), awaited on the UI thread.
struct Answer<T>(Arc<Mutex<Shared<T>>>);

/// An answer, and what gives it.
fn answer<T: Send + 'static>() -> (Answer<T>, impl FnOnce(T) + Send + 'static) {
    let shared = Arc::new(Mutex::new(Shared { result: None, waker: None }));
    let s = shared.clone();
    let done = move |result: T| {
        let mut s = s.lock().unwrap_or_else(|e| e.into_inner());
        s.result = Some(result);
        if let Some(w) = s.waker.take() {
            w.wake();
        }
    };
    (Answer(shared), done)
}

impl<T> Answer<T> {
    /// Whether it is here already.
    fn is_here(&self) -> bool {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).result.is_some()
    }
}

impl<T> Future for Answer<T> {
    type Output = T;
    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<T> {
        let mut s = self.0.lock().unwrap_or_else(|e| e.into_inner());
        match s.result.take() {
            Some(r) => Poll::Ready(r),
            None => {
                s.waker = Some(cx.waker().clone());
                Poll::Pending
            }
        }
    }
}

/// Waiting for another request's load of the same data.
struct Waiting(Rc<RefCell<WaitSlot>>);

impl Future for Waiting {
    type Output = Ended;
    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Ended> {
        let mut s = self.0.borrow_mut();
        match s.result.take() {
            Some(r) => Poll::Ready(r),
            None => {
                s.waker = Some(cx.waker().clone());
                Poll::Pending
            }
        }
    }
}

/// The load of a key under way: those who wait for it told as it ends, or as it is dropped before that.
struct Loading {
    key: String,
    ended: Ended,
}

impl Drop for Loading {
    fn drop(&mut self) {
        // (Gone with its thread: nobody waits.)
        let waiters = MEMORY_CACHE.try_with(|c| c.borrow_mut().loading.remove(&self.key)).ok().flatten();
        for w in waiters.unwrap_or_default() {
            let waker = {
                let mut s = w.slot.borrow_mut();
                s.result = Some(self.ended.clone());
                s.waker.take()
            };
            if let Some(waker) = waker {
                waker.wake();
            }
        }
    }
}

/// `data` loaded by the platform at `size`, and its file's stamp.
async fn load_from_platform(
    context: &PlatformContext,
    data: &ImageData,
    size: ImageRequestSize,
) -> (Option<ImageBitmap>, Option<String>) {
    let (loaded, done) = answer();
    let platform = context.0.get();
    match data {
        ImageData::Uri(model) => {
            platform.load_image_stamped_async(model, size, Box::new(move |image, stamp| done((image, stamp))));
        }
        ImageData::Bytes(bytes) => {
            platform.decode_image_async(bytes.clone(), size, Box::new(move |image| done((image, None))));
        }
        ImageData::Null => done((None, None)),
    }
    loaded.await
}

/// What a target is shown from the memory cache before its file was looked at.
type OnCached<'a> = &'a dyn Fn(ImageBitmap, DataSource);

/// The data's image for `size`: from the memory cache (by `key`, its [`cache_key`]), or once a load ends; one load per
/// data at a time, who waits for a bigger image than it brought loading another (C++'s `requestImage`). The source it
/// came from. With `stamped`, a cached one only if its file is still the one it was loaded from: given to `on_cached`
/// until that is known, and, if it is, `Shown` after.
async fn request_image(
    context: &PlatformContext,
    data: &ImageData,
    key: String,
    stamped: bool,
    size: ImageRequestSize,
    on_cached: Option<OnCached<'_>>,
) -> Requested {
    // (The image another request's load brought isn't the cache's to who waited for it.)
    let mut source = DataSource::MemoryCache;
    let mut shown: Option<u64> = None;
    loop {
        enum Next {
            Hit(ImageBitmap, Option<String>),
            Wait(Rc<RefCell<WaitSlot>>),
            Load,
        }
        let next = MEMORY_CACHE.with(|c| {
            let mut c = c.borrow_mut();
            if let Some((hit, stamp)) = c.find(&key, Some(size)) {
                return Next::Hit(hit, stamp);
            }
            match c.loading.get_mut(&key) {
                Some(waiters) => {
                    let slot = Rc::new(RefCell::new(WaitSlot::default()));
                    waiters.push(Waiter { slot: slot.clone() });
                    Next::Wait(slot)
                }
                None => {
                    c.loading.insert(key.clone(), Vec::new());
                    Next::Load
                }
            }
        });
        match next {
            Next::Hit(image, stamp) => {
                if let (true, ImageData::Uri(model)) = (stamped, data) {
                    let (current, done) = answer();
                    context.0.get().image_stamp_async(model, Box::new(done));
                    if let Some(on_cached) = on_cached
                        && !current.is_here()
                        && shown != Some(image.id())
                    {
                        shown = Some(image.id());
                        on_cached(exactly(image.clone(), size), source);
                    }
                    let current = current.await;
                    if current.is_some() && current != stamp {
                        MEMORY_CACHE.with(|c| c.borrow_mut().remove(&key, &stamp));
                        continue;
                    }
                }
                if shown == Some(image.id()) {
                    return Requested::Shown;
                }
                return Requested::Image(exactly(image, size), source);
            }
            Next::Wait(slot) => {
                // (another request's load: its image if it is big enough, else another load)
                let image = match Waiting(slot).await {
                    Ended::Loaded(image) => image,
                    Ended::Failed => return Requested::Failed,
                    Ended::Cancelled => continue,
                };
                let covers = MEMORY_CACHE.with(|c| c.borrow_mut().find(&key, Some(size)).is_some());
                if !covers && any(size) {
                    return Requested::Image(image, source_of(data));
                }
                source = source_of(data);
            }
            Next::Load => {
                let mut loading = Loading { key: key.clone(), ended: Ended::Cancelled };
                let (loaded, stamp) = load_from_platform(context, data, size).await;
                // Smaller than asked for: the decoder couldn't do better, it is the whole image.
                let whole = loaded
                    .as_ref()
                    .is_some_and(|i| any(size) || !image_covers(i.width(), i.height(), graphics_size(size)));
                if let Some(image) = &loaded {
                    MEMORY_CACHE.with(|c| c.borrow_mut().put(&key, image, whole, stamp));
                }
                // (failures are tried again next time)
                loading.ended = loaded.clone().map_or(Ended::Failed, Ended::Loaded);
                drop(loading);
                return loaded.map_or(Requested::Failed, |i| Requested::Image(exactly(i, size), source_of(data)));
            }
        }
    }
}

/// What [`request_image`] gives.
enum Requested {
    Image(ImageBitmap, DataSource),
    /// What `on_cached` was given.
    Shown,
    Failed,
}

fn source_of(data: &ImageData) -> DataSource {
    match data {
        ImageData::Uri(u) if u.starts_with("http://") || u.starts_with("https://") => DataSource::Network,
        ImageData::Uri(_) => DataSource::Disk,
        _ => DataSource::Memory,
    }
}

// ---- The loader ----------------------------------------------------------------------------------------------------

struct RealImageLoader {
    context: PlatformContext,
    crossfade_millis: i32,
    exif_orientation_strategy: ExifOrientationStrategy,
    max_bitmap_size: CoilSize,
    allow_jpeg_dct_scaling: bool,
    precision: Precision,
    allow_hdr: bool,
    allow_animation: bool,
}

/// What loads images (Coil's `ImageLoader`): through its platform context's image loader, a request's crossfade
/// its own unless it set one. Equal to itself only.
#[derive(Clone)]
pub struct ImageLoader(Rc<RealImageLoader>);

impl PartialEq for ImageLoader {
    fn eq(&self, other: &ImageLoader) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl std::fmt::Debug for ImageLoader {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str("ImageLoader")
    }
}

/// What the request's target is told as it starts (Coil's `Target.onStart(placeholder)`): its placeholder, and
/// whether that came from the memory cache.
pub(crate) type OnStart<'a> = &'a dyn Fn(Option<Image>, bool);

/// What it is told of an image in the memory cache whose file is still to be looked at for changes.
pub(crate) type OnCachedResult<'a> = &'a dyn Fn(SuccessResult);

impl ImageLoader {
    /// A builder (Coil's `ImageLoader.Builder(context)`).
    #[allow(non_snake_case)]
    pub fn Builder(context: &PlatformContext) -> ImageLoaderBuilder {
        ImageLoaderBuilder {
            context: context.clone(),
            crossfade_millis: 0,
            exif_orientation_strategy: ExifOrientationStrategy::default(),
            max_bitmap_size: DEFAULT_MAX_BITMAP_SIZE,
            allow_jpeg_dct_scaling: false,
            precision: Precision::Exact,
            allow_hdr: false,
            allow_animation: true,
        }
    }

    /// Its platform context.
    pub fn context(&self) -> &PlatformContext {
        &self.0.context
    }

    /// Runs `request` (Coil's suspending `execute`).
    pub async fn execute(&self, request: ImageRequest) -> ImageResult {
        // (Nothing is shown meanwhile, so there always is one.)
        let result = self.execute_with(request.clone(), &|_, _| {}, None).await;
        result.unwrap_or_else(|| failed(request))
    }

    /// Runs `request`, its target told as it starts (Coil's `RealImageLoader.execute`): no data an error; the
    /// placeholder (the data's image in the memory cache, of any size, else the request's — KompozR's
    /// placeholder memory cache key), the size resolved, the image from the memory cache or loaded. A cached image
    /// whose file has to be looked at first is given to `on_cached`; none once it proves right.
    pub(crate) async fn execute_with(
        &self,
        mut request: ImageRequest,
        on_start: OnStart<'_>,
        on_cached: Option<OnCachedResult<'_>>,
    ) -> Option<ImageResult> {
        if request.crossfade_millis == 0 {
            request.crossfade_millis = self.0.crossfade_millis;
        }
        if request.data == ImageData::Null {
            on_start(request.placeholder.clone(), false);
            let image = request.fallback.clone().or_else(|| request.error.clone());
            return Some(ImageResult::Error(ErrorResult { image, request, throwable: ImageError::NullRequestData }));
        }
        let decoding = Decoding {
            exif: request.exif_orientation_strategy.unwrap_or(self.0.exif_orientation_strategy),
            max: request.max_bitmap_size.unwrap_or(self.0.max_bitmap_size),
            jpeg_dct_scaling: request.allow_jpeg_dct_scaling.unwrap_or(self.0.allow_jpeg_dct_scaling),
            precision: request.precision.unwrap_or(self.0.precision),
            hdr: request.allow_hdr.unwrap_or(self.0.allow_hdr),
            animation: request.allow_animation.unwrap_or(self.0.allow_animation),
        };
        let own_key = request.memory_cache_key.as_deref();
        let stamped = own_key.is_none();
        let key = cache_key(&request.data, own_key, to_platform_size(CoilSize::ORIGINAL, Scale::Fit, decoding));
        let cached = MEMORY_CACHE.with(|c| {
            let mut c = c.borrow_mut();
            // (Until an HDR one is here, the SDR one: a viewer's opened from a grid's.)
            c.find(&key, None).or_else(|| c.find(key.strip_suffix("#hdr")?, None))
        });
        let cached = cached.map(|(image, _)| Image::new(image));
        let is_placeholder_cached = cached.is_some();
        on_start(cached.or_else(|| request.placeholder.clone()), is_placeholder_cached);
        let size = request.size_resolver().size().await;
        let scale = request.scale.unwrap_or(Scale::Fit);
        let success = |bitmap: ImageBitmap, data_source: DataSource| SuccessResult {
            image: Image::new(bitmap),
            request: request.clone(),
            data_source,
            is_placeholder_cached,
        };
        let tell = on_cached.map(|tell| move |bitmap, source| tell(success(bitmap, source)));
        let tell = tell.as_ref().map(|tell| tell as OnCached<'_>);
        let size = to_platform_size(size, scale, decoding);
        match request_image(&self.0.context, &request.data, key, stamped, size, tell).await {
            Requested::Image(bitmap, data_source) => Some(ImageResult::Success(success(bitmap, data_source))),
            Requested::Shown => None,
            Requested::Failed => Some(failed(request)),
        }
    }
}

/// The result of a request whose image couldn't be loaded.
fn failed(request: ImageRequest) -> ImageResult {
    let image = request.error.clone();
    let message = match &request.data {
        ImageData::Uri(u) => u.to_string(),
        _ => "bytes".into(),
    };
    ImageResult::Error(ErrorResult { image, request, throwable: ImageError::LoadFailed(message) })
}

/// Coil's `ImageLoader.Builder`.
pub struct ImageLoaderBuilder {
    context: PlatformContext,
    crossfade_millis: i32,
    exif_orientation_strategy: ExifOrientationStrategy,
    max_bitmap_size: CoilSize,
    allow_jpeg_dct_scaling: bool,
    precision: Precision,
    allow_hdr: bool,
    allow_animation: bool,
}

impl ImageLoaderBuilder {
    /// Requests cross-faded over 200 ms unless they say otherwise (Coil's `crossfade(enable)`).
    pub fn crossfade(mut self, enable: bool) -> Self {
        self.crossfade_millis = if enable { 200 } else { 0 };
        self
    }
    /// Kotlin: `crossfade(durationMillis: Int)`
    pub fn crossfade_millis(mut self, duration_millis: i32) -> Self {
        self.crossfade_millis = duration_millis.max(0);
        self
    }
    /// Which files' EXIF orientation its requests apply unless they say (Coil's
    /// `bitmapFactoryExifOrientationStrategy`; by default `RESPECT_PERFORMANT`: JPEG's, WebP's and HEIF's).
    pub fn bitmap_factory_exif_orientation_strategy(mut self, strategy: ExifOrientationStrategy) -> Self {
        self.exif_orientation_strategy = strategy;
        self
    }
    /// The most its requests' images are decoded to each way unless they say (Coil's `maxBitmapSize(size)`; 4096 x
    /// 4096 by default; `Size.ORIGINAL`: none, images at their full size).
    pub fn max_bitmap_size(mut self, size: CoilSize) -> Self {
        self.max_bitmap_size = size;
        self
    }
    /// Whether its requests' JPEGs are scaled down as they are decoded unless they say (no by default; see
    /// [`ImageRequestBuilder::allow_jpeg_dct_scaling`](crate::ImageRequestBuilder::allow_jpeg_dct_scaling)).
    pub fn allow_jpeg_dct_scaling(mut self, enable: bool) -> Self {
        self.allow_jpeg_dct_scaling = enable;
        self
    }
    /// Whether its requests' images are made exactly the size resolved unless they say (Coil's `precision`; `EXACT` by
    /// default; `AsyncImage`'s requests of no precision of their own are `INEXACT`, see [`Precision`]).
    pub fn precision(mut self, precision: Precision) -> Self {
        self.precision = precision;
        self
    }
    /// Whether its requests' Ultra HDR pictures are shown in HDR unless they say (no by default; see
    /// [`ImageRequestBuilder::allow_hdr`](crate::ImageRequestBuilder::allow_hdr)).
    pub fn allow_hdr(mut self, enable: bool) -> Self {
        self.allow_hdr = enable;
        self
    }
    /// Whether its requests' animated GIFs and WebPs are played unless they say (yes by default), or only their first
    /// frame shown.
    pub fn allow_animation(mut self, enable: bool) -> Self {
        self.allow_animation = enable;
        self
    }
    pub fn build(self) -> ImageLoader {
        ImageLoader(Rc::new(RealImageLoader {
            context: self.context,
            crossfade_millis: self.crossfade_millis,
            exif_orientation_strategy: self.exif_orientation_strategy,
            max_bitmap_size: self.max_bitmap_size,
            allow_jpeg_dct_scaling: self.allow_jpeg_dct_scaling,
            precision: self.precision,
            allow_hdr: self.allow_hdr,
            allow_animation: self.allow_animation,
        }))
    }
}

kompoz_runtime::tls::thread_local! {
    static SINGLETONS: RefCell<Vec<(PlatformContext, ImageLoader)>> = const { RefCell::new(Vec::new()) };
}

/// The image loader of each platform context (Coil's `SingletonImageLoader`).
pub struct SingletonImageLoader;

impl SingletonImageLoader {
    /// The context's loader, made when first asked (Coil's `SingletonImageLoader.get(context)`).
    pub fn get(context: &PlatformContext) -> ImageLoader {
        SINGLETONS.with(|s| {
            let mut s = s.borrow_mut();
            if let Some((_, l)) = s.iter().find(|(c, _)| c == context) {
                return l.clone();
            }
            let loader = ImageLoader::Builder(context).build();
            s.push((context.clone(), loader.clone()));
            loader
        })
    }
}

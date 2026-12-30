//! Images for `AsyncImage` and image resources: read from the app's files or fetched
//! from an http(s) URL, decoded (kompoz-graphics' PNG, JPEG, WebP, GIF, BMP decoders, scaled down as they are asked for),
//! on a few worker threads; what was downloaded kept in a disk cache in the app's cache directory ([`DiskCache`],
//! the least recently used going first) for the next time and the next run. Fetching is the core HTTP layer's,
//! kompoz-net's, where the app has it (kompoz-coil's network images bring it; [`set_http_client`] chooses another);
//! without a client, URLs that aren't in the cache don't load.

use crate::system::{app_cache_directory, file_stamp, log, read_file};
use kompoz_graphics::{
    ImageBitmap, ImageRequestSize as DecodeSize, RgbaImage, apply_exif_orientation, decode_exact_size,
    decode_image_oriented, exif_orientation, heif_thumbnail, save_png,
};
use kompoz_ui::platform::ImageRequestSize;
use std::collections::HashMap;
#[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
use std::collections::VecDeque;
use std::fs;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};
#[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
use std::sync::Condvar;
use std::sync::{Arc, Mutex, OnceLock, RwLock};
use std::time::SystemTime;

// ---- The disk cache ----------------------------------------------------------------------------------------------

/// Each file starts with this mark, then the key's length (7 bits a byte, the high bit: more), then the key (two
/// keys with the same file name aren't mixed up), then the bytes.
const MARK: &[u8; 4] = b"KZD1";

/// A file name of a key: its FNV-1a hash, 16 hex digits.
fn file_name(key: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in key.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}")
}

fn is_hex(s: &str) -> bool {
    s.bytes().all(|b| b.is_ascii_hexdigit())
}

/// An entry's file name.
fn is_entry(name: &str) -> bool {
    name.len() == 16 && is_hex(name)
}

/// What a write leaves until it is renamed into place ("<entry>.<n>.tmp").
fn is_temp(name: &str) -> bool {
    name.len() > 21 && is_hex(&name[..16]) && name.as_bytes()[16] == b'.' && name.ends_with(".tmp")
}

fn header(key: &str) -> Vec<u8> {
    let mut out = MARK.to_vec();
    let mut n = key.len() as u64;
    loop {
        out.push((n & 0x7f) as u8 | if n >= 0x80 { 0x80 } else { 0 });
        if n < 0x80 {
            break;
        }
        n >>= 7;
    }
    out.extend_from_slice(key.as_bytes());
    out
}

#[derive(Clone, Copy)]
struct Entry {
    bytes: u64,
    used: u64,
}

struct CacheState {
    opened: bool,
    files: HashMap<String, Entry>,
    total: u64,
    clock: u64,
    temp: u64,
}

/// Files kept in a directory by key, the least recently used removed once they add up to more than a size (Coil's
/// DiskCache): where downloaded images are kept, so they show again without the network, after the app is
/// restarted too. Any thread may use it.
pub struct DiskCache {
    directory: PathBuf,
    max_bytes: u64,
    state: Mutex<CacheState>,
}

impl DiskCache {
    /// A cache in `directory` (made when first used), up to `max_bytes`.
    pub fn new(directory: PathBuf, max_bytes: u64) -> DiskCache {
        DiskCache {
            directory,
            max_bytes,
            state: Mutex::new(CacheState { opened: false, files: HashMap::new(), total: 0, clock: 0, temp: 0 }),
        }
    }

    pub fn directory(&self) -> &Path {
        &self.directory
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, CacheState> {
        let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
        self.open(&mut s);
        s
    }

    /// On first use: what is already there, the oldest first; writes left unfinished removed.
    fn open(&self, s: &mut CacheState) {
        if s.opened {
            return;
        }
        s.opened = true;
        let _ = fs::create_dir_all(&self.directory);
        let mut found: Vec<(String, u64, SystemTime)> = Vec::new();
        if let Ok(entries) = fs::read_dir(&self.directory) {
            for entry in entries.flatten() {
                let name = entry.file_name().to_string_lossy().into_owned();
                let Ok(meta) = entry.metadata() else { continue };
                if !meta.is_file() {
                    continue;
                }
                if is_temp(&name) {
                    let _ = fs::remove_file(entry.path());
                } else if is_entry(&name) {
                    found.push((name, meta.len(), meta.modified().unwrap_or(SystemTime::UNIX_EPOCH)));
                }
            }
        }
        found.sort_by_key(|f| f.2);
        for (name, bytes, _) in found {
            s.clock += 1;
            s.files.insert(name, Entry { bytes, used: s.clock });
            s.total += bytes;
        }
        self.trim(s);
    }

    /// The bytes kept for `key` (which counts as used now), if any.
    pub fn get(&self, key: &str) -> Option<Vec<u8>> {
        let mut s = self.lock();
        let name = file_name(key);
        s.files.get(&name)?;
        let path = self.directory.join(&name);
        let expected = header(key);
        let mut head = vec![0u8; expected.len()];
        let read = fs::File::open(&path).and_then(|mut f| {
            f.read_exact(&mut head)?;
            let mut rest = Vec::new();
            f.read_to_end(&mut rest)?;
            Ok(rest)
        });
        let Ok(bytes) = read else {
            forget(&mut s, &name); // gone, or cut short
            return None;
        };
        if head != expected {
            if &head[..4] != MARK {
                forget(&mut s, &name);
            }
            return None; // another key's (or not ours)
        }
        s.clock += 1;
        let used = s.clock;
        if let Some(e) = s.files.get_mut(&name) {
            e.used = used;
        }
        // (The order, for the next run.)
        if let Ok(f) = fs::File::options().write(true).open(&path) {
            let _ = f.set_modified(SystemTime::now());
        }
        Some(bytes)
    }

    /// Keeps `bytes` for `key` (none if they would never fit), the least recently used going while too much is
    /// kept.
    pub fn put(&self, key: &str, bytes: &[u8]) {
        let head = header(key);
        let size = (head.len() + bytes.len()) as u64;
        if size > self.max_bytes {
            return;
        }
        let mut s = self.lock();
        let name = file_name(key);
        // Written beside it and renamed into place: a reader (or the next run, after a crash) never sees half of it.
        s.temp += 1;
        let stamp = kompoz_runtime::clock::unix_time().as_nanos() as u64;
        let temp = self.directory.join(format!("{name}.{}.tmp", stamp % 1_000_000_007 + s.temp));
        let written = fs::File::create(&temp).and_then(|mut f| {
            f.write_all(&head)?;
            f.write_all(bytes)?;
            f.flush()
        });
        let path = self.directory.join(&name);
        if written.is_err() || fs::rename(&temp, &path).is_err() {
            let _ = fs::remove_file(&temp);
            return;
        }
        if let Some(old) = s.files.get(&name).copied() {
            s.total -= old.bytes;
        }
        s.clock += 1;
        let used = s.clock;
        s.files.insert(name, Entry { bytes: size, used });
        s.total += size;
        self.trim(&mut s);
    }

    /// Forgets `key`.
    pub fn remove(&self, key: &str) {
        let mut s = self.lock();
        let name = file_name(key);
        if s.files.contains_key(&name) {
            let _ = fs::remove_file(self.directory.join(&name));
            forget(&mut s, &name);
        }
    }

    /// Forgets everything.
    pub fn clear(&self) {
        let mut s = self.lock();
        for name in s.files.keys() {
            let _ = fs::remove_file(self.directory.join(name));
        }
        s.files.clear();
        s.total = 0;
    }

    /// The bytes kept.
    pub fn size(&self) -> u64 {
        self.lock().total
    }

    fn trim(&self, s: &mut CacheState) {
        if s.total <= self.max_bytes {
            return;
        }
        let mut by_use: Vec<(u64, String)> = s.files.iter().map(|(n, e)| (e.used, n.clone())).collect();
        by_use.sort();
        for (_, name) in by_use {
            if s.total <= self.max_bytes {
                break;
            }
            let _ = fs::remove_file(self.directory.join(&name));
            forget(s, &name);
        }
    }
}

fn forget(s: &mut CacheState, name: &str) {
    if let Some(e) = s.files.remove(name) {
        s.total -= e.bytes;
    }
}

// ---- Fetching, decoding ----------------------------------------------------------------------------------------

/// The app's HTTP client — what fetches an http(s) URL's body: the platform's own (the core HTTP layer's, kompoz-net's:
/// libcurl, WinHTTP, `NSURLSession`, Cronet's `HttpEngine` or HttpURLConnection — where the app has it, as network
/// images, kompoz-http and the media libraries bring it) until [`set_http_client`] says otherwise; none: URLs load
/// only from the disk cache — and whether the app is quitting ([`stopping`]): kompoz-platform-sys's
/// ([`kompoz_platform_sys::http`]), which the KompozR libraries' backends fetch with too (a media player's subtitles).
pub use kompoz_platform_sys::http::{HttpGet, http_client, http_get, set_http_client, stopping};

static DISK: RwLock<Option<Arc<DiskCache>>> = RwLock::new(None);

/// The file a `file://` URI names (Coil's file URIs: a resource's `Res.getUri`), its `%XX` escapes decoded, a
/// Windows drive's `/C:/…` without its first slash; none for anything else.
fn file_uri_path(model: &str) -> Option<String> {
    let rest = model.strip_prefix("file://")?;
    let bytes = rest.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = |b: u8| (b as char).to_digit(16);
        if bytes[i] == b'%'
            && i + 2 < bytes.len()
            && let (Some(h), Some(l)) = (bytes.get(i + 1).and_then(|b| hex(*b)), bytes.get(i + 2).and_then(|b| hex(*b)))
        {
            out.push((h * 16 + l) as u8);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    let path = String::from_utf8_lossy(&out).into_owned();
    let windows_drive = path.as_bytes().get(2) == Some(&b':') && path.starts_with('/');
    Some(if cfg!(windows) && windows_drive { path[1..].to_string() } else { path })
}

fn is_url(model: &str) -> bool {
    model.starts_with("http://") || model.starts_with("https://")
}

fn decode_size(size: ImageRequestSize) -> DecodeSize {
    size.decode_size()
}

/// What decodes a picture of a format KompozR's decoders don't have (Android's BitmapFactory: HEIF, AVIF), for
/// `size` as [`decode`] is; none if it can't either. Called from the loader's threads. It gives the picture as stored
/// (its EXIF orientation, a HEIF's `irot` and `imir`, not applied: [`decode`] turns it) decoded for `size` (the box as
/// stored; never `exact`) at least that big where the picture is, by a power of two at most as KompozR's decoders do
/// ([`image_sample_size`](kompoz_graphics::image_sample_size)) — or more exactly, if the platform scales so —, and
/// the stored picture's own width and height.
pub type FallbackDecoder = fn(&[u8], ImageRequestSize) -> Option<(ImageBitmap, (i32, i32))>;

static FALLBACK: RwLock<Option<FallbackDecoder>> = RwLock::new(None);

/// The platform's decoder of the formats ours lack from now on (none: those don't load), as Android
/// decodes with BitmapFactory what KompozR's own decoders can't. What tells a HEIF's or AVIF's size where its boxes
/// can't be read ([`kompoz_graphics::image_size`]) too.
pub fn set_fallback_decoder(decoder: Option<FallbackDecoder>) {
    *FALLBACK.write().unwrap_or_else(|e| e.into_inner()) = decoder;
    kompoz_graphics::set_image_bounds_fallback(decoder.map(|_| fallback_bounds as fn(&[u8]) -> Option<(i32, i32)>));
}

/// A picture's size as stored, by the platform's decoder: asked for the smallest picture it makes (by a power of two
/// as far as it scales down), its own width and height what is kept.
fn fallback_bounds(bytes: &[u8]) -> Option<(i32, i32)> {
    let fallback = (*FALLBACK.read().unwrap_or_else(|e| e.into_inner()))?;
    let smallest = ImageRequestSize { width: 1, height: 1, ..ImageRequestSize::default() };
    fallback(bytes, smallest).map(|(_, size)| size)
}

/// An image file's bytes decoded for `size`: scaled down as the request allows, turned
/// upright as its EXIF orientation says where the request's `exif_orientation` reads it; a format our decoders lack
/// by the platform's ([`set_fallback_decoder`]: its stored pixels, turned here the same way; a HEIF's or AVIF's
/// thumbnail in its place where that is big enough, [`heif_thumbnail`]), made exactly the size asked for here where
/// the request says `exact`.
pub fn decode(bytes: &[u8], size: ImageRequestSize) -> Option<ImageBitmap> {
    decode_image_oriented(bytes, decode_size(size), size.exif_orientation).or_else(|| {
        let fallback = (*FALLBACK.read().unwrap_or_else(|e| e.into_inner()))?;
        let orientation = exif_orientation(bytes, size.exif_orientation);
        // (the stored picture's box: the request's turned back)
        let swaps = orientation.swaps_sides();
        let (width, height) = if swaps { (size.height, size.width) } else { (size.width, size.height) };
        let stored_size = ImageRequestSize { width, height, exact: false, ..size };
        let thumbnail = heif_thumbnail(bytes, decode_size(stored_size));
        let decoded = thumbnail.and_then(|t| {
            let (image, _) = fallback(&t.file, stored_size)?;
            Some((image, (t.full_width, t.full_height)))
        });
        let (stored, (full_width, full_height)) = decoded.or_else(|| fallback(bytes, stored_size))?;
        let image = if orientation.changes() {
            // (Its pixels as they are, in colors of their own if they are: turned, they still are.)
            let (_, rgba, _, colors) = stored.cpu_copy();
            let image = RgbaImage { width: stored.width(), height: stored.height(), rgba: rgba.as_ref().clone() };
            let image = apply_exif_orientation(image, orientation);
            ImageBitmap::from_pixels_in(image.width, image.height, image.rgba, colors)?
        } else {
            stored
        };
        let full = if swaps { (full_height, full_width) } else { (full_width, full_height) };
        Some(decode_exact_size(image, full, decode_size(size)))
    })
}
/// A platform's decoder that answers later (the web's: the browser's `createImageBitmap`).
pub type LaterDecoder = fn(&[u8], ImageRequestSize, Done);

static LATER: RwLock<Option<LaterDecoder>> = RwLock::new(None);

/// What decodes the formats neither [`decode`] nor its fallback can from now on, calling `done` when it has.
pub fn set_later_decoder(decoder: Option<LaterDecoder>) {
    *LATER.write().unwrap_or_else(|e| e.into_inner()) = decoder;
}

/// `load` (of `what`'s image) run with its panic caught: a decoder that panics, ours or the platform's, fails that
/// image alone (none, said so; the panic itself already reported), not the shared worker thread it runs on.
fn contained(what: impl std::fmt::Display, load: impl FnOnce() -> Option<ImageBitmap>) -> Option<ImageBitmap> {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(load)).unwrap_or_else(|_| {
        log(&format!("kompoz: decoding image {what} panicked"));
        None
    })
}

/// An image file's bytes decoded for `size` as [`decode`] does, else by the platform's later decoder, for `done`.
fn decode_or_later(bytes: &[u8], size: ImageRequestSize, done: Done) {
    let later = *LATER.read().unwrap_or_else(|e| e.into_inner());
    let image = contained(format_args!("of {} bytes", bytes.len()), || decode(bytes, size));
    match (image, later) {
        (None, Some(later)) => later(bytes, size, done),
        (image, _) => done(image),
    }
}

/// An image file's bytes decoded for `size` away from the UI thread (on the web between frames), as a file's are, for
/// `done`, called from there.
pub fn decode_image_async(bytes: Arc<[u8]>, size: ImageRequestSize, done: Done) {
    kompoz_coroutines::run_in_background(move || decode_or_later(&bytes, size, done));
}

/// `KOMPOZ_IMAGE_LOG`: where each image came from, how big.
fn image_log() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| kompoz_runtime::environment::var_os("KOMPOZ_IMAGE_LOG").is_some())
}

/// `model` (a path or an http(s) URL) loaded now, for `size`: a URL from the disk cache, else
/// fetched (and kept if it decodes).
pub fn load_now(model: &str, size: ImageRequestSize) -> Option<ImageBitmap> {
    let disk = if is_url(model) { DISK.read().unwrap_or_else(|e| e.into_inner()).clone() } else { None };
    let mut from = "file";
    let mut bytes = None;
    if let Some(disk) = &disk
        && let Some(kept) = disk.get(model)
    {
        bytes = Some(kept);
        from = "disk";
    }
    if bytes.is_none() {
        if is_url(model) {
            from = "network";
            match kompoz_platform_sys::http::http_client() {
                Some(get) => bytes = get(model),
                None => log(&format!("kompoz: no HTTP client in this build (no kompoz-net): {model}")),
            }
        } else {
            bytes = read_file(&file_uri_path(model).unwrap_or_else(|| model.to_string()));
        }
    }
    let Some(bytes) = bytes.filter(|b| !b.is_empty()) else {
        log(&format!("kompoz: can't load {model}"));
        return None;
    };
    let image = decode(&bytes, size);
    match (&image, &disk) {
        (None, Some(disk)) if from == "disk" => disk.remove(model),
        (Some(_), Some(disk)) if from == "network" => disk.put(model, &bytes), // (only what could be decoded)
        _ => {}
    }
    if image.is_none() {
        log(&format!("kompoz: can't decode {model}"));
    }
    if image_log() {
        let (w, h) = image.as_ref().map_or((0, 0), |i| (i.width(), i.height()));
        log(&format!(
            "kompoz: image {model} from {from}, {} bytes, decoded {w}x{h} for {}x{}{}",
            bytes.len(),
            size.width,
            size.height,
            if size.fill { " (fill)" } else { "" }
        ));
    }
    image
}

/// The stamp of `model`'s file ([`file_stamp`]); a URL has none.
fn model_stamp(model: &str) -> Option<String> {
    if is_url(model) { None } else { file_stamp(&file_uri_path(model).unwrap_or_else(|| model.to_string())) }
}

/// The stamp of `model`'s file read away from the UI thread, for `done` (a URL's none, at once).
pub fn image_stamp_async(model: &str, done: Box<dyn FnOnce(Option<String>) + Send>) {
    // (The web has no files that change.)
    if is_url(model) || cfg!(all(target_family = "wasm", target_os = "unknown")) {
        return done(None);
    }
    let model = model.to_string();
    kompoz_coroutines::run_in_background(move || done(model_stamp(&model)));
}

/// What gets an image decoded.
pub type Done = Box<dyn FnOnce(Option<ImageBitmap>) + Send>;

type StampedDone = Box<dyn FnOnce(Option<ImageBitmap>, Option<String>) + Send>;

/// What gets an image a platform's own loader loaded.
pub type UrlLoadDone = Done;

/// A platform's own loader of http(s) images, which fetches and decodes them itself and calls `done` when it has
/// (the web's: the browser's fetch and `createImageBitmap`).
pub type UrlLoader = fn(&str, ImageRequestSize, UrlLoadDone);

static URL_LOADER: RwLock<Option<UrlLoader>> = RwLock::new(None);

/// The platform's own loader of http(s) images from now on (none: fetched with the HTTP client and decoded here).
pub fn set_url_loader(loader: Option<UrlLoader>) {
    *URL_LOADER.write().unwrap_or_else(|e| e.into_inner()) = loader;
}

#[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
struct Job {
    model: String,
    size: ImageRequestSize,
    done: StampedDone,
}

#[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
#[derive(Default)]
struct Queue {
    jobs: VecDeque<Job>,
    threads: Vec<std::thread::JoinHandle<()>>,
}

#[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
struct Loader {
    queue: Mutex<Queue>,
    wake: Condvar,
}

#[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
fn loader() -> &'static Loader {
    static LOADER: OnceLock<Loader> = OnceLock::new();
    LOADER.get_or_init(|| Loader { queue: Mutex::new(Queue::default()), wake: Condvar::new() })
}

/// A worker thread: loads in turn until the app quits.
#[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
fn work() {
    let l = loader();
    loop {
        let job = {
            let mut q = l.queue.lock().unwrap_or_else(|e| e.into_inner());
            loop {
                if stopping() {
                    return;
                }
                if let Some(job) = q.jobs.pop_front() {
                    break job;
                }
                q = l.wake.wait(q).unwrap_or_else(|e| e.into_inner());
            }
        };
        // (The stamp first: changed as it is read, the file is found to be another next time.)
        let stamp = model_stamp(&job.model);
        // (A decoder that panics, ours or the platform's, fails this load alone: the worker goes on with the next.)
        let image = contained(&job.model, || load_now(&job.model, job.size));
        if !stopping() {
            let done = job.done;
            if std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || done(image, stamp))).is_err() {
                log(&format!("kompoz: what was waiting for image {} panicked", job.model));
            }
        }
    }
}

/// Loads `model` (a path or an http(s) URL) for `size` away from the UI thread and calls `done` with it, from a
/// worker thread: three workers take the loads in turn. A URL goes to the platform's own
/// loader where it has one ([`set_url_loader`]: the web's browser). On the web (no threads) a path's load is the
/// coroutines' background work, which runs on the UI thread between frames
/// ([`run_in_background`](kompoz_coroutines::run_in_background)), `done` called there.
pub fn load_image_async(model: &str, size: ImageRequestSize, done: Done) {
    load_image_stamped_async(model, size, Box::new(move |image, _| done(image)));
}

/// [`load_image_async`], `done` given the file's stamp too (what [`image_stamp_async`] gives), as it was before it was
/// read.
pub fn load_image_stamped_async(model: &str, size: ImageRequestSize, done: StampedDone) {
    if stopping() {
        return;
    }
    if is_url(model)
        && let Some(loader) = *URL_LOADER.read().unwrap_or_else(|e| e.into_inner())
    {
        return loader(model, size, Box::new(move |image| done(image, None)));
    }
    #[cfg(all(target_family = "wasm", target_os = "unknown"))]
    {
        let model = model.to_string();
        kompoz_coroutines::run_in_background(move || {
            let path = file_uri_path(&model).unwrap_or(model);
            let done: Done = Box::new(move |image| {
                if !stopping() {
                    done(image, None);
                }
            });
            match read_file(&path) {
                Some(bytes) => decode_or_later(&bytes, size, done),
                None => {
                    log(&format!("kompoz: can't load {path}"));
                    done(None);
                }
            }
        });
    }
    #[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
    load_on_workers(model, size, done);
}

#[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
fn load_on_workers(model: &str, size: ImageRequestSize, done: StampedDone) {
    let l = loader();
    let mut q = l.queue.lock().unwrap_or_else(|e| e.into_inner());
    if q.threads.is_empty() {
        for i in 0..3 {
            match std::thread::Builder::new().name(format!("kompoz-images-{i}")).spawn(work) {
                Ok(t) => q.threads.push(t),
                Err(_) => log("kompoz: can't start an image loader thread"),
            }
        }
    }
    q.jobs.push_back(Job { model: model.to_string(), size, done });
    l.wake.notify_one();
}

/// Where downloaded images are kept: the app's cache directory's `images`
/// (`KOMPOZ_IMAGE_CACHE` instead, empty for none), up to `max_bytes` (0: none). Before the first load, as an app
/// starts (one stopped before in the process loads again).
pub fn start_image_disk_cache(app_name: &str, max_bytes: u64) {
    kompoz_platform_sys::http::set_stopping(false);
    let directory = match kompoz_runtime::environment::var_os("KOMPOZ_IMAGE_CACHE") {
        Some(own) => (!own.is_empty()).then(|| PathBuf::from(own)),
        None => app_cache_directory(app_name).map(|d| d.join("images")),
    };
    let cache = directory.filter(|_| max_bytes > 0).map(|d| Arc::new(DiskCache::new(d, max_bytes)));
    *DISK.write().unwrap_or_else(|e| e.into_inner()) = cache;
}

/// The disk cache images are kept in, if any.
pub fn image_disk_cache() -> Option<Arc<DiskCache>> {
    DISK.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// At exit: loads waiting are dropped, the running ones stop soon, the workers end.
pub fn stop_image_loader() {
    kompoz_platform_sys::http::set_stopping(true);
    #[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
    stop_workers();
}

#[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
fn stop_workers() {
    let l = loader();
    let threads = {
        let mut q = l.queue.lock().unwrap_or_else(|e| e.into_inner());
        q.jobs.clear();
        std::mem::take(&mut q.threads)
    };
    l.wake.notify_all();
    for t in threads {
        let _ = t.join();
    }
}

/// An image asset or a file next to the binary, decoded; none if it can't be.
pub fn load_image_file(path: &str) -> Option<ImageBitmap> {
    let image = read_file(path).and_then(|bytes| decode(&bytes, ImageRequestSize::default()));
    if image.is_none() {
        log(&format!("kompoz: can't load image {path}"));
    }
    image
}

/// A screenshot from pixels read back (RGBA, top row first), as a PNG.
pub fn save_pixels(path: &str, width: i32, height: i32, rgba: &[u8]) {
    let ok = save_png(path, width, height, rgba).is_ok();
    log(&format!("kompoz: screenshot {path} {}", if ok { "saved" } else { "not saved" }));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A directory of this test's own: its name, the process's and a number no other call in the process has.
    fn temp_dir(name: &str) -> PathBuf {
        static NEXT: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let d = std::env::temp_dir().join(format!("kompoz-image-loader-{name}-{}-{n}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        d
    }

    static FALLBACK_TESTS: std::sync::Mutex<()> = std::sync::Mutex::new(());

    /// The process's fallback decoder while a test lasts: `decoder` from now on, none again when this is dropped
    /// (also when the test fails).
    struct Fallback {
        _one: std::sync::MutexGuard<'static, ()>,
    }

    impl Drop for Fallback {
        fn drop(&mut self) {
            set_fallback_decoder(None);
        }
    }

    /// What every test that can reach the fallback decoder starts with — one that sets it, and one that decodes
    /// (through the loader's workers, [`decode_image_async`] or [`decode`]: what our decoders can't read goes to it):
    /// such tests one at a time, `decoder` the one they meet (none: what our decoders can't read doesn't load).
    fn fallback(decoder: Option<FallbackDecoder>) -> Fallback {
        let one = FALLBACK_TESTS.lock().unwrap_or_else(|e| e.into_inner());
        set_fallback_decoder(decoder);
        Fallback { _one: one }
    }

    /// A format only the platform decodes loads from bytes as from a file (its platform's size, or exactly the size
    /// asked for); what nobody does, from neither.
    #[test]
    fn bytes_are_decoded_as_files_are() {
        const MAGIC: &[u8] = b"a format of the platform's";
        // (a decoder that can't scale)
        let _decoder = fallback(Some(|bytes, size| {
            assert!(!size.exact, "exact sizes are made here");
            let image = ImageBitmap::from_pixels(8, 2, vec![9; 64]).filter(|_| bytes == MAGIC)?;
            Some((image, (8, 2)))
        }));
        let dir = temp_dir("bytes");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a.heic");
        for (bytes, exact, expected) in
            [(MAGIC, false, Some((8, 2))), (MAGIC, true, Some((4, 1))), (b"nothing at all", false, None)]
        {
            fs::write(&path, bytes).unwrap();
            let size = ImageRequestSize { width: 4, exact, ..Default::default() };
            let (sender, images) = std::sync::mpsc::channel();
            let s = sender.clone();
            decode_image_async(bytes.into(), size, Box::new(move |image| s.send(image).unwrap()));
            load_image_async(path.to_str().unwrap(), size, Box::new(move |image| sender.send(image).unwrap()));
            for _ in 0..2 {
                let image = images.recv_timeout(std::time::Duration::from_secs(10)).unwrap();
                assert_eq!(image.map(|i| (i.width(), i.height())), expected);
            }
        }
        let _ = fs::remove_dir_all(&dir);
    }

    /// A HEIF's thumbnail is what the platform decodes where it is big enough, the picture made exactly the size
    /// asked for from it, or by the power of two the platform's decoder takes; the picture itself where it isn't.
    #[test]
    fn a_heifs_thumbnail_is_decoded_where_it_will_do() {
        let bytes = include_bytes!("../../kompoz-graphics/tests/data/heif/thumb.heic");
        // (a decoder that decodes the primary item at a power of two, as BitmapFactory does: 800 x 600, or the
        // thumbnail's 200 x 150 where the file names it)
        let _decoder = fallback(Some(|bytes, size| {
            let thumbnail = bytes.windows(4).any(|w| w == b"kzth");
            let (w, h) = if thumbnail { (200, 150) } else { (800, 600) };
            let sample = kompoz_graphics::image_sample_size(w, h, size.decode_size());
            let (sw, sh) = ((w + sample - 1) / sample, (h + sample - 1) / sample);
            Some((ImageBitmap::from_pixels(sw, sh, vec![7; (sw * sh * 4) as usize])?, (w, h)))
        }));
        let decoded = |width: i32, exact: bool| {
            let size = ImageRequestSize { width, height: width, exact, ..Default::default() };
            decode(bytes, size).map(|i| (i.width(), i.height()))
        };
        assert_eq!(decoded(100, false), Some((100, 75)), "the thumbnail halved");
        assert_eq!(decoded(120, false), Some((200, 150)), "the thumbnail");
        assert_eq!(decoded(120, true), Some((120, 90)), "from the thumbnail");
        assert_eq!(decoded(300, false), Some((400, 300)), "the picture halved");
        assert_eq!(decoded(300, true), Some((300, 225)));
        assert_eq!(decoded(0, false), Some((800, 600)));
    }

    /// A HEIF whose boxes can't be read has the size the platform's decoder gives (asked for its smallest picture),
    /// as stored; once there is no decoder, none.
    #[test]
    fn a_heif_that_cant_be_read_is_sized_by_the_platforms_decoder() {
        let _none = fallback(None);
        let mut bytes = include_bytes!("../../kompoz-graphics/tests/data/heif/plain.heic").to_vec();
        let at = bytes.windows(4).position(|w| w == b"ispe").unwrap();
        bytes[at..at + 4].copy_from_slice(b"none");
        let size = |b: &[u8]| kompoz_graphics::image_size_of_bytes(b).map(|s| (s.width, s.height));
        assert_eq!(size(&bytes), None);
        set_fallback_decoder(Some(|_, size| {
            assert_eq!((size.width, size.height, size.exact), (1, 1, false), "the smallest");
            Some((ImageBitmap::from_pixels(1, 1, vec![0; 4])?, (4032, 3024)))
        }));
        assert_eq!(size(&bytes), Some((4032, 3024)));
        assert_eq!(size(include_bytes!("../../kompoz-graphics/tests/data/heif/plain.heic")), Some((800, 600)));
        set_fallback_decoder(None);
        assert_eq!(size(&bytes), None);
    }

    /// A file's stamp is another once it is changed (its time or its size), the same as a path and a `file://` URI; none
    /// for no file, or a URL.
    #[test]
    fn a_changed_files_stamp_is_another() {
        // (its file, no picture, goes to the fallback decoder as it loads)
        let _none = fallback(None);
        let dir = temp_dir("stamp");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a.png");
        let model = path.to_str().unwrap();
        assert_eq!(model_stamp(model), None);
        fs::write(&path, b"one").unwrap();
        let first = model_stamp(model);
        assert!(first.is_some() && model_stamp(model) == first);
        if cfg!(unix) {
            assert_eq!(model_stamp(&format!("file://{model}")), first);
        }
        fs::write(&path, b"three").unwrap();
        let second = model_stamp(model);
        assert!(second.is_some() && second != first);
        let file = fs::File::options().write(true).open(&path).unwrap();
        file.set_modified(std::time::UNIX_EPOCH - std::time::Duration::from_secs(5)).unwrap();
        assert!(model_stamp(model).is_some_and(|s| Some(&s) != second.as_ref()));
        assert_eq!(model_stamp("https://example.org/a.png"), None);
        let (sender, stamps) = std::sync::mpsc::channel();
        load_image_stamped_async(model, ImageRequestSize::default(), Box::new(move |_, s| sender.send(s).unwrap()));
        assert_eq!(stamps.recv_timeout(std::time::Duration::from_secs(10)).unwrap(), model_stamp(model));
        let _ = fs::remove_dir_all(&dir);
    }

    /// A decoder that panics (the platform's, here) fails the load and the decode it was asked for alone: each gets
    /// its failure (a load its file's stamp too), and the workers — the loader's, the background's — go on with the
    /// next, more failures than there are workers and all; a callback that panics doesn't stop them either.
    #[test]
    fn a_decoder_that_panics_fails_its_load_alone() {
        const GOOD: &[u8] = b"a picture of the platform's";
        const BAD: &[u8] = b"a picture its decoder panics at";
        let _decoder = fallback(Some(|bytes, _| {
            assert!(bytes == GOOD, "a decoder's panic (expected in this test)");
            Some((ImageBitmap::from_pixels(2, 1, vec![1; 8])?, (2, 1)))
        }));
        let dir = temp_dir("panic");
        fs::create_dir_all(&dir).unwrap();
        let (bad, good) = (dir.join("bad.heic"), dir.join("good.heic"));
        fs::write(&bad, BAD).unwrap();
        fs::write(&good, GOOD).unwrap();
        let (bad, good) = (bad.to_str().unwrap(), good.to_str().unwrap());
        let size = ImageRequestSize::default();
        let wait = std::time::Duration::from_secs(10);
        for _ in 0..6 {
            let (sender, failed) = std::sync::mpsc::channel();
            let s = sender.clone();
            load_image_stamped_async(bad, size, Box::new(move |i, stamp| s.send((i.is_none(), stamp)).unwrap()));
            assert_eq!(failed.recv_timeout(wait).unwrap(), (true, model_stamp(bad)));
            decode_image_async(BAD.into(), size, Box::new(move |i| sender.send((i.is_none(), None)).unwrap()));
            assert_eq!(failed.recv_timeout(wait).unwrap(), (true, None));
        }
        let (sender, images) = std::sync::mpsc::channel();
        for _ in 0..6 {
            let (s, t) = (sender.clone(), sender.clone());
            load_image_async(good, size, Box::new(move |i| s.send(i.map(|i| (i.width(), i.height()))).unwrap()));
            decode_image_async(
                GOOD.into(),
                size,
                Box::new(move |i| t.send(i.map(|i| (i.width(), i.height()))).unwrap()),
            );
        }
        for _ in 0..12 {
            assert_eq!(images.recv_timeout(wait).unwrap(), Some((2, 1)));
        }
        for _ in 0..6 {
            load_image_async(good, size, Box::new(|_| panic!("a callback's panic (expected in this test)")));
        }
        load_image_async(good, size, Box::new(move |i| sender.send(i.map(|i| (i.width(), i.height()))).unwrap()));
        assert_eq!(images.recv_timeout(wait).unwrap(), Some((2, 1)));
        let _ = fs::remove_dir_all(&dir);
    }

    /// (What failed on CI: a load of a file no decoder of ours reads, while another test's fallback decoder, one that
    /// panics at what it isn't asked for, was the process's — its worker gone, its callback dropped.) The load gets its
    /// failure and its stamp all the same.
    #[test]
    fn a_stamped_load_whose_decoder_panics_gets_its_failure_and_stamp() {
        let _decoder = fallback(Some(|_, size| {
            assert_eq!((size.width, size.height, size.exact), (1, 1, false), "the smallest (expected in this test)");
            None
        }));
        let dir = temp_dir("stamp-panic");
        fs::create_dir_all(&dir).unwrap();
        let path = dir.join("a.png");
        fs::write(&path, b"three").unwrap();
        let model = path.to_str().unwrap();
        let (sender, loaded) = std::sync::mpsc::channel();
        load_image_stamped_async(
            model,
            ImageRequestSize::default(),
            Box::new(move |i, s| sender.send((i, s)).unwrap()),
        );
        let (image, stamp) = loaded.recv_timeout(std::time::Duration::from_secs(10)).unwrap();
        assert!(image.is_none());
        assert_eq!(stamp, model_stamp(model));
        assert!(stamp.is_some());
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_disk_cache_keeps_the_most_recently_used() {
        let dir = temp_dir("lru");
        let k = |i: usize| format!("https://example.org/{i}.png");
        let entry = (header(&k(0)).len() + 100) as u64;
        let cache = DiskCache::new(dir.clone(), entry * 3);
        for i in 0..3 {
            cache.put(&k(i), &[i as u8; 100]);
        }
        assert_eq!(cache.size(), entry * 3);
        assert_eq!(cache.get(&k(0)), Some(vec![0; 100])); // (now the most recently used)
        cache.put(&k(3), &[3; 100]); // 1 goes
        assert_eq!(cache.get(&k(1)), None);
        assert!(cache.get(&k(0)).is_some() && cache.get(&k(2)).is_some() && cache.get(&k(3)).is_some());
        // Too big for it: not kept. Removed: gone.
        cache.put("big", &vec![0; entry as usize * 4]);
        assert_eq!(cache.get("big"), None);
        cache.remove(&k(0));
        assert_eq!(cache.get(&k(0)), None);
        // The next run finds them, the order kept; a write left unfinished goes.
        fs::write(dir.join(format!("{}.12345.tmp", file_name("x"))), b"half").unwrap();
        let again = DiskCache::new(dir.clone(), entry * 3);
        assert_eq!(again.size(), entry * 2);
        assert_eq!(again.get(&k(3)), Some(vec![3; 100]));
        assert!(fs::read_dir(&dir).unwrap().flatten().all(|e| !e.file_name().to_string_lossy().ends_with(".tmp")));
        again.clear();
        assert_eq!(again.size(), 0);
        let _ = fs::remove_dir_all(&dir);
    }

    /// The disk cache keeps the recently used within its size: the least recently used go past the
    /// size; what never fits isn't kept; a replaced entry; the next run finds them, an unfinished write goes, files
    /// not the cache's stay; removed, cleared; a cache of no size keeps nothing.
    #[test]
    fn disk_cache_keeps_the_recently_used_within_its_size() {
        let dir = temp_dir("cpp");
        let bytes = |v: u8| vec![v; 300];
        {
            let cache = DiskCache::new(dir.clone(), 1000); // each entry is 300 bytes and its key: three fit
            assert_eq!(cache.get("https://x/a"), None);
            cache.put("https://x/a", &bytes(1));
            cache.put("https://x/b", &bytes(2));
            cache.put("https://x/c", &bytes(3));
            assert_eq!(cache.get("https://x/a"), Some(bytes(1))); // used: b is now the oldest
            cache.put("https://x/d", &bytes(4));
            assert_eq!(cache.get("https://x/b"), None);
            assert_eq!(cache.get("https://x/c"), Some(bytes(3)));
            assert_eq!(cache.get("https://x/d"), Some(bytes(4)));
            assert!(cache.size() <= 1000 && cache.size() > 900, "{}", cache.size());
            cache.put("https://x/huge", &[5; 2000]); // would never fit: not kept, nothing goes for it
            assert_eq!(cache.get("https://x/huge"), None);
            assert_eq!(cache.get("https://x/a"), Some(bytes(1)));
            cache.put("https://x/a", &bytes(9)); // replaced
            assert_eq!(cache.get("https://x/a"), Some(bytes(9)));
        }
        fs::write(dir.join("0123456789abcdef.12.tmp"), b"a write that never finished").unwrap();
        fs::write(dir.join("notes.txt"), b"not the cache's").unwrap();
        {
            let again = DiskCache::new(dir.clone(), 1000); // the next run finds them
            assert_eq!(again.get("https://x/a"), Some(bytes(9)));
            assert_eq!(again.get("https://x/d"), Some(bytes(4)));
            assert!(!dir.join("0123456789abcdef.12.tmp").exists() && dir.join("notes.txt").exists());
            again.remove("https://x/a");
            assert_eq!(again.get("https://x/a"), None);
            assert_eq!(again.get("https://x/c"), Some(bytes(3)));
            again.clear();
            assert_eq!(again.size(), 0);
            assert_eq!(again.get("https://x/c"), None);
            assert!(dir.join("notes.txt").exists());
        }
        {
            let none = DiskCache::new(dir.clone(), 0); // keeps nothing
            none.put("https://x/a", &bytes(1));
            assert_eq!(none.get("https://x/a"), None);
        }
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn keys_sharing_a_file_name_are_told_apart() {
        let dir = temp_dir("keys");
        let cache = DiskCache::new(dir.clone(), 1 << 20);
        cache.put("a", b"first");
        // Another key whose file is the same one (written by hand: FNV-1a collisions are rare).
        let path = dir.join(file_name("a"));
        let mut other = header("b");
        other.extend_from_slice(b"second");
        fs::write(&path, other).unwrap();
        assert_eq!(cache.get("a"), None);
        let _ = fs::remove_dir_all(&dir);
    }
}

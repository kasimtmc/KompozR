//! KompozR's PDF pages, a KompozR library (stage 20): a PDF document's pages rendered to bitmaps, with the API of
//! Android's `android.graphics.pdf.PdfRenderer` — open a document, its page count, a page's size, a page rendered at a
//! given size — and composables showing a page:
//!
//! ```text
//! val document = rememberPdfDocument("/sdcard/Download/manual.pdf")
//! LazyColumn {
//!     items(document.pageCount()) { index ->
//!         PdfPageImage(document, index, modifier = Modifier.fillMaxWidth())
//!     }
//! }
//! // or a page's bitmap, to draw as one likes:
//! val page by rememberPdfPage(document, pageIndex = 0, width = 800)
//! page?.let { Image(BitmapPainter(it), contentDescription = null) }
//! ```
//!
//! [`PdfRenderer`] opens a document (a path, or on Android a `content://` URI too), [`PdfRenderer::open_page`] a page
//! ([`PdfPage`]: its size in points, 1/72 inch), [`PdfPage::render`] draws it into an [`ImageBitmap`] of the size asked
//! for (white behind it, as Android's documentation says to fill one). Rendering blocks: off the UI thread
//! (`withContext(Dispatchers.IO)`), as [`remember_pdf_page`] and [`PdfPageImage`] do. A renderer is used by one thread
//! at a time (its calls wait for each other), as Android's is.
//!
//! **The engines** ([`PdfBackend`], the process's: [`pdf_backend`]): Android's own `PdfRenderer` (`android`, its
//! Kotlin half in this crate's `android/` Gradle module, :kompoz-pdf; a password needs Android 15); on the desktops a
//! PDF engine loaded at run time, never linked — PDFium (`libpdfium.so`, `pdfium.dll`, `libpdfium.dylib`: Chrome's
//! engine), else Poppler's GLib API (`libpoppler-glib.so.8` with cairo, GLib and GObject: what GNOME's and most
//! Linux desktops' viewers use) — whichever the system (or the app's package) has, said by [`current_pdf_engine`];
//! where there is none, opening says so ([`PdfError::Unsupported`], [`pdf_unavailable_reason`]).
//! `KOMPOZ_PDF_ENGINE=pdfium|poppler|none` picks one, `KOMPOZ_PDFIUM_LIBRARY` names PDFium's file. The web has none
//! (pdf.js would be the browser's, and it isn't there offline): a document can't be opened there. An app's own
//! engine (MuPDF, a test's) is a [`PdfBackend`] given to [`set_pdf_backend`].
//!
//! (stage 20) A KompozR library: the umbrella `kompoz` links it (`kompoz::pdf`, its names in the prelude); an app on
//! the crates directly names it once: `kompoz_platform::link_libraries!(kompoz_pdf);`.

#![deny(unsafe_op_in_unsafe_fn, clippy::undocumented_unsafe_blocks)]
#![allow(non_snake_case)]

#[cfg(any(target_os = "android", test))]
#[cfg_attr(not(target_os = "android"), allow(dead_code))]
mod android;
mod compose;
#[cfg(not(any(target_os = "android", target_family = "wasm")))]
mod pdfium;
#[cfg(not(any(target_os = "android", target_family = "wasm")))]
mod poppler;

pub use compose::{PdfDocumentState, PdfPageImage, remember_pdf_document, remember_pdf_page};

use kompoz_graphics::ImageBitmap;
use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, RwLock};

#[cfg(target_os = "android")]
fn jni_load(load: &kompoz_platform_sys::library::JniLoad) {
    android::load(&load.env());
}

#[cfg(target_os = "android")]
kompoz_platform_sys::library!(kompoz_platform_sys::library::Library::new("kompoz-pdf").on_jni_load(jni_load));
#[cfg(not(target_os = "android"))]
kompoz_platform_sys::library!(kompoz_platform_sys::library::Library::new("kompoz-pdf"));

// (Kotlin's toString() of its enums: `cargo xtask kotlin-index`'s)
mod kotlin_names;

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// Why a document or a page couldn't be opened or rendered.
///
/// Kotlin: `PdfError`
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum PdfError {
    /// No engine renders PDFs here (none installed, or the web): why.
    Unsupported(String),
    /// The file couldn't be read (not there, no permission): why.
    Io(String),
    /// It isn't a PDF, or it is damaged: what the engine said.
    NotPdf(String),
    /// It is encrypted and the password is missing or wrong.
    PasswordRequired,
    /// No page of that index.
    PageOutOfRange { index: i32, count: i32 },
    /// The page couldn't be rendered (a size a bitmap can't be, the engine failed): why.
    RenderFailed(String),
}

impl fmt::Display for PdfError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            PdfError::Unsupported(why) => write!(f, "PDF rendering isn't available: {why}"),
            PdfError::Io(why) => write!(f, "the document couldn't be read: {why}"),
            PdfError::NotPdf(why) => write!(f, "not a PDF document, or a damaged one: {why}"),
            PdfError::PasswordRequired => write!(f, "the document is encrypted: its password is missing or wrong"),
            PdfError::PageOutOfRange { index, count } => write!(f, "no page {index}: the document has {count}"),
            PdfError::RenderFailed(why) => write!(f, "the page couldn't be rendered: {why}"),
        }
    }
}

impl std::error::Error for PdfError {}

/// What a page is rendered for (Android's `RENDER_MODE_FOR_DISPLAY`, `RENDER_MODE_FOR_PRINT`): the screen (its
/// annotations drawn, text anti-aliased for it) or a printer.
///
/// Kotlin: `PdfRenderMode`
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum PdfRenderMode {
    #[default]
    ForDisplay,
    ForPrint,
}

/// The engine that renders: Android's `PdfRenderer`, PDFium, Poppler, or an app's own.
///
/// Kotlin: `PdfEngine`
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PdfEngine {
    Android,
    Pdfium,
    Poppler,
    /// An app's own ([`set_pdf_backend`]).
    Other,
}

/// A PDF engine: what opens documents (the platform's, loaded as it is first asked for; an app's own).
pub trait PdfBackend: Send + Sync {
    /// Which engine it is.
    fn engine(&self) -> PdfEngine;
    /// Opens the document at `source` (a path; on Android a `content://` URI too), with its password if it has one.
    fn open(&self, source: &str, password: Option<&str>) -> Result<Box<dyn PdfBackendDocument>, PdfError>;
}

/// A document a [`PdfBackend`] opened: used by one thread at a time (the renderer locks it), closed when dropped.
pub trait PdfBackendDocument: Send {
    /// How many pages it has.
    fn page_count(&self) -> i32;
    /// Page `index`'s size in points (1/72 inch), as it is shown (its rotation applied).
    fn page_size(&self, index: i32) -> Result<(f32, f32), PdfError>;
    /// Page `index` drawn to `width` x `height` pixels, white behind it: straight RGBA, 8 bits a channel, the top row
    /// first.
    fn render(&self, index: i32, width: i32, height: i32, mode: PdfRenderMode) -> Result<Vec<u8>, PdfError>;
}

static BACKEND: RwLock<Option<Arc<dyn PdfBackend>>> = RwLock::new(None);
static PLATFORM: OnceLock<Result<Arc<dyn PdfBackend>, String>> = OnceLock::new();

/// Sets the process's engine (an app's own, a test's); none: the platform's again.
pub fn set_pdf_backend(backend: Option<Arc<dyn PdfBackend>>) {
    *BACKEND.write().unwrap_or_else(|e| e.into_inner()) = backend;
}

/// The process's engine: the one set, else the platform's (loaded the first time it is asked for); why there is none.
pub fn pdf_backend() -> Result<Arc<dyn PdfBackend>, String> {
    if let Some(b) = BACKEND.read().unwrap_or_else(|e| e.into_inner()).clone() {
        return Ok(b);
    }
    PLATFORM.get_or_init(platform_backend).clone()
}

/// The platform's engine.
fn platform_backend() -> Result<Arc<dyn PdfBackend>, String> {
    #[cfg(target_os = "android")]
    {
        android::backend()
    }
    #[cfg(target_family = "wasm")]
    {
        Err("the web has no PDF engine (pdf.js would be the browser's, and it isn't there offline)".into())
    }
    #[cfg(not(any(target_os = "android", target_family = "wasm")))]
    {
        let choice = std::env::var("KOMPOZ_PDF_ENGINE").unwrap_or_default().to_ascii_lowercase();
        let mut why = Vec::new();
        if choice == "none" {
            return Err("KOMPOZ_PDF_ENGINE is none".into());
        }
        if choice.is_empty() || choice == "pdfium" {
            match pdfium::backend() {
                Ok(b) => return Ok(b),
                Err(e) => why.push(e),
            }
        }
        if choice.is_empty() || choice == "poppler" {
            match poppler::backend() {
                Ok(b) => return Ok(b),
                Err(e) => why.push(e),
            }
        }
        if why.is_empty() {
            why.push(format!("KOMPOZ_PDF_ENGINE names no engine: {choice}"));
        }
        Err(format!("no PDF engine is installed (PDFium, or Poppler's GLib API): {}", why.join("; ")))
    }
}

/// The engine documents are opened with here, if there is one.
pub fn current_pdf_engine() -> Option<PdfEngine> {
    pdf_backend().ok().map(|b| b.engine())
}

/// Whether PDF documents can be opened here.
pub fn is_pdf_rendering_available() -> bool {
    pdf_backend().is_ok()
}

/// Why PDF documents can't be opened here (none: they can).
pub fn pdf_unavailable_reason() -> Option<String> {
    pdf_backend().err()
}

struct Shared {
    document: Mutex<Box<dyn PdfBackendDocument>>,
    page_count: i32,
    engine: PdfEngine,
}

/// A PDF document's pages rendered (Android's `PdfRenderer`): opened from a path (on Android a `content://` URI
/// too), its pages counted, opened ([`open_page`](PdfRenderer::open_page)) and rendered. Closed when the last of it
/// (its clones, its pages) is dropped. Its calls from several threads wait for each other.
///
/// Kotlin: `PdfRenderer`
#[derive(Clone)]
pub struct PdfRenderer {
    shared: Arc<Shared>,
}

impl PartialEq for PdfRenderer {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.shared, &other.shared)
    }
}

impl fmt::Debug for PdfRenderer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PdfRenderer")
            .field("page_count", &self.shared.page_count)
            .field("engine", &self.shared.engine)
            .finish()
    }
}

impl PdfRenderer {
    /// Opens the document at `source` (a path; on Android a `content://` URI too). Blocking: off the UI thread.
    pub fn open(source: &str) -> Result<PdfRenderer, PdfError> {
        PdfRenderer::open_with_password(source, None)
    }

    /// Opens an encrypted document with its password (Android: from Android 15, as its `PdfRenderer`'s
    /// `LoadParams`).
    pub fn open_with_password(source: &str, password: Option<&str>) -> Result<PdfRenderer, PdfError> {
        let backend = pdf_backend().map_err(PdfError::Unsupported)?;
        let document = backend.open(source, password)?;
        let page_count = document.page_count().max(0);
        Ok(PdfRenderer {
            shared: Arc::new(Shared { document: Mutex::new(document), page_count, engine: backend.engine() }),
        })
    }

    /// How many pages it has (Android's `getPageCount()`).
    pub fn page_count(&self) -> i32 {
        self.shared.page_count
    }

    /// The engine that opened it.
    pub fn engine(&self) -> PdfEngine {
        self.shared.engine
    }

    /// Page `index` (from 0; Android's `openPage`): its size read.
    pub fn open_page(&self, index: i32) -> Result<PdfPage, PdfError> {
        let count = self.shared.page_count;
        if index < 0 || index >= count {
            return Err(PdfError::PageOutOfRange { index, count });
        }
        let (width, height) = lock(&self.shared.document).page_size(index)?;
        Ok(PdfPage { renderer: self.clone(), index, width, height })
    }

    /// Every page's size in points, in their order.
    pub fn page_sizes(&self) -> Result<Vec<(f32, f32)>, PdfError> {
        let document = lock(&self.shared.document);
        (0..self.shared.page_count).map(|i| document.page_size(i)).collect()
    }

    /// Closes it (Android's `close()`): its document is closed once its clones and pages are dropped too.
    pub fn close(self) {}
}

/// A page of a document (Android's `PdfRenderer.Page`): its index and size, rendered to a bitmap.
///
/// Kotlin: `PdfPage`
#[derive(Clone, PartialEq, Debug)]
pub struct PdfPage {
    renderer: PdfRenderer,
    index: i32,
    width: f32,
    height: f32,
}

impl PdfPage {
    /// Its index (Android's `getIndex()`).
    pub fn index(&self) -> i32 {
        self.index
    }

    /// Its width in points, 1/72 inch (Android's `getWidth()`).
    pub fn width(&self) -> f32 {
        self.width
    }

    /// Its height in points.
    pub fn height(&self) -> f32 {
        self.height
    }

    /// It drawn into a bitmap of `width` x `height` pixels (stretched to it: keep its aspect ratio for it unstretched),
    /// white behind it (Android's `render(bitmap, null, null, mode)` into a bitmap filled white). Blocking: off the UI
    /// thread.
    pub fn render(&self, width: i32, height: i32, mode: PdfRenderMode) -> Result<ImageBitmap, PdfError> {
        if !ImageBitmap::size_ok(width, height) {
            return Err(PdfError::RenderFailed(format!("a bitmap can't be {width}x{height}")));
        }
        let rgba = lock(&self.renderer.shared.document).render(self.index, width, height, mode)?;
        ImageBitmap::from_pixels(width, height, rgba)
            .ok_or_else(|| PdfError::RenderFailed("the engine gave too few pixels".into()))
    }

    /// It drawn at `scale` pixels a point (2: 144 dots an inch), its aspect ratio kept.
    pub fn render_scaled(&self, scale: f32, mode: PdfRenderMode) -> Result<ImageBitmap, PdfError> {
        let (w, h) = self.size_at_width((self.width * scale).round() as i32);
        self.render(w, h, mode)
    }

    /// Its size in pixels at `width` pixels wide, its aspect ratio kept.
    pub fn size_at_width(&self, width: i32) -> (i32, i32) {
        let width = width.max(1);
        let height = if self.width > 0.0 { (width as f32 * self.height / self.width).round() as i32 } else { width };
        (width, height.max(1))
    }
}

/// Straight RGBA from BGRA (or BGRx: alpha opaque where `opaque`) rows of `stride` bytes.
#[cfg_attr(any(target_os = "android", target_family = "wasm"), allow(dead_code))]
pub(crate) fn rgba_from_bgra(src: &[u8], width: usize, height: usize, stride: usize, opaque: bool) -> Vec<u8> {
    let mut out = Vec::with_capacity(width * height * 4);
    for y in 0..height {
        let row = &src[y * stride..y * stride + width * 4];
        for px in row.as_chunks::<4>().0 {
            out.extend_from_slice(&[px[2], px[1], px[0], if opaque { 255 } else { px[3] }]);
        }
    }
    out
}

#[cfg(test)]
mod tests;

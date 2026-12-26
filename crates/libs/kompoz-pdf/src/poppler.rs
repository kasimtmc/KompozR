//! Poppler's GLib API (poppler-document.h, poppler-page.h) drawing into cairo's image surfaces, loaded at run time —
//! `libpoppler-glib.so.8` with `libcairo.so.2`, `libgobject-2.0.so.0` and `libglib-2.0.so.0` (Linux, the BSDs; on
//! macOS Homebrew's `.dylib`s, on Windows MSYS2's `.dll`s) —, never linked. A document is used by one thread at a time
//! (the renderer locks it), which is all poppler-glib asks.
//!
//! An FFI module: every `unsafe` block says why it holds.

#![allow(unsafe_code, non_camel_case_types)]

use crate::{PdfBackend, PdfBackendDocument, PdfEngine, PdfError, PdfRenderMode, rgba_from_bgra};
use kompoz_platform_sys::dl;
use std::ffi::{CStr, CString, c_char, c_double, c_int, c_uint, c_void};
use std::sync::{Arc, OnceLock};

type PopplerDocument = c_void;
type PopplerPage = c_void;
type cairo_surface_t = c_void;
type cairo_t = c_void;

#[repr(C)]
struct GError {
    domain: c_uint,
    code: c_int,
    message: *mut c_char,
}

// PopplerError's codes.
const POPPLER_ERROR_ENCRYPTED: c_int = 1;
const POPPLER_ERROR_OPEN_FILE: c_int = 2;

const CAIRO_FORMAT_RGB24: c_int = 1;

struct Api {
    document_new_from_file:
        unsafe extern "C" fn(*const c_char, *const c_char, *mut *mut GError) -> *mut PopplerDocument,
    document_get_n_pages: unsafe extern "C" fn(*mut PopplerDocument) -> c_int,
    document_get_page: unsafe extern "C" fn(*mut PopplerDocument, c_int) -> *mut PopplerPage,
    page_get_size: unsafe extern "C" fn(*mut PopplerPage, *mut c_double, *mut c_double),
    page_render: unsafe extern "C" fn(*mut PopplerPage, *mut cairo_t),
    page_render_for_printing: unsafe extern "C" fn(*mut PopplerPage, *mut cairo_t),
    error_quark: unsafe extern "C" fn() -> c_uint,
    image_surface_create: unsafe extern "C" fn(c_int, c_int, c_int) -> *mut cairo_surface_t,
    image_surface_get_data: unsafe extern "C" fn(*mut cairo_surface_t) -> *mut u8,
    image_surface_get_stride: unsafe extern "C" fn(*mut cairo_surface_t) -> c_int,
    surface_status: unsafe extern "C" fn(*mut cairo_surface_t) -> c_int,
    surface_flush: unsafe extern "C" fn(*mut cairo_surface_t),
    surface_destroy: unsafe extern "C" fn(*mut cairo_surface_t),
    create: unsafe extern "C" fn(*mut cairo_surface_t) -> *mut cairo_t,
    destroy: unsafe extern "C" fn(*mut cairo_t),
    set_source_rgb: unsafe extern "C" fn(*mut cairo_t, c_double, c_double, c_double),
    paint: unsafe extern "C" fn(*mut cairo_t),
    scale: unsafe extern "C" fn(*mut cairo_t, c_double, c_double),
    object_unref: unsafe extern "C" fn(*mut c_void),
    error_free: unsafe extern "C" fn(*mut GError),
    _libraries: [dl::Library; 4],
}

static API: OnceLock<Result<Arc<Api>, String>> = OnceLock::new();

/// A library's file on this platform: Linux's (and the BSDs'), macOS's, Windows'.
fn file(linux: &'static str, macos: &'static str, windows: &'static str) -> &'static str {
    if cfg!(windows) {
        windows
    } else if cfg!(target_os = "macos") {
        macos
    } else {
        linux
    }
}

fn load() -> Result<Arc<Api>, String> {
    let open = |n: &str| dl::Library::open_kept(&[n]).map_err(|e| format!("Poppler: {e}"));
    let glib = open(file("libglib-2.0.so.0", "libglib-2.0.0.dylib", "libglib-2.0-0.dll"))?;
    let gobject = open(file("libgobject-2.0.so.0", "libgobject-2.0.0.dylib", "libgobject-2.0-0.dll"))?;
    let cairo = open(file("libcairo.so.2", "libcairo.2.dylib", "libcairo-2.dll"))?;
    let poppler = open(file("libpoppler-glib.so.8", "libpoppler-glib.8.dylib", "libpoppler-glib-8.dll"))?;
    macro_rules! sym {
        ($lib:ident, $name:literal) => {{
            let p = $lib.symbol($name).ok_or_else(|| format!("Poppler: no {}", $name.to_string_lossy()))?;
            // SAFETY: the symbol is the library's function of that name, whose C signature the field's type is
            // (poppler-glib's, cairo's, GObject's, GLib's headers); the libraries are kept while the table lives.
            unsafe { std::mem::transmute_copy(&p) }
        }};
    }
    Ok(Arc::new(Api {
        document_new_from_file: sym!(poppler, c"poppler_document_new_from_file"),
        document_get_n_pages: sym!(poppler, c"poppler_document_get_n_pages"),
        document_get_page: sym!(poppler, c"poppler_document_get_page"),
        page_get_size: sym!(poppler, c"poppler_page_get_size"),
        page_render: sym!(poppler, c"poppler_page_render"),
        page_render_for_printing: sym!(poppler, c"poppler_page_render_for_printing"),
        error_quark: sym!(poppler, c"poppler_error_quark"),
        image_surface_create: sym!(cairo, c"cairo_image_surface_create"),
        image_surface_get_data: sym!(cairo, c"cairo_image_surface_get_data"),
        image_surface_get_stride: sym!(cairo, c"cairo_image_surface_get_stride"),
        surface_status: sym!(cairo, c"cairo_surface_status"),
        surface_flush: sym!(cairo, c"cairo_surface_flush"),
        surface_destroy: sym!(cairo, c"cairo_surface_destroy"),
        create: sym!(cairo, c"cairo_create"),
        destroy: sym!(cairo, c"cairo_destroy"),
        set_source_rgb: sym!(cairo, c"cairo_set_source_rgb"),
        paint: sym!(cairo, c"cairo_paint"),
        scale: sym!(cairo, c"cairo_scale"),
        object_unref: sym!(gobject, c"g_object_unref"),
        error_free: sym!(glib, c"g_error_free"),
        _libraries: [glib, gobject, cairo, poppler],
    }))
}

/// Poppler as the engine, if it loads.
pub(crate) fn backend() -> Result<Arc<dyn PdfBackend>, String> {
    let api = API.get_or_init(load).clone()?;
    Ok(Arc::new(Poppler { api }))
}

/// A `file://` URI of an absolute path, what poppler_document_new_from_file takes: its bytes outside RFC 3986's
/// unreserved ones and `/` percent-encoded (on Windows `file:///C:/…`).
pub(crate) fn file_uri(path: &std::path::Path) -> String {
    let text = path.to_string_lossy().replace('\\', "/");
    let mut uri = String::from(if text.starts_with('/') { "file://" } else { "file:///" });
    for b in text.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~/".contains(&b) || (b == b':' && cfg!(windows)) {
            uri.push(b as char);
        } else {
            uri.push_str(&format!("%{b:02X}"));
        }
    }
    uri
}

struct Poppler {
    api: Arc<Api>,
}

impl PdfBackend for Poppler {
    fn engine(&self) -> PdfEngine {
        PdfEngine::Poppler
    }

    fn open(&self, source: &str, password: Option<&str>) -> Result<Box<dyn PdfBackendDocument>, PdfError> {
        let path = std::fs::canonicalize(source).map_err(|e| PdfError::Io(e.to_string()))?;
        if path.is_dir() {
            return Err(PdfError::Io("a folder".into()));
        }
        let uri = CString::new(file_uri(&path)).map_err(|_| PdfError::Io("a path with a NUL".into()))?;
        let password = password.map(CString::new).transpose().map_err(|_| PdfError::PasswordRequired)?;
        let api = &self.api;
        let mut error: *mut GError = std::ptr::null_mut();
        // SAFETY: valid C strings (the password's may be null: none), a GError pointer to set; the document is ours
        // (one reference), unreferenced when dropped.
        let document = unsafe {
            (api.document_new_from_file)(
                uri.as_ptr(),
                password.as_ref().map_or(std::ptr::null(), |p| p.as_ptr()),
                &mut error,
            )
        };
        if document.is_null() {
            if error.is_null() {
                return Err(PdfError::NotPdf("Poppler couldn't open it".into()));
            }
            // SAFETY: Poppler set a GError, valid until freed (once, here); its message a C string or null.
            let (domain, code, message) = unsafe {
                let e = &*error;
                let message = if e.message.is_null() {
                    String::new()
                } else {
                    CStr::from_ptr(e.message).to_string_lossy().into_owned()
                };
                let r = (e.domain, e.code, message);
                (api.error_free)(error);
                r
            };
            // SAFETY: a plain function returning Poppler's error domain.
            let poppler = domain == unsafe { (api.error_quark)() };
            return Err(match code {
                POPPLER_ERROR_ENCRYPTED if poppler => PdfError::PasswordRequired,
                POPPLER_ERROR_OPEN_FILE if poppler => PdfError::Io(message),
                _ => PdfError::NotPdf(message),
            });
        }
        // SAFETY: an open document.
        let page_count = unsafe { (api.document_get_n_pages)(document) };
        Ok(Box::new(Document { api: api.clone(), document, page_count }))
    }
}

struct Document {
    api: Arc<Api>,
    document: *mut PopplerDocument,
    page_count: i32,
}

// SAFETY: the document is used from one thread at a time (the renderer locks it); poppler-glib's objects aren't tied
// to the thread that made them.
unsafe impl Send for Document {}

impl Drop for Document {
    fn drop(&mut self) {
        // SAFETY: our one reference, dropped once.
        unsafe { (self.api.object_unref)(self.document) };
    }
}

impl Document {
    /// Page `index`, its reference ours while `f` runs.
    fn with_page<R>(&self, index: i32, f: impl FnOnce(*mut PopplerPage) -> R) -> Result<R, PdfError> {
        // SAFETY: an open document, an index in range (the renderer checks it); the page a new reference.
        let page = unsafe { (self.api.document_get_page)(self.document, index) };
        if page.is_null() {
            return Err(PdfError::NotPdf(format!("page {index} couldn't be read")));
        }
        let r = f(page);
        // SAFETY: the reference got above, dropped once.
        unsafe { (self.api.object_unref)(page) };
        Ok(r)
    }
}

impl PdfBackendDocument for Document {
    fn page_count(&self) -> i32 {
        self.page_count
    }

    fn page_size(&self, index: i32) -> Result<(f32, f32), PdfError> {
        self.with_page(index, |page| {
            let (mut w, mut h) = (0.0, 0.0);
            // SAFETY: a page of ours, two doubles to write.
            unsafe { (self.api.page_get_size)(page, &mut w, &mut h) };
            (w as f32, h as f32)
        })
    }

    fn render(&self, index: i32, width: i32, height: i32, mode: PdfRenderMode) -> Result<Vec<u8>, PdfError> {
        let api = &self.api;
        self.with_page(index, |page| {
            let (mut pw, mut ph) = (0.0, 0.0);
            // SAFETY: a page of ours, two doubles to write; the surface and the context are made, used and destroyed
            // here (each once); the surface's data is `stride` x `height` bytes while it lives, read before it is
            // destroyed and after it is flushed.
            unsafe {
                (api.page_get_size)(page, &mut pw, &mut ph);
                let surface = (api.image_surface_create)(CAIRO_FORMAT_RGB24, width, height);
                if (api.surface_status)(surface) != 0 {
                    (api.surface_destroy)(surface);
                    return Err(PdfError::RenderFailed(format!("cairo couldn't make a {width}x{height} surface")));
                }
                let cr = (api.create)(surface);
                (api.set_source_rgb)(cr, 1.0, 1.0, 1.0);
                (api.paint)(cr);
                if pw > 0.0 && ph > 0.0 {
                    (api.scale)(cr, width as f64 / pw, height as f64 / ph);
                }
                match mode {
                    PdfRenderMode::ForDisplay => (api.page_render)(page, cr),
                    PdfRenderMode::ForPrint => (api.page_render_for_printing)(page, cr),
                }
                (api.destroy)(cr);
                (api.surface_flush)(surface);
                let stride = (api.image_surface_get_stride)(surface) as usize;
                let data = (api.image_surface_get_data)(surface);
                let rgba = if data.is_null() {
                    Err(PdfError::RenderFailed("cairo's surface has no pixels".into()))
                } else {
                    let bytes = std::slice::from_raw_parts(data, stride * height as usize);
                    Ok(bgra_of_native(bytes, width as usize, height as usize, stride))
                };
                (api.surface_destroy)(surface);
                rgba
            }
        })?
    }
}

/// RGBA of cairo's RGB24 pixels: native-endian 32-bit words, `0x00RRGGBB` (BGRx in memory on little-endian machines).
fn bgra_of_native(bytes: &[u8], width: usize, height: usize, stride: usize) -> Vec<u8> {
    if cfg!(target_endian = "little") {
        return rgba_from_bgra(bytes, width, height, stride, true);
    }
    let mut out = Vec::with_capacity(width * height * 4);
    for y in 0..height {
        for px in bytes[y * stride..y * stride + width * 4].as_chunks::<4>().0 {
            out.extend_from_slice(&[px[1], px[2], px[3], 255]);
        }
    }
    out
}

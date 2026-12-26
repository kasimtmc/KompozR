//! PDFium's C API (fpdfview.h), loaded at run time — `libpdfium.so` (Linux), `pdfium.dll` (Windows),
//! `libpdfium.dylib` (macOS), the first found of `KOMPOZ_PDFIUM_LIBRARY`, the app's own beside its program, the
//! system's —, never linked. PDFium isn't thread-safe: every call is made under one lock.
//!
//! An FFI module: every `unsafe` block says why it holds.

#![allow(unsafe_code, non_camel_case_types)]

use crate::{PdfBackend, PdfBackendDocument, PdfEngine, PdfError, PdfRenderMode, rgba_from_bgra};
use kompoz_platform_sys::dl;
use std::ffi::{CString, c_char, c_double, c_int, c_ulong, c_void};
use std::sync::{Arc, Mutex, OnceLock};

type FPDF_DOCUMENT = *mut c_void;
type FPDF_PAGE = *mut c_void;
type FPDF_BITMAP = *mut c_void;

// FPDF_GetLastError's codes.
const FPDF_ERR_FILE: c_ulong = 2;
const FPDF_ERR_FORMAT: c_ulong = 3;
const FPDF_ERR_PASSWORD: c_ulong = 4;
const FPDF_ERR_SECURITY: c_ulong = 5;

// FPDF_RenderPageBitmap's flags.
const FPDF_ANNOT: c_int = 0x01;
const FPDF_LCD_TEXT: c_int = 0x02;
const FPDF_PRINTING: c_int = 0x800;

struct Api {
    init_library: unsafe extern "C" fn(),
    load_document: unsafe extern "C" fn(*const c_char, *const c_char) -> FPDF_DOCUMENT,
    get_last_error: unsafe extern "C" fn() -> c_ulong,
    get_page_count: unsafe extern "C" fn(FPDF_DOCUMENT) -> c_int,
    get_page_size_by_index: unsafe extern "C" fn(FPDF_DOCUMENT, c_int, *mut c_double, *mut c_double) -> c_int,
    load_page: unsafe extern "C" fn(FPDF_DOCUMENT, c_int) -> FPDF_PAGE,
    close_page: unsafe extern "C" fn(FPDF_PAGE),
    close_document: unsafe extern "C" fn(FPDF_DOCUMENT),
    bitmap_create: unsafe extern "C" fn(c_int, c_int, c_int) -> FPDF_BITMAP,
    bitmap_fill_rect: unsafe extern "C" fn(FPDF_BITMAP, c_int, c_int, c_int, c_int, c_ulong),
    bitmap_get_buffer: unsafe extern "C" fn(FPDF_BITMAP) -> *mut c_void,
    bitmap_get_stride: unsafe extern "C" fn(FPDF_BITMAP) -> c_int,
    bitmap_destroy: unsafe extern "C" fn(FPDF_BITMAP),
    render_page_bitmap: unsafe extern "C" fn(FPDF_BITMAP, FPDF_PAGE, c_int, c_int, c_int, c_int, c_int, c_int),
    _library: dl::Library,
}

/// PDFium's calls, one at a time.
static LOCK: Mutex<()> = Mutex::new(());
static API: OnceLock<Result<Arc<Api>, String>> = OnceLock::new();

/// The names PDFium's library is looked for by, the first that loads.
fn names() -> Vec<String> {
    let mut names = Vec::new();
    if let Ok(path) = std::env::var("KOMPOZ_PDFIUM_LIBRARY")
        && !path.is_empty()
    {
        names.push(path);
    }
    let file = if cfg!(windows) {
        "pdfium.dll"
    } else if cfg!(target_os = "macos") {
        "libpdfium.dylib"
    } else {
        "libpdfium.so"
    };
    if let Some(dir) = std::env::current_exe().ok().and_then(|p| p.parent().map(|d| d.to_path_buf())) {
        names.push(dir.join(file).to_string_lossy().into_owned());
        names.push(dir.join("pdfium").join(file).to_string_lossy().into_owned());
    }
    names.push(file.to_string());
    names
}

fn load() -> Result<Arc<Api>, String> {
    let names = names();
    let refs: Vec<&str> = names.iter().map(String::as_str).collect();
    let library = dl::Library::open_kept(&refs).map_err(|e| format!("PDFium: {e}"))?;
    macro_rules! sym {
        ($name:literal) => {{
            let p = library.symbol($name).ok_or_else(|| format!("PDFium: no {}", $name.to_string_lossy()))?;
            // SAFETY: the symbol is PDFium's function of that name, whose C signature the field's type is
            // (fpdfview.h); the library is kept while the table lives (it is never closed).
            unsafe { std::mem::transmute_copy(&p) }
        }};
    }
    let api = Api {
        init_library: sym!(c"FPDF_InitLibrary"),
        load_document: sym!(c"FPDF_LoadDocument"),
        get_last_error: sym!(c"FPDF_GetLastError"),
        get_page_count: sym!(c"FPDF_GetPageCount"),
        get_page_size_by_index: sym!(c"FPDF_GetPageSizeByIndex"),
        load_page: sym!(c"FPDF_LoadPage"),
        close_page: sym!(c"FPDF_ClosePage"),
        close_document: sym!(c"FPDF_CloseDocument"),
        bitmap_create: sym!(c"FPDFBitmap_Create"),
        bitmap_fill_rect: sym!(c"FPDFBitmap_FillRect"),
        bitmap_get_buffer: sym!(c"FPDFBitmap_GetBuffer"),
        bitmap_get_stride: sym!(c"FPDFBitmap_GetStride"),
        bitmap_destroy: sym!(c"FPDFBitmap_Destroy"),
        render_page_bitmap: sym!(c"FPDF_RenderPageBitmap"),
        _library: library,
    };
    let _lock = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    // SAFETY: PDFium's initialization, once (the table is made once), before any other call, under its lock.
    unsafe { (api.init_library)() };
    Ok(Arc::new(api))
}

/// PDFium as the engine, if it loads.
pub(crate) fn backend() -> Result<Arc<dyn PdfBackend>, String> {
    let api = API.get_or_init(load).clone()?;
    Ok(Arc::new(Pdfium { api }))
}

struct Pdfium {
    api: Arc<Api>,
}

impl PdfBackend for Pdfium {
    fn engine(&self) -> PdfEngine {
        PdfEngine::Pdfium
    }

    fn open(&self, source: &str, password: Option<&str>) -> Result<Box<dyn PdfBackendDocument>, PdfError> {
        std::fs::metadata(source).map_err(|e| PdfError::Io(e.to_string()))?;
        let path = CString::new(source).map_err(|_| PdfError::Io("a path with a NUL".into()))?;
        let password = password.map(CString::new).transpose().map_err(|_| PdfError::PasswordRequired)?;
        let api = &self.api;
        let _lock = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        // SAFETY: valid C strings (the password's may be null: none), under PDFium's lock.
        let document =
            unsafe { (api.load_document)(path.as_ptr(), password.as_ref().map_or(std::ptr::null(), |p| p.as_ptr())) };
        if document.is_null() {
            // SAFETY: under the lock, right after the call that failed.
            return Err(match unsafe { (api.get_last_error)() } {
                FPDF_ERR_FILE => PdfError::Io("PDFium couldn't open the file".into()),
                FPDF_ERR_PASSWORD => PdfError::PasswordRequired,
                FPDF_ERR_SECURITY => PdfError::NotPdf("an unsupported security handler".into()),
                FPDF_ERR_FORMAT => PdfError::NotPdf("not a PDF, or a damaged one".into()),
                code => PdfError::NotPdf(format!("PDFium's error {code}")),
            });
        }
        // SAFETY: an open document, under the lock.
        let page_count = unsafe { (api.get_page_count)(document) };
        Ok(Box::new(Document { api: api.clone(), document, page_count }))
    }
}

struct Document {
    api: Arc<Api>,
    document: FPDF_DOCUMENT,
    page_count: i32,
}

// SAFETY: the document is used from one thread at a time (the renderer locks it, and every PDFium call is under
// PDFium's lock); PDFium's objects aren't tied to the thread that made them.
unsafe impl Send for Document {}

impl Drop for Document {
    fn drop(&mut self) {
        let _lock = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        // SAFETY: the document opened, closed once, under the lock; no page of it is open (pages are closed after
        // each call).
        unsafe { (self.api.close_document)(self.document) };
    }
}

impl PdfBackendDocument for Document {
    fn page_count(&self) -> i32 {
        self.page_count
    }

    fn page_size(&self, index: i32) -> Result<(f32, f32), PdfError> {
        let (mut w, mut h) = (0.0, 0.0);
        let _lock = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        // SAFETY: an open document, an index in range (the renderer checks it), two doubles to write, under the lock.
        let ok = unsafe { (self.api.get_page_size_by_index)(self.document, index, &mut w, &mut h) };
        if ok == 0 {
            return Err(PdfError::NotPdf(format!("page {index}'s size couldn't be read")));
        }
        Ok((w as f32, h as f32))
    }

    fn render(&self, index: i32, width: i32, height: i32, mode: PdfRenderMode) -> Result<Vec<u8>, PdfError> {
        let api = &self.api;
        let _lock = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        // SAFETY: an open document, an index in range, under the lock.
        let page = unsafe { (api.load_page)(self.document, index) };
        if page.is_null() {
            return Err(PdfError::RenderFailed(format!("page {index} couldn't be loaded")));
        }
        // SAFETY: a size a bitmap can be (the renderer checks it); no alpha: BGRx.
        let bitmap = unsafe { (api.bitmap_create)(width, height, 0) };
        if bitmap.is_null() {
            // SAFETY: the page loaded, closed once.
            unsafe { (api.close_page)(page) };
            return Err(PdfError::RenderFailed(format!("PDFium couldn't make a {width}x{height} bitmap")));
        }
        let flags = match mode {
            PdfRenderMode::ForDisplay => FPDF_ANNOT | FPDF_LCD_TEXT,
            PdfRenderMode::ForPrint => FPDF_ANNOT | FPDF_PRINTING,
        };
        // SAFETY: the bitmap and the page are PDFium's, alive here; the rectangle is the bitmap's; its buffer is
        // `stride` x `height` bytes while the bitmap lives, read before it is destroyed; each closed once.
        let rgba = unsafe {
            (api.bitmap_fill_rect)(bitmap, 0, 0, width, height, 0xFFFF_FFFF);
            (api.render_page_bitmap)(bitmap, page, 0, 0, width, height, 0, flags);
            let stride = (api.bitmap_get_stride)(bitmap) as usize;
            let buffer = (api.bitmap_get_buffer)(bitmap) as *const u8;
            let bytes = std::slice::from_raw_parts(buffer, stride * height as usize);
            let rgba = rgba_from_bgra(bytes, width as usize, height as usize, stride, true);
            (api.bitmap_destroy)(bitmap);
            (api.close_page)(page);
            rgba
        };
        Ok(rgba)
    }
}

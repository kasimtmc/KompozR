use super::*;

#[path = "../tests/support/sample_pdf.rs"]
mod sample_pdf;
use sample_pdf::{pixel, sample_pdf_file};

/// A fake engine: documents of two pages, 100 x 50 and 50 x 100 points, a page rendered as its index's gray.
struct Fake;

struct FakeDocument;

impl PdfBackend for Fake {
    fn engine(&self) -> PdfEngine {
        PdfEngine::Other
    }

    fn open(&self, source: &str, password: Option<&str>) -> Result<Box<dyn PdfBackendDocument>, PdfError> {
        match (source, password) {
            ("locked.pdf", None) => Err(PdfError::PasswordRequired),
            ("missing.pdf", _) => Err(PdfError::Io("not there".into())),
            _ => Ok(Box::new(FakeDocument)),
        }
    }
}

impl PdfBackendDocument for FakeDocument {
    fn page_count(&self) -> i32 {
        2
    }

    fn page_size(&self, index: i32) -> Result<(f32, f32), PdfError> {
        Ok(if index == 0 { (100.0, 50.0) } else { (50.0, 100.0) })
    }

    fn render(&self, index: i32, width: i32, height: i32, _: PdfRenderMode) -> Result<Vec<u8>, PdfError> {
        let v = (index * 100) as u8;
        Ok([v, v, v, 255].repeat((width * height) as usize))
    }
}

/// The tests setting the process's engine, one at a time.
static ENGINE: Mutex<()> = Mutex::new(());

#[test]
fn a_renderer_over_an_engine() {
    let _one = lock(&ENGINE);
    set_pdf_backend(Some(Arc::new(Fake)));
    assert_eq!(current_pdf_engine(), Some(PdfEngine::Other));
    assert!(is_pdf_rendering_available() && pdf_unavailable_reason().is_none());
    let r = PdfRenderer::open("a.pdf").unwrap();
    assert_eq!((r.page_count(), r.engine()), (2, PdfEngine::Other));
    assert_eq!(r.page_sizes().unwrap(), [(100.0, 50.0), (50.0, 100.0)]);
    let page = r.open_page(1).unwrap();
    assert_eq!((page.index(), page.width(), page.height()), (1, 50.0, 100.0));
    assert_eq!(page.size_at_width(30), (30, 60));
    let bitmap = page.render(30, 60, PdfRenderMode::ForDisplay).unwrap();
    assert_eq!((bitmap.width(), bitmap.height()), (30, 60));
    assert_eq!(pixel(&bitmap.pixels(), 30, 29, 59), [100, 100, 100, 255]);
    let scaled = r.open_page(0).unwrap().render_scaled(2.0, PdfRenderMode::ForPrint).unwrap();
    assert_eq!((scaled.width(), scaled.height()), (200, 100));
    // What can't be.
    assert_eq!(r.open_page(2), Err(PdfError::PageOutOfRange { index: 2, count: 2 }));
    assert_eq!(r.open_page(-1).unwrap_err().to_string(), "no page -1: the document has 2");
    assert!(matches!(page.render(0, 10, PdfRenderMode::ForDisplay), Err(PdfError::RenderFailed(_))));
    assert_eq!(PdfRenderer::open("locked.pdf").unwrap_err(), PdfError::PasswordRequired);
    assert!(PdfRenderer::open_with_password("locked.pdf", Some("secret")).is_ok());
    assert!(matches!(PdfRenderer::open("missing.pdf"), Err(PdfError::Io(_))));
    set_pdf_backend(None);
}

#[test]
fn engine_pixels_to_rgba() {
    // Two BGRA pixels a row, rows of 12 bytes (4 of padding).
    let bgra = [1, 2, 3, 4, 5, 6, 7, 8, 0, 0, 0, 0, 9, 10, 11, 12, 13, 14, 15, 16, 0, 0, 0, 0];
    assert_eq!(rgba_from_bgra(&bgra, 2, 2, 12, false), [3, 2, 1, 4, 7, 6, 5, 8, 11, 10, 9, 12, 15, 14, 13, 16]);
    assert_eq!(rgba_from_bgra(&bgra, 1, 1, 12, true), [3, 2, 1, 255]);
}

#[test]
fn androids_codes() {
    use android::*;
    assert_eq!(error_of(ERROR_IO, "gone".into()), PdfError::Io("gone".into()));
    assert_eq!(error_of(ERROR_PASSWORD, String::new()), PdfError::PasswordRequired);
    assert_eq!(error_of(ERROR_UNSUPPORTED, "15".into()), PdfError::Unsupported("15".into()));
    assert_eq!(error_of(ERROR_NOT_PDF, "bad".into()), PdfError::NotPdf("bad".into()));
    assert_eq!((mode_code(PdfRenderMode::ForDisplay), mode_code(PdfRenderMode::ForPrint)), (1, 2));
}

#[cfg(not(any(target_os = "android", target_family = "wasm")))]
#[test]
fn file_uris_for_poppler() {
    let uri = poppler::file_uri(std::path::Path::new("/home/a b/Belge ğ#1.pdf"));
    assert_eq!(uri, "file:///home/a%20b/Belge%20%C4%9F%231.pdf");
}

/// The system's engine, where there is one (Linux CI's has Poppler when libpoppler-glib8 is installed; else it says
/// why it can't, and that is checked instead).
#[cfg(not(any(target_os = "android", target_family = "wasm")))]
#[test]
fn the_systems_engine_renders_a_document() {
    let _one = lock(&ENGINE);
    set_pdf_backend(None);
    let path = sample_pdf_file("unit");
    let renderer = match PdfRenderer::open(&path) {
        Err(PdfError::Unsupported(why)) => {
            eprintln!("no PDF engine here: {why}");
            assert!(!is_pdf_rendering_available() && pdf_unavailable_reason().is_some());
            std::fs::remove_file(&path).unwrap();
            return;
        }
        r => r.unwrap(),
    };
    eprintln!("engine: {:?}", renderer.engine());
    assert_eq!(renderer.page_count(), 2);
    assert_eq!(renderer.page_sizes().unwrap(), [(200.0, 100.0), (100.0, 200.0)]);
    // Page 0 at 2 px a point: its left half black, its right half white.
    let page = renderer.open_page(0).unwrap();
    let bitmap = page.render_scaled(2.0, PdfRenderMode::ForDisplay).unwrap();
    assert_eq!((bitmap.width(), bitmap.height()), (400, 200));
    let px = bitmap.pixels();
    assert_eq!(pixel(&px, 400, 50, 100), [0, 0, 0, 255]);
    assert_eq!(pixel(&px, 400, 350, 100), [255, 255, 255, 255]);
    // Page 1: its top half red.
    let page = renderer.open_page(1).unwrap();
    let bitmap = page.render(50, 100, PdfRenderMode::ForPrint).unwrap();
    let px = bitmap.pixels();
    assert_eq!(pixel(&px, 50, 25, 20), [255, 0, 0, 255]);
    assert_eq!(pixel(&px, 50, 25, 80), [255, 255, 255, 255]);
    // Not a PDF; not there.
    let text = std::env::temp_dir().join(format!("kompoz-pdf-not-{}.pdf", std::process::id()));
    std::fs::write(&text, "plain text").unwrap();
    assert!(matches!(PdfRenderer::open(&text.to_string_lossy()), Err(PdfError::NotPdf(_))));
    assert!(matches!(PdfRenderer::open("/nonexistent/kompoz.pdf"), Err(PdfError::Io(_))));
    std::fs::remove_file(&text).unwrap();
    std::fs::remove_file(&path).unwrap();
}

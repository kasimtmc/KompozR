//! KompozR's PDF pages in a composition: a document opened off the UI thread, a page's bitmap, a page shown at the
//! width it is laid out at — over an engine of the test's (the same on every machine), and over the system's where
//! there is one.

#![allow(non_snake_case)]

#[path = "../../../core/kompoz-foundation/tests/common/mod.rs"]
mod common;
mod support;

use common::*;
use kompoz_foundation::prelude::*;
use kompoz_graphics::*;
use kompoz_pdf::*;
use kompoz_runtime::*;
use kompoz_test::KompozTestRule;
use kompoz_ui::*;
use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use support::sample_pdf::{pixel, sample_pdf_file};

tests!(
    a_document_and_its_pages_over_an_engine,
    a_document_that_cant_be_opened_says_why,
    the_systems_engine_in_a_composition
);

/// The test's engine: documents of three pages of 100 x 50 points, a page rendered as its index's gray.
struct Fake;
struct FakeDocument;

impl PdfBackend for Fake {
    fn engine(&self) -> PdfEngine {
        PdfEngine::Other
    }

    fn open(&self, source: &str, _: Option<&str>) -> Result<Box<dyn PdfBackendDocument>, PdfError> {
        if source.ends_with("broken.pdf") {
            return Err(PdfError::NotPdf("broken".into()));
        }
        Ok(Box::new(FakeDocument))
    }
}

impl PdfBackendDocument for FakeDocument {
    fn page_count(&self) -> i32 {
        3
    }

    fn page_size(&self, _: i32) -> Result<(f32, f32), PdfError> {
        Ok((100.0, 50.0))
    }

    fn render(&self, index: i32, width: i32, height: i32, _: PdfRenderMode) -> Result<Vec<u8>, PdfError> {
        let v = (index * 100) as u8;
        Ok([v, v, v, 255].repeat((width * height) as usize))
    }
}

type Seen = Rc<RefCell<Option<(PdfDocumentState, Option<ImageBitmap>)>>>;

/// A composition of the document at `source`: page 1's bitmap 120 px wide, and pages shown in a column 300 px wide.
fn compose(source: &str) -> (KompozTestRule, Seen) {
    let seen: Seen = Rc::new(RefCell::new(None));
    let (s, source) = (seen.clone(), source.to_string());
    let rule = KompozTestRule::with_viewport(
        kompozable_lambda!(move || {
            let document = remember_pdf_document(source.clone());
            let page = remember_pdf_page(document.clone(), 1, 120);
            *s.borrow_mut() = Some((document.clone(), page.get()));
            named_args!(Column(
                modifier = Modifier.width(Dp(300.0)),
                content = move || {
                    for i in 0..document.page_count() {
                        named_args!(PdfPageImage(
                            document.clone(),
                            i,
                            modifier = Modifier.fill_max_width().test_tag(format!("page{i}")),
                            content_description = Some(format!("Page {}", i + 1))
                        ));
                    }
                }
            ));
        }),
        IntSize::new(400, 800),
    );
    for _ in 0..400 {
        settle(&rule);
        let done = seen.borrow().as_ref().is_some_and(|(d, p)| !d.is_loading() && (p.is_some() || d.error().is_some()));
        if done {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    for _ in 0..20 {
        settle(&rule);
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
    (rule, seen)
}

fn a_document_and_its_pages_over_an_engine() {
    set_pdf_backend(Some(Arc::new(Fake)));
    let (rule, seen) = compose("manual.pdf");
    let (document, page) = seen.borrow().clone().unwrap();
    assert!(document.error().is_none() && !document.is_loading());
    assert_eq!(document.page_count(), 3);
    assert_eq!(document.page_size(2), Some((100.0, 50.0)));
    assert_eq!(document.page_size(3), None);
    assert_eq!(document.renderer().map(|r| r.engine()), Some(PdfEngine::Other));
    // Page 1's bitmap, 120 px wide, its aspect ratio kept.
    let page = page.unwrap();
    assert_eq!((page.width(), page.height()), (120, 60));
    assert_eq!(pixel(&page.pixels(), 120, 0, 0), [100, 100, 100, 255]);
    // The pages shown at the column's width, their heights their aspect ratio's.
    for i in 0..3 {
        let node = rule.on_node_with_tag(&format!("page{i}")).fetch_semantics_node();
        let b = node.unclipped_bounds_in_root();
        assert!((b.width() - 300.0).abs() < 0.5 && (b.height() - 150.0).abs() < 0.5, "page {i}: {b:?}");
    }
    assert!(rule.on_node_with_content_description("Page 3").exists());
    set_pdf_backend(None);
}

fn a_document_that_cant_be_opened_says_why() {
    set_pdf_backend(Some(Arc::new(Fake)));
    let (rule, seen) = compose("broken.pdf");
    let (document, page) = seen.borrow().clone().unwrap();
    assert_eq!(document.error(), Some(PdfError::NotPdf("broken".into())));
    assert_eq!((document.page_count(), document.renderer(), page), (0, None, None));
    assert!(!rule.on_node_with_tag("page0").exists());
    set_pdf_backend(None);
}

fn the_systems_engine_in_a_composition() {
    set_pdf_backend(None);
    let path = sample_pdf_file("ui");
    let (rule, seen) = compose(&path);
    let (document, page) = seen.borrow().clone().unwrap();
    std::fs::remove_file(&path).unwrap();
    if let Some(PdfError::Unsupported(why)) = document.error() {
        eprintln!("no PDF engine here: {why}");
        return;
    }
    assert_eq!(document.page_count(), 2);
    // Page 1 (100 x 200 points) at 120 px wide: 240 high, its top half red.
    let page = page.unwrap();
    assert_eq!((page.width(), page.height()), (120, 240));
    assert_eq!(pixel(&page.pixels(), 120, 60, 40), [255, 0, 0, 255]);
    assert_eq!(pixel(&page.pixels(), 120, 60, 200), [255, 255, 255, 255]);
    let b = rule.on_node_with_tag("page0").fetch_semantics_node().unclipped_bounds_in_root();
    assert!((b.width() - 300.0).abs() < 0.5 && (b.height() - 150.0).abs() < 0.5, "{b:?}");
}

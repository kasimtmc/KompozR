//! A PDF document and its pages in a composition: the document opened off the UI thread
//! ([`remember_pdf_document`]), a page's bitmap rendered off it ([`remember_pdf_page`]), a page shown at the width it is
//! laid out at ([`PdfPageImage`]).

use crate::{PdfError, PdfRenderMode, PdfRenderer};
use kompoz_coroutines::{LaunchedEffect, produce_state, with_background};
use kompoz_foundation::BitmapImage;
use kompoz_foundation::layout::Box;
use kompoz_foundation::prelude::*;
use kompoz_graphics::ImageBitmap;
use kompoz_runtime::{MutableState, State, kompozable, mutable_state_of, named_args, remember, remember_keyed};
use kompoz_ui::Modifier;
use std::fmt;
use std::rc::Rc;
use std::sync::Arc;

struct Inner {
    renderer: MutableState<Option<PdfRenderer>>,
    error: MutableState<Option<PdfError>>,
    loading: MutableState<bool>,
    page_sizes: MutableState<Arc<Vec<(f32, f32)>>>,
}

/// A PDF document opened for a composition ([`remember_pdf_document`]): its renderer once it is open, why it couldn't
/// be, its pages' count and sizes. What reads them recomposes as the document opens.
///
/// Kotlin: `PdfDocumentState`
#[derive(Clone)]
pub struct PdfDocumentState {
    inner: Rc<Inner>,
}

impl PartialEq for PdfDocumentState {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.inner, &other.inner)
    }
}

impl fmt::Debug for PdfDocumentState {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PdfDocumentState")
            .field("page_count", &self.inner.page_sizes.peek().len())
            .field("error", &self.inner.error.peek())
            .finish()
    }
}

impl Default for PdfDocumentState {
    fn default() -> Self {
        PdfDocumentState::new()
    }
}

impl PdfDocumentState {
    /// A state with no document (opened by [`open`](PdfDocumentState::open)).
    pub fn new() -> PdfDocumentState {
        PdfDocumentState {
            inner: Rc::new(Inner {
                renderer: mutable_state_of(None),
                error: mutable_state_of(None),
                loading: mutable_state_of(false),
                page_sizes: mutable_state_of(Arc::new(Vec::new())),
            }),
        }
    }

    /// Opens the document at `source` (a path; on Android a `content://` URI too) off the UI thread, with its password
    /// if it has one; what was open is closed.
    pub async fn open(&self, source: String, password: Option<String>) {
        let inner = &self.inner;
        inner.loading.set(true);
        inner.renderer.set(None);
        inner.error.set(None);
        inner.page_sizes.set(Arc::new(Vec::new()));
        let opened = with_background(move || {
            let renderer = PdfRenderer::open_with_password(&source, password.as_deref())?;
            let sizes = renderer.page_sizes()?;
            Ok::<_, PdfError>((renderer, sizes))
        })
        .await;
        match opened {
            Ok((renderer, sizes)) => {
                inner.page_sizes.set(Arc::new(sizes));
                inner.renderer.set(Some(renderer));
            }
            Err(e) => inner.error.set(Some(e)),
        }
        inner.loading.set(false);
    }

    /// Its renderer, once the document is open.
    pub fn renderer(&self) -> Option<PdfRenderer> {
        self.inner.renderer.get()
    }

    /// Why the document couldn't be opened.
    pub fn error(&self) -> Option<PdfError> {
        self.inner.error.get()
    }

    /// Whether it is being opened.
    pub fn is_loading(&self) -> bool {
        self.inner.loading.get()
    }

    /// How many pages it has (0 until it is open).
    pub fn page_count(&self) -> i32 {
        self.inner.page_sizes.with(|s| s.len() as i32)
    }

    /// Page `index`'s size in points (1/72 inch), once the document is open.
    pub fn page_size(&self, index: i32) -> Option<(f32, f32)> {
        self.inner.page_sizes.with(|s| usize::try_from(index).ok().and_then(|i| s.get(i).copied()))
    }
}

/// The PDF document at `source` (a path; on Android a `content://` URI too), opened off the UI thread as this enters
/// the composition and again when `source` or `password` change, closed when it leaves.
///
/// Kotlin: `rememberPdfDocument(source: String, password: String? = null): PdfDocumentState`
#[kompozable]
pub fn remember_pdf_document(source: String, #[default(None)] password: Option<String>) -> PdfDocumentState {
    let state = remember(PdfDocumentState::new);
    let s = state.clone();
    LaunchedEffect((source.clone(), password.clone()), async move { s.open(source, password).await });
    state
}

/// Page `page_index` of `document` rendered off the UI thread to `width` pixels wide (its aspect ratio kept): none
/// until it is (or while the document opens, or where it can't be), rendered again when the page, the width or the
/// mode change.
///
/// Kotlin: `rememberPdfPage(document: PdfDocumentState, pageIndex: Int, width: Int, mode: PdfRenderMode = PdfRenderMode.ForDisplay): State<ImageBitmap?>`
#[kompozable]
pub fn remember_pdf_page(
    document: PdfDocumentState,
    page_index: i32,
    width: i32,
    #[default(PdfRenderMode::ForDisplay)] mode: PdfRenderMode,
) -> State<Option<ImageBitmap>> {
    let renderer = document.renderer();
    produce_state(None, (renderer.clone(), page_index, width, mode), move |scope| async move {
        let Some(renderer) = renderer else {
            scope.set(None);
            return;
        };
        if width <= 0 {
            return;
        }
        let page = with_background(move || {
            let page = renderer.open_page(page_index)?;
            let (w, h) = page.size_at_width(width);
            page.render(w, h, mode)
        })
        .await;
        scope.set(page.ok());
    })
}

/// Page `page_index` of `document` shown at the width it is laid out at (its height the page's aspect ratio's once
/// the document is open), rendered off the UI thread for that width.
///
/// Kotlin: `PdfPageImage(document: PdfDocumentState, pageIndex: Int, modifier: Modifier = Modifier, contentDescription: String? = null, mode: PdfRenderMode = PdfRenderMode.ForDisplay)`
#[kompozable]
pub fn PdfPageImage(
    document: PdfDocumentState,
    page_index: i32,
    #[default(Modifier)] modifier: Modifier,
    #[default(None)] content_description: Option<String>,
    #[default(PdfRenderMode::ForDisplay)] mode: PdfRenderMode,
) {
    let width = remember_keyed(page_index, || mutable_state_of(0));
    let w = width.clone();
    let sized = match document.page_size(page_index) {
        Some((pw, ph)) if pw > 0.0 && ph > 0.0 => modifier.aspect_ratio(pw / ph),
        _ => modifier,
    };
    let page = named_args!(remember_pdf_page(document, page_index, width.get(), mode = mode));
    named_args!(Box(
        modifier = sized.on_size_changed(move |size| w.set(size.width)),
        content = move || {
            if let Some(bitmap) = page.get() {
                named_args!(BitmapImage(bitmap, content_description, modifier = Modifier.fill_max_size()));
            }
        }
    ));
}

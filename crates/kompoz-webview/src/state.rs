//! A WebView's state (compose-webview-multiplatform's `WebViewState`): what it should show and what it shows, its
//! settings, what it was when it went (for the next WebView to show again), saved with the app's state by its
//! saver; and the `remember…WebViewState…` functions.

use crate::cookies::CookieManager;
use crate::engine::WebEngine;
use crate::types::{LoadingState, WebContent, WebSettings, WebViewBundle, WebViewError, WebViewFileReadType};
use kompoz_runtime::{MutableState, SavedValue, Saver, kompozable, mutable_state_of, remember, remember_saveable_with};
use std::cell::{Cell, RefCell, RefMut};
use std::collections::BTreeMap;
use std::rc::{Rc, Weak};

/// A WebView's engine as its state and navigator reach it (the WebView's, while it is there).
pub(crate) type EngineCell = Rc<RefCell<Box<dyn WebEngine>>>;

pub(crate) struct WebViewData {
    pub(crate) last_loaded_url: MutableState<Option<String>>,
    pub(crate) content: MutableState<WebContent>,
    pub(crate) loading_state: MutableState<LoadingState>,
    pub(crate) page_title: MutableState<Option<String>>,
    pub(crate) errors: MutableState<Vec<WebViewError>>,
    pub(crate) settings: RefCell<WebSettings>,
    /// What its WebView was when it went (or when it was saved).
    pub(crate) view_state: RefCell<Option<WebViewBundle>>,
    pub(crate) scroll: Cell<(i32, i32)>,
    /// Its WebView's engine now (what is saved is that one's).
    pub(crate) engine: RefCell<Weak<RefCell<Box<dyn WebEngine>>>>,
}

/// A WebView's state (compose-webview-multiplatform's `WebViewState`): what it should show (setting
/// [`content`](Self::set_content) loads it), and what it shows — the last URL, the title, how loading goes, the
/// errors of the current load (states: what reads them is told when they change) —; its settings, changed in
/// place. Clones share it.
///
/// Kotlin: `WebViewState(webContent: WebContent)`
#[derive(Clone)]
pub struct WebViewState(pub(crate) Rc<WebViewData>);

impl PartialEq for WebViewState {
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl std::fmt::Debug for WebViewState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("WebViewState").field("content", &self.0.content.peek()).finish()
    }
}

impl WebViewState {
    /// A state showing `web_content` (Kotlin's constructor).
    pub fn new(web_content: WebContent) -> WebViewState {
        WebViewState(Rc::new(WebViewData {
            last_loaded_url: mutable_state_of(None),
            content: mutable_state_of(web_content),
            loading_state: mutable_state_of(LoadingState::Initializing),
            page_title: mutable_state_of(None),
            errors: mutable_state_of(Vec::new()),
            settings: RefCell::new(WebSettings::default()),
            view_state: RefCell::new(None),
            scroll: Cell::new((0, 0)),
            engine: RefCell::new(Weak::new()),
        }))
    }

    /// The URL of the page shown last (as its engine says it).
    pub fn last_loaded_url(&self) -> Option<String> {
        self.0.last_loaded_url.get()
    }
    /// What it should show.
    pub fn content(&self) -> WebContent {
        self.0.content.get()
    }
    /// Shows `content` (its WebView loads it).
    pub fn set_content(&self, content: WebContent) {
        self.0.content.set(content);
    }
    /// How loading goes.
    pub fn loading_state(&self) -> LoadingState {
        self.0.loading_state.get()
    }
    /// Whether a load isn't finished (before the first too).
    pub fn is_loading(&self) -> bool {
        !self.loading_state().is_finished()
    }
    /// The page's title.
    pub fn page_title(&self) -> Option<String> {
        self.0.page_title.get()
    }
    /// The errors of the load under way or done last.
    pub fn errors_for_current_request(&self) -> Vec<WebViewError> {
        self.0.errors.get()
    }
    /// Its settings, changed in place (`state.web_settings().zoom_level = 1.5`), taken by its WebView as it composes.
    pub fn web_settings(&self) -> RefMut<'_, WebSettings> {
        self.0.settings.borrow_mut()
    }
    /// The WebViews' cookies.
    pub fn cookie_manager(&self) -> CookieManager {
        CookieManager
    }
    /// What its WebView was when it went (or when the state was saved: `remember_saveable_web_view_state`),
    /// shown again by the next WebView of a `NavigatorOnly` state.
    pub fn view_state(&self) -> Option<WebViewBundle> {
        self.0.view_state.borrow().clone()
    }
    /// The page's scroll then, px.
    ///
    /// Kotlin: `scrollOffset`
    pub fn scroll_offset(&self) -> (i32, i32) {
        self.0.scroll.get()
    }

    pub(crate) fn engine(&self) -> Option<EngineCell> {
        self.0.engine.borrow().upgrade()
    }
}

/// A saved session as text (a saved value has no bytes): base64.
pub(crate) fn base64(bytes: &[u8]) -> String {
    const DIGITS: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for chunk in bytes.chunks(3) {
        let n = (chunk[0] as u32) << 16
            | (chunk.get(1).copied().unwrap_or(0) as u32) << 8
            | chunk.get(2).copied().unwrap_or(0) as u32;
        out.push(DIGITS[(n >> 18 & 63) as usize] as char);
        out.push(DIGITS[(n >> 12 & 63) as usize] as char);
        out.push(if chunk.len() > 1 { DIGITS[(n >> 6 & 63) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { DIGITS[(n & 63) as usize] as char } else { '=' });
    }
    out
}

pub(crate) fn unbase64(text: &str) -> Vec<u8> {
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut n, mut bits) = (0u32, 0);
    for c in text.bytes() {
        let v = match c {
            b'A'..=b'Z' => c - b'A',
            b'a'..=b'z' => c - b'a' + 26,
            b'0'..=b'9' => c - b'0' + 52,
            b'+' => 62,
            b'/' => 63,
            _ => continue,
        };
        n = n << 6 | v as u32;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((n >> bits) as u8);
        }
    }
    out
}

/// What a state is saved as (compose-webview-multiplatform's `WebStateSaver`): its title, its last URL, its
/// WebView's session now (base64) and the page's scroll — under the library's keys `pagetitle`, `lastloaded`,
/// `bundle`, `scrollOffset` —; restored, a `NavigatorOnly` state with them.
///
/// Kotlin: `WebStateSaver`
pub fn web_state_saver() -> Saver<WebViewState> {
    Saver::new(
        |state: &WebViewState| {
            let d = &state.0;
            let mut bundle = d.view_state.borrow().clone();
            let mut scroll = d.scroll.get();
            if let Some(engine) = state.engine()
                && let Ok(mut e) = engine.try_borrow_mut()
            {
                // (its WebView's, as it is now)
                if let Some(session) = e.save_state() {
                    bundle = Some(WebViewBundle { data: session });
                }
                scroll = e.scroll_offset();
            }
            let mut m: BTreeMap<String, SavedValue> = BTreeMap::new();
            if let Some(title) = d.page_title.peek() {
                m.insert("pagetitle".into(), SavedValue::String(title));
            }
            if let Some(url) = d.last_loaded_url.peek() {
                m.insert("lastloaded".into(), SavedValue::String(url));
            }
            if let Some(b) = bundle {
                m.insert("bundle".into(), SavedValue::String(base64(&b.data)));
            }
            m.insert(
                "scrollOffset".into(),
                SavedValue::list([SavedValue::Int(scroll.0 as i64), SavedValue::Int(scroll.1 as i64)]),
            );
            SavedValue::map(m)
        },
        |saved| {
            saved.as_map()?;
            let state = WebViewState::new(WebContent::NavigatorOnly);
            let d = &state.0;
            if let Some(title) = saved.get("pagetitle").as_str() {
                d.page_title.set(Some(title.to_string()));
            }
            if let Some(url) = saved.get("lastloaded").as_str() {
                d.last_loaded_url.set(Some(url.to_string()));
            }
            if let Some(bundle) = saved.get("bundle").as_str() {
                *d.view_state.borrow_mut() = Some(WebViewBundle { data: unbase64(bundle) });
            }
            if let Some([x, y]) = saved.get("scrollOffset").as_list() {
                d.scroll.set((x.as_int().unwrap_or(0) as i32, y.as_int().unwrap_or(0) as i32));
            }
            Some(state)
        },
    )
}

/// The state remembered, its content set to `content` each time (a new URL loads it), `extra_settings` applied to
/// its settings each time.
#[kompozable]
fn remember_with_content(content: WebContent, extra_settings: impl FnOnce(&mut WebSettings)) -> WebViewState {
    let initial = content.clone();
    let state = remember(move || WebViewState::new(initial));
    state.set_content(content);
    extra_settings(&mut state.web_settings());
    state
}

/// The state of a WebView showing `url` (compose-webview-multiplatform's `rememberWebViewState`): remembered, a
/// new URL loads it; `extra_settings` changes its settings as it composes.
///
/// Kotlin: `rememberWebViewState(url: String, additionalHttpHeaders: Map<String, String> = emptyMap(), extraSettings: WebSettings.() -> Unit = {})`
#[kompozable]
pub fn remember_web_view_state(
    url: impl Into<String>,
    #[default(BTreeMap::new())] additional_http_headers: BTreeMap<String, String>,
    #[default(|_: &mut WebSettings| {})] extra_settings: impl FnOnce(&mut WebSettings),
) -> WebViewState {
    remember_with_content(WebContent::Url { url: url.into(), additional_http_headers }, extra_settings)
}

/// The state of a WebView showing HTML (compose-webview-multiplatform's `rememberWebViewStateWithHTMLData`).
///
/// Kotlin: `rememberWebViewStateWithHTMLData(data: String, baseUrl: String? = null, encoding: String = "utf-8", mimeType: String? = null, historyUrl: String? = null)`
#[kompozable]
pub fn remember_web_view_state_with_html_data(
    data: impl Into<String>,
    #[default(None)] base_url: Option<String>,
    #[default("utf-8".to_string())] encoding: String,
    #[default(None)] mime_type: Option<String>,
    #[default(None)] history_url: Option<String>,
) -> WebViewState {
    let content = WebContent::Data { data: data.into(), base_url, encoding, mime_type, history_url };
    remember_with_content(content, |_: &mut WebSettings| {})
}

/// The state of a WebView showing a file of the app's (compose-webview-multiplatform's
/// `rememberWebViewStateWithHTMLFile`): Android's assets (`file:///android_asset/`), elsewhere the app's resource
/// directory, or (`COMPOSE_RESOURCE_FILES`) a path.
///
/// Kotlin: `rememberWebViewStateWithHTMLFile(fileName: String, readType: WebViewFileReadType = WebViewFileReadType.ASSET_RESOURCES)`
#[kompozable]
pub fn remember_web_view_state_with_html_file(
    file_name: impl Into<String>,
    #[default(WebViewFileReadType::ASSET_RESOURCES)] read_type: WebViewFileReadType,
) -> WebViewState {
    remember_with_content(WebContent::File { file_name: file_name.into(), read_type }, |_: &mut WebSettings| {})
}

/// A state saved with the app's (compose-webview-multiplatform's `rememberSaveableWebViewState`): its WebView's
/// history, page and scroll, the title and URL. It shows nothing of its own (`NavigatorOnly`: `if
/// (state.viewState == null) navigator.loadUrl(url)`); `url` and the headers are the library's signature's.
///
/// Kotlin: `rememberSaveableWebViewState(url: String, additionalHttpHeaders: Map<String, String> = emptyMap())`
#[kompozable]
pub fn remember_saveable_web_view_state(
    url: impl Into<String>,
    #[default(BTreeMap::new())] additional_http_headers: BTreeMap<String, String>,
) -> WebViewState {
    let _ = (url.into(), additional_http_headers);
    remember_saveable_with(&web_state_saver(), || WebViewState::new(WebContent::NavigatorOnly))
}

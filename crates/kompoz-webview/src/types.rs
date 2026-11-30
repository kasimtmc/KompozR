//! The values a WebView's state, navigator and engine talk in (compose-webview-multiplatform's data classes and
//! sealed classes): how loading goes, what to show, a failed load, the settings, a cookie, a saved session, a
//! navigation and what an interceptor makes of it, a message from the page.

#![allow(non_snake_case)]

use kompoz_graphics::Color;
use kompoz_runtime::KotlinProperties;
use std::collections::BTreeMap;
use std::fmt;

/// How loading goes (compose-webview-multiplatform's sealed `LoadingState`): not started, under way (its progress,
/// 0..1), done.
///
/// Kotlin: `LoadingState`
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum LoadingState {
    /// Kotlin: `LoadingState.Initializing`
    #[default]
    Initializing,
    /// Kotlin: `LoadingState.Loading(progress: Float)`
    Loading { progress: f32 },
    /// Kotlin: `LoadingState.Finished`
    Finished,
}

/// A load under way, as Kotlin's `is` / `as` give it (`if (state.loadingState is LoadingState.Loading)
/// state.loadingState.progress`): [`LoadingState::Loading`]'s progress.
///
/// Kotlin: `LoadingState.Loading`
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LoadingStateLoading {
    progress: f32,
}

impl LoadingStateLoading {
    /// How far it is, 0..1.
    pub fn progress(&self) -> f32 {
        self.progress
    }
}

/// Kotlin's `state is LoadingState.Loading` / `as? LoadingState.Loading`.
impl kompoz_runtime::kt::KtAs<LoadingStateLoading> for LoadingState {
    fn kt_as_safe(&self) -> Option<LoadingStateLoading> {
        match *self {
            LoadingState::Loading { progress } => Some(LoadingStateLoading { progress }),
            _ => None,
        }
    }
}

impl LoadingState {
    /// Whether a load is under way.
    pub fn is_loading(&self) -> bool {
        matches!(self, LoadingState::Loading { .. })
    }
    /// Whether the last load is done.
    pub fn is_finished(&self) -> bool {
        matches!(self, LoadingState::Finished)
    }
    /// The progress: a load's, 1 when done, 0 before.
    pub fn progress(&self) -> f32 {
        match self {
            LoadingState::Initializing => 0.0,
            LoadingState::Loading { progress } => *progress,
            LoadingState::Finished => 1.0,
        }
    }
}

/// Where a file of [`WebContent::File`] is read from (compose-webview-multiplatform's `WebViewFileReadType`): the
/// app's assets (Android's `file:///android_asset/`, the app's resource directory elsewhere), or Compose
/// resources' files (a path).
///
/// Kotlin: `WebViewFileReadType`
#[allow(non_camel_case_types)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub enum WebViewFileReadType {
    #[default]
    ASSET_RESOURCES,
    COMPOSE_RESOURCE_FILES,
}

/// What a WebView shows (compose-webview-multiplatform's sealed `WebContent`): a URL (with headers), HTML data (its
/// base URL, encoding, MIME type, history URL), a file of the app's, a URL posted to, or only what its navigator is
/// told (`NavigatorOnly`).
///
/// Kotlin: `WebContent`
#[derive(Clone, Debug, Default, PartialEq)]
pub enum WebContent {
    /// Kotlin: `WebContent.Url(url: String, additionalHttpHeaders: Map<String, String> = emptyMap())`
    Url { url: String, additional_http_headers: BTreeMap<String, String> },
    /// Kotlin: `WebContent.Data(data: String, baseUrl: String? = null, encoding: String = "utf-8", mimeType: String? = null, historyUrl: String? = null)`
    Data {
        data: String,
        base_url: Option<String>,
        encoding: String,
        mime_type: Option<String>,
        history_url: Option<String>,
    },
    /// Kotlin: `WebContent.File(fileName: String, readType: WebViewFileReadType = WebViewFileReadType.ASSET_RESOURCES)`
    File { file_name: String, read_type: WebViewFileReadType },
    /// Kotlin: `WebContent.Post(url: String, postData: ByteArray)`
    Post { url: String, post_data: Vec<u8> },
    /// Kotlin: `WebContent.NavigatorOnly`
    #[default]
    NavigatorOnly,
}

impl WebContent {
    /// A URL to load (`WebContent.Url(url)`), without headers.
    pub fn url(url: impl Into<String>) -> WebContent {
        WebContent::Url { url: url.into(), additional_http_headers: BTreeMap::new() }
    }
    /// HTML to show (`WebContent.Data(data)`), as UTF-8 with no base URL.
    pub fn data(data: impl Into<String>) -> WebContent {
        WebContent::Data {
            data: data.into(),
            base_url: None,
            encoding: "utf-8".to_string(),
            mime_type: None,
            history_url: None,
        }
    }
    /// The URL it loads, if it is one (Kotlin's `(content as? WebContent.Url)?.url`).
    pub fn url_or_null(&self) -> Option<&str> {
        match self {
            WebContent::Url { url, .. } | WebContent::Post { url, .. } => Some(url),
            _ => None,
        }
    }
}

/// A failed load (compose-webview-multiplatform's `WebViewError`): the engine's code and description, whether the
/// page's own load failed (not a subresource's).
///
/// Kotlin: `WebViewError(code: Int, description: String, isFromMainFrame: Boolean = true)`
#[derive(Clone, Debug, PartialEq, Eq, KotlinProperties)]
pub struct WebViewError {
    pub code: i32,
    pub description: String,
    pub is_from_main_frame: bool,
}

impl WebViewError {
    pub fn new(code: i32, description: impl Into<String>, is_from_main_frame: bool) -> WebViewError {
        WebViewError { code, description: description.into(), is_from_main_frame }
    }
}

/// How much a WebView logs (compose-webview-multiplatform's `KLogSeverity`): what it tells of its work (to the
/// platform's log, "kompoz: webview: …"), from this level up.
///
/// Kotlin: `KLogSeverity`
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub enum KLogSeverity {
    Verbose,
    Debug,
    #[default]
    Info,
    Warn,
    Error,
    Assert,
}

/// Android's own settings (compose-webview-multiplatform's `PlatformWebSettings.AndroidWebSettings`), taken by
/// android.webkit.WebView.
///
/// Kotlin: `PlatformWebSettings.AndroidWebSettings`
#[derive(Clone, Debug, PartialEq, KotlinProperties)]
#[kotlin(set)]
pub struct AndroidWebSettings {
    pub allow_file_access: bool,
    pub text_zoom: i32,
    pub use_wide_view_port: bool,
    pub standard_font_family: String,
    pub default_font_size: i32,
    pub loads_images_automatically: bool,
    pub is_algorithmic_darkening_allowed: bool,
    pub safe_browsing_enabled: bool,
    pub dom_storage_enabled: bool,
    pub media_playback_requires_user_gesture: bool,
    pub allow_protected_media: bool,
    pub allow_midi_sysex_messages: bool,
    pub hide_default_video_poster: bool,
    /// One of [`LayerType`]'s (Android's `View.LAYER_TYPE_…`).
    pub layer_type: i32,
    pub enable_sandbox: bool,
    pub sandbox_subdomain: String,
}

/// Android's view layer types (compose-webview-multiplatform's `AndroidWebSettings.LayerType`).
///
/// Kotlin: `PlatformWebSettings.AndroidWebSettings.LayerType`
pub struct LayerType;

impl LayerType {
    pub const NONE: i32 = 0;
    pub const SOFTWARE: i32 = 1;
    pub const HARDWARE: i32 = 2;
}

impl Default for AndroidWebSettings {
    fn default() -> Self {
        AndroidWebSettings {
            allow_file_access: false,
            text_zoom: 100,
            use_wide_view_port: false,
            standard_font_family: "sans-serif".to_string(),
            default_font_size: 16,
            loads_images_automatically: true,
            is_algorithmic_darkening_allowed: false,
            safe_browsing_enabled: true,
            dom_storage_enabled: false,
            media_playback_requires_user_gesture: true,
            allow_protected_media: false,
            allow_midi_sysex_messages: false,
            hide_default_video_poster: false,
            layer_type: LayerType::HARDWARE,
            enable_sandbox: false,
            sandbox_subdomain: "/app/".to_string(),
        }
    }
}

/// The desktop's own settings (compose-webview-multiplatform's `PlatformWebSettings.DesktopWebSettings`: its KCEF's
/// offscreen rendering and transparency; `disablePopupWindows` is every desktop engine's here: a page's popup
/// loads in the WebView itself rather than nowhere).
///
/// Kotlin: `PlatformWebSettings.DesktopWebSettings`
#[derive(Clone, Debug, PartialEq, KotlinProperties)]
#[kotlin(set)]
pub struct DesktopWebSettings {
    pub off_screen_rendering: bool,
    pub transparent: bool,
    pub disable_popup_windows: bool,
}

impl Default for DesktopWebSettings {
    fn default() -> Self {
        DesktopWebSettings { off_screen_rendering: false, transparent: true, disable_popup_windows: false }
    }
}

/// Apple's own settings (compose-webview-multiplatform's `PlatformWebSettings.IOSWebSettings`), taken by macOS's
/// WKWebView where they apply (its background, inspectability, media's gesture).
///
/// Kotlin: `PlatformWebSettings.IOSWebSettings`
#[derive(Clone, Debug, PartialEq, KotlinProperties)]
#[kotlin(set)]
pub struct IOSWebSettings {
    pub opaque: bool,
    pub background_color: Option<Color>,
    pub under_page_background_color: Option<Color>,
    pub bounces: bool,
    pub scroll_enabled: bool,
    pub show_horizontal_scroll_indicator: bool,
    pub show_vertical_scroll_indicator: bool,
    pub media_playback_requires_user_gesture: bool,
    pub is_inspectable: bool,
}

impl Default for IOSWebSettings {
    fn default() -> Self {
        IOSWebSettings {
            opaque: false,
            background_color: None,
            under_page_background_color: None,
            bounces: true,
            scroll_enabled: true,
            show_horizontal_scroll_indicator: true,
            show_vertical_scroll_indicator: true,
            media_playback_requires_user_gesture: true,
            is_inspectable: false,
        }
    }
}

/// The web's own settings (compose-webview-multiplatform's `PlatformWebSettings.WasmJSWebSettings`), taken by the
/// `<iframe>` the web's WebView is.
///
/// Kotlin: `PlatformWebSettings.WasmJSWebSettings`
#[derive(Clone, Debug, PartialEq, KotlinProperties)]
#[kotlin(set)]
pub struct WasmJSWebSettings {
    pub background_color: Option<Color>,
    pub show_border: bool,
    pub border_style: String,
    pub enable_sandbox: bool,
    pub sandbox_permissions: String,
    pub allow_fullscreen: bool,
    pub custom_container_style: Option<String>,
    pub enable_console_logging: bool,
}

impl Default for WasmJSWebSettings {
    fn default() -> Self {
        WasmJSWebSettings {
            background_color: None,
            show_border: false,
            border_style: "1px solid #ccc".to_string(),
            enable_sandbox: false,
            sandbox_permissions: "allow-scripts allow-same-origin allow-forms".to_string(),
            allow_fullscreen: true,
            custom_container_style: None,
            enable_console_logging: false,
        }
    }
}

/// Each platform's own settings (compose-webview-multiplatform's `PlatformWebSettings`): its classes' namespace.
///
/// Kotlin: `PlatformWebSettings`
pub struct PlatformWebSettings;

impl PlatformWebSettings {
    /// Kotlin: `PlatformWebSettings.AndroidWebSettings()`
    pub fn AndroidWebSettings() -> AndroidWebSettings {
        AndroidWebSettings::default()
    }
    /// Kotlin: `PlatformWebSettings.DesktopWebSettings()`
    pub fn DesktopWebSettings() -> DesktopWebSettings {
        DesktopWebSettings::default()
    }
    /// Kotlin: `PlatformWebSettings.IOSWebSettings`
    pub fn IOSWebSettings() -> IOSWebSettings {
        IOSWebSettings::default()
    }
    /// Kotlin: `PlatformWebSettings.WasmJSWebSettings()`
    pub fn WasmJSWebSettings() -> WasmJSWebSettings {
        WasmJSWebSettings::default()
    }
}

/// A page's settings (compose-webview-multiplatform's `WebSettings`, the ones every engine takes, and each
/// platform's own): a WebView state's own, changed in place (`state.web_settings().is_java_script_enabled =
/// false`, Kotlin's `state.webSettings.isJavaScriptEnabled = false`) and taken by its WebView as it composes.
///
/// Kotlin: `WebSettings`
#[derive(Clone, Debug, PartialEq, KotlinProperties)]
#[kotlin(set)]
pub struct WebSettings {
    pub is_java_script_enabled: bool,
    pub custom_user_agent_string: Option<String>,
    pub zoom_level: f64,
    pub support_zoom: bool,
    pub allow_file_access_from_file_URLs: bool,
    pub allow_universal_access_from_file_URLs: bool,
    pub log_severity: KLogSeverity,
    pub background_color: Color,
    /// (each platform's own, changed in place: `androidWebSettings.textZoom = 120`)
    #[kotlin(skip)]
    pub android_web_settings: AndroidWebSettings,
    #[kotlin(skip)]
    pub desktop_web_settings: DesktopWebSettings,
    #[kotlin(skip)]
    pub iOSWebSettings: IOSWebSettings,
    #[kotlin(skip)]
    pub wasm_JS_web_settings: WasmJSWebSettings,
}

impl Default for WebSettings {
    fn default() -> Self {
        WebSettings {
            is_java_script_enabled: true,
            custom_user_agent_string: None,
            zoom_level: 1.0,
            support_zoom: true,
            allow_file_access_from_file_URLs: false,
            allow_universal_access_from_file_URLs: false,
            log_severity: KLogSeverity::Info,
            background_color: Color::Transparent,
            android_web_settings: AndroidWebSettings::default(),
            desktop_web_settings: DesktopWebSettings::default(),
            iOSWebSettings: IOSWebSettings::default(),
            wasm_JS_web_settings: WasmJSWebSettings::default(),
        }
    }
}

// (each platform's settings as Kotlin's properties: a getter changing them in place, a setter replacing them)
macro_rules! platform_settings {
    ($($field:ident, $setter:ident: $ty:ty;)*) => {
        impl WebSettings {
            $(
                pub fn $field(&mut self) -> &mut $ty {
                    &mut self.$field
                }
                pub fn $setter(&mut self, value: $ty) {
                    self.$field = value;
                }
            )*
        }
    };
}

platform_settings! {
    android_web_settings, set_android_web_settings: AndroidWebSettings;
    desktop_web_settings, set_desktop_web_settings: DesktopWebSettings;
    iOSWebSettings, set_iOSWebSettings: IOSWebSettings;
    wasm_JS_web_settings, set_wasm_JS_web_settings: WasmJSWebSettings;
}

/// A cookie's SameSite policy (compose-webview-multiplatform's `Cookie.HTTPCookieSameSitePolicy`).
///
/// Kotlin: `Cookie.HTTPCookieSameSitePolicy`
#[allow(clippy::upper_case_acronyms)]
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum HTTPCookieSameSitePolicy {
    NONE,
    LAX,
    STRICT,
}

/// A cookie (compose-webview-multiplatform's `Cookie`): `expires_date` and `max_age` in seconds (since the epoch for
/// the date); one without an expiry, or session-only, lasts as long as the app. Its `Display` is its Set-Cookie
/// line.
///
/// Kotlin: `Cookie(name: String, value: String, domain: String? = null, path: String? = null, expiresDate: Long? = null, isSessionOnly: Boolean = false, sameSite: HTTPCookieSameSitePolicy? = null, isSecure: Boolean? = null, isHttpOnly: Boolean? = null, maxAge: Long? = null)`
#[derive(Clone, Debug, Default, PartialEq, Eq, KotlinProperties)]
pub struct Cookie {
    pub name: String,
    pub value: String,
    pub domain: Option<String>,
    pub path: Option<String>,
    pub expires_date: Option<i64>,
    pub is_session_only: bool,
    pub same_site: Option<HTTPCookieSameSitePolicy>,
    pub is_secure: Option<bool>,
    pub is_http_only: Option<bool>,
    pub max_age: Option<i64>,
}

impl Cookie {
    /// A cookie of a name and a value, the rest unset (Kotlin's `Cookie(name = …, value = …)`).
    pub fn new(name: impl Into<String>, value: impl Into<String>) -> Cookie {
        Cookie { name: name.into(), value: value.into(), ..Cookie::default() }
    }
}

/// A cookie (Kotlin's constructor, `Cookie(name = "theme", value = "dark", isSecure = true)`).
#[kompoz_runtime::named(type)]
#[allow(clippy::too_many_arguments)]
pub fn Cookie(
    name: impl Into<String>,
    value: impl Into<String>,
    #[default(None)] domain: Option<String>,
    #[default(None)] path: Option<String>,
    #[default(None)] expires_date: Option<i64>,
    #[default(false)] is_session_only: bool,
    #[default(None)] same_site: Option<HTTPCookieSameSitePolicy>,
    #[default(None)] is_secure: Option<bool>,
    #[default(None)] is_http_only: Option<bool>,
    #[default(None)] max_age: Option<i64>,
) -> Cookie {
    Cookie {
        name: name.into(),
        value: value.into(),
        domain,
        path,
        expires_date,
        is_session_only,
        same_site,
        is_secure,
        is_http_only,
        max_age,
    }
}

/// The days and months of HTTP's dates, in English whatever the locale.
const DAYS: [&str; 7] = ["Thu", "Fri", "Sat", "Sun", "Mon", "Tue", "Wed"];
const MONTHS: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

/// A day count since the epoch as its civil date (year, month 1..12, day 1..31): Howard Hinnant's
/// `civil_from_days`.
pub(crate) fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(month <= 2), month, day)
}

/// Seconds since the epoch as HTTP's date ("Sat, 09 Feb 2030 10:36:18 GMT").
pub fn http_date(seconds: i64) -> String {
    let days = seconds.div_euclid(86_400);
    let secs = seconds.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    format!(
        "{}, {:02} {} {:04} {:02}:{:02}:{:02} GMT",
        DAYS[days.rem_euclid(7) as usize],
        day,
        MONTHS[(month - 1) as usize],
        year,
        secs / 3600,
        secs / 60 % 60,
        secs % 60
    )
}

impl fmt::Display for Cookie {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}={}", self.name, self.value)?;
        if let Some(domain) = &self.domain {
            write!(f, "; Domain={domain}")?;
        }
        if let Some(path) = &self.path {
            write!(f, "; Path={path}")?;
        }
        if let Some(at) = self.expires_date.filter(|_| !self.is_session_only) {
            write!(f, "; Expires={}", http_date(at))?;
        }
        if let Some(age) = self.max_age {
            write!(f, "; Max-Age={age}")?;
        }
        if self.is_secure == Some(true) {
            f.write_str("; Secure")?;
        }
        if self.is_http_only == Some(true) {
            f.write_str("; HttpOnly")?;
        }
        match self.same_site {
            Some(HTTPCookieSameSitePolicy::NONE) => f.write_str("; SameSite=None")?,
            Some(HTTPCookieSameSitePolicy::LAX) => f.write_str("; SameSite=Lax")?,
            Some(HTTPCookieSameSitePolicy::STRICT) => f.write_str("; SameSite=Strict")?,
            None => {}
        }
        Ok(())
    }
}

/// Kotlin's `cookie.toString()`: its Set-Cookie line, as its `Display`.
impl kompoz_runtime::kt::KtToString for Cookie {
    fn kt_write(&self, out: &mut String) {
        out.push_str(&self.to_string());
    }
}

/// A WebView's saved state (compose-webview-multiplatform's `WebViewBundle`): its engine's session (the history,
/// the page), as the engine writes it.
///
/// Kotlin: `WebViewBundle`
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WebViewBundle {
    pub data: Vec<u8>,
}

/// A navigation the page is about to make (compose-webview-multiplatform's `WebRequest`).
///
/// Kotlin: `WebRequest(url: String, headers: MutableMap<String, String> = mutableMapOf(), isForMainFrame: Boolean = false, isRedirect: Boolean = false, method: String = "GET")`
#[derive(Clone, Debug, PartialEq, Eq, KotlinProperties)]
pub struct WebRequest {
    pub url: String,
    pub headers: BTreeMap<String, String>,
    pub is_for_main_frame: bool,
    pub is_redirect: bool,
    pub method: String,
}

impl Default for WebRequest {
    fn default() -> Self {
        WebRequest {
            url: String::new(),
            headers: BTreeMap::new(),
            is_for_main_frame: false,
            is_redirect: false,
            method: "GET".to_string(),
        }
    }
}

impl WebRequest {
    /// A GET of `url` (Kotlin's `WebRequest(url = …)`).
    pub fn new(url: impl Into<String>) -> WebRequest {
        WebRequest { url: url.into(), ..WebRequest::default() }
    }
}

/// A request (Kotlin's constructor: an interceptor's `Modify(WebRequest(url = …, headers = …))`).
#[kompoz_runtime::named(type)]
pub fn WebRequest(
    url: impl Into<String>,
    #[default(BTreeMap::new())] headers: BTreeMap<String, String>,
    #[default(false)] is_for_main_frame: bool,
    #[default(false)] is_redirect: bool,
    #[default("GET".to_string())] method: String,
) -> WebRequest {
    WebRequest { url: url.into(), headers, is_for_main_frame, is_redirect, method }
}

/// What a [`RequestInterceptor`](crate::RequestInterceptor) makes of a navigation (compose-webview-multiplatform's
/// sealed `WebRequestInterceptResult`): let it go, stop it, or load another request instead.
///
/// Kotlin: `WebRequestInterceptResult`
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WebRequestInterceptResult {
    /// Kotlin: `WebRequestInterceptResult.Allow`
    Allow,
    /// Kotlin: `WebRequestInterceptResult.Reject`
    Reject,
    /// Kotlin: `WebRequestInterceptResult.Modify(request: WebRequest)`
    Modify(WebRequest),
}

/// A call from the page (compose-webview-multiplatform's `JsMessage`): `window.kmpJsBridge.callNative(methodName,
/// params, callback)`, its params a string (JSON as a rule), its callback's id (-1: none).
///
/// Kotlin: `JsMessage(callbackId: Int, methodName: String, params: String)`
#[derive(Clone, Debug, PartialEq, Eq, KotlinProperties)]
pub struct JsMessage {
    pub callback_id: i32,
    pub method_name: String,
    pub params: String,
}

impl Default for JsMessage {
    fn default() -> Self {
        JsMessage { callback_id: -1, method_name: String::new(), params: String::new() }
    }
}

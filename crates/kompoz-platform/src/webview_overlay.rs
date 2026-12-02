//! What the WebView's overlay engines share (Windows' WebView2, macOS's WKWebView: a view of the platform's laid over
//! the window, the page talking to the app through one message channel of the engine's): the scripts each page is
//! given — the JS bridge (`window.<name>.callNative`, compose-webview-multiplatform's, as C++'s WPE engine injects
//! it), the console's capture, the scroll's tracking —, what the page's messages say, a saved session's bytes, a
//! file's URL. Plain Rust, tested on every host.
//!
//! Every message of the page comes as one string through the engine's channel (`post`: WebView2's
//! `window.chrome.webview.postMessage`, WKWebView's `window.webkit.messageHandlers.kompoz.postMessage`), its first
//! character saying whose it is: `b` the bridge's (the call's JSON), `c` the console's (`{level, content, sourceId,
//! lineNumber}`), `s` the scroll's (`{x, y}`), `k` the cursor's (its CSS name). One channel rather than one each:
//! WebView2 has only the one.

use kompoz_graphics::IntRect;
use kompoz_webview::engine::visible_parts;
use kompoz_webview::json::{JsonValue, quoted};
use std::path::Path;

/// A message of the page, by whose it is.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum PageMessage {
    /// A call to the JS bridge (`{methodName, params, callbackId}`), as the bridge's handlers take it.
    Bridge(String),
    /// A console message: its level (log, info, warn, error, debug), its text, where it was called.
    Console { level: String, content: String, source_id: Option<String>, line_number: i32 },
    /// The page's scroll now, px.
    Scroll(i32, i32),
    /// The mouse pointer's look the page now asks for where the mouse is: a CSS `cursor` keyword
    /// (`kompoz_webview::engine::pointer_icon_of_css` makes it the WebView's hover icon).
    Cursor(String),
}

/// What the page's message `text` is (none: not one of the scripts').
pub(crate) fn page_message(text: &str) -> Option<PageMessage> {
    let mut chars = text.chars();
    let kind = chars.next()?;
    let rest = chars.as_str();
    match kind {
        'b' => Some(PageMessage::Bridge(rest.to_string())),
        'c' => {
            let v = JsonValue::parse(rest).ok()?;
            let level = v.get("level").and_then(JsonValue::as_str).unwrap_or("log").to_string();
            let content = v.get("content").and_then(JsonValue::as_str).unwrap_or("").to_string();
            let source_id = v.get("sourceId").and_then(JsonValue::as_str).map(str::to_string);
            let line_number = v.get("lineNumber").and_then(JsonValue::as_i64).unwrap_or(0) as i32;
            Some(PageMessage::Console { level, content, source_id, line_number })
        }
        's' => {
            let v = JsonValue::parse(rest).ok()?;
            let x = v.get("x").and_then(JsonValue::as_i64).unwrap_or(0) as i32;
            let y = v.get("y").and_then(JsonValue::as_i64).unwrap_or(0) as i32;
            Some(PageMessage::Scroll(x, y))
        }
        'k' => Some(PageMessage::Cursor(rest.to_string())),
        _ => None,
    }
}

/// The JS bridge as `window.<name>` (C++'s WPE engine's, compose-webview-multiplatform's): `callNative(methodName,
/// params, callback)` posts the call (its callback kept by its id), `onCallback(id, data)` is how the app answers;
/// `post` is the engine's channel's function. Made once per page (a page that has it keeps its callbacks).
pub(crate) fn bridge_script(name: &str, post: &str) -> String {
    format!(
        r#"(function () {{ var name = {name};
if (typeof window[name] === 'undefined') {{
    var bridge = window[name] = {{
        callbacks: {{}},
        callbackId: 0,
        callNative: function (methodName, params, callback) {{
            var message = {{ methodName: methodName, params: params, callbackId: callback ? bridge.callbackId++ : -1 }};
            if (callback) bridge.callbacks[message.callbackId] = callback;
            bridge.postMessage(JSON.stringify(message));
        }},
        onCallback: function (callbackId, data) {{
            var callback = bridge.callbacks[callbackId];
            if (callback) {{
                callback(data);
                delete bridge.callbacks[callbackId];
            }}
        }}
    }};
}}
window[name].postMessage = function (message) {{ {post}('b' + message); }};
}})();"#,
        name = quoted(name),
    )
}

/// The console's capture (C++'s WPE engine's): `log`, `info`, `warn`, `error` and `debug` (each still the
/// console's) and the uncaught errors, posted with where they were called. Once per page.
pub(crate) fn console_script(post: &str) -> String {
    format!(
        r#"(function () {{
    if (window.__kompozConsole) return;
    window.__kompozConsole = true;
    function post(level, content, source, line) {{
        try {{
            {post}('c' + JSON.stringify({{ level: level, content: content, sourceId: source, lineNumber: line }}));
        }} catch (e) {{}}
    }}
    function text(a) {{
        if (typeof a === 'string') return a;
        try {{ var s = JSON.stringify(a); return s === undefined ? String(a) : s; }} catch (e) {{ return String(a); }}
    }}
    ['log', 'info', 'warn', 'error', 'debug'].forEach(function (level) {{
        var original = console[level];
        console[level] = function () {{
            // (the caller's frame: the second of the stack, after Chromium's "Error" heading where it has one)
            var lines = ((new Error()).stack || '').split('\n');
            if (lines.length && !/:\d+:\d+\)?$/.test(lines[0])) lines.shift();
            var where = lines[1] || '';
            var m = /\(?([^@( ]*):(\d+):\d+\)?$/.exec(where);
            post(level, Array.prototype.map.call(arguments, text).join(' '), m ? m[1] : null, m ? parseInt(m[2], 10) : 0);
            return original.apply(console, arguments);
        }};
    }});
    window.addEventListener('error', function (e) {{ post('error', 'Uncaught ' + e.message, e.filename || null, e.lineno || 0); }});
}})();"#
    )
}

/// The page's scroll posted as it changes (once a frame at most), for a session saved with it.
pub(crate) fn scroll_script(post: &str) -> String {
    format!(
        r#"(function () {{
    if (window.__kompozScroll) return;
    window.__kompozScroll = true;
    var pending = false;
    window.addEventListener('scroll', function () {{
        if (pending) return;
        pending = true;
        requestAnimationFrame(function () {{
            pending = false;
            {post}('s' + JSON.stringify({{ x: Math.round(window.scrollX), y: Math.round(window.scrollY) }}));
        }});
    }}, {{ passive: true }});
}})();"#
    )
}

/// The page's cursor posted as it changes under the mouse, for an engine whose view sets the platform's cursor
/// itself while the app's view sets it too from the WebView's hover icon (WKWebView: both must say the same). Given
/// to every frame: a frame's document sees the mouse only while it is over it, so each reports its own cursor, a
/// frame forgets the one it reported as the mouse leaves it, and a parent its own as the mouse enters a child frame
/// (it reports again as the mouse comes back). The computed `cursor` (its last keyword, after an image's `url(..)`
/// fallbacks); `auto` as the browser shows it (WebKit's `EventHandler::selectCursor`): a hand over a link (or an
/// image's submit button) that isn't editable — WebKit's style sheet gives links `cursor: auto`, the hand being its
/// event handler's own choice, so the computed style alone never says it —, text over an editable field or over
/// text, the default elsewhere. Also asked by the engine at a point (`cursor_at_script`, the main frame's
/// `__kompozCursorAt`: the element there, as the mouse's moves over the app's view reach the WebView), so that the
/// WebView's hover icon follows the app's own mouse whether or not the page hears it (WebKit gives a page its moves
/// only in the key window of the active app, and only from AppKit's own tracking of the mouse).
pub(crate) fn cursor_script(post: &str) -> String {
    format!(
        r#"(function () {{
    if (window.__kompozCursor) return;
    window.__kompozCursor = true;
    var last = null;
    function editable(t) {{
        if (t.isContentEditable) return true;
        var name = t.nodeName;
        if (name === 'TEXTAREA') return !t.disabled;
        if (name !== 'INPUT' || t.disabled) return false;
        return ['button', 'checkbox', 'color', 'file', 'hidden', 'image', 'radio', 'range', 'reset', 'submit']
            .indexOf((t.type || 'text').toLowerCase()) < 0;
    }}
    function overText(e, t) {{
        if (getComputedStyle(t).userSelect === 'none') return false;
        var r = document.caretRangeFromPoint ? document.caretRangeFromPoint(e.clientX, e.clientY) : null;
        if (!r || r.startContainer.nodeType !== 3) return false;
        // (the caret's text: over it only if one of its lines' boxes holds the point)
        var all = document.createRange();
        all.selectNodeContents(r.startContainer);
        var boxes = all.getClientRects();
        for (var i = 0; i < boxes.length; i++) {{
            var b = boxes[i];
            if (e.clientX >= b.left && e.clientX < b.right && e.clientY >= b.top && e.clientY < b.bottom) return true;
        }}
        return false;
    }}
    function link(t) {{
        if (t.isContentEditable) return false;
        if (t.nodeName === 'INPUT') return (t.type || '').toLowerCase() === 'image';
        try {{ return !!t.closest(':any-link'); }} catch (x) {{ return !!t.closest('a[href], area[href]'); }}
    }}
    function report(e) {{
        var t = e.target;
        if (t && t.nodeType !== 1) t = t.parentElement;
        if (!t) return;
        if (t.nodeName === 'IFRAME' || t.nodeName === 'FRAME') {{ last = null; return; }}
        var c = (getComputedStyle(t).cursor || 'auto').split(',').pop().trim();
        if (c === 'auto') c = link(t) ? 'pointer' : editable(t) || overText(e, t) ? 'text' : 'default';
        if (c === last) return;
        last = c;
        try {{ {post}('k' + c); }} catch (x) {{}}
    }}
    window.__kompozCursorAt = function (x, y) {{
        // (the view's point, CSS px of the page unzoomed by a pinch: the layout viewport's client point)
        var v = window.visualViewport;
        var cx = v ? v.offsetLeft + x / v.scale : x, cy = v ? v.offsetTop + y / v.scale : y;
        report({{ target: document.elementFromPoint(cx, cy), clientX: cx, clientY: cy }});
    }};
    document.addEventListener('mousemove', report, {{ capture: true, passive: true }});
    document.addEventListener('mouseover', report, {{ capture: true, passive: true }});
    document.addEventListener('mouseout', function (e) {{ if (!e.relatedTarget) last = null; }}, {{ capture: true, passive: true }});
}})();"#
    )
}

/// The page's cursor at (`x`, `y`) of its view, CSS px (`cursor_script`'s report, if it differs from the last one).
pub(crate) fn cursor_at_script(x: f64, y: f64) -> String {
    format!("window.__kompozCursorAt && window.__kompozCursorAt({x}, {y}); 0")
}

/// What an overlay engine's view shows of the page's `visible` part with `covered` drawn over it by the app (px
/// from the page's top left): none while all of it shows (nothing covers it: no mask), else the parts left, px from
/// the visible part's top left (where the view's own space starts; empty: none of it shows).
pub(crate) fn shown_parts(visible: IntRect, covered: &[IntRect]) -> Option<Vec<IntRect>> {
    let parts = visible_parts(visible, covered);
    if parts.len() == 1 && parts[0] == visible {
        return None;
    }
    let (x, y) = (visible.left, visible.top);
    Some(parts.into_iter().map(|p| IntRect::new(p.left - x, p.top - y, p.right - x, p.bottom - y)).collect())
}

/// The web's iframe told what shows of it (web.js's `covered` option): "" all of it, "-" none, else its parts
/// ("left,top,right,bottom", `;` between).
pub(crate) fn covered_option(parts: Option<&[IntRect]>) -> String {
    match parts {
        None => String::new(),
        Some([]) => "-".into(),
        Some(parts) => {
            parts.iter().map(|p| format!("{},{},{},{}", p.left, p.top, p.right, p.bottom)).collect::<Vec<_>>().join(";")
        }
    }
}

/// The page scrolled to (`x`, `y`) px (a restored session's, once it has loaded).
pub(crate) fn scroll_to_script(x: i32, y: i32) -> String {
    format!("window.scrollTo({x}, {y})")
}

/// A WebView's saved session as an overlay engine keeps it (what its engine can give: WKWebView's interaction state
/// is the whole history; WebView2 has none to give, so its page alone — a URL, or the HTML it was given).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Session {
    /// A page by its URL.
    Url(String),
    /// HTML shown as data (and the base URL it was shown at).
    Data { data: String, base_url: Option<String> },
    /// The engine's own state (WKWebView's `interactionState`, archived).
    Engine(Vec<u8>),
}

const MAGIC: &[u8] = b"KWVS1";

impl Session {
    /// Its bytes: the magic, its kind, its fields (each a u32 length, little-endian, then the bytes).
    pub(crate) fn encode(&self) -> Vec<u8> {
        let mut out = MAGIC.to_vec();
        let field = |out: &mut Vec<u8>, bytes: &[u8]| {
            out.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
            out.extend_from_slice(bytes);
        };
        match self {
            Session::Url(url) => {
                out.push(0);
                field(&mut out, url.as_bytes());
            }
            Session::Data { data, base_url } => {
                out.push(1);
                field(&mut out, data.as_bytes());
                if let Some(base) = base_url {
                    field(&mut out, base.as_bytes());
                }
            }
            Session::Engine(state) => {
                out.push(2);
                field(&mut out, state);
            }
        }
        out
    }

    /// A session of its bytes (none: not one of ours).
    pub(crate) fn decode(bytes: &[u8]) -> Option<Session> {
        let rest = bytes.strip_prefix(MAGIC)?;
        let (&kind, mut rest) = rest.split_first()?;
        let mut fields = Vec::new();
        while !rest.is_empty() {
            let (len, tail) = rest.split_at_checked(4)?;
            let len = u32::from_le_bytes(len.try_into().ok()?) as usize;
            let (field, tail) = tail.split_at_checked(len)?;
            fields.push(field);
            rest = tail;
        }
        let text = |b: &[u8]| String::from_utf8(b.to_vec()).ok();
        match (kind, fields.as_slice()) {
            (0, [url]) => Some(Session::Url(text(url)?)),
            (1, [data]) => Some(Session::Data { data: text(data)?, base_url: None }),
            (1, [data, base]) => Some(Session::Data { data: text(data)?, base_url: Some(text(base)?) }),
            (2, [state]) => Some(Session::Engine(state.to_vec())),
            _ => None,
        }
    }
}

/// A `WebContent.File`'s path as the engine loads it: as it is if absolute, else from the working directory.
pub(crate) fn file_path(name: &str) -> std::path::PathBuf {
    let path = Path::new(name);
    if path.is_absolute() {
        path.to_path_buf()
    } else {
        std::env::current_dir().map(|d| d.join(path)).unwrap_or_else(|_| path.to_path_buf())
    }
}

#[cfg_attr(all(target_os = "macos", not(test)), allow(dead_code))] // (macOS: NSURL's own)
/// A file's `file://` URL: its path's bytes percent-encoded but for the unreserved and `/`; a Windows path's
/// backslashes as slashes, its drive (`C:`) after a third slash.
pub(crate) fn file_url(path: &str) -> String {
    let slashed = path.replace('\\', "/");
    let mut out = String::from("file://");
    if !slashed.starts_with('/') {
        out.push('/');
    }
    for (i, b) in slashed.bytes().enumerate() {
        let drive_colon = i == 1 && b == b':' && slashed.as_bytes()[0].is_ascii_alphabetic();
        if b.is_ascii_alphanumeric() || b"-._~/".contains(&b) || drive_colon {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{b:02X}"));
        }
    }
    out
}

/// A URL's host (`https://user@example.com:8080/a` → `example.com`; empty if it has none).
pub(crate) fn host_of(url: &str) -> String {
    let Some((_, rest)) = url.split_once("://") else { return String::new() };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
    let host = authority.rsplit('@').next().unwrap_or("");
    if let Some(v6) = host.strip_prefix('[') {
        return v6.split(']').next().unwrap_or("").to_string();
    }
    host.split(':').next().unwrap_or("").to_lowercase()
}

/// A cookie's expiry as seconds since the epoch (what the engines take): its date, or now and its max age; none: a
/// session's cookie.
pub(crate) fn cookie_expiry(cookie: &kompoz_webview::Cookie, now_seconds: i64) -> Option<i64> {
    if cookie.is_session_only {
        return None;
    }
    match (cookie.max_age, cookie.expires_date) {
        (Some(age), _) => Some(now_seconds + age),
        (None, Some(at)) => Some(at),
        (None, None) => None,
    }
}

#[cfg_attr(all(windows, not(test)), allow(dead_code))] // (Windows: WebView2's cookie manager matches them itself)
/// Whether a cookie of `domain`, `path` (secure only: `secure`) is sent to `url`, as RFC 6265 matches them (a
/// store that gives all of its cookies, WKHTTPCookieStore's, asked for a URL's).
pub(crate) fn cookie_matches(url: &str, domain: &str, path: &str, secure: bool) -> bool {
    let host = host_of(url);
    let domain = domain.trim_start_matches('.').to_lowercase();
    let domain_matches = host == domain || host.strip_suffix(domain.as_str()).is_some_and(|h| h.ends_with('.'));
    let url_path = url
        .split_once("://")
        .map(|(_, rest)| rest.split(['?', '#']).next().unwrap_or(""))
        .and_then(|rest| rest.find('/').map(|i| &rest[i..]))
        .unwrap_or("/");
    let path = if path.is_empty() { "/" } else { path };
    let path_matches = url_path == path
        || url_path.strip_prefix(path).is_some_and(|rest| path.ends_with('/') || rest.starts_with('/'));
    domain_matches && path_matches && (!secure || url.starts_with("https:"))
}

/// Seconds since the epoch now.
pub(crate) fn now_seconds() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// A `WebContent.Post`'s body as the engine sends it, and its type (a form's, as Android's `postUrl` sends it).
pub(crate) const POST_CONTENT_TYPE: &str = "application/x-www-form-urlencoded";

/// Values that live on the thread that made them, handed across where a `Send` is asked of them though only that
/// thread uses them (a navigation's decision, which the WebView makes on the UI thread): taken there, or never; one
/// dropped elsewhere is leaked rather than dropped off its thread.
pub(crate) struct OnThread<T> {
    value: std::mem::ManuallyDrop<T>,
    thread: std::thread::ThreadId,
}

// SAFETY: the value is reached only on the thread that made it (`take` checks it; `Drop` leaks it elsewhere).
#[allow(unsafe_code)]
unsafe impl<T> Send for OnThread<T> {}

impl<T> OnThread<T> {
    pub(crate) fn new(value: T) -> OnThread<T> {
        OnThread { value: std::mem::ManuallyDrop::new(value), thread: std::thread::current().id() }
    }

    /// The value, lent on its thread (none elsewhere): what a handler `Send` must be called with keeps (WinRT's,
    /// which its thread's dispatcher queue calls).
    pub(crate) fn get(&self) -> Option<&T> {
        (std::thread::current().id() == self.thread).then(|| &*self.value)
    }

    /// The value, on its thread (none elsewhere: it is leaked there).
    pub(crate) fn take(self) -> Option<T> {
        let mut this = std::mem::ManuallyDrop::new(self);
        if std::thread::current().id() != this.thread {
            return None;
        }
        // SAFETY: taken once: `this` is never dropped (ManuallyDrop), so the value isn't dropped twice.
        #[allow(unsafe_code)]
        Some(unsafe { std::mem::ManuallyDrop::take(&mut this.value) })
    }
}

impl<T> Drop for OnThread<T> {
    fn drop(&mut self) {
        if std::thread::current().id() == self.thread {
            // SAFETY: dropped once, here, on its own thread.
            #[allow(unsafe_code)]
            unsafe {
                std::mem::ManuallyDrop::drop(&mut self.value)
            };
        }
    }
}

/// A `Cookie` request header's text ("a=1; b=2", as android.webkit.CookieManager gives a URL's) as cookies.
pub(crate) fn cookie_header(text: &str) -> Vec<kompoz_webview::Cookie> {
    text.split(';')
        .map(str::trim)
        .filter(|p| !p.is_empty())
        .map(|pair| {
            let (name, value) = pair.split_once('=').unwrap_or((pair, ""));
            kompoz_webview::Cookie::new(name, value)
        })
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_cookie_header_is_its_cookies() {
        let cookies = super::cookie_header("a=1; b=x=y;  c");
        let pairs: Vec<(String, String)> = cookies.into_iter().map(|c| (c.name, c.value)).collect();
        assert_eq!(pairs, [("a".into(), "1".into()), ("b".into(), "x=y".into()), ("c".into(), String::new())]);
    }

    use super::*;

    #[test]
    fn messages_by_whose_they_are() {
        assert_eq!(
            page_message(r#"b{"methodName":"m","params":"{}","callbackId":0}"#),
            Some(PageMessage::Bridge(r#"{"methodName":"m","params":"{}","callbackId":0}"#.to_string()))
        );
        assert_eq!(
            page_message(r#"c{"level":"warn","content":"a b","sourceId":"https://x/a.js","lineNumber":12}"#),
            Some(PageMessage::Console {
                level: "warn".into(),
                content: "a b".into(),
                source_id: Some("https://x/a.js".into()),
                line_number: 12
            })
        );
        assert_eq!(
            page_message(r#"c{"level":"log","content":"x","sourceId":null,"lineNumber":0}"#),
            Some(PageMessage::Console { level: "log".into(), content: "x".into(), source_id: None, line_number: 0 })
        );
        assert_eq!(page_message(r#"s{"x":3,"y":420}"#), Some(PageMessage::Scroll(3, 420)));
        assert_eq!(page_message("kpointer"), Some(PageMessage::Cursor("pointer".into())));
        assert_eq!(page_message(""), None);
        assert_eq!(page_message("zzz"), None);
        assert_eq!(page_message("cnot json"), None);
    }

    #[test]
    fn the_scripts_post_through_the_channel() {
        let b = bridge_script("kmp\"Bridge", "window.chrome.webview.postMessage");
        assert!(b.contains(r#"var name = "kmp\"Bridge";"#), "{b}");
        assert!(b.contains("window.chrome.webview.postMessage('b' + message)"));
        assert!(console_script("P").contains("P('c' + JSON.stringify("));
        assert!(scroll_script("P").contains("P('s' + JSON.stringify("));
        assert_eq!(scroll_to_script(0, 250), "window.scrollTo(0, 250)");
        let k = cursor_script("P");
        assert!(k.contains("P('k' + c)"), "{k}");
        // (a link's hand its own: WebKit computes `auto` for one)
        assert!(k.contains("closest(':any-link')") && k.contains("link(t) ? 'pointer'"), "{k}");
        // (asked at a point too: the element there, reported as a move over it is)
        assert!(k.contains("window.__kompozCursorAt = function (x, y) {"), "{k}");
        assert!(k.contains("report({ target: document.elementFromPoint(cx, cy), clientX: cx, clientY: cy })"), "{k}");
        assert_eq!(cursor_at_script(60.0, 30.5), "window.__kompozCursorAt && window.__kompozCursorAt(60, 30.5); 0");
        // (one script: the format's braces all doubled, so balanced in what it makes)
        assert_eq!(k.matches('{').count(), k.matches('}').count());
        assert!(k.starts_with("(function () {") && k.ends_with("})();"));
    }

    #[test]
    fn what_shows_of_an_overlay() {
        let visible = IntRect::new(0, 100, 300, 250);
        // (nothing over it, or only what's outside it: all of it, no mask)
        assert_eq!(shown_parts(visible, &[]), None);
        assert_eq!(shown_parts(visible, &[IntRect::new(0, 0, 300, 100)]), None);
        // (all of it covered: nothing)
        assert_eq!(shown_parts(visible, &[IntRect::new(0, 0, 400, 400)]), Some(Vec::new()));
        // (a box over its middle: the rest, from the visible part's top left, as much as all of it less the box)
        let parts = shown_parts(visible, &[IntRect::new(200, 120, 260, 160)]).unwrap();
        let area = |r: &IntRect| (r.right - r.left) * (r.bottom - r.top);
        assert_eq!(parts.iter().map(area).sum::<i32>(), 300 * 150 - 60 * 40);
        for p in &parts {
            assert!(p.left >= 0 && p.top >= 0 && p.right <= 300 && p.bottom <= 150, "{p:?}");
            assert!(p.right <= 200 || p.left >= 260 || p.bottom <= 20 || p.top >= 60, "{p:?} overlaps the box");
        }
        assert_eq!(covered_option(None), "");
        assert_eq!(covered_option(Some(&[])), "-");
        assert_eq!(
            covered_option(Some(&[IntRect::new(0, 0, 300, 20), IntRect::new(260, 20, 300, 60)])),
            "0,0,300,20;260,20,300,60"
        );
    }

    #[test]
    fn sessions_round_trip() {
        for s in [
            Session::Url("https://example.com/a?b".into()),
            Session::Data { data: "<p>ü\n</p>".into(), base_url: None },
            Session::Data { data: String::new(), base_url: Some("https://e.com/".into()) },
            Session::Engine(vec![0, 1, 2, 255]),
        ] {
            assert_eq!(Session::decode(&s.encode()), Some(s));
        }
        assert_eq!(Session::decode(b"other"), None);
        let mut cut = Session::Url("https://example.com".into()).encode();
        cut.pop();
        assert_eq!(Session::decode(&cut), None);
    }

    #[test]
    fn file_urls() {
        assert_eq!(file_url("/tmp/a b/ü.html"), "file:///tmp/a%20b/%C3%BC.html");
        assert_eq!(file_url(r"C:\Users\x\page #1.html"), "file:///C:/Users/x/page%20%231.html");
    }

    #[test]
    fn hosts() {
        assert_eq!(host_of("https://user@Example.com:8080/a?b"), "example.com");
        assert_eq!(host_of("http://[::1]:80/"), "::1");
        assert_eq!(host_of("about:blank"), "");
    }

    #[test]
    fn cookies_matched_to_urls() {
        assert!(cookie_matches("https://www.example.com/a/b", ".example.com", "/", false));
        assert!(cookie_matches("https://example.com/a/b", "example.com", "/a", true));
        assert!(!cookie_matches("https://example.com/a", "example.com", "/a/", false));
        assert!(cookie_matches("https://example.com/a/", "example.com", "/a/", false));
        assert!(!cookie_matches("https://example.com/ab", "example.com", "/a", false));
        assert!(!cookie_matches("https://badexample.com/", "example.com", "/", false));
        assert!(!cookie_matches("http://example.com/", "example.com", "/", true));
        assert!(cookie_matches("https://example.com", "example.com", "/", false));
    }

    #[test]
    fn cookie_expiries() {
        let mut c = kompoz_webview::Cookie::new("a", "b");
        assert_eq!(cookie_expiry(&c, 100), None);
        c.expires_date = Some(5000);
        assert_eq!(cookie_expiry(&c, 100), Some(5000));
        c.max_age = Some(60);
        assert_eq!(cookie_expiry(&c, 100), Some(160));
        c.is_session_only = true;
        assert_eq!(cookie_expiry(&c, 100), None);
    }

    #[test]
    fn on_thread_values_stay_there() {
        let v = OnThread::new(std::rc::Rc::new(5));
        assert_eq!(v.take().map(|r| *r), Some(5));
        let elsewhere = OnThread::new(std::rc::Rc::new(6));
        let taken = std::thread::spawn(move || elsewhere.take().is_some()).join().unwrap();
        assert!(!taken);
    }
}

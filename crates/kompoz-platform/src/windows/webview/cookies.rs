//! The WebViews' cookies on Windows: WebView2's cookie manager (the profile's, which every WebView of the app
//! shares). WebView2 gives one only through a WebView, so the store has one of its own: a controller over a hidden
//! window, made at the first call (the calls before it is there wait for it, in order) and kept for the app's life.

#![allow(unsafe_code)]

use super::com::*;
use super::{bool_of, interface_of, loader, string_of, wide};
use crate::webview_overlay::{cookie_expiry, host_of, now_seconds};
use ::windows::Win32::Foundation::HWND;
use ::windows::Win32::UI::WindowsAndMessaging as wm;
use ::windows_core::{HRESULT, Interface, PCWSTR};
use kompoz_webview::engine::WebCookieStore;
use kompoz_webview::{Cookie, HTTPCookieSameSitePolicy};
use std::cell::RefCell;

type Waiting = Box<dyn FnOnce(Option<&ICoreWebView2CookieManager>)>;

enum Host {
    Unstarted,
    Waiting(Vec<Waiting>),
    /// The manager, and the controller and window it is had through (kept).
    Ready(ICoreWebView2CookieManager, #[allow(dead_code)] ICoreWebView2Controller),
    Failed,
}

kompoz_runtime::tls::thread_local! {
    static HOST: RefCell<Host> = const { RefCell::new(Host::Unstarted) };
}

/// `f` with the cookie manager once there is one (none: WebView2 can't be had here).
fn with_manager(f: impl FnOnce(Option<&ICoreWebView2CookieManager>) + 'static) {
    let start = HOST.with(|h| {
        let mut host = h.borrow_mut();
        match &mut *host {
            Host::Ready(manager, _) => {
                let manager = manager.clone();
                drop(host);
                f(Some(&manager));
                false
            }
            Host::Failed => {
                drop(host);
                f(None);
                false
            }
            Host::Waiting(waiting) => {
                waiting.push(Box::new(f));
                false
            }
            Host::Unstarted => {
                *host = Host::Waiting(vec![Box::new(f)]);
                true
            }
        }
    });
    if start {
        start_host();
    }
}

fn settle(result: Option<(ICoreWebView2CookieManager, ICoreWebView2Controller)>) {
    let waiting = HOST.with(|h| {
        let next = match &result {
            Some((m, c)) => Host::Ready(m.clone(), c.clone()),
            None => Host::Failed,
        };
        match std::mem::replace(&mut *h.borrow_mut(), next) {
            Host::Waiting(w) => w,
            _ => Vec::new(),
        }
    });
    for f in waiting {
        f(result.as_ref().map(|(m, _)| m));
    }
}

/// The hidden window and its controller made, the manager had of it.
fn start_host() {
    let class = wide("Static");
    // SAFETY: a hidden window of the system's static class (it needs no procedure of ours), the UI thread's, kept
    // for the app's life.
    let window = unsafe {
        wm::CreateWindowExW(
            wm::WS_EX_TOOLWINDOW,
            PCWSTR(class.as_ptr()),
            PCWSTR::null(),
            wm::WS_POPUP,
            0,
            0,
            1,
            1,
            None,
            None,
            None,
            None,
        )
    };
    let Ok(window) = window else { return settle(None) };
    loader::with_environment(move |env| {
        let Ok(env) = env else { return settle(None) };
        make_controller(env, window);
    });
}

fn make_controller(env: &ICoreWebView2Environment, window: HWND) {
    let handler = ControllerCompleted::make(move |code, result| {
        // SAFETY: the controller WebView2 hands the handler, borrowed for the call: cloned (AddRef) to keep.
        let controller = (code.is_ok() && !result.is_null())
            .then(|| unsafe { ICoreWebView2Controller::from_raw_borrowed(&result) }.cloned())
            .flatten();
        let manager = controller.as_ref().and_then(|c| {
            // SAFETY: out pointers of the interfaces' types.
            let web = interface_of::<ICoreWebView2>(|out| unsafe { c.get_CoreWebView2(out) })?;
            let web2 = web.cast::<ICoreWebView2_2>().ok()?;
            // SAFETY: as above.
            interface_of::<ICoreWebView2CookieManager>(|out| unsafe { web2.get_CookieManager(out) })
        });
        settle(manager.zip(controller));
        HRESULT(0)
    });
    // SAFETY: the window is the store's; the handler is AddRef'ed by WebView2.
    if unsafe { env.CreateCoreWebView2Controller(window, handler.as_raw()) }.is_err() {
        settle(None);
    }
}

/// A cookie of WebView2's as the WebView's.
fn cookie_of(c: &ICoreWebView2Cookie) -> Cookie {
    // SAFETY (each): properties of the cookie's, its out strings taken.
    let text = |get: &dyn Fn(*mut ::windows_core::PWSTR) -> HRESULT| string_of(get).unwrap_or_default();
    // SAFETY: as above.
    let mut cookie = Cookie::new(text(&|p| unsafe { c.get_Name(p) }), text(&|p| unsafe { c.get_Value(p) }));
    // SAFETY: as above.
    cookie.domain = Some(text(&|p| unsafe { c.get_Domain(p) })).filter(|d| !d.is_empty());
    // SAFETY: as above.
    cookie.path = Some(text(&|p| unsafe { c.get_Path(p) })).filter(|p| !p.is_empty());
    // SAFETY: as above.
    cookie.is_session_only = bool_of(|b| unsafe { c.get_IsSession(b) });
    let mut expires = -1.0;
    // SAFETY: as above.
    let _ = unsafe { c.get_Expires(&mut expires) };
    cookie.expires_date = (!cookie.is_session_only && expires >= 0.0).then_some(expires as i64);
    let mut same_site = -1;
    // SAFETY: as above.
    let _ = unsafe { c.get_SameSite(&mut same_site) };
    cookie.same_site = match same_site {
        COOKIE_SAME_SITE_NONE => Some(HTTPCookieSameSitePolicy::NONE),
        COOKIE_SAME_SITE_LAX => Some(HTTPCookieSameSitePolicy::LAX),
        COOKIE_SAME_SITE_STRICT => Some(HTTPCookieSameSitePolicy::STRICT),
        _ => None,
    };
    // SAFETY: as above.
    cookie.is_secure = Some(bool_of(|b| unsafe { c.get_IsSecure(b) }));
    // SAFETY: as above.
    cookie.is_http_only = Some(bool_of(|b| unsafe { c.get_IsHttpOnly(b) }));
    cookie
}

/// The cookies `url` is sent, to `done` (on the UI thread).
fn cookies_of(manager: &ICoreWebView2CookieManager, url: &str, done: impl FnOnce(Vec<ICoreWebView2Cookie>) + 'static) {
    let done = RefCell::new(Some(done));
    let handler = GetCookiesCompleted::make(move |code, result| {
        let mut cookies = Vec::new();
        if code.is_ok() && !result.is_null() {
            // SAFETY: the list WebView2 hands the handler, borrowed for the call.
            if let Some(list) = unsafe { ICoreWebView2CookieList::from_raw_borrowed(&result) } {
                let mut count = 0u32;
                // SAFETY: the list's methods, their out pointers of the interface's type.
                let _ = unsafe { list.get_Count(&mut count) };
                for i in 0..count {
                    // SAFETY: as above.
                    if let Some(c) = interface_of::<ICoreWebView2Cookie>(|out| unsafe { list.GetValueAtIndex(i, out) })
                    {
                        cookies.push(c);
                    }
                }
            }
        }
        if let Some(done) = done.borrow_mut().take() {
            done(cookies);
        }
        HRESULT(0)
    });
    let w = wide(url);
    // SAFETY: the URL lives through the call; the handler is AddRef'ed by WebView2.
    let _ = unsafe { manager.GetCookies(PCWSTR(w.as_ptr()), handler.as_raw()) };
}

/// WebView2's cookie store (the platform's [`WebCookieStore`]).
pub(super) struct WebView2Cookies;

impl WebCookieStore for WebView2Cookies {
    fn set(&self, url: &str, cookie: &Cookie, done: Box<dyn FnOnce() + Send>) {
        let (url, cookie) = (url.to_string(), cookie.clone());
        with_manager(move |manager| {
            if let Some(manager) = manager {
                let domain = cookie.domain.clone().unwrap_or_else(|| host_of(&url));
                let path = cookie.path.clone().unwrap_or_else(|| "/".to_string());
                let (n, v, d, p) = (wide(&cookie.name), wide(&cookie.value), wide(&domain), wide(&path));
                let made: Option<ICoreWebView2Cookie> = interface_of(|out| {
                    // SAFETY: the strings live through the call.
                    unsafe {
                        manager.CreateCookie(
                            PCWSTR(n.as_ptr()),
                            PCWSTR(v.as_ptr()),
                            PCWSTR(d.as_ptr()),
                            PCWSTR(p.as_ptr()),
                            out,
                        )
                    }
                });
                if let Some(c) = made {
                    let expires = cookie_expiry(&cookie, now_seconds()).map_or(-1.0, |at| at as f64);
                    let same_site = match cookie.same_site {
                        Some(HTTPCookieSameSitePolicy::NONE) => Some(COOKIE_SAME_SITE_NONE),
                        Some(HTTPCookieSameSitePolicy::LAX) => Some(COOKIE_SAME_SITE_LAX),
                        Some(HTTPCookieSameSitePolicy::STRICT) => Some(COOKIE_SAME_SITE_STRICT),
                        None => None,
                    };
                    // SAFETY: properties of the cookie's, then the manager's method with it alive.
                    unsafe {
                        let _ = c.put_Expires(expires);
                        if let Some(secure) = cookie.is_secure {
                            let _ = c.put_IsSecure(secure.into());
                        }
                        if let Some(http_only) = cookie.is_http_only {
                            let _ = c.put_IsHttpOnly(http_only.into());
                        }
                        if let Some(same_site) = same_site {
                            let _ = c.put_SameSite(same_site);
                        }
                        let _ = manager.AddOrUpdateCookie(c.as_raw());
                    }
                }
            }
            done();
        });
    }

    fn get(&self, url: &str, done: Box<dyn FnOnce(Vec<Cookie>) + Send>) {
        let url = url.to_string();
        with_manager(move |manager| match manager {
            Some(manager) => cookies_of(manager, &url, move |cookies| done(cookies.iter().map(cookie_of).collect())),
            None => done(Vec::new()),
        });
    }

    fn remove_all(&self, done: Box<dyn FnOnce() + Send>) {
        with_manager(move |manager| {
            if let Some(manager) = manager {
                // SAFETY: a method of the manager's.
                let _ = unsafe { manager.DeleteAllCookies() };
            }
            done();
        });
    }

    fn remove(&self, url: &str, done: Box<dyn FnOnce() + Send>) {
        let url = url.to_string();
        with_manager(move |manager| match manager {
            Some(manager) => remove_until_gone(manager.clone(), url, done, 4),
            None => done(),
        });
    }
}

/// Deletes `url`'s cookies and reads them again, until none is left (or `tries` rounds): WebView2's `DeleteCookie`
/// returns before the browser process has deleted it, and a read right after can still list one (CI saw "1 left"),
/// so the removal is done only once a read says so.
fn remove_until_gone(manager: ICoreWebView2CookieManager, url: String, done: Box<dyn FnOnce() + Send>, tries: u32) {
    let kept = manager.clone();
    cookies_of(&manager, &url.clone(), move |cookies| {
        if cookies.is_empty() || tries == 0 {
            done();
            return;
        }
        for c in &cookies {
            // SAFETY: a method of the manager's, the cookie alive through it.
            let _ = unsafe { kept.DeleteCookie(c.as_raw()) };
        }
        remove_until_gone(kept, url, done, tries - 1);
    });
}

//! The WebViews' cookies (compose-webview-multiplatform's `CookieManager`): one store for all of an app's WebViews,
//! the platform's ([`set_web_cookie_store`](crate::engine::set_web_cookie_store)); its calls suspend until the
//! store is done, in a coroutine (a `LaunchedEffect`'s, a scope's). Without a store: done at once, no cookies.

use crate::engine::web_cookie_store;
use crate::types::Cookie;
use parking_lot::Mutex;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
use std::task::{Context, Poll, Waker};

struct Slot<T> {
    value: Option<T>,
    waker: Option<Waker>,
}

/// What a store's call gives when it is done (from any thread), awaited.
pub(crate) struct CookieCall<T> {
    slot: Arc<Mutex<Slot<T>>>,
}

impl<T: Send + 'static> CookieCall<T> {
    /// A call `start`ed with what to call when it is done.
    fn new(start: impl FnOnce(Box<dyn FnOnce(T) + Send>)) -> CookieCall<T> {
        let slot = Arc::new(Mutex::new(Slot { value: None, waker: None }));
        let s = slot.clone();
        start(Box::new(move |value| {
            let waker = {
                let mut g = s.lock();
                g.value = Some(value);
                g.waker.take()
            };
            if let Some(w) = waker {
                w.wake();
            }
        }));
        CookieCall { slot }
    }
}

impl<T> Future for CookieCall<T> {
    type Output = T;
    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<T> {
        let mut g = self.slot.lock();
        match g.value.take() {
            Some(v) => Poll::Ready(v),
            None => {
                g.waker = Some(cx.waker().clone());
                Poll::Pending
            }
        }
    }
}

/// The WebViews' cookies (compose-webview-multiplatform's `CookieManager`): `state.cookie_manager()`, or
/// [`WebViewCookieManager`].
///
/// Kotlin: `CookieManager`
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CookieManager;

impl CookieManager {
    /// Sets `cookie` for `url` (a cookie without a domain: the URL's host; without a path: the whole site).
    ///
    /// Kotlin: `setCookie(url: String, cookie: Cookie)`
    pub async fn set_cookie(&self, url: impl Into<String>, cookie: Cookie) {
        let url = url.into();
        CookieCall::new(move |done| match web_cookie_store() {
            Some(store) => store.set(&url, &cookie, Box::new(move || done(()))),
            None => done(()),
        })
        .await
    }
    /// The cookies `url` is sent.
    ///
    /// Kotlin: `getCookies(url: String): List<Cookie>`
    pub async fn get_cookies(&self, url: impl Into<String>) -> Vec<Cookie> {
        let url = url.into();
        CookieCall::new(move |done| match web_cookie_store() {
            Some(store) => store.get(&url, done),
            None => done(Vec::new()),
        })
        .await
    }
    /// Removes every cookie.
    ///
    /// Kotlin: `removeAllCookies()`
    pub async fn remove_all_cookies(&self) {
        CookieCall::new(move |done| match web_cookie_store() {
            Some(store) => store.remove_all(Box::new(move || done(()))),
            None => done(()),
        })
        .await
    }
    /// Removes the cookies `url` is sent.
    ///
    /// Kotlin: `removeCookies(url: String)`
    pub async fn remove_cookies(&self, url: impl Into<String>) {
        let url = url.into();
        CookieCall::new(move |done| match web_cookie_store() {
            Some(store) => store.remove(&url, Box::new(move || done(()))),
            None => done(()),
        })
        .await
    }
}

/// The WebViews' cookies (compose-webview-multiplatform's `WebViewCookieManager()`).
///
/// Kotlin: `WebViewCookieManager(): CookieManager`
#[allow(non_snake_case)]
pub fn WebViewCookieManager() -> CookieManager {
    CookieManager
}

//! (stage 20) Android's `ContentResolver.call`: a method of another app's content provider called with a string and
//! a [`Bundle`], answered with a bundle — how an app talks to another app's local API on Android (Konrul's
//! `content://com.plyg.airlink.api`: one JSON request in the arg, one JSON answer in the bundle's `"response"`).
//!
//! ```text
//! val answer = withContext(Dispatchers.IO) {
//!     context.contentResolver.call(Uri.parse("content://com.plyg.airlink.api"), "request", line, null)
//! }?.getString("response")
//! ```
//!
//! [`Context::content_resolver`] gives the process's [`ContentResolver`] (Kotlin's `context.contentResolver`); its
//! [`call`](ContentResolver::call) throws as Android's does (Kotlin's exceptions: an `IllegalArgumentException` for an
//! authority no provider has, a `SecurityException` for one the app may not call, the provider's own exception), and
//! [`try_call`](ContentResolver::try_call) gives the same as a [`ContentResolverError`]. It blocks until the provider
//! answers — Android's binder call, which a provider may take seconds over — so an app calls it off the UI thread
//! (`withContext(Dispatchers.IO)`, a thread of its own); on the UI thread it works, as on Android, and holds the
//! frame until it returns.
//!
//! What a platform does is its [`PlatformContentResolver`] (the process's: [`set_content_resolver_backend`]). Android
//! (kompoz-platform's, through the core module's KompozContent): the app context's `ContentResolver.call(authority,
//! method, arg, extras)`, the bundles crossing JNI in kompoz-platform-sys's `bundle_wire` format. The desktops and
//! the web have no content providers: the call fails with an `UnsupportedOperationException` there (a local API is
//! reached through a Unix socket or a named pipe, `std`'s). A test sets a [`FakeContentProviders`].

use crate::configuration::Context;
use crate::uri::Uri;
use kompoz_lifecycle::Bundle;
use kompoz_runtime::SavedValue;
use std::collections::BTreeMap;
use std::fmt;
use std::sync::{Arc, Mutex, MutexGuard, RwLock};

/// A bundle's entries as they cross to the platform (a [`Bundle`]'s saved value's map: plain values, `Send`).
pub type BundleEntries = BTreeMap<String, SavedValue>;

/// Why a [`ContentResolver::try_call`] failed: what Android throws, its class and message ([`class`](Self::class),
/// [`message`](Self::message); `Display` writes them as Kotlin's `toString()` of the exception does).
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum ContentResolverError {
    /// No content provider has the authority (Android's `IllegalArgumentException: Unknown authority …`: the app
    /// isn't installed, or its provider isn't visible to this app — a `<queries>` entry in the manifest makes it
    /// so).
    UnknownAuthority(String),
    /// The URI has no authority (Android's `NullPointerException: authority`).
    NoAuthority,
    /// The provider refused the caller (Android's `SecurityException`: a permission the app doesn't hold, a provider
    /// not exported); its message.
    Security(String),
    /// The provider threw something else: its class (simple name: `IllegalStateException`) and message.
    Provider { class: String, message: String },
    /// This platform has no content providers (the desktops, the web: Kotlin's `UnsupportedOperationException`).
    Unsupported,
}

impl ContentResolverError {
    /// The class of the exception Android throws (simple name).
    pub fn class(&self) -> &str {
        match self {
            ContentResolverError::UnknownAuthority(_) => "IllegalArgumentException",
            ContentResolverError::NoAuthority => "NullPointerException",
            ContentResolverError::Security(_) => "SecurityException",
            ContentResolverError::Provider { class, .. } => class,
            ContentResolverError::Unsupported => "UnsupportedOperationException",
        }
    }

    /// The exception's message.
    pub fn message(&self) -> String {
        match self {
            ContentResolverError::UnknownAuthority(authority) => format!("Unknown authority {authority}"),
            ContentResolverError::NoAuthority => "authority".to_string(),
            ContentResolverError::Security(message) => message.clone(),
            ContentResolverError::Provider { message, .. } => message.clone(),
            ContentResolverError::Unsupported => {
                "ContentResolver.call: this platform has no content providers".to_string()
            }
        }
    }

    /// The error of an exception Java threw, by its class (a qualified name taken to its simple one) and message.
    pub fn of_exception(class: &str, message: &str) -> ContentResolverError {
        let simple = class.rsplit(['.', '$']).next().unwrap_or(class);
        match simple {
            "SecurityException" => ContentResolverError::Security(message.to_string()),
            "IllegalArgumentException" if message.starts_with("Unknown authority ") => {
                ContentResolverError::UnknownAuthority(message["Unknown authority ".len()..].to_string())
            }
            _ => ContentResolverError::Provider { class: simple.to_string(), message: message.to_string() },
        }
    }
}

impl fmt::Display for ContentResolverError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}: {}", self.class(), self.message())
    }
}

impl std::error::Error for ContentResolverError {}

/// What a platform does for [`ContentResolver`]: a provider's method called (`authority`'s provider, its `method`
/// with `arg` and `extras`), on the calling thread, blocking until it answers. Set for the process with
/// [`set_content_resolver_backend`].
pub trait PlatformContentResolver: Send + Sync {
    /// The provider's answer (none: it answered null), or what it threw.
    fn call(
        &self,
        authority: &str,
        method: &str,
        arg: Option<&str>,
        extras: Option<&BundleEntries>,
    ) -> Result<Option<BundleEntries>, ContentResolverError>;
}

static BACKEND: RwLock<Option<Arc<dyn PlatformContentResolver>>> = RwLock::new(None);

/// Sets the process's content resolver (the platform's, as the app starts; a test's [`FakeContentProviders`]);
/// none: the call is unsupported.
pub fn set_content_resolver_backend(backend: Option<Arc<dyn PlatformContentResolver>>) {
    *BACKEND.write().unwrap_or_else(|e| e.into_inner()) = backend;
}

/// The process's content resolver backend, if one is set.
pub fn content_resolver_backend() -> Option<Arc<dyn PlatformContentResolver>> {
    BACKEND.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// The app's way to other apps' content providers (Android's `android.content.ContentResolver`, a context's
/// `contentResolver`): here, their methods called ([`call`](Self::call)). The process's, the same from every
/// context; `Send` and `Copy`, so a background thread gets one and calls with it.
///
/// Kotlin: `android.content.ContentResolver`
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ContentResolver {
    _private: (),
}

impl Context {
    /// The app's content resolver (Android's `getContentResolver()`: Kotlin's `context.contentResolver`).
    pub fn content_resolver(&self) -> ContentResolver {
        ContentResolver::default()
    }
}

impl ContentResolver {
    /// The provider of `uri`'s authority's method `method`, called with `arg` and `extras`: what it answers (none:
    /// null). Blocks until it answers (call it off the UI thread). Throws as Android's does — a Kotlin exception:
    /// `IllegalArgumentException` (no provider has the authority), `SecurityException` (the provider refused the
    /// app), the provider's own, `UnsupportedOperationException` where there are no providers; [`try_call`]
    /// (Self::try_call) gives these as an error.
    ///
    /// Kotlin: `call(uri: Uri, method: String, arg: String?, extras: Bundle?): Bundle?`
    pub fn call(&self, uri: &Uri, method: &str, arg: Option<&str>, extras: Option<&Bundle>) -> Option<Bundle> {
        self.try_call(uri, method, arg, extras)
            .unwrap_or_else(|e| kompoz_runtime::kt::panic_kt(e.class(), &e.message()))
    }

    /// [`call`](Self::call) with what Android throws as an error.
    pub fn try_call(
        &self,
        uri: &Uri,
        method: &str,
        arg: Option<&str>,
        extras: Option<&Bundle>,
    ) -> Result<Option<Bundle>, ContentResolverError> {
        let authority = uri.get_authority().ok_or(ContentResolverError::NoAuthority)?;
        self.try_call_authority(&authority, method, arg, extras)
    }

    /// The provider of `authority`'s method `method` (Android's `call(authority, …)`, API 29), as [`call`]
    /// (Self::call).
    ///
    /// Kotlin: `call(authority: String, method: String, arg: String?, extras: Bundle?): Bundle?`
    pub fn call_authority(
        &self,
        authority: &str,
        method: &str,
        arg: Option<&str>,
        extras: Option<&Bundle>,
    ) -> Option<Bundle> {
        self.try_call_authority(authority, method, arg, extras)
            .unwrap_or_else(|e| kompoz_runtime::kt::panic_kt(e.class(), &e.message()))
    }

    /// [`call_authority`](Self::call_authority) with what Android throws as an error.
    pub fn try_call_authority(
        &self,
        authority: &str,
        method: &str,
        arg: Option<&str>,
        extras: Option<&Bundle>,
    ) -> Result<Option<Bundle>, ContentResolverError> {
        let backend = content_resolver_backend().ok_or(ContentResolverError::Unsupported)?;
        let entries = extras.map(entries_of);
        let answer = backend.call(authority, method, arg, entries.as_ref())?;
        Ok(answer.map(bundle_of))
    }
}

/// A bundle's entries.
pub fn entries_of(bundle: &Bundle) -> BundleEntries {
    bundle.to_saved_value().as_map().cloned().unwrap_or_default()
}

/// A bundle of `entries`.
pub fn bundle_of(entries: BundleEntries) -> Bundle {
    Bundle::from_saved_value(&SavedValue::Map(Arc::new(entries)))
}

/// A provider of a [`FakeContentProviders`]: its method called with the arg and the extras, its answer or what it
/// throws.
pub type FakeProvider =
    dyn Fn(&str, Option<&str>, Option<Bundle>) -> Result<Option<Bundle>, ContentResolverError> + Send + Sync;

/// A call a [`FakeContentProviders`] took.
#[derive(Clone, PartialEq, Debug)]
pub struct FakeProviderCall {
    pub authority: String,
    pub method: String,
    pub arg: Option<String>,
    pub extras: Option<BundleEntries>,
}

/// A test's content providers (the process's backend while it is set: [`set_content_resolver_backend`]): providers
/// by authority, each a function of the method, the arg and the extras, called on the calling thread; an authority
/// none has fails as Android's (`IllegalArgumentException: Unknown authority …`). It keeps the calls it took
/// ([`calls`](Self::calls)).
#[derive(Default)]
pub struct FakeContentProviders {
    providers: Mutex<Vec<(String, Arc<FakeProvider>)>>,
    calls: Mutex<Vec<FakeProviderCall>>,
}

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

impl FakeContentProviders {
    pub fn new() -> Arc<FakeContentProviders> {
        Arc::new(FakeContentProviders::default())
    }

    /// Adds `authority`'s provider (replacing one it had).
    pub fn add_provider(
        &self,
        authority: &str,
        provider: impl Fn(&str, Option<&str>, Option<Bundle>) -> Result<Option<Bundle>, ContentResolverError>
        + Send
        + Sync
        + 'static,
    ) {
        let mut providers = lock(&self.providers);
        providers.retain(|(a, _)| a != authority);
        providers.push((authority.to_string(), Arc::new(provider)));
    }

    /// The calls taken so far, in order.
    pub fn calls(&self) -> Vec<FakeProviderCall> {
        lock(&self.calls).clone()
    }
}

impl PlatformContentResolver for FakeContentProviders {
    fn call(
        &self,
        authority: &str,
        method: &str,
        arg: Option<&str>,
        extras: Option<&BundleEntries>,
    ) -> Result<Option<BundleEntries>, ContentResolverError> {
        lock(&self.calls).push(FakeProviderCall {
            authority: authority.to_string(),
            method: method.to_string(),
            arg: arg.map(str::to_string),
            extras: extras.cloned(),
        });
        let provider = lock(&self.providers).iter().find(|(a, _)| a == authority).map(|(_, p)| p.clone());
        let provider = provider.ok_or_else(|| ContentResolverError::UnknownAuthority(authority.to_string()))?;
        let answer = provider(method, arg, extras.cloned().map(bundle_of))?;
        Ok(answer.as_ref().map(entries_of))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kompoz_lifecycle::{BundleGetters, BundleSetters};

    // (the backend is the process's: the tests that set it run one at a time)
    static SERIAL: Mutex<()> = Mutex::new(());

    fn konrul() -> Arc<FakeContentProviders> {
        let fake = FakeContentProviders::new();
        fake.add_provider("com.plyg.airlink.api", |method, arg, _| match method {
            "request" => {
                let answer = Bundle::new();
                answer.put_string("response", Some(format!("{{\"echo\":{}}}", arg.unwrap_or("null"))));
                Ok(Some(answer))
            }
            "locked" => Err(ContentResolverError::Security("Permission Denial: not allowed".into())),
            _ => Ok(None),
        });
        fake
    }

    #[test]
    fn a_providers_method_answers_with_a_bundle() {
        let _serial = lock(&SERIAL);
        let fake = konrul();
        set_content_resolver_backend(Some(fake.clone()));
        let resolver = ContentResolver::default();
        let uri = Uri::parse("content://com.plyg.airlink.api");
        let extras = Bundle::new();
        extras.put_int("v", 1);
        let answer = resolver.call(&uri, "request", Some("{\"id\":1}"), Some(&extras)).expect("an answer");
        assert_eq!(answer.get_string("response").as_deref(), Some("{\"echo\":{\"id\":1}}"));
        assert_eq!(resolver.call(&uri, "other", None, None), None);
        let calls = fake.calls();
        assert_eq!(calls.len(), 2);
        assert_eq!(calls[0].authority, "com.plyg.airlink.api");
        assert_eq!(calls[0].arg.as_deref(), Some("{\"id\":1}"));
        assert_eq!(calls[0].extras.as_ref().and_then(|e| e.get("v")), Some(&SavedValue::Int(1)));
        // from a background thread too
        let resolver = Context::new(Default::default(), Default::default()).content_resolver();
        let answer = std::thread::spawn(move || {
            resolver
                .try_call_authority("com.plyg.airlink.api", "request", Some("2"), None)
                .map(|b| b.and_then(|b| b.get_string("response")))
        })
        .join()
        .unwrap();
        assert_eq!(answer, Ok(Some("{\"echo\":2}".to_string())));
        set_content_resolver_backend(None);
    }

    #[test]
    fn what_android_throws_is_thrown() {
        let _serial = lock(&SERIAL);
        set_content_resolver_backend(Some(konrul()));
        let resolver = ContentResolver::default();
        let missing = resolver.try_call(&Uri::parse("content://com.example.none"), "request", None, None);
        assert_eq!(missing, Err(ContentResolverError::UnknownAuthority("com.example.none".into())));
        assert_eq!(missing.unwrap_err().to_string(), "IllegalArgumentException: Unknown authority com.example.none");
        let locked = resolver.try_call(&Uri::parse("content://com.plyg.airlink.api"), "locked", None, None);
        assert_eq!(locked.unwrap_err().to_string(), "SecurityException: Permission Denial: not allowed");
        assert_eq!(
            resolver.try_call(&Uri::parse("mailto:a@b"), "request", None, None),
            Err(ContentResolverError::NoAuthority)
        );
        let thrown = kompoz_runtime::kt::catching(|| {
            ContentResolver::default().call(&Uri::parse("content://com.example.none"), "request", None, None)
        })
        .unwrap_err();
        assert!(thrown.is_a("IllegalArgumentException"));
        assert_eq!(thrown.message().as_deref(), Some("Unknown authority com.example.none"));
        let refused = kompoz_runtime::kt::catching(|| {
            ContentResolver::default().call(&Uri::parse("content://com.plyg.airlink.api"), "locked", None, None)
        })
        .unwrap_err();
        assert!(refused.is_a("SecurityException") && refused.is_a("RuntimeException"));
        set_content_resolver_backend(None);
        assert_eq!(
            resolver.try_call_authority("com.plyg.airlink.api", "request", None, None),
            Err(ContentResolverError::Unsupported)
        );
    }

    #[test]
    fn javas_exceptions_are_read_by_their_class() {
        assert_eq!(
            ContentResolverError::of_exception("java.lang.SecurityException", "no"),
            ContentResolverError::Security("no".into())
        );
        assert_eq!(
            ContentResolverError::of_exception("java.lang.IllegalArgumentException", "Unknown authority a.b"),
            ContentResolverError::UnknownAuthority("a.b".into())
        );
        let other = ContentResolverError::of_exception("android.os.DeadObjectException", "gone");
        assert_eq!(other.class(), "DeadObjectException");
        assert_eq!(other.to_string(), "DeadObjectException: gone");
    }
}

//! What the app reads through Java on any thread (KompozContent, a class of the core's Gradle module; a worker thread
//! attached to the VM as it first calls): an http(s) URL's body through HttpURLConnection (the app's HTTP client on
//! Android, as libcurl is on Linux and WinHTTP on Windows: [`http`](crate::http)), a `content://` URI's bytes
//! through the ContentResolver (what the asset reader gives for one: a keyboard's picture, a drop's, the
//! clipboard's), and what stamps one's content. KompozContent's static methods are found as the library loads
//! ([`load`], on the UI thread: a worker thread's class loader can't see the app's classes).

use super::jni::{Env, Global, MethodId, jvalue};
use super::{log_error, thread_env};
use std::sync::OnceLock;

/// KompozContent's class and its static methods.
struct Content {
    class: Global,
    http_get: MethodId,
    read_content: MethodId,
    content_stamp: MethodId,
}

// SAFETY: a global reference is valid on every thread (JNI's "global references ... can be used across threads");
// this one is the process's for good (never dropped: a static), so no thread deletes it while another uses it.
#[allow(unsafe_code)]
unsafe impl Send for Content {}
// SAFETY: as above; its method ids are plain identifiers.
#[allow(unsafe_code)]
unsafe impl Sync for Content {}

static CONTENT: OnceLock<Content> = OnceLock::new();

/// KompozContent's methods found (the platform's `JNI_OnLoad`, on the UI thread): whether they are there (logged if
/// not: no HTTP, no `content://`).
pub fn load(env: &Env<'_>) -> bool {
    let found = (|| {
        let class = env.find_class(c"dev/kompozr/KompozContent")?;
        let m = |name: &std::ffi::CStr, signature: &std::ffi::CStr| env.static_method(&class, name, signature);
        Some(Content {
            http_get: m(c"httpGet", c"([B)[B")?,
            read_content: m(c"readContent", c"([B)[B")?,
            content_stamp: m(c"contentStamp", c"([B)[B")?,
            class: env.new_global(class.object())?,
        })
    })();
    let Some(content) = found else {
        log_error("kompoz: KompozContent's methods aren't there: no HTTP, no content://");
        return false;
    };
    let _ = CONTENT.set(content);
    true
}

/// `KompozContent.<method>(bytes)`'s byte array.
fn call_bytes(method: fn(&Content) -> MethodId, argument: &[u8]) -> Option<Vec<u8>> {
    let content = CONTENT.get()?;
    let env = thread_env()?;
    let argument = env.new_bytes(argument)?;
    let result = env.call_static_object(content.class.object(), method(content), &[jvalue::from(argument.object())])?;
    env.bytes(result.object())
}

/// An http(s) URL's body (none: it failed, or the server said no; logged by KompozContent): the app's HTTP client
/// on Android.
pub fn http_get(url: &str) -> Option<Vec<u8>> {
    call_bytes(|c| c.http_get, url.as_bytes()).filter(|b| !b.is_empty())
}

/// A `content://` URI's bytes from its provider (none if it can't be read).
pub fn read_content(uri: &str) -> Option<Vec<u8>> {
    call_bytes(|c| c.read_content, uri.as_bytes())
}

/// What tells a `content://` URI's content from what it was before it was changed, as far as its provider does (none
/// if it doesn't).
pub fn content_stamp(uri: &str) -> Option<String> {
    call_bytes(|c| c.content_stamp, uri.as_bytes()).and_then(|b| String::from_utf8(b).ok())
}

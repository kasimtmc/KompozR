//! KompozArtworkProvider's downloads (stage 20): a URL's artwork fetched through the core HTTP layer
//! (`kompoz_net::http`: Cronet's `HttpEngine` where the system has it, else HttpURLConnection, the core's
//! redirect rules), as the media modules' and the image loader's are — no HTTP client of the provider's own. Plain
//! HTTP is allowed (an artwork's URL is the app's, as a media's is); the app's cleartext permission still applies.
//!
//! An FFI module: its native's arguments are Java's references, read through kompoz-platform-sys's `jni`.

use super::VM;
use super::guard;
use super::jni::{Env, JNIEnv, JObject, Local, native};
use super::log_line;
use kompoz_net::http::{HttpError, HttpExchange, HttpHead, HttpRequest, http_execute, stopping};
use std::ffi::c_void;
use std::fs::File;
use std::io::Write;
use std::time::Duration;

/// How long the connection may take to be made, and the longest a download may go without a byte (the provider's
/// HttpURLConnection had these as its connect and read timeouts).
const TIMEOUT: Duration = Duration::from_secs(10);

/// KompozArtworkProvider's native registered (JNI_OnLoad, where the app's classes are); without the provider (no
/// `:kompoz-media-session-media3` in the app) nothing.
pub(crate) fn load(env: &Env<'_>) {
    if let Some(class) = env.find_class(c"dev/kompozr/media/session/media3/KompozArtworkProvider") {
        register(env, &class);
    }
}

/// `nativeDownload` registered on `class` (the provider's; stage 21: the framework session's, KompozPlatformMediaSession,
/// which reads a URL's artwork itself).
pub(crate) fn register(env: &Env<'_>, class: &Local<'_>) {
    let natives = [native(
        c"nativeDownload",
        c"(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;",
        native_download as *mut c_void,
    )];
    if !env.register_natives(class, &natives) {
        log_line("kompoz: the media session's artwork native not registered: a URL's artwork can't be downloaded");
    }
}

/// The body of a 2xx answer written to a file as it comes.
struct ToFile {
    file: File,
    /// Why it stopped early (an answer that isn't a 2xx, a write that failed).
    failed: Option<String>,
}

impl HttpExchange for ToFile {
    fn on_head(&mut self, head: &HttpHead) -> bool {
        if !head.is_success() {
            self.failed = Some(format!("HTTP {}", head.status));
        }
        self.failed.is_none()
    }

    fn on_data(&mut self, bytes: &[u8]) -> bool {
        if let Err(e) = self.file.write_all(bytes) {
            self.failed = Some(format!("writing the artwork: {e}"));
        }
        self.failed.is_none()
    }

    fn cancelled(&self) -> bool {
        stopping()
    }
}

/// `url`'s body written to the file `path`: none once it is all there, else why not.
fn download(url: &str, path: &str) -> Result<(), String> {
    let file = File::create(path).map_err(|e| format!("{path}: {e}"))?;
    let mut request = HttpRequest::get(url);
    request.https_only = false;
    request.connect_timeout = Some(TIMEOUT);
    request.socket_timeout = Some(TIMEOUT);
    let mut exchange = ToFile { file, failed: None };
    let result = http_execute(request, &mut exchange);
    if let Some(why) = exchange.failed {
        return Err(why);
    }
    result.map_err(|e: HttpError| e.to_string())?;
    exchange.file.sync_all().map_err(|e| format!("{path}: {e}"))
}

/// `KompozArtworkProvider.nativeDownload(url, path)` (and KompozPlatformMediaSession's): null once the file is whole,
/// else why it isn't (the provider's binder thread, the session's artwork thread, which it blocks until then).
extern "system" fn native_download(_: *mut JNIEnv, _: JObject, url: JObject, path: JObject) -> JObject {
    guard("KompozArtworkProvider.nativeDownload", JObject::null(), || {
        let Some(env) = VM.get().and_then(|vm| vm.env()) else { return JObject::null() };
        let (Some(url), Some(path)) = (env.string(url), env.string(path)) else {
            return env.new_string("no URL or file").map(|s| s.into_object()).unwrap_or(JObject::null());
        };
        match download(&url, &path) {
            Ok(()) => JObject::null(),
            Err(why) => env.new_string(&format!("{url}: {why}")).map(|s| s.into_object()).unwrap_or(JObject::null()),
        }
    })
}

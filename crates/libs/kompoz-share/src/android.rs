//! (stage 21) Sharing on Android: KompozShare (a Kotlin object of this crate's `android/` module) makes the
//! `ACTION_SEND` / `ACTION_SEND_MULTIPLE` intent — each local file a `content://` URI of KompozR's file provider,
//! read permission granted, the URIs as its `ClipData` too — and starts the system's chooser
//! (`Intent.createChooser`). How a request crosses JNI is plain Rust, tested on every host.
//!
//! An FFI module: what Java passes is raw; each `unsafe` block says why it holds.

#![cfg_attr(target_os = "android", allow(unsafe_code))]

use crate::{ShareError, ShareRequest};

/// Texts joined for KompozShare, each ended by a NUL.
pub fn joined<S: AsRef<str>>(texts: &[S]) -> Vec<u8> {
    let mut out = Vec::new();
    for t in texts {
        out.extend_from_slice(t.as_ref().as_bytes());
        out.push(0);
    }
    out
}

/// What KompozShare is given for `request`: the files' paths (or URIs), their types (empty for a `content://` URI:
/// KompozShare asks its provider), the texts, the title (empty: the chooser's own). The intent's one type is
/// KompozShare's, once every file's is known, by [`common_mime_type`](crate::common_mime_type)'s rule.
pub fn wire(request: &ShareRequest) -> [Vec<u8>; 4] {
    let paths: Vec<String> = request.files.iter().map(|f| f.path.to_string_lossy().into_owned()).collect();
    let types: Vec<&str> = request.files.iter().map(|f| f.mime_type.as_str()).collect();
    [joined(&paths), joined(&types), joined(&request.texts), request.title.clone().unwrap_or_default().into_bytes()]
}

/// KompozShare's answer (UTF-8): `ok`, else what failed.
pub fn answer_of(text: &str) -> Result<(), ShareError> {
    match text {
        "ok" => Ok(()),
        why => Err(ShareError::Failed(why.to_string())),
    }
}

#[cfg(target_os = "android")]
pub(crate) use java::load;

#[cfg(target_os = "android")]
mod java {
    use super::{answer_of, wire};
    use crate::{ShareBackend, ShareDone, ShareError, ShareRequest};
    use kompoz_platform_sys::android::jni::{Env, Global, MethodId, jvalue};
    use kompoz_platform_sys::android::{log_error, thread_env};
    use std::sync::{Arc, OnceLock};

    struct Java {
        class: Global,
        share: MethodId,
    }

    // SAFETY: a global reference is valid on every thread (JNI's "global references ... can be used across
    // threads"); this one is the process's for good (a static, never dropped).
    unsafe impl Send for Java {}
    // SAFETY: as above; its method id is a plain identifier.
    unsafe impl Sync for Java {}

    static JAVA: OnceLock<Java> = OnceLock::new();

    /// KompozShare found (JNI_OnLoad, where the app's classes are); the backend set as the process's.
    pub(crate) fn load(env: &Env<'_>) {
        let found = (|| {
            let class = env.find_class(c"dev/kompozr/share/KompozShare")?;
            Some(Java {
                share: env.static_method(&class, c"share", c"([B[B[B[B)[B")?,
                class: env.new_global(class.object())?,
            })
        })();
        let Some(java) = found else {
            log_error("kompoz: KompozShare isn't there: no sharing");
            return;
        };
        let _ = JAVA.set(java);
        crate::set_share_backend(Some(Arc::new(ShareIntent)));
    }

    struct ShareIntent;

    impl ShareBackend for ShareIntent {
        fn is_available(&self) -> bool {
            true
        }

        fn share(&self, request: ShareRequest, done: ShareDone) {
            let args = wire(&request);
            let answer = (|| {
                let env: Env<'static> = thread_env()?;
                let java = JAVA.get()?;
                let arrays: Vec<_> = args.iter().map(|a| env.new_bytes(a)).collect::<Option<_>>()?;
                let values: Vec<jvalue> = arrays.iter().map(|a| jvalue::from(a.object())).collect();
                let answer = env.call_static_object(java.class.object(), java.share, &values)?;
                env.bytes(answer.object())
            })();
            done(match answer {
                Some(bytes) => answer_of(&String::from_utf8_lossy(&bytes)),
                None => Err(ShareError::Failed("KompozShare didn't answer".into())),
            });
        }
    }
}

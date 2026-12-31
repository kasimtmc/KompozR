//! KompozContentPicker's native side (the library's `android/` module's Kotlin object
//! `dev.kompozr.content.picker.KompozContentPicker`): found as the app's library loads (JNI_OnLoad, where the app's
//! classes are), the backend set then; called from any thread.
//!
//! An FFI module: what Java passes is raw; each `unsafe` block says why it holds.

#![allow(unsafe_code)]

use crate::{ContentPickerBackend, ContentPickerError, ContentRequest, decode_request};
use kompoz_platform_sys::android::jni::{Env, Global, MethodId, jvalue};
use kompoz_platform_sys::android::{log_error, thread_env};
use std::path::PathBuf;
use std::sync::{Arc, OnceLock};

struct Java {
    class: Global,
    request: MethodId,
    finish: MethodId,
    cancel: MethodId,
}

// SAFETY: a global reference is valid on every thread (JNI's "global references ... can be used across threads");
// this one is the process's for good (a static, never dropped).
unsafe impl Send for Java {}
// SAFETY: as above; its method ids are plain identifiers.
unsafe impl Sync for Java {}

static JAVA: OnceLock<Java> = OnceLock::new();

/// KompozContentPicker found (JNI_OnLoad); the backend set.
pub(crate) fn load(env: &Env<'_>) {
    let found = (|| {
        let class = env.find_class(c"dev/kompozr/content/picker/KompozContentPicker")?;
        Some(Java {
            request: env.static_method(&class, c"request", c"()[B")?,
            finish: env.static_method(&class, c"finish", c"([B)[B")?,
            cancel: env.static_method(&class, c"cancel", c"()[B")?,
            class: env.new_global(class.object())?,
        })
    })();
    let Some(java) = found else {
        log_error("kompoz-content-picker: KompozContentPicker isn't there: no app's request is answered");
        return;
    };
    let _ = JAVA.set(java);
    crate::set_content_picker_backend(Some(Arc::new(ActivityRequest)));
}

/// A static method of KompozContentPicker taking byte arrays, its answer's bytes.
fn call_bytes(method: impl Fn(&Java) -> MethodId, args: &[&[u8]]) -> Option<Vec<u8>> {
    let env = thread_env()?;
    let java = JAVA.get()?;
    let arrays: Vec<_> = args.iter().map(|a| env.new_bytes(a)).collect::<Option<_>>()?;
    let values: Vec<jvalue> = arrays.iter().map(|a| jvalue::from(a.object())).collect();
    let answer = env.call_static_object(java.class.object(), method(java), &values)?;
    env.bytes(answer.object())
}

/// KompozContentPicker's answer: `ok`, `no request`, or what failed.
fn answer(bytes: Option<Vec<u8>>) -> Result<(), ContentPickerError> {
    let bytes = bytes.ok_or_else(|| ContentPickerError::Failed("the activity didn't answer".into()))?;
    match String::from_utf8_lossy(&bytes).as_ref() {
        "ok" => Ok(()),
        "no request" => Err(ContentPickerError::NoRequest),
        why => Err(ContentPickerError::Failed(why.to_string())),
    }
}

struct ActivityRequest;

impl ContentPickerBackend for ActivityRequest {
    fn request(&self) -> Option<ContentRequest> {
        decode_request(&call_bytes(|j| j.request, &[])?)
    }

    fn finish(&self, files: &[PathBuf]) -> Result<(), ContentPickerError> {
        use std::os::unix::ffi::OsStrExt;
        let mut joined = Vec::new();
        for f in files {
            joined.extend_from_slice(f.as_os_str().as_bytes());
            joined.push(0);
        }
        answer(call_bytes(|j| j.finish, &[&joined]))
    }

    fn cancel(&self) -> Result<(), ContentPickerError> {
        answer(call_bytes(|j| j.cancel, &[]))
    }
}

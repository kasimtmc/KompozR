//! KompozShortcuts' native side (the library's `android/` module's Kotlin object `dev.kompozr.shortcuts.KompozShortcuts`):
//! found as the app's library loads (JNI_OnLoad, where the app's classes are), the backend set then.
//!
//! An FFI module: what Java passes is raw; each `unsafe` block says why it holds.

#![allow(unsafe_code)]

use crate::{ShortcutError, ShortcutInfo, ShortcutsBackend, answer_of, encode_shortcut};
use kompoz_platform_sys::android::jni::{Env, Global, MethodId, jvalue};
use kompoz_platform_sys::android::{log_error, thread_env};
use std::sync::{Arc, OnceLock};

struct Java {
    class: Global,
    supported: MethodId,
    pin: MethodId,
    remove: MethodId,
}

// SAFETY: a global reference is valid on every thread (JNI's "global references ... can be used across threads");
// this one is the process's for good (a static, never dropped).
unsafe impl Send for Java {}
// SAFETY: as above; its method ids are plain identifiers.
unsafe impl Sync for Java {}

static JAVA: OnceLock<Java> = OnceLock::new();

/// KompozShortcuts found (JNI_OnLoad); the backend set.
pub(crate) fn load(env: &Env<'_>) {
    let found = (|| {
        let class = env.find_class(c"dev/kompozr/shortcuts/KompozShortcuts")?;
        Some(Java {
            supported: env.static_method(&class, c"isRequestPinShortcutSupported", c"()Z")?,
            pin: env.static_method(&class, c"requestPinShortcut", c"([B)[B")?,
            remove: env.static_method(&class, c"remove", c"([B)[B")?,
            class: env.new_global(class.object())?,
        })
    })();
    let Some(java) = found else {
        log_error("kompoz-shortcuts: KompozShortcuts isn't there: no shortcut is placed");
        return;
    };
    let _ = JAVA.set(java);
    crate::set_shortcuts_backend(Some(Arc::new(LauncherShortcuts)));
}

/// A static method of KompozShortcuts taking one byte array, its answer as text.
fn call_text(method: impl Fn(&Java) -> MethodId, arg: &[u8]) -> Option<String> {
    let env = thread_env()?;
    let java = JAVA.get()?;
    let array = env.new_bytes(arg)?;
    let answer = env.call_static_object(java.class.object(), method(java), &[jvalue::from(array.object())])?;
    Some(String::from_utf8_lossy(&env.bytes(answer.object())?).into_owned())
}

struct LauncherShortcuts;

impl ShortcutsBackend for LauncherShortcuts {
    fn is_supported(&self) -> bool {
        (|| {
            let env = thread_env()?;
            let java = JAVA.get()?;
            Some(env.call_static_boolean(java.class.object(), java.supported, &[]))
        })()
        .unwrap_or(false)
    }

    fn request_pin(&self, shortcut: &ShortcutInfo) -> Result<(), ShortcutError> {
        let text = call_text(|j| j.pin, &encode_shortcut(shortcut))
            .ok_or_else(|| ShortcutError::Failed("the launcher didn't answer".into()))?;
        answer_of(&text, &shortcut.id)
    }

    fn remove(&self, id: &str) -> Result<(), ShortcutError> {
        let text = call_text(|j| j.remove, id.as_bytes())
            .ok_or_else(|| ShortcutError::Failed("the launcher didn't answer".into()))?;
        answer_of(&text, id)
    }
}

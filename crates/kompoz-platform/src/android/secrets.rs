//! (stage 19 E) The secret store on Android: KompozSecrets (a Kotlin object of this crate's `android/` module) keeps
//! each secret in a file of the app's no-backup storage, encrypted with AES-256-GCM by a key the Android Keystore
//! holds (made there, never exported); the encryption is the Keystore's cipher, not KompozR's. Its calls are made from
//! the secret store's worker thread (attached to the VM as it first calls); what its answers mean is plain Rust,
//! tested on every host.
//!
//! An FFI module: what Java passes is raw; each `unsafe` block says why it holds.

#![cfg_attr(target_os = "android", allow(unsafe_code))]

use kompoz_ui::secret_store::SecretStoreError;

// KompozSecrets's statuses (an answer's first byte).
const OK: u8 = 0;
const NOT_FOUND: u8 = 1;
const UNAVAILABLE: u8 = 2;

/// What an answer of KompozSecrets says: its status, and what follows (the secret, a deletion's `1`/`0`, a
/// message); none: the call itself failed (an exception JNI cleared).
pub fn answer_of(answer: Option<Vec<u8>>) -> Result<Option<Vec<u8>>, SecretStoreError> {
    let Some((status, rest)) = answer.as_deref().and_then(<[u8]>::split_first) else {
        return Err(SecretStoreError::Platform("KompozSecrets' call failed".into()));
    };
    let text = || String::from_utf8_lossy(rest).into_owned();
    match *status {
        OK => Ok(Some(rest.to_vec())),
        NOT_FOUND => Ok(None),
        UNAVAILABLE => Err(SecretStoreError::Unavailable(text())),
        _ => Err(SecretStoreError::Platform(text())),
    }
}

#[cfg(target_os = "android")]
pub(super) use java::load;

#[cfg(target_os = "android")]
mod java {
    use super::answer_of;
    use crate::android::app::VM;
    use crate::android::jni::{Env, Global, MethodId, jvalue};
    use crate::android::log_error;
    use kompoz_ui::secret_store::{SecretBackend, SecretCancel, SecretStoreError};
    use std::ffi::CStr;
    use std::sync::{Arc, OnceLock};

    /// KompozSecrets's class and its static methods.
    struct Java {
        class: Global,
        set: MethodId,
        get: MethodId,
        delete: MethodId,
    }

    // SAFETY: a global reference is valid on every thread (JNI's "global references ... can be used across
    // threads"), this one the process's for good (a static, never dropped); the method ids are plain identifiers.
    unsafe impl Send for Java {}
    // SAFETY: as above.
    unsafe impl Sync for Java {}

    static JAVA: OnceLock<Java> = OnceLock::new();

    /// KompozSecrets found (JNI_OnLoad, on the UI thread, where the app's classes are) and the secret store set;
    /// logged if it isn't there (the store is then unavailable).
    pub(in crate::android) fn load(env: &Env<'_>) {
        let found = (|| {
            let class = env.find_class(c"dev/kompozr/KompozSecrets")?;
            let s = |name: &CStr, signature: &CStr| env.static_method(&class, name, signature);
            Some(Java {
                set: s(c"set", c"([B[B[B)[B")?,
                get: s(c"get", c"([B[B)[B")?,
                delete: s(c"delete", c"([B[B)[B")?,
                class: env.new_global(class.object())?,
            })
        })();
        let Some(java) = found else {
            log_error("kompoz: KompozSecrets isn't there: no secret store");
            return;
        };
        let _ = JAVA.set(java);
        kompoz_ui::secret_store::set_secret_backend(Some(Arc::new(AndroidKeystore)));
    }

    /// Detaches the worker thread as it ends (attached by this module).
    struct Attached;

    impl Drop for Attached {
        fn drop(&mut self) {
            if let Some(vm) = VM.get() {
                vm.detach();
            }
        }
    }

    kompoz_runtime::tls::thread_local! {
        static ATTACHED: std::cell::RefCell<Option<Attached>> = const { std::cell::RefCell::new(None) };
    }

    /// `KompozSecrets.<method>(arguments…)`'s answer.
    fn call(method: fn(&Java) -> MethodId, args: &[&[u8]]) -> Result<Option<Vec<u8>>, SecretStoreError> {
        let answer = (|| {
            let java = JAVA.get()?;
            let vm = VM.get()?;
            let env = match vm.env() {
                Some(env) => env,
                None => {
                    let env = vm.attach()?;
                    ATTACHED.with(|a| *a.borrow_mut() = Some(Attached));
                    env
                }
            };
            let locals: Vec<_> = args.iter().map(|a| env.new_bytes(a)).collect::<Option<_>>()?;
            let args: Vec<jvalue> = locals.iter().map(|l| jvalue::from(l.object())).collect();
            let result = env.call_static_object(java.class.object(), method(java), &args)?;
            env.bytes(result.object())
        })();
        answer_of(answer)
    }

    /// KompozSecrets' files under the Keystore's key.
    struct AndroidKeystore;

    impl SecretBackend for AndroidKeystore {
        fn default_service(&self) -> String {
            crate::system::app_id()
        }

        fn set(&self, service: &str, key: &str, value: &[u8], _: &SecretCancel) -> Result<(), SecretStoreError> {
            call(|j| j.set, &[service.as_bytes(), key.as_bytes(), value]).map(drop)
        }

        fn get(&self, service: &str, key: &str, _: &SecretCancel) -> Result<Option<Vec<u8>>, SecretStoreError> {
            call(|j| j.get, &[service.as_bytes(), key.as_bytes()])
        }

        fn delete(&self, service: &str, key: &str, _: &SecretCancel) -> Result<bool, SecretStoreError> {
            Ok(call(|j| j.delete, &[service.as_bytes(), key.as_bytes()])? == Some(vec![1]))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keystore_answers_are_read() {
        assert_eq!(answer_of(Some(vec![OK, 1, 2])), Ok(Some(vec![1, 2])));
        assert_eq!(answer_of(Some(vec![OK])), Ok(Some(vec![])));
        assert_eq!(answer_of(Some(vec![NOT_FOUND])), Ok(None));
        assert_eq!(
            answer_of(Some(b"\x02no context".to_vec())),
            Err(SecretStoreError::Unavailable("no context".into()))
        );
        assert_eq!(answer_of(Some(b"\x03bad tag".to_vec())), Err(SecretStoreError::Platform("bad tag".into())));
        assert!(matches!(answer_of(None), Err(SecretStoreError::Platform(_))));
        assert!(matches!(answer_of(Some(vec![])), Err(SecretStoreError::Platform(_))));
    }
}

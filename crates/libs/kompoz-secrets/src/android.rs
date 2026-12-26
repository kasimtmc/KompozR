//! (stage 19 E) The secret store on Android: KompozSecrets (a Kotlin object of this crate's `android/` module) keeps
//! each secret in a file of the app's no-backup storage, encrypted with AES-256-GCM by a key the Android Keystore
//! holds (made there, never exported); the encryption is the Keystore's cipher, not KompozR's. Its calls are made from
//! the secret store's worker thread (attached to the VM as it first calls); what its answers mean is plain Rust,
//! tested on every host. The secrets kept under the program's name before the app's id was its package's are moved
//! to the app's service as they are first reached ([`LegacyServiceMigration`]).
//!
//! An FFI module: what Java passes is raw; each `unsafe` block says why it holds.

#![cfg_attr(target_os = "android", allow(unsafe_code))]

use crate::{SecretBackend, SecretCancel, SecretStoreError};
use std::sync::Arc;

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

/// The secrets kept before the app's id was its package name (5388b23b) moved to it as they are first reached: the
/// app's id then was the program's name (`app_process64`), the service those secrets are under. Their files are named
/// by a digest of the service and the key and encrypted with both as associated data, so they can't be listed or
/// moved without their keys: each one is moved — read under the old service, kept under the app's, deleted from the
/// old — the first time its key is asked for of the app's own service and isn't there; a `set` or a `delete` of the
/// app's service deletes the old one too, so that it never comes back. Other services are the backend's as they are.
pub struct LegacyServiceMigration {
    inner: Arc<dyn SecretBackend>,
    legacy: Option<String>,
}

impl LegacyServiceMigration {
    /// `inner` with the secrets of `legacy` (the program's name the app's id once was) moved to the app's service.
    pub fn new(inner: Arc<dyn SecretBackend>, legacy: Option<String>) -> LegacyServiceMigration {
        LegacyServiceMigration { inner, legacy: legacy.filter(|l| !l.is_empty()) }
    }

    /// The old service to move `service`'s secrets from: only the app's own service has one, and only when it isn't
    /// the old one itself (the app's id unset).
    fn legacy_of(&self, service: &str) -> Option<&str> {
        self.legacy.as_deref().filter(|legacy| *legacy != service && service == self.inner.default_service())
    }
}

impl SecretBackend for LegacyServiceMigration {
    fn default_service(&self) -> String {
        self.inner.default_service()
    }

    fn max_size(&self) -> Option<usize> {
        self.inner.max_size()
    }

    fn set(&self, service: &str, key: &str, value: &[u8], cancel: &SecretCancel) -> Result<(), SecretStoreError> {
        self.inner.set(service, key, value, cancel)?;
        if let Some(legacy) = self.legacy_of(service) {
            self.inner.delete(legacy, key, cancel)?;
        }
        Ok(())
    }

    fn get(&self, service: &str, key: &str, cancel: &SecretCancel) -> Result<Option<Vec<u8>>, SecretStoreError> {
        if let Some(value) = self.inner.get(service, key, cancel)? {
            return Ok(Some(value));
        }
        let Some(legacy) = self.legacy_of(service) else { return Ok(None) };
        let Some(value) = self.inner.get(legacy, key, cancel)? else { return Ok(None) };
        // Read old, write new, delete old: the old one deleted only once the new one is kept.
        self.inner.set(service, key, &value, cancel)?;
        self.inner.delete(legacy, key, cancel)?;
        Ok(Some(value))
    }

    fn delete(&self, service: &str, key: &str, cancel: &SecretCancel) -> Result<bool, SecretStoreError> {
        let deleted = self.inner.delete(service, key, cancel)?;
        let legacy_deleted = match self.legacy_of(service) {
            Some(legacy) => self.inner.delete(legacy, key, cancel)?,
            None => false,
        };
        Ok(deleted || legacy_deleted)
    }
}

#[cfg(target_os = "android")]
pub(crate) use java::load;

#[cfg(target_os = "android")]
mod java {
    use super::{LegacyServiceMigration, answer_of};
    use crate::{SecretBackend, SecretCancel, SecretStoreError};
    use kompoz_platform_sys::android::VM;
    use kompoz_platform_sys::android::jni::{Env, Global, MethodId, jvalue};
    use kompoz_platform_sys::android::log_error;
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
    pub(crate) fn load(env: &Env<'_>) {
        let found = (|| {
            let class = env.find_class(c"dev/kompozr/secrets/KompozSecrets")?;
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
        // (the secrets kept under the program's name, `app_process64`, before the app's id was its package's)
        let legacy = kompoz_platform_sys::system::program_name();
        crate::set_secret_backend(Some(Arc::new(LegacyServiceMigration::new(Arc::new(AndroidKeystore), legacy))));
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
            kompoz_platform_sys::system::app_id()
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
    use crate::MemorySecretBackend;

    fn migrating() -> (Arc<MemorySecretBackend>, LegacyServiceMigration) {
        let memory = Arc::new(MemorySecretBackend::new().with_default_service("dev.kompozr.showcase"));
        let backend = LegacyServiceMigration::new(memory.clone(), Some("app_process64".into()));
        (memory, backend)
    }

    #[test]
    fn a_secret_of_the_old_service_moves_to_the_apps_as_it_is_read() {
        let (memory, backend) = migrating();
        let c = SecretCancel::new();
        memory.set("app_process64", "token", b"old", &c).unwrap();
        memory.set("app_process64", "other", b"left", &c).unwrap();
        assert_eq!(backend.get("dev.kompozr.showcase", "token", &c), Ok(Some(b"old".to_vec())));
        // Moved: under the app's service, no longer under the old one; the others stay until they are read.
        assert_eq!(memory.get("dev.kompozr.showcase", "token", &c), Ok(Some(b"old".to_vec())));
        assert_eq!(memory.get("app_process64", "token", &c), Ok(None));
        assert_eq!(memory.get("app_process64", "other", &c), Ok(Some(b"left".to_vec())));
        assert_eq!(memory.len(), 2);
        // Nothing under either: none.
        assert_eq!(backend.get("dev.kompozr.showcase", "missing", &c), Ok(None));
    }

    #[test]
    fn the_apps_own_secret_wins_and_set_or_delete_drop_the_old_one() {
        let (memory, backend) = migrating();
        let c = SecretCancel::new();
        memory.set("app_process64", "token", b"old", &c).unwrap();
        backend.set("dev.kompozr.showcase", "token", b"new", &c).unwrap();
        assert_eq!(memory.get("app_process64", "token", &c), Ok(None));
        assert_eq!(backend.get("dev.kompozr.showcase", "token", &c), Ok(Some(b"new".to_vec())));
        // A deletion deletes both: the old one never comes back.
        memory.set("app_process64", "token", b"old", &c).unwrap();
        assert_eq!(backend.delete("dev.kompozr.showcase", "token", &c), Ok(true));
        assert_eq!(backend.get("dev.kompozr.showcase", "token", &c), Ok(None));
        assert!(memory.is_empty());
        // Only the old one there: deleted, said so.
        memory.set("app_process64", "k", b"old", &c).unwrap();
        assert_eq!(backend.delete("dev.kompozr.showcase", "k", &c), Ok(true));
        assert_eq!(backend.delete("dev.kompozr.showcase", "k", &c), Ok(false));
    }

    #[test]
    fn other_services_and_an_unset_id_are_left_alone() {
        let (memory, backend) = migrating();
        let c = SecretCancel::new();
        memory.set("app_process64", "token", b"old", &c).unwrap();
        // Another service of the app's: nothing moved into it.
        assert_eq!(backend.get("dev.kompozr.other", "token", &c), Ok(None));
        assert_eq!(memory.get("app_process64", "token", &c), Ok(Some(b"old".to_vec())));
        // The old service asked for by name: its own secrets.
        assert_eq!(backend.get("app_process64", "token", &c), Ok(Some(b"old".to_vec())));
        // The app's id still the program's name: nothing to move.
        let same = Arc::new(MemorySecretBackend::new().with_default_service("app_process64"));
        let backend = LegacyServiceMigration::new(same.clone(), Some("app_process64".into()));
        same.set("app_process64", "token", b"v", &c).unwrap();
        assert_eq!(backend.delete("app_process64", "token", &c), Ok(true));
        assert!(same.is_empty());
    }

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

//! (stage 19 E) The secret store on Windows: the Credential Manager's generic credentials (`CredWriteW`,
//! `CredReadW`, `CredDeleteW`), the user's, kept on this computer (`CRED_PERSIST_LOCAL_MACHINE`: not roamed with a
//! roaming profile), encrypted by Windows with the user's logon (DPAPI). A secret is the credential whose target is
//! `service/key` ([`target_name`]: what the Credential Manager's "Windows Credentials" list shows), its user name the
//! key. Windows keeps at most [`MAX_SIZE`] bytes a credential (`CRED_MAX_CREDENTIAL_BLOB_SIZE`).
//!
//! A program of the user's reads every generic credential of the user's: the Credential Manager keeps secrets off the
//! disk in the clear, not from the user's other programs.

#![allow(unsafe_code)]

use kompoz_ui::secret_store::{SecretBackend, SecretCancel, SecretStoreError};
use std::sync::Arc;
use windows::Win32::Foundation::{ERROR_NO_SUCH_LOGON_SESSION, ERROR_NOT_FOUND};
use windows::Win32::Security::Credentials::{
    CRED_MAX_CREDENTIAL_BLOB_SIZE, CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredDeleteW, CredFree,
    CredReadW, CredWriteW,
};
use windows::core::{HRESULT, PCWSTR, PWSTR};

/// The largest secret Windows keeps.
pub const MAX_SIZE: usize = CRED_MAX_CREDENTIAL_BLOB_SIZE as usize;

/// A secret's credential's target name.
pub fn target_name(service: &str, key: &str) -> String {
    format!("{service}/{key}")
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(Some(0)).collect()
}

fn is(e: &windows::core::Error, code: windows::Win32::Foundation::WIN32_ERROR) -> bool {
    e.code() == HRESULT::from_win32(code.0)
}

/// What Windows' error means (a credential that isn't there isn't one: the callers take it first).
fn error_of(e: windows::core::Error) -> SecretStoreError {
    if is(&e, ERROR_NO_SUCH_LOGON_SESSION) {
        return SecretStoreError::Unavailable(format!("the Credential Manager: no logon session ({e})"));
    }
    SecretStoreError::Platform(format!("the Credential Manager: {e}"))
}

/// The Credential Manager's generic credentials.
pub struct CredentialManager;

impl SecretBackend for CredentialManager {
    fn default_service(&self) -> String {
        crate::system::app_id()
    }

    fn max_size(&self) -> Option<usize> {
        Some(MAX_SIZE)
    }

    fn set(&self, service: &str, key: &str, value: &[u8], _: &SecretCancel) -> Result<(), SecretStoreError> {
        let mut target = wide(&target_name(service, key));
        let mut user = wide(key);
        let mut blob = value.to_vec();
        let credential = CREDENTIALW {
            Type: CRED_TYPE_GENERIC,
            TargetName: PWSTR(target.as_mut_ptr()),
            UserName: PWSTR(user.as_mut_ptr()),
            CredentialBlobSize: blob.len() as u32,
            CredentialBlob: if blob.is_empty() { std::ptr::null_mut() } else { blob.as_mut_ptr() },
            Persist: CRED_PERSIST_LOCAL_MACHINE,
            ..Default::default()
        };
        // SAFETY: the credential's strings are NUL-ended and its blob is `CredentialBlobSize` bytes, all alive for
        // the call (Windows copies them).
        let written = unsafe { CredWriteW(&credential, 0) };
        blob.fill(0);
        written.map_err(error_of)
    }

    fn get(&self, service: &str, key: &str, _: &SecretCancel) -> Result<Option<Vec<u8>>, SecretStoreError> {
        let target = wide(&target_name(service, key));
        let mut credential: *mut CREDENTIALW = std::ptr::null_mut();
        // SAFETY: a NUL-ended target name; Windows writes the credential it allocates into `credential`.
        match unsafe { CredReadW(PCWSTR(target.as_ptr()), CRED_TYPE_GENERIC, None, &mut credential) } {
            Err(e) if is(&e, ERROR_NOT_FOUND) => Ok(None),
            Err(e) => Err(error_of(e)),
            Ok(()) if credential.is_null() => Err(SecretStoreError::Platform("CredReadW gave nothing".into())),
            Ok(()) => {
                // SAFETY: the credential CredReadW gave (its blob `CredentialBlobSize` bytes), read once and freed.
                unsafe {
                    let c = &*credential;
                    let value = if c.CredentialBlob.is_null() || c.CredentialBlobSize == 0 {
                        Vec::new()
                    } else {
                        std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize).to_vec()
                    };
                    CredFree(credential as *const _);
                    Ok(Some(value))
                }
            }
        }
    }

    fn delete(&self, service: &str, key: &str, _: &SecretCancel) -> Result<bool, SecretStoreError> {
        let target = wide(&target_name(service, key));
        // SAFETY: a NUL-ended target name.
        match unsafe { CredDeleteW(PCWSTR(target.as_ptr()), CRED_TYPE_GENERIC, None) } {
            Ok(()) => Ok(true),
            Err(e) if is(&e, ERROR_NOT_FOUND) => Ok(false),
            Err(e) => Err(error_of(e)),
        }
    }
}

/// The Credential Manager as the app's secret store (set as the platform starts).
pub fn install() {
    kompoz_ui::secret_store::set_secret_backend(Some(Arc::new(CredentialManager)));
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A secret of a test-only service kept, read, replaced and deleted in the user's Credential Manager (skipped
    /// where the session has none: a service's).
    #[test]
    fn the_credential_manager_keeps_secrets() {
        let (store, none) = (CredentialManager, SecretCancel::new());
        let (service, key) = ("dev.kompozr.test.secret-store", format!("probe-{}", std::process::id()));
        match store.set(service, &key, b"kompoz", &none) {
            Ok(()) => {}
            Err(e @ SecretStoreError::Unavailable(_)) => return println!("({e}: skipped)"),
            Err(e) => panic!("{e}"),
        }
        let read = store.get(service, &key, &none);
        let replaced = store.set(service, &key, &[7; MAX_SIZE], &none);
        let read_again = store.get(service, &key, &none);
        let deleted = store.delete(service, &key, &none);
        assert_eq!(read, Ok(Some(b"kompoz".to_vec())));
        assert_eq!(replaced, Ok(()));
        assert_eq!(read_again, Ok(Some(vec![7; MAX_SIZE])));
        assert_eq!(deleted, Ok(true));
        assert_eq!(store.get(service, &key, &none), Ok(None));
        assert_eq!(store.delete(service, &key, &none), Ok(false));
        assert_eq!(target_name(service, "k"), "dev.kompozr.test.secret-store/k");
    }
}

//! (stage 19 E) The secret store on macOS: generic password items of the user's keychain (Security.framework's
//! `SecItemAdd`, `SecItemUpdate`, `SecItemCopyMatching`, `SecItemDelete`), through plain C calls. A secret is the item
//! of class `kSecClassGenericPassword` whose service (`kSecAttrService`) is the store's and whose account
//! (`kSecAttrAccount`) is the key, labelled `service: key` (what Keychain Access shows).
//!
//! The items are the login keychain's (the file-based one: the data protection keychain needs a signed program with
//! a keychain-access-groups entitlement). Its access list is the program that made an item: another build of it
//! (signed otherwise, or not at all) is asked about by the system ("… wants to use your confidential information"),
//! and a locked keychain is unlocked by the system's own prompt. A prompt closed: [`SecretStoreError::UserCanceled`].

#![allow(unsafe_code)]

use kompoz_ui::secret_store::{SecretBackend, SecretCancel, SecretStoreError};
use std::ffi::c_void;
use std::ptr;
use std::sync::Arc;

type CFTypeRef = *const c_void;
type OSStatus = i32;

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    static kCFBooleanTrue: CFTypeRef;
    static kCFTypeDictionaryKeyCallBacks: u8;
    static kCFTypeDictionaryValueCallBacks: u8;
    fn CFDictionaryCreate(
        allocator: CFTypeRef,
        keys: *const CFTypeRef,
        values: *const CFTypeRef,
        count: isize,
        key_callbacks: *const c_void,
        value_callbacks: *const c_void,
    ) -> CFTypeRef;
    fn CFStringCreateWithBytes(
        allocator: CFTypeRef,
        bytes: *const u8,
        count: isize,
        encoding: u32,
        external: u8,
    ) -> CFTypeRef;
    fn CFStringGetLength(string: CFTypeRef) -> isize;
    fn CFStringGetCString(string: CFTypeRef, buffer: *mut u8, size: isize, encoding: u32) -> u8;
    fn CFDataCreate(allocator: CFTypeRef, bytes: *const u8, length: isize) -> CFTypeRef;
    fn CFDataGetLength(data: CFTypeRef) -> isize;
    fn CFDataGetBytePtr(data: CFTypeRef) -> *const u8;
    fn CFRelease(object: CFTypeRef);
}

#[link(name = "Security", kind = "framework")]
unsafe extern "C" {
    static kSecClass: CFTypeRef;
    static kSecClassGenericPassword: CFTypeRef;
    static kSecAttrService: CFTypeRef;
    static kSecAttrAccount: CFTypeRef;
    static kSecAttrLabel: CFTypeRef;
    static kSecValueData: CFTypeRef;
    static kSecReturnData: CFTypeRef;
    static kSecMatchLimit: CFTypeRef;
    static kSecMatchLimitOne: CFTypeRef;
    fn SecItemAdd(attributes: CFTypeRef, result: *mut CFTypeRef) -> OSStatus;
    fn SecItemUpdate(query: CFTypeRef, attributes: CFTypeRef) -> OSStatus;
    fn SecItemCopyMatching(query: CFTypeRef, result: *mut CFTypeRef) -> OSStatus;
    fn SecItemDelete(query: CFTypeRef) -> OSStatus;
    fn SecCopyErrorMessageString(status: OSStatus, reserved: *const c_void) -> CFTypeRef;
}

const UTF8: u32 = 0x0800_0100;

// Security's statuses.
const SUCCESS: OSStatus = 0;
const USER_CANCELED: OSStatus = -128;
const NOT_AVAILABLE: OSStatus = -25291;
const AUTH_FAILED: OSStatus = -25293;
const NO_SUCH_KEYCHAIN: OSStatus = -25294;
const ITEM_NOT_FOUND: OSStatus = -25300;
const INTERACTION_NOT_ALLOWED: OSStatus = -25308;
const MISSING_ENTITLEMENT: OSStatus = -34018;

/// A CoreFoundation object of ours, released when dropped.
struct Owned(CFTypeRef);

impl Drop for Owned {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: an object this module created or was given (a Create or Copy call's), released once.
            unsafe { CFRelease(self.0) };
        }
    }
}

fn string(s: &str) -> Owned {
    // SAFETY: UTF-8 bytes of that length; CoreFoundation copies them.
    Owned(unsafe { CFStringCreateWithBytes(ptr::null(), s.as_ptr(), s.len() as isize, UTF8, 0) })
}

fn data(bytes: &[u8]) -> Owned {
    // SAFETY: bytes of that length; CoreFoundation copies them.
    Owned(unsafe { CFDataCreate(ptr::null(), bytes.as_ptr(), bytes.len() as isize) })
}

/// A dictionary of these keys and values (retained by it).
fn dictionary(entries: &[(CFTypeRef, CFTypeRef)]) -> Owned {
    let keys: Vec<CFTypeRef> = entries.iter().map(|e| e.0).collect();
    let values: Vec<CFTypeRef> = entries.iter().map(|e| e.1).collect();
    // SAFETY: as many keys as values, all CoreFoundation objects; the CFType callbacks retain them.
    Owned(unsafe {
        CFDictionaryCreate(
            ptr::null(),
            keys.as_ptr(),
            values.as_ptr(),
            entries.len() as isize,
            (&raw const kCFTypeDictionaryKeyCallBacks).cast(),
            (&raw const kCFTypeDictionaryValueCallBacks).cast(),
        )
    })
}

/// What Security says a status is.
fn message(status: OSStatus) -> String {
    // SAFETY: a copied string (released by `Owned`), read into a buffer large enough for its UTF-8.
    unsafe {
        let text = Owned(SecCopyErrorMessageString(status, ptr::null()));
        if text.0.is_null() {
            return format!("OSStatus {status}");
        }
        let mut buffer = vec![0u8; CFStringGetLength(text.0) as usize * 4 + 1];
        if CFStringGetCString(text.0, buffer.as_mut_ptr(), buffer.len() as isize, UTF8) == 0 {
            return format!("OSStatus {status}");
        }
        let end = buffer.iter().position(|b| *b == 0).unwrap_or(buffer.len());
        format!("{} ({status})", String::from_utf8_lossy(&buffer[..end]))
    }
}

/// What a status other than success and "not found" means.
pub fn error_of(status: OSStatus, message: impl FnOnce(OSStatus) -> String) -> SecretStoreError {
    match status {
        USER_CANCELED | AUTH_FAILED => SecretStoreError::UserCanceled,
        INTERACTION_NOT_ALLOWED => SecretStoreError::Locked,
        NOT_AVAILABLE | NO_SUCH_KEYCHAIN | MISSING_ENTITLEMENT => {
            SecretStoreError::Unavailable(format!("the keychain: {}", message(status)))
        }
        _ => SecretStoreError::Platform(format!("the keychain: {}", message(status))),
    }
}

/// The user's keychain's generic passwords.
pub struct Keychain;

/// `f` given the query of `service`'s `key` (and the objects it is made of, alive meanwhile).
fn with_query<R>(service: &str, key: &str, extra: &[(CFTypeRef, CFTypeRef)], f: impl FnOnce(CFTypeRef) -> R) -> R {
    let (service, key) = (string(service), string(key));
    // SAFETY: Security's constants (linked above).
    let mut entries =
        unsafe { vec![(kSecClass, kSecClassGenericPassword), (kSecAttrService, service.0), (kSecAttrAccount, key.0)] };
    entries.extend_from_slice(extra);
    let query = dictionary(&entries);
    f(query.0)
}

impl SecretBackend for Keychain {
    fn default_service(&self) -> String {
        crate::system::app_id()
    }

    fn set(&self, service: &str, key: &str, value: &[u8], _: &SecretCancel) -> Result<(), SecretStoreError> {
        let value_is_empty = value.is_empty();
        let value = data(value);
        let label = string(&format!("{service}: {key}"));
        // SAFETY: Security's constants; the dictionaries alive for the calls.
        let status = unsafe {
            let changes = dictionary(&[(kSecValueData, value.0)]);
            // The file keychain takes an update to no bytes as success but keeps the old ones: an empty value
            // replaces the item instead.
            let updated = if value_is_empty {
                match with_query(service, key, &[], |query| SecItemDelete(query)) {
                    SUCCESS => ITEM_NOT_FOUND,
                    status => status,
                }
            } else {
                with_query(service, key, &[], |query| SecItemUpdate(query, changes.0))
            };
            match updated {
                ITEM_NOT_FOUND => {
                    with_query(service, key, &[(kSecValueData, value.0), (kSecAttrLabel, label.0)], |a| {
                        SecItemAdd(a, ptr::null_mut())
                    })
                }
                status => status,
            }
        };
        if status == SUCCESS { Ok(()) } else { Err(error_of(status, message)) }
    }

    fn get(&self, service: &str, key: &str, _: &SecretCancel) -> Result<Option<Vec<u8>>, SecretStoreError> {
        let mut result: CFTypeRef = ptr::null();
        // SAFETY: Security's constants; the query alive for the call, which gives a copied CFData.
        let status = unsafe {
            let extra = [(kSecReturnData, kCFBooleanTrue), (kSecMatchLimit, kSecMatchLimitOne)];
            with_query(service, key, &extra, |query| SecItemCopyMatching(query, &mut result))
        };
        let result = Owned(result);
        match status {
            SUCCESS if result.0.is_null() => Ok(Some(Vec::new())),
            // SAFETY: the CFData the call copied, read while it is held.
            SUCCESS => Ok(Some(unsafe {
                let length = CFDataGetLength(result.0) as usize;
                if length == 0 {
                    Vec::new()
                } else {
                    std::slice::from_raw_parts(CFDataGetBytePtr(result.0), length).to_vec()
                }
            })),
            ITEM_NOT_FOUND => Ok(None),
            status => Err(error_of(status, message)),
        }
    }

    fn delete(&self, service: &str, key: &str, _: &SecretCancel) -> Result<bool, SecretStoreError> {
        // SAFETY: the query alive for the call.
        match with_query(service, key, &[], |query| unsafe { SecItemDelete(query) }) {
            SUCCESS => Ok(true),
            ITEM_NOT_FOUND => Ok(false),
            status => Err(error_of(status, message)),
        }
    }
}

/// The keychain as the app's secret store (set as the platform starts).
pub fn install() {
    kompoz_ui::secret_store::set_secret_backend(Some(Arc::new(Keychain)));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_keychains_statuses_are_told_apart() {
        let m = |_| "m".to_string();
        assert_eq!(error_of(USER_CANCELED, m), SecretStoreError::UserCanceled);
        assert_eq!(error_of(INTERACTION_NOT_ALLOWED, m), SecretStoreError::Locked);
        assert!(error_of(NO_SUCH_KEYCHAIN, m).is_unavailable());
        assert!(matches!(error_of(-50, m), SecretStoreError::Platform(_)));
    }

    /// A secret of a test-only service kept, read, replaced and deleted in the user's keychain (skipped where it
    /// can't be reached without the user: a locked keychain, none).
    #[test]
    fn the_keychain_keeps_secrets() {
        let (store, none) = (Keychain, SecretCancel::new());
        let (service, key) = ("dev.kompozr.test.secret-store", format!("probe-{}", std::process::id()));
        match store.set(service, &key, b"kompoz", &none) {
            Ok(()) => {}
            Err(e @ (SecretStoreError::Unavailable(_) | SecretStoreError::Locked | SecretStoreError::UserCanceled)) => {
                return println!("({e}: skipped)");
            }
            Err(e) => panic!("{e}"),
        }
        let read = store.get(service, &key, &none);
        let replaced = store.set(service, &key, b"", &none);
        let read_again = store.get(service, &key, &none);
        let deleted = store.delete(service, &key, &none);
        assert_eq!(read, Ok(Some(b"kompoz".to_vec())));
        assert_eq!(replaced, Ok(()));
        assert_eq!(read_again, Ok(Some(Vec::new())));
        assert_eq!(deleted, Ok(true));
        assert_eq!(store.get(service, &key, &none), Ok(None));
        assert_eq!(store.delete(service, &key, &none), Ok(false));
    }
}

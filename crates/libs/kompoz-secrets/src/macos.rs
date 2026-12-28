//! (stage 19 E) The secret store on macOS: generic password items of the user's keychain (Security.framework's
//! `SecItemAdd`, `SecItemUpdate`, `SecItemCopyMatching`, `SecItemDelete`), through plain C calls. A secret is the item
//! of class `kSecClassGenericPassword` whose service (`kSecAttrService`) is the store's and whose account
//! (`kSecAttrAccount`) is the key, labelled `service: key` (what Keychain Access shows).
//!
//! The items are the login keychain's (the file-based one: the data protection keychain needs a signed program with
//! a keychain-access-groups entitlement). Its access list is the program that made an item: another build of it
//! (signed otherwise, or not at all) is asked about by the system ("… wants to use your confidential information"),
//! and a locked keychain is unlocked by the system's own prompt. A prompt closed: [`SecretStoreError::UserCanceled`].
//!
//! An I/O error of the keychain's file (`errSecIO`, or `UNIX[Input/output error]`, 100005, from securityd) is
//! transient: securityd failing to write the keychain's database this once, as the login keychain of CI's macOS runners
//! did now and then, on an item added (a new one, and one replaced by an empty value), the reads around it working and
//! a rerun passing. An operation that gets it is tried again whole a few times, waiting a little longer each time
//! (`IO_RETRY_DELAYS`, 0.75 s in all), unless the caller cancels; then the error is the caller's
//! ([`SecretStoreError::Platform`]). The other statuses aren't tried again: a locked keychain, a prompt refused or no
//! keychain don't change by waiting.

#![allow(unsafe_code)]

use crate::{SecretBackend, SecretCancel, SecretStoreError};
use std::ffi::c_void;
use std::ptr;
use std::sync::Arc;
use std::time::Duration;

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
/// `errSecIO`.
const IO: OSStatus = -36;
/// `EIO` in the keychain's UNIX error domain (securityd's errno plus 100000), what the file keychain says of an I/O
/// error of its database.
const UNIX_IO: OSStatus = 100_000 + 5;

/// The waits before an operation that got an I/O error is tried again (then its error is the caller's).
const IO_RETRY_DELAYS: [Duration; 4] =
    [Duration::from_millis(50), Duration::from_millis(100), Duration::from_millis(200), Duration::from_millis(400)];

/// Whether a status is a transient I/O error of the keychain's file, which an operation is tried again after.
fn is_transient(status: OSStatus) -> bool {
    matches!(status, IO | UNIX_IO)
}

/// The status of `op`, tried again after the delays while it is a transient I/O error and `cancel` isn't cancelled
/// (`wait` waits: `std::thread::sleep` but in tests). An operation is tried again whole: each of this module's is
/// one that may be (a replacement, a read, a deletion: what an earlier try did is found by the next).
fn retrying(
    cancel: &SecretCancel,
    delays: &[Duration],
    mut wait: impl FnMut(Duration),
    mut op: impl FnMut() -> OSStatus,
) -> OSStatus {
    let mut status = op();
    for delay in delays {
        if !is_transient(status) || cancel.is_cancelled() {
            break;
        }
        wait(*delay);
        status = op();
    }
    status
}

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
        kompoz_platform_sys::system::app_id()
    }

    fn set(&self, service: &str, key: &str, value: &[u8], cancel: &SecretCancel) -> Result<(), SecretStoreError> {
        let value_is_empty = value.is_empty();
        let value = data(value);
        let label = string(&format!("{service}: {key}"));
        // SAFETY: Security's constants; the dictionaries alive for the calls.
        let status = retrying(cancel, &IO_RETRY_DELAYS, std::thread::sleep, || unsafe {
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
        });
        if status == SUCCESS { Ok(()) } else { Err(error_of(status, message)) }
    }

    fn get(&self, service: &str, key: &str, cancel: &SecretCancel) -> Result<Option<Vec<u8>>, SecretStoreError> {
        let mut result = Owned(ptr::null());
        // SAFETY: Security's constants; the query alive for the call, which gives a copied CFData (held by
        // `result`, an earlier try's released).
        let status = retrying(cancel, &IO_RETRY_DELAYS, std::thread::sleep, || unsafe {
            let extra = [(kSecReturnData, kCFBooleanTrue), (kSecMatchLimit, kSecMatchLimitOne)];
            let mut copied: CFTypeRef = ptr::null();
            let status = with_query(service, key, &extra, |query| SecItemCopyMatching(query, &mut copied));
            result = Owned(copied);
            status
        });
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

    fn delete(&self, service: &str, key: &str, cancel: &SecretCancel) -> Result<bool, SecretStoreError> {
        // SAFETY: the query alive for the call.
        let delete = || with_query(service, key, &[], |query| unsafe { SecItemDelete(query) });
        match retrying(cancel, &IO_RETRY_DELAYS, std::thread::sleep, delete) {
            SUCCESS => Ok(true),
            ITEM_NOT_FOUND => Ok(false),
            status => Err(error_of(status, message)),
        }
    }
}

/// The keychain as the app's secret store (set as the platform starts).
pub fn install() {
    crate::set_secret_backend(Some(Arc::new(Keychain)));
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
        assert!(matches!(error_of(UNIX_IO, m), SecretStoreError::Platform(_)));
    }

    /// An I/O error is tried again after each delay until the operation gets something else; other statuses, and a
    /// cancelled caller's, aren't; the last try's status is the caller's.
    #[test]
    fn io_errors_are_tried_again() {
        let none = SecretCancel::new();
        let delays = [Duration::from_millis(1), Duration::from_millis(2), Duration::from_millis(3)];
        let run = |statuses: &[OSStatus], cancel: &SecretCancel| {
            let (mut calls, mut waited) = (0, Vec::new());
            let status = retrying(
                cancel,
                &delays,
                |d| waited.push(d),
                || {
                    calls += 1;
                    statuses[calls - 1]
                },
            );
            (status, calls, waited)
        };
        assert_eq!(run(&[UNIX_IO, IO, SUCCESS], &none), (SUCCESS, 3, delays[..2].to_vec()));
        assert_eq!(run(&[UNIX_IO, ITEM_NOT_FOUND], &none), (ITEM_NOT_FOUND, 2, delays[..1].to_vec()));
        assert_eq!(run(&[UNIX_IO; 4], &none), (UNIX_IO, 4, delays.to_vec()));
        assert_eq!(run(&[INTERACTION_NOT_ALLOWED], &none), (INTERACTION_NOT_ALLOWED, 1, Vec::new()));
        let cancelled = SecretCancel::new();
        cancelled.cancel();
        assert_eq!(run(&[IO, SUCCESS], &cancelled), (IO, 1, Vec::new()));
    }

    /// A secret of a test-only service kept, read, replaced and deleted in the user's default keychain (CI's own,
    /// made for the job; skipped where it can't be reached without the user: a locked keychain, none; unless
    /// `KOMPOZ_KEYCHAIN_REQUIRED=1`, CI's, makes that a failure).
    #[test]
    fn the_keychain_keeps_secrets() {
        let (store, none) = (Keychain, SecretCancel::new());
        let (service, key) = ("dev.kompozr.test.secret-store", format!("probe-{}", std::process::id()));
        match store.set(service, &key, b"kompoz", &none) {
            Ok(()) => {}
            Err(e @ (SecretStoreError::Unavailable(_) | SecretStoreError::Locked | SecretStoreError::UserCanceled)) => {
                assert!(std::env::var_os("KOMPOZ_KEYCHAIN_REQUIRED").is_none_or(|v| v != "1"), "{e}");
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

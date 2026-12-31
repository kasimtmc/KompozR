//! (stage 21) Unix's owners: `chown`/`lchown`, and the accounts' names through the system's user database
//! (`getpwuid_r`, `getgrgid_r`, `getpwnam_r`, `getgrnam_r`: NSS's, so LDAP's and systemd's users too), each id's name
//! kept for the process once looked up (a folder's listing asks of the same few again and again).
//!
//! An FFI module: each `unsafe` block says why it holds.

#![allow(unsafe_code)]

use crate::PermissionsError;
use std::collections::HashMap;
use std::ffi::{CStr, CString, c_char};
use std::path::Path;
use std::sync::Mutex;

/// The names looked up so far, by uid and by gid (none: no account has it).
static USERS: Mutex<Option<HashMap<u32, Option<String>>>> = Mutex::new(None);
static GROUPS: Mutex<Option<HashMap<u32, Option<String>>>> = Mutex::new(None);

/// A lookup's buffer, grown while the call says it is too small (`ERANGE`), to at most 1 MiB.
fn with_buffer<T>(mut call: impl FnMut(&mut [c_char]) -> Result<Option<T>, i32>) -> Option<T> {
    let mut size = 1024;
    loop {
        let mut buffer = vec![0 as c_char; size];
        match call(&mut buffer) {
            Ok(found) => return found,
            Err(libc::ERANGE) if size < 1 << 20 => size *= 4,
            Err(_) => return None,
        }
    }
}

fn cached(
    table: &Mutex<Option<HashMap<u32, Option<String>>>>,
    id: u32,
    look: impl FnOnce() -> Option<String>,
) -> Option<String> {
    if let Some(known) = table.lock().unwrap_or_else(|e| e.into_inner()).as_ref().and_then(|t| t.get(&id)) {
        return known.clone();
    }
    let found = look();
    table.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).insert(id, found.clone());
    found
}

/// A C string's text (as the database has it; not UTF-8 read lossily).
///
/// # Safety
/// `text` is a NUL-terminated string.
unsafe fn text_of(text: *const c_char) -> Option<String> {
    // SAFETY: the caller's.
    (!text.is_null()).then(|| unsafe { CStr::from_ptr(text) }.to_string_lossy().into_owned())
}

pub(crate) fn user_name(uid: u32) -> Option<String> {
    cached(&USERS, uid, || {
        with_buffer(|buffer| {
            // SAFETY: `entry` and `found` are written by the call, the strings they point to are in `buffer`, as long
            // as said; read before it goes.
            unsafe {
                let mut entry: libc::passwd = std::mem::zeroed();
                let mut found: *mut libc::passwd = std::ptr::null_mut();
                let e = libc::getpwuid_r(uid as libc::uid_t, &mut entry, buffer.as_mut_ptr(), buffer.len(), &mut found);
                if e != 0 {
                    return Err(e);
                }
                Ok(if found.is_null() { None } else { text_of(entry.pw_name) })
            }
        })
    })
}

pub(crate) fn group_name(gid: u32) -> Option<String> {
    cached(&GROUPS, gid, || {
        with_buffer(|buffer| {
            // SAFETY: as `user_name`'s.
            unsafe {
                let mut entry: libc::group = std::mem::zeroed();
                let mut found: *mut libc::group = std::ptr::null_mut();
                let e = libc::getgrgid_r(gid as libc::gid_t, &mut entry, buffer.as_mut_ptr(), buffer.len(), &mut found);
                if e != 0 {
                    return Err(e);
                }
                Ok(if found.is_null() { None } else { text_of(entry.gr_name) })
            }
        })
    })
}

pub(crate) fn user_id(name: &str) -> Option<u32> {
    let name = CString::new(name).ok()?;
    with_buffer(|buffer| {
        // SAFETY: `name` is NUL-terminated; as `user_name`'s otherwise.
        unsafe {
            let mut entry: libc::passwd = std::mem::zeroed();
            let mut found: *mut libc::passwd = std::ptr::null_mut();
            let e = libc::getpwnam_r(name.as_ptr(), &mut entry, buffer.as_mut_ptr(), buffer.len(), &mut found);
            if e != 0 {
                return Err(e);
            }
            Ok((!found.is_null()).then_some(entry.pw_uid as u32))
        }
    })
}

pub(crate) fn group_id(name: &str) -> Option<u32> {
    let name = CString::new(name).ok()?;
    with_buffer(|buffer| {
        // SAFETY: as `user_id`'s.
        unsafe {
            let mut entry: libc::group = std::mem::zeroed();
            let mut found: *mut libc::group = std::ptr::null_mut();
            let e = libc::getgrnam_r(name.as_ptr(), &mut entry, buffer.as_mut_ptr(), buffer.len(), &mut found);
            if e != 0 {
                return Err(e);
            }
            Ok((!found.is_null()).then_some(entry.gr_gid as u32))
        }
    })
}

/// `path` given to `uid` and/or `gid`: the link followed where `follow`, the link itself otherwise.
#[cfg_attr(target_os = "android", allow(dead_code))]
pub(crate) fn chown(path: &Path, uid: Option<u32>, gid: Option<u32>, follow: bool) -> Result<(), PermissionsError> {
    let done =
        if follow { std::os::unix::fs::chown(path, uid, gid) } else { std::os::unix::fs::lchown(path, uid, gid) };
    done.map_err(|e| PermissionsError::of_io(&e, path))
}

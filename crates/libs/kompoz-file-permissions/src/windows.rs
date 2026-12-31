//! (stage 21) Owners on Windows: the owner and the group of a file's security descriptor (`GetNamedSecurityInfoW`),
//! their SIDs as text (`ConvertSidToStringSidW`) and their accounts' names (`LookupAccountSidW`: `DOMAIN\name`); an
//! owner given by an account's name (`LookupAccountNameW`, `SetNamedSecurityInfoW`), the right to restore files
//! (`SeRestorePrivilege`, which lets any owner be set) or to take their ownership (`SeTakeOwnershipPrivilege`, the
//! process's own account only) enabled first where the process's token holds it.
//!
//! An FFI module: each `unsafe` block says why it holds.

#![allow(unsafe_code)]

use crate::{Account, FileOwner, PermissionsError};
use std::ffi::OsStr;
use std::os::windows::ffi::OsStrExt;
use std::path::Path;
use windows::Win32::Foundation::{
    CloseHandle, ERROR_ACCESS_DENIED, ERROR_FILE_NOT_FOUND, ERROR_INVALID_OWNER, ERROR_PATH_NOT_FOUND,
    ERROR_PRIVILEGE_NOT_HELD, HANDLE, HLOCAL, LUID, LocalFree, WIN32_ERROR,
};
use windows::Win32::Security::Authorization::{
    ConvertSidToStringSidW, GetNamedSecurityInfoW, SE_FILE_OBJECT, SetNamedSecurityInfoW,
};
use windows::Win32::Security::{
    AdjustTokenPrivileges, GROUP_SECURITY_INFORMATION, GetTokenInformation, LUID_AND_ATTRIBUTES, LookupAccountNameW,
    LookupAccountSidW, LookupPrivilegeValueW, OWNER_SECURITY_INFORMATION, PSECURITY_DESCRIPTOR, PSID,
    SE_PRIVILEGE_ENABLED, SE_RESTORE_NAME, SE_TAKE_OWNERSHIP_NAME, SID_NAME_USE, TOKEN_ADJUST_PRIVILEGES,
    TOKEN_PRIVILEGES, TOKEN_QUERY, TokenPrivileges,
};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::core::{PCWSTR, PWSTR};

fn wide(text: &OsStr) -> Vec<u16> {
    text.encode_wide().chain(Some(0)).collect()
}

fn error_at(e: WIN32_ERROR, path: &Path) -> PermissionsError {
    match e {
        ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => PermissionsError::NotFound(path.to_path_buf()),
        ERROR_ACCESS_DENIED | ERROR_INVALID_OWNER | ERROR_PRIVILEGE_NOT_HELD => {
            PermissionsError::PermissionDenied(path.to_path_buf())
        }
        e => PermissionsError::Failed(format!(
            "{}: {}",
            path.display(),
            windows::core::Error::from(e.to_hresult()).message()
        )),
    }
}

/// The process's token, closed as it is dropped.
struct Token(HANDLE);

impl Token {
    fn open(access: windows::Win32::Security::TOKEN_ACCESS_MASK) -> Option<Token> {
        let mut token = HANDLE::default();
        // SAFETY: the current process's pseudo handle; `token` is written and closed on drop.
        unsafe { OpenProcessToken(GetCurrentProcess(), access, &mut token) }.ok().map(|_| Token(token))
    }
}

impl Drop for Token {
    fn drop(&mut self) {
        // SAFETY: the handle OpenProcessToken opened.
        let _ = unsafe { CloseHandle(self.0) };
    }
}

fn privilege(name: PCWSTR) -> Option<LUID> {
    let mut luid = LUID::default();
    // SAFETY: `name` is a static wide string; `luid` is written.
    unsafe { LookupPrivilegeValueW(PCWSTR::null(), name, &mut luid) }.ok().map(|_| luid)
}

/// Whether the token holds the privilege `luid` (enabled or not).
fn holds(token: &Token, luid: LUID) -> bool {
    let mut size = 0u32;
    // SAFETY: the size asked first, then the privileges read into a buffer of that size aligned for
    // TOKEN_PRIVILEGES (u64s), read within the count the call wrote.
    unsafe {
        let _ = GetTokenInformation(token.0, TokenPrivileges, None, 0, &mut size);
        let mut buffer = vec![0u64; (size as usize).div_ceil(8).max(1)];
        if GetTokenInformation(token.0, TokenPrivileges, Some(buffer.as_mut_ptr().cast()), size, &mut size).is_err() {
            return false;
        }
        let list = &*(buffer.as_ptr() as *const TOKEN_PRIVILEGES);
        let all = std::slice::from_raw_parts(list.Privileges.as_ptr(), list.PrivilegeCount as usize);
        all.iter().any(|p| p.Luid.LowPart == luid.LowPart && p.Luid.HighPart == luid.HighPart)
    }
}

/// Whether the process may give a file another owner: its token holds the right to restore files or to take their
/// ownership (an elevated administrator's).
pub(crate) fn can_change_owner() -> bool {
    let Some(token) = Token::open(TOKEN_QUERY) else { return false };
    [SE_RESTORE_NAME, SE_TAKE_OWNERSHIP_NAME].into_iter().filter_map(privilege).any(|luid| holds(&token, luid))
}

/// The rights an owner's change needs enabled on the token, where it holds them (each separately: one held is
/// enough for the change it allows).
fn enable_owner_privileges() {
    let Some(token) = Token::open(TOKEN_ADJUST_PRIVILEGES | TOKEN_QUERY) else { return };
    for luid in [SE_RESTORE_NAME, SE_TAKE_OWNERSHIP_NAME].into_iter().filter_map(privilege) {
        let wanted = TOKEN_PRIVILEGES {
            PrivilegeCount: 1,
            Privileges: [LUID_AND_ATTRIBUTES { Luid: luid, Attributes: SE_PRIVILEGE_ENABLED }],
        };
        // SAFETY: one privilege, the structure as long as said; the previous state isn't asked for.
        let _ = unsafe { AdjustTokenPrivileges(token.0, false, Some(&wanted), 0, None, None) };
    }
}

/// A SID as text (`S-1-5-…`).
fn sid_text(sid: PSID) -> Option<String> {
    let mut text = PWSTR::null();
    // SAFETY: `sid` is a valid SID of a descriptor still held; the text the call allocates is freed with LocalFree.
    unsafe {
        ConvertSidToStringSidW(sid, &mut text).ok()?;
        let out = text.to_string().ok();
        let _ = LocalFree(Some(HLOCAL(text.0.cast())));
        out
    }
}

/// A SID's account as `DOMAIN\name` (`name` where it has no domain).
fn account_of(sid: PSID) -> Option<String> {
    let (mut name_len, mut domain_len) = (0u32, 0u32);
    let mut kind = SID_NAME_USE::default();
    // SAFETY: the lengths asked first, then the names read into buffers of those lengths.
    unsafe {
        let _ = LookupAccountSidW(PCWSTR::null(), sid, None, &mut name_len, None, &mut domain_len, &mut kind);
        if name_len == 0 {
            return None;
        }
        let mut name = vec![0u16; name_len as usize];
        let mut domain = vec![0u16; domain_len.max(1) as usize];
        LookupAccountSidW(
            PCWSTR::null(),
            sid,
            Some(PWSTR(name.as_mut_ptr())),
            &mut name_len,
            Some(PWSTR(domain.as_mut_ptr())),
            &mut domain_len,
            &mut kind,
        )
        .ok()?;
        let name = String::from_utf16_lossy(&name[..name_len as usize]);
        let domain = String::from_utf16_lossy(&domain[..domain_len as usize]);
        Some(if domain.is_empty() { name } else { format!("{domain}\\{name}") })
    }
}

pub(crate) fn owner_of(path: &Path) -> Result<FileOwner, PermissionsError> {
    let path_w = wide(path.as_os_str());
    let (mut owner, mut group) = (PSID::default(), PSID::default());
    let mut descriptor = PSECURITY_DESCRIPTOR::default();
    // SAFETY: a NUL-terminated path; the SIDs point into the descriptor the call allocates, freed with LocalFree
    // after they are read.
    unsafe {
        let e = GetNamedSecurityInfoW(
            PCWSTR(path_w.as_ptr()),
            SE_FILE_OBJECT,
            OWNER_SECURITY_INFORMATION | GROUP_SECURITY_INFORMATION,
            Some(&mut owner),
            Some(&mut group),
            None,
            None,
            &mut descriptor,
        );
        if e.is_err() {
            return Err(error_at(e, path));
        }
        let read = FileOwner {
            user: (!owner.is_invalid()).then(|| account_of(owner)).flatten(),
            group: (!group.is_invalid()).then(|| account_of(group)).flatten(),
            user_id: None,
            group_id: None,
            user_sid: (!owner.is_invalid()).then(|| sid_text(owner)).flatten(),
            group_sid: (!group.is_invalid()).then(|| sid_text(group)).flatten(),
        };
        let _ = LocalFree(Some(HLOCAL(descriptor.0)));
        Ok(read)
    }
}

/// An account's SID by its name, in a buffer of its own.
fn sid_of(name: &str) -> Option<Vec<u64>> {
    let name_w = wide(OsStr::new(name));
    let (mut sid_len, mut domain_len) = (0u32, 0u32);
    let mut kind = SID_NAME_USE::default();
    // SAFETY: the lengths asked first, then the SID and the domain read into buffers of those lengths (the SID's
    // aligned as u64s).
    unsafe {
        let _ = LookupAccountNameW(
            PCWSTR::null(),
            PCWSTR(name_w.as_ptr()),
            None,
            &mut sid_len,
            None,
            &mut domain_len,
            &mut kind,
        );
        if sid_len == 0 {
            return None;
        }
        let mut sid = vec![0u64; (sid_len as usize).div_ceil(8)];
        let mut domain = vec![0u16; domain_len.max(1) as usize];
        LookupAccountNameW(
            PCWSTR::null(),
            PCWSTR(name_w.as_ptr()),
            Some(PSID(sid.as_mut_ptr().cast())),
            &mut sid_len,
            Some(PWSTR(domain.as_mut_ptr())),
            &mut domain_len,
            &mut kind,
        )
        .ok()?;
        Some(sid)
    }
}

pub(crate) fn set_owner(path: &Path, user: Option<&Account>, group: Option<&Account>) -> Result<(), PermissionsError> {
    std::fs::metadata(path).map_err(|e| PermissionsError::of_io(&e, path))?;
    let by_name = |account: Option<&Account>, missing: fn(String) -> PermissionsError| match account {
        None => Ok(None),
        // (Windows has no uids: an account is named)
        Some(Account::Id(_)) => Err(PermissionsError::Unsupported),
        Some(Account::Name(name)) => sid_of(name).map(Some).ok_or_else(|| missing(name.clone())),
    };
    let user_sid = by_name(user, PermissionsError::NoSuchUser)?;
    let group_sid = by_name(group, PermissionsError::NoSuchGroup)?;
    enable_owner_privileges();
    let mut what = windows::Win32::Security::OBJECT_SECURITY_INFORMATION(0);
    if user_sid.is_some() {
        what |= OWNER_SECURITY_INFORMATION;
    }
    if group_sid.is_some() {
        what |= GROUP_SECURITY_INFORMATION;
    }
    let path_w = wide(path.as_os_str());
    let sid = |s: &Option<Vec<u64>>| s.as_ref().map(|s| PSID(s.as_ptr() as *mut _));
    // SAFETY: a NUL-terminated path; the SIDs are valid, in buffers that outlive the call.
    let e = unsafe {
        SetNamedSecurityInfoW(
            PCWSTR(path_w.as_ptr()),
            SE_FILE_OBJECT,
            what,
            sid(&user_sid),
            sid(&group_sid),
            None,
            None,
        )
    };
    if e.is_err() { Err(error_at(e, path)) } else { Ok(()) }
}

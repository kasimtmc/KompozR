//! macOS's own parts of the app's install: the disk image through `hdiutil` and `ditto`, the signature through the
//! Security framework (`SecStaticCodeCheckValidity`), the swap through `renamex_np(RENAME_SWAP)`, the restart
//! through `open`.

#![allow(unsafe_code)]

use super::{Signature, Tools, one_app};
use std::ffi::{CString, OsString, c_void};
use std::os::unix::ffi::OsStrExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

pub(crate) struct System;

type CFTypeRef = *const c_void;

#[link(name = "CoreFoundation", kind = "framework")]
unsafe extern "C" {
    fn CFURLCreateFromFileSystemRepresentation(
        allocator: CFTypeRef,
        buffer: *const u8,
        length: isize,
        is_directory: u8,
    ) -> CFTypeRef;
    fn CFRelease(object: CFTypeRef);
    fn CFDictionaryGetValue(dictionary: CFTypeRef, key: CFTypeRef) -> CFTypeRef;
    fn CFEqual(a: CFTypeRef, b: CFTypeRef) -> u8;
}

#[link(name = "Security", kind = "framework")]
unsafe extern "C" {
    fn SecStaticCodeCreateWithPath(path: CFTypeRef, flags: u32, code: *mut CFTypeRef) -> i32;
    fn SecStaticCodeCheckValidity(code: CFTypeRef, flags: u32, requirement: CFTypeRef) -> i32;
    fn SecCodeCopyDesignatedRequirement(code: CFTypeRef, flags: u32, requirement: *mut CFTypeRef) -> i32;
    fn SecCodeCopySigningInformation(code: CFTypeRef, flags: u32, information: *mut CFTypeRef) -> i32;
    static kSecCodeInfoIdentifier: CFTypeRef;
    static kSecCodeInfoTeamIdentifier: CFTypeRef;
}

unsafe extern "C" {
    fn renamex_np(from: *const std::ffi::c_char, to: *const std::ffi::c_char, flags: u32) -> i32;
}

/// `renamex_np`'s exchange of the two paths.
const RENAME_SWAP: u32 = 0x2;
/// SecCSFlags: every architecture, nested code (frameworks, helpers), strict (no extra files in the bundle).
const VALIDITY: u32 = (1 << 0) | (1 << 3) | (1 << 4);
/// kSecCSSigningInformation: the team identifier among the signing information.
const SIGNING_INFORMATION: u32 = 1 << 1;
/// errSecCSUnsigned.
const UNSIGNED: i32 = -67062;

/// A Core Foundation object owned here, released once.
struct Owned(CFTypeRef);

impl Drop for Owned {
    fn drop(&mut self) {
        if !self.0.is_null() {
            // SAFETY: an object this code created or copied, released once.
            unsafe { CFRelease(self.0) };
        }
    }
}

/// The static code of the bundle at `path`.
fn static_code(path: &Path) -> Result<Owned, String> {
    let bytes = path.as_os_str().as_bytes();
    // SAFETY: the path's bytes and length; the URL is owned below.
    let url = Owned(unsafe {
        CFURLCreateFromFileSystemRepresentation(std::ptr::null(), bytes.as_ptr(), bytes.len() as isize, 1)
    });
    if url.0.is_null() {
        return Err(format!("{}: no URL", path.display()));
    }
    let mut code: CFTypeRef = std::ptr::null();
    // SAFETY: a valid URL and an out pointer.
    let status = unsafe { SecStaticCodeCreateWithPath(url.0, 0, &mut code) };
    let code = Owned(code);
    if status != 0 || code.0.is_null() {
        return Err(format!("{}: its code isn't read (OSStatus {status})", path.display()));
    }
    Ok(code)
}

/// The signing information's identifier and team identifier (either may be missing: unsigned, ad hoc).
struct Signer {
    info: Owned,
}

impl Signer {
    fn of(code: &Owned) -> Result<Signer, String> {
        let mut info: CFTypeRef = std::ptr::null();
        // SAFETY: a valid static code and an out pointer.
        let status = unsafe { SecCodeCopySigningInformation(code.0, SIGNING_INFORMATION, &mut info) };
        let info = Owned(info);
        if status != 0 || info.0.is_null() {
            return Err(format!("its signing information isn't read (OSStatus {status})"));
        }
        Ok(Signer { info })
    }

    fn get(&self, key: CFTypeRef) -> CFTypeRef {
        // SAFETY: a dictionary and one of the framework's keys; the value is borrowed from the dictionary.
        unsafe { CFDictionaryGetValue(self.info.0, key) }
    }

    fn identifier(&self) -> CFTypeRef {
        // SAFETY: the framework's constant.
        self.get(unsafe { kSecCodeInfoIdentifier })
    }

    fn team(&self) -> CFTypeRef {
        // SAFETY: the framework's constant.
        self.get(unsafe { kSecCodeInfoTeamIdentifier })
    }
}

fn equal(a: CFTypeRef, b: CFTypeRef) -> bool {
    // SAFETY: two Core Foundation objects, neither null.
    !a.is_null() && !b.is_null() && unsafe { CFEqual(a, b) } != 0
}

fn run(program: &str, args: &[&std::ffi::OsStr]) -> Result<(), String> {
    let out = Command::new(program).args(args).stdin(Stdio::null()).output().map_err(|e| format!("{program}: {e}"))?;
    if out.status.success() {
        Ok(())
    } else {
        Err(format!("{program}: {}: {}", out.status, String::from_utf8_lossy(&out.stderr).trim()))
    }
}

impl Tools for System {
    fn copy_from_disk_image(&self, image: &Path, volume: &Path, into: &Path) -> Result<PathBuf, String> {
        std::fs::create_dir_all(volume).map_err(|e| format!("{}: {e}", volume.display()))?;
        std::fs::create_dir_all(into).map_err(|e| format!("{}: {e}", into.display()))?;
        run(
            "/usr/bin/hdiutil",
            &[
                "attach".as_ref(),
                "-nobrowse".as_ref(),
                "-noautoopen".as_ref(),
                "-readonly".as_ref(),
                "-mountpoint".as_ref(),
                volume.as_os_str(),
                image.as_os_str(),
            ],
        )?;
        let copied = one_app(volume).map_err(|e| e.to_string()).and_then(|app| {
            let copy = into.join(app.file_name().unwrap_or_default());
            run("/usr/bin/ditto", &[app.as_os_str(), copy.as_os_str()]).map(|()| copy)
        });
        let detach = |force: bool| {
            let mut args: Vec<&std::ffi::OsStr> = vec!["detach".as_ref(), volume.as_os_str()];
            if force {
                args.push("-force".as_ref());
            }
            run("/usr/bin/hdiutil", &args)
        };
        if detach(false).is_err() {
            let _ = detach(true);
        }
        copied
    }

    fn verify(&self, new: &Path, running: &Path) -> Result<(), Signature> {
        let new_code = static_code(new).map_err(Signature::Invalid)?;
        // SAFETY: a valid static code; no requirement (its own validity first).
        let status = unsafe { SecStaticCodeCheckValidity(new_code.0, VALIDITY, std::ptr::null()) };
        if status != 0 {
            return Err(Signature::Invalid(format!("SecStaticCodeCheckValidity: OSStatus {status}")));
        }
        let new_signer = Signer::of(&new_code).map_err(Signature::Invalid)?;
        let old_code = static_code(running).map_err(Signature::Invalid)?;
        let old_signer = Signer::of(&old_code).map_err(Signature::Invalid)?;
        if !old_signer.team().is_null() {
            // A Developer ID app: the new one must satisfy the running one's designated requirement (its
            // identifier, Apple's anchor, the team).
            let mut requirement: CFTypeRef = std::ptr::null();
            // SAFETY: a valid static code and an out pointer.
            let status = unsafe { SecCodeCopyDesignatedRequirement(old_code.0, 0, &mut requirement) };
            let requirement = Owned(requirement);
            if status != 0 || requirement.0.is_null() {
                return Err(Signature::Invalid(format!("the running app's requirement: OSStatus {status}")));
            }
            // SAFETY: a valid static code and requirement.
            let status = unsafe { SecStaticCodeCheckValidity(new_code.0, VALIDITY, requirement.0) };
            return match status {
                0 => Ok(()),
                _ => Err(Signature::OtherSigner(format!("not the running app's signer (OSStatus {status})"))),
            };
        }
        // Ad hoc (or an unsigned running app): the new one ad hoc too, of the same identifier (an ad hoc
        // requirement is the code's own hash, which a new version never meets).
        if !new_signer.team().is_null() {
            return Err(Signature::OtherSigner("signed by a team, the running app ad hoc".into()));
        }
        // SAFETY: a valid static code; no requirement.
        let old_status = unsafe { SecStaticCodeCheckValidity(old_code.0, 0, std::ptr::null()) };
        if old_status == UNSIGNED || old_signer.identifier().is_null() {
            return Ok(());
        }
        if equal(old_signer.identifier(), new_signer.identifier()) {
            Ok(())
        } else {
            Err(Signature::OtherSigner("another identifier than the running app's".into()))
        }
    }

    fn exchange(&self, a: &Path, b: &Path) -> std::io::Result<bool> {
        let c = |p: &Path| CString::new(p.as_os_str().as_bytes()).map_err(std::io::Error::other);
        let (a, b) = (c(a)?, c(b)?);
        // SAFETY: two NUL-terminated paths.
        if unsafe { renamex_np(a.as_ptr(), b.as_ptr(), RENAME_SWAP) } == 0 {
            return Ok(true);
        }
        let e = std::io::Error::last_os_error();
        // (ENOTSUP, EINVAL: a volume that can't swap, HFS+ or another; then two renames)
        match e.raw_os_error() {
            Some(45 | 22) => Ok(false),
            _ => Err(e),
        }
    }

    fn open(&self, args: &[OsString]) -> Result<(), String> {
        let args: Vec<&std::ffi::OsStr> = args.iter().map(OsString::as_os_str).collect();
        run("/usr/bin/open", &args)
    }
}

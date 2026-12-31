//! (stage 21) Links on Windows: symbolic links (`CreateSymbolicLinkW`, unprivileged where Developer Mode allows),
//! junctions (a mount point's reparse data set on a new folder with `FSCTL_SET_REPARSE_POINT`), shell shortcuts
//! (`IShellLinkW` saved and loaded through `IPersistFile`, COM started on the calling thread for the call).
//!
//! An FFI module: each `unsafe` block says why it holds.

#![allow(unsafe_code)]

use crate::{LinkError, Shortcut, ShortcutIcon};
use std::ffi::OsStr;
use std::os::windows::ffi::{OsStrExt, OsStringExt};
use std::path::{Path, PathBuf};
use windows::Win32::Foundation::{CloseHandle, ERROR_INVALID_PARAMETER, ERROR_PRIVILEGE_NOT_HELD, HANDLE, LUID};
use windows::Win32::Security::{
    GetTokenInformation, LookupPrivilegeValueW, SE_CREATE_SYMBOLIC_LINK_NAME, TOKEN_PRIVILEGES, TOKEN_QUERY,
    TokenPrivileges,
};
use windows::Win32::Storage::FileSystem::{
    CreateFileW, CreateSymbolicLinkW, FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS,
    FILE_FLAG_OPEN_REPARSE_POINT, FILE_GENERIC_WRITE, FILE_SHARE_MODE, FindClose, FindFirstFileW, OPEN_EXISTING,
    SYMBOLIC_LINK_FLAG_ALLOW_UNPRIVILEGED_CREATE, SYMBOLIC_LINK_FLAG_DIRECTORY, SYMBOLIC_LINK_FLAGS, WIN32_FIND_DATAW,
};
use windows::Win32::System::Com::{
    CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoCreateInstance, CoInitializeEx,
    CoUninitialize, IPersistFile, STGM_READ,
};
use windows::Win32::System::IO::DeviceIoControl;
use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RegGetValueW};
use windows::Win32::System::Threading::{GetCurrentProcess, OpenProcessToken};
use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
use windows::core::{Interface, PCWSTR, w};

/// `FSCTL_SET_REPARSE_POINT` (winioctl.h; the windows crate's `Win32_System_Ioctl` is a large module for one number).
const FSCTL_SET_REPARSE_POINT: u32 = 0x0009_00A4;
/// `IO_REPARSE_TAG_MOUNT_POINT` (winnt.h): a junction's reparse tag.
const IO_REPARSE_TAG_MOUNT_POINT: u32 = 0xA000_0003;
/// The longest path a shell link's fields hold (`MAX_PATH`), and its arguments (`INFOTIPSIZE`).
const MAX_PATH: usize = 260;
const INFOTIPSIZE: usize = 1024;

/// `path` as a NUL-terminated wide string.
fn wide(path: &OsStr) -> Vec<u16> {
    path.encode_wide().chain(Some(0)).collect()
}

/// A wide buffer's text up to its NUL.
fn narrow(buffer: &[u16]) -> std::ffi::OsString {
    let end = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    std::ffi::OsString::from_wide(&buffer[..end])
}

/// Whether the process may make symbolic links: Developer Mode is on (its registry value), or its token has the
/// right to make them (an elevated administrator's), or — where neither says (a policy granting the right to users,
/// wine) — a link made in the temporary folder, once, and removed (the answer kept for the process).
pub(crate) fn can_make_symbolic_links() -> bool {
    static PROBED: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    developer_mode() || has_privilege(SE_CREATE_SYMBOLIC_LINK_NAME) || *PROBED.get_or_init(probe)
}

/// A dangling link made in the temporary folder and removed: whether this process can make one.
fn probe() -> bool {
    let link = std::env::temp_dir().join(format!("kompoz-link-probe-{}", std::process::id()));
    let _ = std::fs::remove_file(&link);
    let made = create_symbolic_link(&link, Path::new("kompoz-link-probe-target")).is_ok();
    let _ = std::fs::remove_file(&link);
    made
}

/// Developer Mode: `HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\AppModelUnlock`'s
/// `AllowDevelopmentWithoutDevLicense` is 1.
fn developer_mode() -> bool {
    let mut value = 0u32;
    let mut size = 4u32;
    // SAFETY: the key and value names are static wide strings; `value` is a DWORD the call writes at most `size`
    // bytes of.
    let status = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!(r"SOFTWARE\Microsoft\Windows\CurrentVersion\AppModelUnlock"),
            w!("AllowDevelopmentWithoutDevLicense"),
            RRF_RT_REG_DWORD,
            None,
            Some((&mut value as *mut u32).cast()),
            Some(&mut size),
        )
    };
    status.is_ok() && value == 1
}

/// Whether the process's token holds the privilege `name` (enabled or not: a call enables it as it needs it).
fn has_privilege(name: PCWSTR) -> bool {
    let mut luid = LUID::default();
    // SAFETY: `name` is a static wide string; `luid` is written.
    if unsafe { LookupPrivilegeValueW(PCWSTR::null(), name, &mut luid) }.is_err() {
        return false;
    }
    let mut token = HANDLE::default();
    // SAFETY: the current process's pseudo handle; `token` is written and closed below.
    if unsafe { OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut token) }.is_err() {
        return false;
    }
    let mut size = 0u32;
    // SAFETY: the size is asked first (no buffer), then the privileges read into a buffer of that size, aligned for
    // TOKEN_PRIVILEGES (u64s).
    unsafe {
        let _ = GetTokenInformation(token, TokenPrivileges, None, 0, &mut size);
        let mut buffer = vec![0u64; (size as usize).div_ceil(8).max(1)];
        let read = GetTokenInformation(token, TokenPrivileges, Some(buffer.as_mut_ptr().cast()), size, &mut size);
        let _ = CloseHandle(token);
        if read.is_err() {
            return false;
        }
        let list = &*(buffer.as_ptr() as *const TOKEN_PRIVILEGES);
        let all = std::slice::from_raw_parts(list.Privileges.as_ptr(), list.PrivilegeCount as usize);
        all.iter().any(|p| p.Luid.LowPart == luid.LowPart && p.Luid.HighPart == luid.HighPart)
    }
}

/// A symbolic link at `link` to `target`: a folder's link where `target` (from the link's folder, if relative) is
/// a folder now.
pub(crate) fn create_symbolic_link(link: &Path, target: &Path) -> Result<(), LinkError> {
    let from_link =
        if target.is_absolute() { target.to_path_buf() } else { link.parent().unwrap_or(Path::new(".")).join(target) };
    let flags = if from_link.is_dir() { SYMBOLIC_LINK_FLAG_DIRECTORY } else { SYMBOLIC_LINK_FLAGS(0) };
    let (link_w, target_w) = (wide(link.as_os_str()), wide(target.as_os_str()));
    let make = |flags: SYMBOLIC_LINK_FLAGS| {
        // SAFETY: both are NUL-terminated wide strings that outlive the call.
        let made = unsafe { CreateSymbolicLinkW(PCWSTR(link_w.as_ptr()), PCWSTR(target_w.as_ptr()), flags) };
        if made { Ok(()) } else { Err(windows::core::Error::from_thread()) }
    };
    let mut made = make(flags | SYMBOLIC_LINK_FLAG_ALLOW_UNPRIVILEGED_CREATE);
    // (a Windows before 10's Creators Update doesn't know the flag)
    if made.as_ref().is_err_and(|e| e.code() == ERROR_INVALID_PARAMETER.to_hresult()) {
        made = make(flags);
    }
    made.map_err(|e| {
        if e.code() == ERROR_PRIVILEGE_NOT_HELD.to_hresult() {
            LinkError::NeedsDeveloperMode
        } else {
            let io = std::io::Error::from_raw_os_error(e.code().0 & 0xFFFF);
            LinkError::of_io(&io, link)
        }
    })
}

/// Whether `path` is a junction: a reparse point tagged as a mount point (`FindFirstFileW`'s `dwReserved0`).
pub(crate) fn is_junction(path: &Path) -> bool {
    let path_w = wide(path.as_os_str());
    let mut data = WIN32_FIND_DATAW::default();
    // SAFETY: a NUL-terminated wide string; `data` is written; the search handle is closed at once.
    unsafe {
        let Ok(find) = FindFirstFileW(PCWSTR(path_w.as_ptr()), &mut data) else { return false };
        let _ = FindClose(find);
    }
    data.dwFileAttributes & FILE_ATTRIBUTE_REPARSE_POINT.0 != 0 && data.dwReserved0 == IO_REPARSE_TAG_MOUNT_POINT
}

/// A mount point's reparse data (`REPARSE_DATA_BUFFER`'s `MountPointReparseBuffer`) to `target` (absolute, without a
/// verbatim prefix): its substitute name `\??\C:\target`, its print name `C:\target`, each NUL-ended.
pub(crate) fn mount_point_data(target: &str) -> Vec<u8> {
    let substitute: Vec<u16> = format!(r"\??\{target}").encode_utf16().collect();
    let print: Vec<u16> = target.encode_utf16().collect();
    let (sub_bytes, print_bytes) = (substitute.len() * 2, print.len() * 2);
    // (the path buffer: the substitute name, its NUL, the print name, its NUL)
    let path_bytes = sub_bytes + 2 + print_bytes + 2;
    let mut data = Vec::with_capacity(8 + 8 + path_bytes);
    data.extend_from_slice(&IO_REPARSE_TAG_MOUNT_POINT.to_le_bytes());
    data.extend_from_slice(&((8 + path_bytes) as u16).to_le_bytes());
    data.extend_from_slice(&0u16.to_le_bytes());
    data.extend_from_slice(&0u16.to_le_bytes()); // SubstituteNameOffset
    data.extend_from_slice(&(sub_bytes as u16).to_le_bytes());
    data.extend_from_slice(&((sub_bytes + 2) as u16).to_le_bytes()); // PrintNameOffset
    data.extend_from_slice(&(print_bytes as u16).to_le_bytes());
    for unit in substitute.iter().chain(&[0]).chain(&print).chain(&[0]) {
        data.extend_from_slice(&unit.to_le_bytes());
    }
    data
}

/// A junction at `link` (a new folder) to the folder `target`.
pub(crate) fn create_junction(link: &Path, target: &Path) -> Result<(), LinkError> {
    if std::fs::symlink_metadata(link).is_ok() {
        return Err(LinkError::AlreadyExists(link.to_path_buf()));
    }
    let full = std::path::absolute(target).map_err(|e| LinkError::of_io(&e, target))?;
    match std::fs::metadata(&full) {
        Err(e) => return Err(LinkError::of_io(&e, &full)),
        Ok(m) if !m.is_dir() => return Err(LinkError::NotALink(full)),
        Ok(_) => {}
    }
    let full = crate::strip_verbatim(full);
    let text = full.to_str().ok_or_else(|| LinkError::Failed(format!("{} isn't Unicode", full.display())))?;
    // (a junction is to a local disk's folder: `C:\…`, not a share's `\\host\…`)
    if text.starts_with(r"\\") || text.len() > 0x3FF0 {
        return Err(LinkError::NotALink(full.clone()));
    }
    let data = mount_point_data(text);
    std::fs::create_dir(link).map_err(|e| LinkError::of_io(&e, link))?;
    let link_w = wide(link.as_os_str());
    // SAFETY: a NUL-terminated wide string; the handle is closed below.
    let handle = unsafe {
        CreateFileW(
            PCWSTR(link_w.as_ptr()),
            FILE_GENERIC_WRITE.0,
            FILE_SHARE_MODE(0),
            None,
            OPEN_EXISTING,
            FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS,
            None,
        )
    };
    let set = handle.and_then(|handle| {
        // SAFETY: `data` is the reparse buffer, its length said; the handle is the new folder's, closed after.
        let set = unsafe {
            DeviceIoControl(
                handle,
                FSCTL_SET_REPARSE_POINT,
                Some(data.as_ptr().cast()),
                data.len() as u32,
                None,
                0,
                None,
                None,
            )
        };
        // SAFETY: the handle CreateFileW opened.
        let _ = unsafe { CloseHandle(handle) };
        set
    });
    set.map_err(|e| {
        let _ = std::fs::remove_dir(link);
        LinkError::Failed(format!("{}: {}", link.display(), e.message()))
    })
}

/// COM started on this thread for a call, as an apartment the shell's objects want, ended as it is dropped where
/// this started it (a thread with COM already started keeps its own).
struct Com(bool);

impl Com {
    fn start() -> Com {
        // SAFETY: matched by CoUninitialize on drop where it succeeded (S_OK or S_FALSE).
        let hr = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
        Com(hr.is_ok())
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        if self.0 {
            // SAFETY: COM was started on this thread by `start`.
            unsafe { CoUninitialize() };
        }
    }
}

fn failed(at: &Path, e: windows::core::Error) -> LinkError {
    LinkError::Failed(format!("{}: {}", at.display(), e.message()))
}

/// A shell link saved at `at`.
pub(crate) fn create_shortcut(at: &Path, shortcut: &Shortcut) -> Result<(), LinkError> {
    let _com = Com::start();
    let target = std::path::absolute(&shortcut.target).unwrap_or_else(|_| shortcut.target.clone());
    let at_full = std::path::absolute(at).unwrap_or_else(|_| at.to_path_buf());
    let (target_w, args_w, desc_w) =
        (wide(target.as_os_str()), wide(OsStr::new(&shortcut.arguments)), wide(OsStr::new(&shortcut.description)));
    let at_w = wide(at_full.as_os_str());
    // SAFETY: COM is started on this thread; every string is NUL-terminated and outlives its call.
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).map_err(|e| failed(at, e))?;
        link.SetPath(PCWSTR(target_w.as_ptr())).map_err(|e| failed(at, e))?;
        link.SetArguments(PCWSTR(args_w.as_ptr())).map_err(|e| failed(at, e))?;
        link.SetDescription(PCWSTR(desc_w.as_ptr())).map_err(|e| failed(at, e))?;
        if let Some(dir) = &shortcut.working_directory {
            let dir_w = wide(dir.as_os_str());
            link.SetWorkingDirectory(PCWSTR(dir_w.as_ptr())).map_err(|e| failed(at, e))?;
        }
        if let Some(icon) = &shortcut.icon {
            let icon_w = wide(icon.path.as_os_str());
            link.SetIconLocation(PCWSTR(icon_w.as_ptr()), icon.index).map_err(|e| failed(at, e))?;
        }
        let file: IPersistFile = link.cast().map_err(|e| failed(at, e))?;
        file.Save(PCWSTR(at_w.as_ptr()), true).map_err(|e| {
            let io = std::io::Error::from_raw_os_error(e.code().0 & 0xFFFF);
            match LinkError::of_io(&io, at) {
                LinkError::Failed(_) => failed(at, e),
                known => known,
            }
        })
    }
}

/// The shell link saved at `at`.
pub(crate) fn read_shortcut(at: &Path) -> Result<Shortcut, LinkError> {
    std::fs::metadata(at).map_err(|e| LinkError::of_io(&e, at))?;
    let _com = Com::start();
    let at_full = std::path::absolute(at).unwrap_or_else(|_| at.to_path_buf());
    let at_w = wide(at_full.as_os_str());
    // SAFETY: COM is started on this thread; the buffers are as long as said to each call.
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).map_err(|e| failed(at, e))?;
        let file: IPersistFile = link.cast().map_err(|e| failed(at, e))?;
        file.Load(PCWSTR(at_w.as_ptr()), STGM_READ).map_err(|_| LinkError::NotALink(at.to_path_buf()))?;
        let mut path = vec![0u16; MAX_PATH * 4];
        // (SLGP_RAWPATH: the path as saved, its variables not expanded)
        let _ = link.GetPath(&mut path, std::ptr::null_mut(), 0x4);
        let mut arguments = vec![0u16; INFOTIPSIZE * 32];
        let _ = link.GetArguments(&mut arguments);
        let mut dir = vec![0u16; MAX_PATH * 4];
        let _ = link.GetWorkingDirectory(&mut dir);
        let mut icon = vec![0u16; MAX_PATH * 4];
        let mut index = 0i32;
        let _ = link.GetIconLocation(&mut icon, &mut index);
        let mut description = vec![0u16; INFOTIPSIZE];
        let _ = link.GetDescription(&mut description);
        let dir = narrow(&dir);
        let icon = narrow(&icon);
        Ok(Shortcut {
            target: PathBuf::from(narrow(&path)),
            arguments: narrow(&arguments).to_string_lossy().into_owned(),
            working_directory: (!dir.is_empty()).then(|| PathBuf::from(dir)),
            icon: (!icon.is_empty()).then(|| ShortcutIcon { path: PathBuf::from(icon), index }),
            description: narrow(&description).to_string_lossy().into_owned(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_junctions_data_is_a_mount_points() {
        let data = mount_point_data(r"C:\x");
        assert_eq!(u32::from_le_bytes(data[0..4].try_into().unwrap()), IO_REPARSE_TAG_MOUNT_POINT);
        // (`\??\C:\x` is 8 units, `C:\x` 4: 16 + 2 + 8 + 2 bytes, and the 8 of the offsets)
        assert_eq!(u16::from_le_bytes([data[4], data[5]]), 8 + 28);
        assert_eq!(u16::from_le_bytes([data[10], data[11]]), 16);
        assert_eq!(u16::from_le_bytes([data[12], data[13]]), 18);
        assert_eq!(u16::from_le_bytes([data[14], data[15]]), 8);
        assert_eq!(data.len(), 16 + 28);
    }
}

//! (stage 21) "Open with" on Windows ([`ShellHandlers`]): the shell's association handlers of a file's extension
//! (`SHAssocEnumHandlers`, the recommended ones — those the Explorer's "Open with" lists first): each one's name
//! (`IAssocHandler::GetName`: its program's path, or a Store app's id), its display name, its icon (its location's
//! icon drawn in pixels, or a Store app's image file); the default the one `AssocQueryString` names; files opened
//! with one (`IAssocHandler::Invoke` with their shell items' data object), and the "Open with" dialog
//! (`SHOpenWithDialog`, which opens the file with the app chosen). A MIME type's extension is the registry's
//! (`HKEY_CLASSES_ROOT\MIME\Database\Content Type`), else kompoz-mime's. Windows lets no app make an app the default
//! (the user does: Settings, the dialog's "Always use this app").
//!
//! An FFI module: each `unsafe` block says why it holds. Each call is on a thread of its own, COM started on it as
//! a single-threaded apartment (as the shell's objects want).

#![allow(unsafe_code)]

use crate::{AppIcon, AppInfo, OpenWithBackend, OpenWithError, OpenWithFeature};
use kompoz_platform_sys::windows::sys::{narrow, wide};
use std::path::{Path, PathBuf};
use windows::Win32::Graphics::Gdi::{
    BI_RGB, BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, DIB_RGB_COLORS, DeleteDC, DeleteObject, GetDIBits,
    HGDIOBJ,
};
use windows::Win32::System::Com::{
    COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoTaskMemFree, CoUninitialize, IDataObject,
};
use windows::Win32::System::Registry::{HKEY_CLASSES_ROOT, RRF_RT_REG_SZ, RegGetValueW};
use windows::Win32::UI::Shell::Common::ITEMIDLIST;
use windows::Win32::UI::Shell::{
    ASSOC_FILTER_RECOMMENDED, ASSOCF_INIT_IGNOREUNKNOWN, ASSOCSTR, ASSOCSTR_APPID, ASSOCSTR_EXECUTABLE,
    AssocQueryStringW, BHID_DataObject, ExtractIconExW, IAssocHandler, ILFree, OAIF_ALLOW_REGISTRATION, OAIF_EXEC,
    OAIF_REGISTER_EXT, OPENASINFO, SHAssocEnumHandlers, SHCreateShellItemArrayFromIDLists, SHLoadIndirectString,
    SHOpenWithDialog, SHParseDisplayName,
};
use windows::Win32::UI::WindowsAndMessaging::{DestroyIcon, GetIconInfo, HICON, ICONINFO};
use windows::core::{PCWSTR, PWSTR};

/// `ERROR_CANCELLED` as an HRESULT: the dialog closed without a choice.
const CANCELLED: i32 = 0x800704C7_u32 as i32;

/// The shell's association handlers.
pub(crate) struct ShellHandlers;

/// COM, started on this thread for as long as it lives.
struct Com;

impl Com {
    fn start() -> Com {
        // SAFETY: COM started on this thread, once; matched by the guard's CoUninitialize.
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
        Com
    }
}

impl Drop for Com {
    fn drop(&mut self) {
        // SAFETY: COM was started on this thread by `start`.
        unsafe { CoUninitialize() };
    }
}

/// A string the shell allocated (CoTaskMemAlloc), read and freed.
fn taken(s: PWSTR) -> String {
    if s.is_null() {
        return String::new();
    }
    // SAFETY: `s` is a NUL-terminated string the call allocated, ours to free once read.
    unsafe {
        let text = s.to_string().unwrap_or_default();
        CoTaskMemFree(Some(s.0 as *const _));
        text
    }
}

/// `.ext` of a path, else of a MIME type (the registry's, else kompoz-mime's).
fn extension_for(path: Option<&Path>, mime_type: &str) -> Option<String> {
    if let Some(e) = path.and_then(|p| p.extension()).map(|e| e.to_string_lossy().into_owned()) {
        return Some(format!(".{e}"));
    }
    let key = wide(&format!("MIME\\Database\\Content Type\\{mime_type}"));
    let value = wide("Extension");
    let mut buf = [0u16; 64];
    let mut size = (buf.len() * 2) as u32;
    // SAFETY: the key and value names are NUL-terminated; `buf` has `size` bytes of room.
    let found = unsafe {
        RegGetValueW(
            HKEY_CLASSES_ROOT,
            PCWSTR(key.as_ptr()),
            PCWSTR(value.as_ptr()),
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut size),
        )
    };
    if found.is_ok() {
        let ext = narrow(&buf);
        if ext.starts_with('.') {
            return Some(ext);
        }
    }
    kompoz_mime::MimeTypeMap::get_singleton().get_extension_from_mime_type(mime_type).map(|e| format!(".{e}"))
}

/// What `AssocQueryString` says of `extension`'s default (`what`): its program, or a Store app's id.
fn query(extension: &str, what: ASSOCSTR) -> Option<String> {
    let ext = wide(extension);
    let verb = wide("open");
    let mut buf = vec![0u16; 1024];
    let mut len = buf.len() as u32;
    // SAFETY: the strings are NUL-terminated; `buf` has `len` characters of room.
    let hr = unsafe {
        AssocQueryStringW(
            ASSOCF_INIT_IGNOREUNKNOWN,
            what,
            PCWSTR(ext.as_ptr()),
            PCWSTR(verb.as_ptr()),
            Some(PWSTR(buf.as_mut_ptr())),
            &mut len,
        )
    };
    (hr.is_ok() && len > 1).then(|| narrow(&buf)).filter(|s| !s.is_empty())
}

/// The recommended handlers of `extension`.
fn handlers(extension: &str) -> Result<Vec<IAssocHandler>, OpenWithError> {
    let ext = wide(extension);
    // SAFETY: `ext` is NUL-terminated.
    let all = unsafe { SHAssocEnumHandlers(PCWSTR(ext.as_ptr()), ASSOC_FILTER_RECOMMENDED) }
        .map_err(|e| OpenWithError::Failed(e.message()))?;
    let mut out = Vec::new();
    loop {
        let mut one = [None];
        let mut fetched = 0u32;
        // SAFETY: `one` has room for one handler; `fetched` says whether it came.
        let next = unsafe { all.Next(&mut one, Some(&mut fetched)) };
        match (next, one[0].take()) {
            (Ok(()), Some(h)) if fetched == 1 => out.push(h),
            _ => break,
        }
    }
    Ok(out)
}

/// A handler's name: the id [`AppInfo::id`] is.
fn name_of(h: &IAssocHandler) -> String {
    // SAFETY: a handler of the enumeration's; the string is the caller's to free (`taken`).
    taken(unsafe { h.GetName() }.unwrap_or(PWSTR::null()))
}

/// An icon's pixels (RGBA, not premultiplied: the icon's own alpha, or its mask's where it has none).
fn icon_pixels(icon: HICON) -> Option<AppIcon> {
    let mut info = ICONINFO::default();
    // SAFETY: `icon` is a valid icon; `info` is written by the call (its bitmaps ours to delete).
    unsafe { GetIconInfo(icon, &mut info) }.ok()?;
    let read = |bitmap| -> Option<(u32, u32, Vec<u8>)> {
        // SAFETY: a memory DC compatible with the screen, deleted below.
        let dc = unsafe { CreateCompatibleDC(None) };
        let mut bmi = BITMAPINFO::default();
        bmi.bmiHeader.biSize = std::mem::size_of::<BITMAPINFOHEADER>() as u32;
        // SAFETY: a first call with no buffer fills the header with the bitmap's size.
        let got = unsafe { GetDIBits(dc, bitmap, 0, 0, None, &mut bmi, DIB_RGB_COLORS) };
        let (w, h) = (bmi.bmiHeader.biWidth.unsigned_abs(), bmi.bmiHeader.biHeight.unsigned_abs());
        let mut out = None;
        if got != 0 && w > 0 && h > 0 && w <= 1024 && h <= 1024 {
            bmi.bmiHeader.biBitCount = 32;
            bmi.bmiHeader.biCompression = BI_RGB.0;
            bmi.bmiHeader.biHeight = -(h as i32);
            let mut bgra = vec![0u8; (w * h * 4) as usize];
            // SAFETY: `bgra` has room for `h` rows of `w` 32-bit pixels, as the header asks.
            let rows = unsafe { GetDIBits(dc, bitmap, 0, h, Some(bgra.as_mut_ptr().cast()), &mut bmi, DIB_RGB_COLORS) };
            if rows as u32 == h {
                out = Some((w, h, bgra));
            }
        }
        // SAFETY: the DC made above.
        let _ = unsafe { DeleteDC(dc) };
        out
    };
    let colour = read(info.hbmColor);
    let mask = read(info.hbmMask);
    // SAFETY: the bitmaps GetIconInfo made, ours to delete.
    unsafe {
        let _ = DeleteObject(HGDIOBJ(info.hbmColor.0));
        let _ = DeleteObject(HGDIOBJ(info.hbmMask.0));
    }
    let (w, h, bgra) = colour?;
    let has_alpha = bgra.as_chunks::<4>().0.iter().any(|p| p[3] != 0);
    let mut rgba = Vec::with_capacity(bgra.len());
    for (i, p) in bgra.as_chunks::<4>().0.iter().enumerate() {
        let alpha = if has_alpha {
            p[3]
        } else {
            // (no alpha: the mask's black pixels are the icon's)
            match &mask {
                Some((_, _, m)) if m.len() == bgra.len() && m[i * 4] != 0 => 0,
                _ => 255,
            }
        };
        rgba.extend_from_slice(&[p[2], p[1], p[0], alpha]);
    }
    Some(AppIcon::Pixels { width: w, height: h, rgba })
}

/// A handler's icon: a Store app's image file, else the icon at its location in pixels.
fn icon_of(h: &IAssocHandler) -> Option<AppIcon> {
    let mut path = PWSTR::null();
    let mut index = 0i32;
    // SAFETY: a handler of the enumeration's; the path is the caller's to free (`taken`).
    unsafe { h.GetIconLocation(&mut path, &mut index) }.ok()?;
    let location = taken(path);
    if location.starts_with('@') {
        // (a Store app's resource: the image file it is)
        let source = wide(&location);
        let mut buf = vec![0u16; 1024];
        // SAFETY: `source` is NUL-terminated, `buf` the room for the answer.
        unsafe { SHLoadIndirectString(PCWSTR(source.as_ptr()), &mut buf, None) }.ok()?;
        let file = PathBuf::from(narrow(&buf));
        return file.is_file().then_some(AppIcon::File(file));
    }
    let file = wide(&location);
    let mut large = HICON::default();
    // SAFETY: `file` is NUL-terminated; one large icon asked for, written to `large`.
    let n = unsafe { ExtractIconExW(PCWSTR(file.as_ptr()), index, Some(&mut large), None, 1) };
    if n == 0 || large.is_invalid() {
        return None;
    }
    let icon = icon_pixels(large);
    // SAFETY: the icon ExtractIconExW made.
    let _ = unsafe { DestroyIcon(large) };
    icon
}

/// The data object of `paths`' shell items (what a handler is invoked with).
fn data_object(paths: &[PathBuf]) -> Result<IDataObject, OpenWithError> {
    let mut pidls: Vec<*mut ITEMIDLIST> = Vec::new();
    let mut failed = None;
    for p in paths {
        let name = wide(&p.to_string_lossy());
        let mut pidl = std::ptr::null_mut();
        // SAFETY: `name` is NUL-terminated; the item id list is ours to free (ILFree below).
        match unsafe { SHParseDisplayName(PCWSTR(name.as_ptr()), None, &mut pidl, 0, None) } {
            Ok(()) => pidls.push(pidl),
            Err(e) => {
                failed = Some(OpenWithError::Failed(format!("{}: {}", p.display(), e.message())));
                break;
            }
        }
    }
    let result = match failed {
        Some(e) => Err(e),
        None => {
            let list: Vec<*const ITEMIDLIST> = pidls.iter().map(|p| *p as *const _).collect();
            // SAFETY: `list` holds valid absolute item id lists.
            unsafe { SHCreateShellItemArrayFromIDLists(&list) }
                // SAFETY: an item array's data object, by its handler id.
                .and_then(|items| unsafe { items.BindToHandler::<_, IDataObject>(None, &BHID_DataObject) })
                .map_err(|e| OpenWithError::Failed(e.message()))
        }
    };
    for p in pidls {
        // SAFETY: each list SHParseDisplayName made, freed once.
        unsafe { ILFree(Some(p as *const _)) };
    }
    result
}

impl OpenWithBackend for ShellHandlers {
    fn is_available(&self, feature: OpenWithFeature) -> bool {
        feature != OpenWithFeature::SetDefault
    }

    fn apps_for(&self, path: Option<&Path>, mime_type: &str) -> Result<Vec<AppInfo>, OpenWithError> {
        let _com = Com::start();
        let Some(extension) = extension_for(path, mime_type) else { return Ok(Vec::new()) };
        let defaults: Vec<String> =
            [ASSOCSTR_EXECUTABLE, ASSOCSTR_APPID].into_iter().filter_map(|w| query(&extension, w)).collect();
        let mut apps = Vec::new();
        for h in handlers(&extension)? {
            let id = name_of(&h);
            if id.is_empty() {
                continue;
            }
            // SAFETY: a handler of the enumeration's; the string is the caller's to free (`taken`).
            let name = taken(unsafe { h.GetUIName() }.unwrap_or(PWSTR::null()));
            let is_default = defaults.iter().any(|d| d.eq_ignore_ascii_case(&id));
            apps.push(AppInfo {
                name: if name.is_empty() { id.clone() } else { name },
                icon: icon_of(&h),
                id,
                is_default,
            });
        }
        Ok(crate::default_first(apps))
    }

    fn open_with(&self, app_id: &str, paths: &[PathBuf], mime_types: &[String]) -> Result<(), OpenWithError> {
        let _com = Com::start();
        let extension = extension_for(paths.first().map(PathBuf::as_path), mime_types.first().map_or("", |s| s))
            .ok_or_else(|| OpenWithError::NoSuchApp(app_id.to_string()))?;
        let handler = handlers(&extension)?
            .into_iter()
            .find(|h| name_of(h).eq_ignore_ascii_case(app_id))
            .ok_or_else(|| OpenWithError::NoSuchApp(app_id.to_string()))?;
        let data = data_object(paths)?;
        // SAFETY: a handler of the enumeration's, invoked with the files' data object.
        unsafe { handler.Invoke(&data) }.map_err(|e| OpenWithError::Failed(e.message()))
    }

    fn choose_app_for(&self, path: &Path, _: &str) -> Result<(), OpenWithError> {
        let _com = Com::start();
        let file = wide(&path.to_string_lossy());
        let info = OPENASINFO {
            pcszFile: PCWSTR(file.as_ptr()),
            pcszClass: PCWSTR::null(),
            oaifInFlags: OAIF_ALLOW_REGISTRATION | OAIF_REGISTER_EXT | OAIF_EXEC,
        };
        // SAFETY: `info` names a NUL-terminated path alive for the call (which shows the dialog until it closes).
        match unsafe { SHOpenWithDialog(None, &info) } {
            Ok(()) => Ok(()),
            Err(e) if e.code().0 == CANCELLED => Err(OpenWithError::Cancelled),
            Err(e) => Err(OpenWithError::Failed(e.message())),
        }
    }

    fn set_default_app(&self, _: &str, _: &str) -> Result<(), OpenWithError> {
        Err(OpenWithError::Unsupported)
    }
}

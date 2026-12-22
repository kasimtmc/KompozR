//! Shared libraries loaded at run time, on every desktop and mobile platform: `dlopen` and `dlsym` on Unix (Linux,
//! Android, macOS), `LoadLibraryW` and `GetProcAddress` on Windows. The core's FFI modules (xkbcommon, Wayland's
//! client, X11's, the WebViews' loaders …) and the KompozR libraries' (kompoz-mpv's libmpv, its EGL; the media
//! engines' GStreamer) turn the symbols they look up into functions; what a symbol is, the module looking it up says,
//! and it keeps the library while it uses the symbol.

#![allow(unsafe_code)]

use std::ffi::{CStr, c_void};

/// A shared library, loaded now with its symbols kept to itself (`RTLD_NOW | RTLD_LOCAL` on Unix), closed when dropped
/// unless it was opened to be kept ([`open_kept`](Library::open_kept): the process's from then on).
pub struct Library {
    handle: *mut c_void,
    kept: bool,
}

impl Library {
    /// The first of `names` that loads ("libxkbcommon.so.0", then "libxkbcommon.so"; a name or a path); why none did.
    pub fn open(names: &[&str]) -> Result<Library, String> {
        let mut why = String::new();
        for name in names {
            match open_one(name) {
                Ok(handle) => return Ok(Library { handle, kept: false }),
                Err(e) => why = e,
            }
        }
        Err(if why.is_empty() { format!("{} not found", names.join(", ")) } else { why })
    }

    /// [`open`](Library::open), the library never closed (its symbols kept by code that doesn't hold it: a library
    /// whose functions a table of pointers keeps, an API loaded once).
    pub fn open_kept(names: &[&str]) -> Result<Library, String> {
        Library::open(names).map(|mut library| {
            library.kept = true;
            library
        })
    }

    /// The address of the symbol `name`, if the library has it.
    pub fn symbol(&self, name: &CStr) -> Option<*mut c_void> {
        // SAFETY: the handle is open while `self` lives; `name` is a valid C string.
        let p = unsafe { sys::symbol(self.handle, name) };
        (!p.is_null()).then_some(p)
    }
}

impl Drop for Library {
    fn drop(&mut self) {
        if !self.kept {
            // SAFETY: the handle opened, closed once; no symbol of it is used after (its users hold the library).
            unsafe { sys::close(self.handle) };
        }
    }
}

// SAFETY: a library's handle may be used and closed from any thread (dlsym and dlclose, GetProcAddress and
// FreeLibrary are thread-safe).
unsafe impl Send for Library {}
// SAFETY: as above: looking symbols up from several threads at once is safe.
unsafe impl Sync for Library {}

fn open_one(name: &str) -> Result<*mut c_void, String> {
    // SAFETY: the library's constructors run, as linking it would run them.
    unsafe { sys::open(name) }
}

#[cfg(unix)]
mod sys {
    use super::{CStr, c_void};
    use std::ffi::CString;

    pub(super) unsafe fn open(name: &str) -> Result<*mut c_void, String> {
        let c = CString::new(name).map_err(|_| format!("{name}: a NUL in the name"))?;
        // SAFETY: `c` is a valid C string (the caller's contract: the library's constructors may run).
        let handle = unsafe { libc::dlopen(c.as_ptr(), libc::RTLD_NOW | libc::RTLD_LOCAL) };
        if handle.is_null() {
            let why = error();
            return Err(if why.is_empty() { format!("{name} can't be opened") } else { why });
        }
        Ok(handle)
    }

    pub(super) unsafe fn symbol(handle: *mut c_void, name: &CStr) -> *mut c_void {
        // SAFETY: an open handle (the caller's) and a valid C string.
        unsafe { libc::dlsym(handle, name.as_ptr()) }
    }

    pub(super) unsafe fn close(handle: *mut c_void) {
        // SAFETY: the caller's: an open handle, closed once.
        unsafe { libc::dlclose(handle) };
    }

    /// dlerror's message (none: an empty string).
    fn error() -> String {
        // SAFETY: dlerror returns null or a C string valid until the next dl call on this thread, copied at once.
        let e = unsafe { libc::dlerror() };
        if e.is_null() {
            return String::new();
        }
        // SAFETY: not null: a valid C string, as above.
        unsafe { CStr::from_ptr(e) }.to_string_lossy().into_owned()
    }
}

#[cfg(windows)]
mod sys {
    use super::{CStr, c_void};

    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn LoadLibraryW(name: *const u16) -> *mut c_void;
        fn GetProcAddress(module: *mut c_void, name: *const u8) -> *mut c_void;
        fn FreeLibrary(module: *mut c_void) -> i32;
        fn GetLastError() -> u32;
    }

    pub(super) unsafe fn open(name: &str) -> Result<*mut c_void, String> {
        let wide: Vec<u16> = name.encode_utf16().chain(std::iter::once(0)).collect();
        // SAFETY: a NUL-terminated UTF-16 name (the caller's contract: the library's DllMain runs).
        let handle = unsafe { LoadLibraryW(wide.as_ptr()) };
        if handle.is_null() {
            // SAFETY: a plain call, right after the failed one.
            return Err(format!("{name} can't be loaded (error {})", unsafe { GetLastError() }));
        }
        Ok(handle)
    }

    pub(super) unsafe fn symbol(handle: *mut c_void, name: &CStr) -> *mut c_void {
        // SAFETY: an open module (the caller's) and a NUL-terminated name.
        unsafe { GetProcAddress(handle, name.as_ptr().cast()) }
    }

    pub(super) unsafe fn close(handle: *mut c_void) {
        // SAFETY: the caller's: an open module, freed once.
        unsafe { FreeLibrary(handle) };
    }
}

#[cfg(not(any(unix, windows)))]
mod sys {
    use super::{CStr, c_void};

    pub(super) unsafe fn open(name: &str) -> Result<*mut c_void, String> {
        Err(format!("{name}: no shared libraries on this platform"))
    }

    pub(super) unsafe fn symbol(_handle: *mut c_void, _name: &CStr) -> *mut c_void {
        std::ptr::null_mut()
    }

    pub(super) unsafe fn close(_handle: *mut c_void) {}
}

#[cfg(all(test, target_os = "linux"))]
mod tests {
    use super::Library;

    #[test]
    fn a_library_is_opened_and_its_symbols_found() {
        let z = Library::open(&["libz-none.so.9", "libz.so.1"]).expect("zlib");
        assert!(z.symbol(c"zlibVersion").is_some());
        assert!(z.symbol(c"no_such_symbol_here").is_none());
        let why = Library::open(&["libkompoz-none.so"]).err().expect("none");
        assert!(why.contains("libkompoz-none.so"), "{why}");
        let kept = Library::open_kept(&["libz.so.1"]).expect("zlib");
        assert!(kept.symbol(c"zlibVersion").is_some());
    }
}

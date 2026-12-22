//! Win32 helpers the Windows platform and the KompozR libraries' Windows backends share, made safe here: wide
//! strings and the ANSI code page, the last error, the process's AppUserModelID, the debugger's output, a panic
//! caught in a callback Windows called (a window procedure, a COM object's method) carried out of Win32's frames and
//! resumed on the loop, whether this runs under wine. (The platform's own Win32 layer — windows, messages, the
//! clipboard, monitors — is kompoz-platform's `windows::sys`, which re-exports these.)
//!
//! An FFI module: each `unsafe` block says why it holds.

#![allow(unsafe_code)]

use ::windows::Win32::Foundation::GetLastError;
use ::windows::Win32::System::Diagnostics::Debug::OutputDebugStringW;
use ::windows::Win32::System::LibraryLoader::{GetModuleHandleW, GetProcAddress};
use ::windows::core::PCWSTR;
use std::any::Any;
use std::cell::RefCell;

// ---- Strings ----------------------------------------------------------------------------------------------------

/// `s` as UTF-16 with a terminating 0 (what Win32's wide functions take).
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// UTF-16 as UTF-8, up to its first 0 (unpaired surrogates as U+FFFD).
pub fn narrow(w: &[u16]) -> String {
    let end = w.iter().position(|&c| c == 0).unwrap_or(w.len());
    String::from_utf16_lossy(&w[..end])
}

/// Text in the ANSI code page (`CF_TEXT`'s: what it can't say as its default character), without a 0.
pub fn ansi_of(text: &str) -> Vec<u8> {
    use ::windows::Win32::Globalization::{CP_ACP, WideCharToMultiByte};
    let units: Vec<u16> = text.encode_utf16().collect();
    if units.is_empty() {
        return Vec::new();
    }
    // SAFETY: the first call measures (no buffer), the second writes up to the buffer's length.
    unsafe {
        let n = WideCharToMultiByte(CP_ACP, 0, &units, None, ::windows::core::PCSTR::null(), None);
        let mut out = vec![0u8; n.max(0) as usize];
        let n = WideCharToMultiByte(CP_ACP, 0, &units, Some(&mut out), ::windows::core::PCSTR::null(), None);
        out.truncate(n.max(0) as usize);
        out
    }
}

/// Text in the ANSI code page as Unicode.
pub fn text_of_ansi(bytes: &[u8]) -> String {
    use ::windows::Win32::Globalization::{CP_ACP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS, MultiByteToWideChar};
    if bytes.is_empty() {
        return String::new();
    }
    // SAFETY: the first call measures (no buffer), the second writes up to the buffer's length.
    unsafe {
        let n = MultiByteToWideChar(CP_ACP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0), bytes, None);
        let mut out = vec![0u16; n.max(0) as usize];
        let n = MultiByteToWideChar(CP_ACP, MULTI_BYTE_TO_WIDE_CHAR_FLAGS(0), bytes, Some(&mut out));
        String::from_utf16_lossy(&out[..n.max(0) as usize])
    }
}

/// `GetLastError`'s code, as the log shows it.
pub fn last_error() -> String {
    // SAFETY: reads the thread's last error.
    let code = unsafe { GetLastError() };
    format!("error {}", code.0)
}

// ---- The process -------------------------------------------------------------------------------------------------

/// The process's AppUserModelID (`SetCurrentProcessExplicitAppUserModelID`).
pub fn set_app_user_model_id(id: &str) -> ::windows::core::Result<()> {
    let wide: Vec<u16> = id.encode_utf16().chain(std::iter::once(0)).collect();
    // SAFETY: a NUL-terminated string alive across the call, which copies it.
    unsafe {
        ::windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID(::windows::core::PCWSTR(wide.as_ptr()))
    }
}

/// A line to the debugger (`OutputDebugStringW`: Visual Studio's output, DebugView, wine's `+debugstr`).
pub fn debug_output(line: &str) {
    let text = wide(&format!("{line}\n"));
    // SAFETY: a 0-terminated wide string living through the call.
    unsafe { OutputDebugStringW(PCWSTR(text.as_ptr())) };
}

/// Whether this runs under wine (its ntdll says its version): what tests whose Windows parts wine lacks, or has
/// where Windows doesn't (an input method that composes), ask (the display tests too).
pub fn under_wine() -> bool {
    // SAFETY: queries of the process's ntdll.
    unsafe {
        GetModuleHandleW(::windows::core::w!("ntdll.dll"))
            .is_ok_and(|m| GetProcAddress(m, ::windows::core::s!("wine_get_version")).is_some())
    }
}

// ---- Panics in callbacks ---------------------------------------------------------------------------------------

kompoz_runtime::tls::thread_local! {
    /// A panic caught in a window procedure (it can't unwind through Win32's frames), resumed once out of them.
    static PANIC: RefCell<Option<Box<dyn Any + Send>>> = const { RefCell::new(None) };
}

/// A panic a window procedure caught, unwound from here (out of Win32's frames: after `DispatchMessageW`, after a
/// call that sent messages).
pub fn resume_panic() {
    if let Some(payload) = PANIC.with(|p| p.borrow_mut().take()) {
        std::panic::resume_unwind(payload);
    }
}

/// A panic caught by a callback Windows called (a window procedure's: it can't unwind through Win32's frames), kept
/// for [`resume_panic`].
pub fn keep_panic(payload: Box<dyn Any + Send>) {
    PANIC.with(|p| *p.borrow_mut() = Some(payload));
}

/// `f`'s answer, or `fallback` if it panicked — the panic kept for [`resume_panic`] (what a COM object's method
/// called by Windows does: WebView2's handlers can't unwind through its frames either).
pub fn catch_panic<R>(fallback: R, f: impl FnOnce() -> R) -> R {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(r) => r,
        Err(payload) => {
            keep_panic(payload);
            fallback
        }
    }
}

// ---- The process's modules ---------------------------------------------------------------------------------------

#[link(name = "kernel32")]
unsafe extern "system" {
    /// psapi's EnumProcessModules as kernel32 has it since Windows 7 (no psapi.lib, no `windows` feature).
    fn K32EnumProcessModules(process: isize, modules: *mut isize, size: u32, needed: *mut u32) -> i32;
    fn K32GetModuleFileNameExW(process: isize, module: isize, name: *mut u16, size: u32) -> u32;
}

/// (stage 20) The paths of the modules (DLLs and the program) this process has loaded now (`KOMPOZ_INFO`'s list).
pub fn loaded_modules() -> Vec<String> {
    const CURRENT_PROCESS: isize = -1; // (GetCurrentProcess's pseudo handle)
    let mut modules: Vec<isize> = vec![0; 512];
    let mut needed = 0u32;
    loop {
        let size = (modules.len() * size_of::<isize>()) as u32;
        // SAFETY: `modules` has `size` bytes; `needed` is written.
        if unsafe { K32EnumProcessModules(CURRENT_PROCESS, modules.as_mut_ptr(), size, &mut needed) } == 0 {
            return Vec::new();
        }
        if needed <= size {
            modules.truncate(needed as usize / size_of::<isize>());
            break;
        }
        modules.resize(needed as usize / size_of::<isize>() + 16, 0);
    }
    let mut name = vec![0u16; 1024];
    modules
        .iter()
        .filter_map(|&module| {
            // SAFETY: `name` has room for its length in u16s; the module handle came from the process's list.
            let n = unsafe { K32GetModuleFileNameExW(CURRENT_PROCESS, module, name.as_mut_ptr(), name.len() as u32) };
            (n > 0).then(|| narrow(&name[..n as usize]))
        })
        .collect()
}

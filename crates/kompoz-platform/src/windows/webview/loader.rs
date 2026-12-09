//! WebView2's environment (one per process, shared by its WebViews and the cookie store: one browser process, one
//! profile in one user data folder), made the way WebView2's own loader makes it:
//! - where the app ships the SDK's `WebView2Loader.dll` beside it, through it (`CreateCoreWebView2EnvironmentWithOptions`,
//!   the documented way: it also honours a fixed-version runtime and the `WEBVIEW2_*` variables and policies);
//! - otherwise our own loader, so that an app needs nothing beside it: the Evergreen runtime's install folder from
//!   EdgeUpdate's registry (`Software\Microsoft\EdgeUpdate\ClientState\{F3017226-…}`'s `EBWebView`, the machine's
//!   then the user's, in the 32-bit view where EdgeUpdate writes), its `EBWebView\<arch>\EmbeddedBrowserWebView.dll`
//!   loaded and its `CreateWebViewEnvironmentWithOptionsInternal` called as the SDK's loader calls it (as
//!   OpenWebView2Loader documents it: `(true, 0 = an installed runtime, the user data folder, the options, the
//!   handler)`).
//!
//! Its user data folder (where its profile, cookies included, is kept): `WEBVIEW2_USER_DATA_FOLDER` if set, else
//! `%LOCALAPPDATA%\<program's name>\WebView2` — not WebView2's default beside the program, which an installed app
//! (in Program Files) can't write.

#![allow(unsafe_code)]

use super::com::{EnvironmentCompleted, ICoreWebView2Environment};
use ::windows::Win32::Foundation::HMODULE;
use ::windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use ::windows::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use ::windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RRF_SUBKEY_WOW6432KEY, RegGetValueW,
};
use ::windows_core::{HRESULT, Interface, PCWSTR, s};
use std::cell::RefCell;
use std::ffi::c_void;
use std::path::PathBuf;

/// The Evergreen runtime's (stable channel's) id in EdgeUpdate's registry.
const STABLE: &str = "{F3017226-FE2A-4295-8BDF-00C3A9A7E4C5}";

/// The client library's folder for this process's architecture.
#[cfg(target_arch = "x86_64")]
const ARCH: &str = "x64";
#[cfg(target_arch = "aarch64")]
const ARCH: &str = "arm64";
#[cfg(target_arch = "x86")]
const ARCH: &str = "x86";

/// `WebView2Loader.dll`'s `CreateCoreWebView2EnvironmentWithOptions`.
type CreateWithOptions = unsafe extern "system" fn(PCWSTR, PCWSTR, *mut c_void, *mut c_void) -> HRESULT;
/// The runtime's `CreateWebViewEnvironmentWithOptionsInternal`.
type CreateInternal = unsafe extern "system" fn(bool, i32, PCWSTR, *mut c_void, *mut c_void) -> HRESULT;

/// How the environment is made here.
#[derive(Clone)]
enum Loader {
    Sdk(CreateWithOptions),
    Runtime(CreateInternal),
}

/// What is waiting for the environment, or what it came to.
enum State {
    Unstarted,
    Waiting(Vec<Box<dyn FnOnce(Result<&ICoreWebView2Environment, &str>)>>),
    Ready(ICoreWebView2Environment),
    Failed(String),
}

kompoz_runtime::tls::thread_local! {
    static LOADER: RefCell<Option<Option<Loader>>> = const { RefCell::new(None) };
    static ENVIRONMENT: RefCell<State> = const { RefCell::new(State::Unstarted) };
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain(std::iter::once(0)).collect()
}

/// A library loaded (its search order Windows' own: the program's folder first).
fn load(name: &str) -> Option<HMODULE> {
    let w = wide(name);
    // SAFETY: the name lives through the call; the module stays loaded for the process's life (never freed: the
    // environment's code runs from it).
    unsafe { LoadLibraryW(PCWSTR(w.as_ptr())) }.ok()
}

/// A string value of the registry (`RRF_SUBKEY_WOW6432KEY`: the 32-bit view, where EdgeUpdate writes).
fn registry_string(root: HKEY, key: &str, value: &str) -> Option<String> {
    let (k, v) = (wide(key), wide(value));
    let mut buffer = vec![0u16; 1024];
    let mut size = (buffer.len() * 2) as u32;
    // SAFETY: the strings live through the call; the buffer is `size` bytes, written 0-terminated.
    let read = unsafe {
        RegGetValueW(
            root,
            PCWSTR(k.as_ptr()),
            PCWSTR(v.as_ptr()),
            RRF_RT_REG_SZ | RRF_SUBKEY_WOW6432KEY,
            None,
            Some(buffer.as_mut_ptr() as *mut c_void),
            Some(&mut size),
        )
    };
    if read.is_err() {
        return None;
    }
    let len = buffer.iter().position(|&c| c == 0).unwrap_or(buffer.len());
    let s = String::from_utf16_lossy(&buffer[..len]);
    (!s.is_empty()).then_some(s)
}

/// The installed Evergreen runtime's client library (the machine's, else the user's).
fn runtime_client() -> Option<PathBuf> {
    let key = format!(r"Software\Microsoft\EdgeUpdate\ClientState\{STABLE}");
    [HKEY_LOCAL_MACHINE, HKEY_CURRENT_USER].into_iter().find_map(|root| {
        let folder = registry_string(root, &key, "EBWebView")?;
        let dll = PathBuf::from(folder).join("EBWebView").join(ARCH).join("EmbeddedBrowserWebView.dll");
        dll.is_file().then_some(dll)
    })
}

/// How the environment is made here (looked for once): none where there's no WebView2.
fn loader() -> Option<Loader> {
    LOADER.with(|l| {
        l.borrow_mut()
            .get_or_insert_with(|| {
                if let Some(module) = load("WebView2Loader.dll") {
                    // SAFETY: the module's export, of the SDK's documented signature.
                    if let Some(f) = unsafe { GetProcAddress(module, s!("CreateCoreWebView2EnvironmentWithOptions")) } {
                        // SAFETY: the export is that function (WebView2.h's declaration).
                        return Some(Loader::Sdk(unsafe {
                            std::mem::transmute::<unsafe extern "system" fn() -> isize, CreateWithOptions>(f)
                        }));
                    }
                }
                let dll = runtime_client()?;
                let module = load(&dll.to_string_lossy())?;
                // SAFETY: the runtime's export, of the signature the SDK's loader calls it with.
                let f = unsafe { GetProcAddress(module, s!("CreateWebViewEnvironmentWithOptionsInternal")) }?;
                // SAFETY: as above.
                Some(Loader::Runtime(unsafe {
                    std::mem::transmute::<unsafe extern "system" fn() -> isize, CreateInternal>(f)
                }))
            })
            .clone()
    })
}

/// Whether WebView2 can be used here (its loader shipped, or its runtime installed).
pub(super) fn available() -> bool {
    loader().is_some()
}

/// The user data folder: `WEBVIEW2_USER_DATA_FOLDER`, else `%LOCALAPPDATA%\<program>\WebView2`.
fn user_data_folder() -> Option<PathBuf> {
    if let Some(folder) = std::env::var_os("WEBVIEW2_USER_DATA_FOLDER") {
        return Some(PathBuf::from(folder));
    }
    let base = std::env::var_os("LOCALAPPDATA")?;
    let program = std::env::current_exe().ok()?.file_stem()?.to_string_lossy().into_owned();
    Some(PathBuf::from(base).join(program).join("WebView2"))
}

/// `f` with the environment once it is made (at once if it is; with why not if it can't be).
pub(super) fn with_environment(f: impl FnOnce(Result<&ICoreWebView2Environment, &str>) + 'static) {
    let start = ENVIRONMENT.with(|e| {
        let mut state = e.borrow_mut();
        match &mut *state {
            State::Ready(env) => {
                let env = env.clone();
                drop(state);
                f(Ok(&env));
                false
            }
            State::Failed(why) => {
                let why = why.clone();
                drop(state);
                f(Err(&why));
                false
            }
            State::Waiting(waiting) => {
                waiting.push(Box::new(f));
                false
            }
            State::Unstarted => {
                *state = State::Waiting(vec![Box::new(f)]);
                true
            }
        }
    });
    if start {
        start_environment();
    }
}

/// The environment's making begun; what waits for it told when it's done.
fn start_environment() {
    let Some(loader) = loader() else {
        settle(Err("WebView2 isn't installed (no WebView2 runtime, no WebView2Loader.dll)".to_string()));
        return;
    };
    // (WebView2 needs the UI thread in a single-threaded apartment: OLE's drag and drop has it there already where
    // it is set up; S_FALSE then. Never uninitialized: the WebViews live as long as the thread.)
    // SAFETY: COM initialized on this thread, as WebView2 asks.
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let handler = EnvironmentCompleted::make(|code, result| {
        if code.is_ok() && !result.is_null() {
            // SAFETY: the environment WebView2 hands the handler, borrowed for the call: cloned (AddRef) to keep.
            let env = unsafe { ICoreWebView2Environment::from_raw_borrowed(&result) }.cloned();
            settle(env.ok_or_else(|| "WebView2 gave no environment".to_string()));
        } else {
            settle(Err(format!("WebView2's environment couldn't be made ({:#010x})", code.0)));
        }
        HRESULT(0)
    });
    let folder = user_data_folder().map(|p| wide(&p.to_string_lossy()));
    let folder_ptr = folder.as_ref().map_or(PCWSTR::null(), |f| PCWSTR(f.as_ptr()));
    // SAFETY: the folder lives through the call (WebView2 copies it); the handler is AddRef'ed by WebView2 while it
    // keeps it; no options (the defaults).
    let started = unsafe {
        match loader {
            Loader::Sdk(create) => create(PCWSTR::null(), folder_ptr, std::ptr::null_mut(), handler.as_raw()),
            Loader::Runtime(create) => create(true, 0, folder_ptr, std::ptr::null_mut(), handler.as_raw()),
        }
    };
    if started.is_err() {
        // (the handler isn't called then)
        let still_waiting = ENVIRONMENT.with(|e| matches!(*e.borrow(), State::Waiting(_)));
        if still_waiting {
            settle(Err(format!("WebView2's environment couldn't be made ({:#010x})", started.0)));
        }
    }
}

/// The environment made (or not): what waited for it told.
fn settle(result: Result<ICoreWebView2Environment, String>) {
    let waiting = ENVIRONMENT.with(|e| {
        let next = match &result {
            Ok(env) => State::Ready(env.clone()),
            Err(why) => State::Failed(why.clone()),
        };
        match std::mem::replace(&mut *e.borrow_mut(), next) {
            State::Waiting(waiting) => waiting,
            _ => Vec::new(),
        }
    });
    for f in waiting {
        match &result {
            Ok(env) => f(Ok(env)),
            Err(why) => f(Err(why)),
        }
    }
}

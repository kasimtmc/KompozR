//! (stage 21) Sharing on Windows ([`ShareSheet`]): the share sheet of the app's window, Windows 10 and later's
//! (`DataTransferManager`, a desktop app's through `IDataTransferManagerInterop`: `GetForWindow`,
//! `ShowShareUIForWindow`). The sheet asks for its data as it opens (`DataRequested`, on the window's thread): the
//! texts set at once (`DataPackage.SetText`, one after the other, a line each), the files opened as `StorageFile`s
//! on a thread of their own while the sheet waits (`DataRequest.GetDeferral`) and set as its storage items
//! (`SetStorageItems`, read only). Windows shows no sheet without a title: the one given, else the first file's
//! name.
//!
//! An FFI module: each `unsafe` block says why it holds.

#![allow(unsafe_code)]

use crate::{ShareBackend, ShareDone, ShareError, ShareRequest, title_of};
use ::windows::ApplicationModel::DataTransfer::{DataRequestedEventArgs, DataTransferManager};
use ::windows::Foundation::TypedEventHandler;
use ::windows::Storage::{IStorageItem, StorageFile};
use ::windows::Win32::Foundation::HWND;
use ::windows::Win32::UI::Input::KeyboardAndMouse::GetActiveWindow;
use ::windows::Win32::UI::Shell::IDataTransferManagerInterop;
use ::windows::core::{HSTRING, Interface};
use kompoz_ui::platform::NativeWindow;
use std::cell::RefCell;
use std::collections::HashMap;
use std::path::PathBuf;
use std::sync::Mutex;
use std::time::{Duration, Instant};

/// How long a file may take to open as a `StorageFile` (a wedged network share's).
const OPEN_DEADLINE: Duration = Duration::from_secs(20);

pub(crate) struct ShareSheet;

/// What the next `DataRequested` fills the sheet with.
struct Pending {
    files: Vec<PathBuf>,
    texts: Vec<String>,
    title: String,
}

static PENDING: Mutex<Option<Pending>> = Mutex::new(None);

kompoz_runtime::tls::thread_local! {
    /// The windows (by their HWND) whose `DataRequested` is listened to, their managers kept.
    static LISTENING: RefCell<HashMap<isize, DataTransferManager>> = RefCell::new(HashMap::new());
}

fn failed(e: ::windows::core::Error) -> ShareError {
    ShareError::Failed(e.message())
}

/// The window's manager, its `DataRequested` listened to (once per window).
fn manager(hwnd: HWND) -> ::windows::core::Result<DataTransferManager> {
    if let Some(m) = LISTENING.with(|l| l.borrow().get(&(hwnd.0 as isize)).cloned()) {
        return Ok(m);
    }
    let interop = ::windows::core::factory::<DataTransferManager, IDataTransferManagerInterop>()?;
    // SAFETY: a live window of this process's (the composition's, or the thread's active one), on its thread.
    let manager: DataTransferManager = unsafe { interop.GetForWindow(hwnd)? };
    let handler = TypedEventHandler::<DataTransferManager, DataRequestedEventArgs>::new(|_, args| {
        let Some(args) = args.as_ref() else { return Ok(()) };
        let Some(pending) = PENDING.lock().unwrap_or_else(|e| e.into_inner()).take() else { return Ok(()) };
        fill(args, pending)
    });
    manager.DataRequested(&handler)?;
    LISTENING.with(|l| l.borrow_mut().insert(hwnd.0 as isize, manager.clone()));
    Ok(manager)
}

/// The sheet's data: its title and texts now, its files once opened (on a thread of their own, the request deferred).
fn fill(args: &DataRequestedEventArgs, pending: Pending) -> ::windows::core::Result<()> {
    let request = args.Request()?;
    let data = request.Data()?;
    data.Properties()?.SetTitle(&HSTRING::from(pending.title.as_str()))?;
    if !pending.texts.is_empty() {
        data.SetText(&HSTRING::from(pending.texts.join("\n")))?;
    }
    if pending.files.is_empty() {
        return Ok(());
    }
    let deferral = request.GetDeferral()?;
    let opened = std::thread::Builder::new().name("kompoz-share".into()).spawn(move || {
        match storage_items(&pending.files) {
            Ok(items) => {
                let items = windows_collections::IIterable::<IStorageItem>::from(items);
                if let Err(e) = data.SetStorageItems(&items, true) {
                    let _ = request.FailWithDisplayText(&HSTRING::from(e.message()));
                }
            }
            Err(why) => {
                let _ = request.FailWithDisplayText(&HSTRING::from(why));
            }
        }
        let _ = deferral.Complete();
    });
    if let Err(e) = opened {
        let _ = args.Request()?.FailWithDisplayText(&HSTRING::from(format!("no thread to open the files on: {e}")));
    }
    Ok(())
}

/// Each file opened as a `StorageFile` (`GetFileFromPathAsync`, waited for here): the sheet's items, or why one
/// can't be.
fn storage_items(paths: &[PathBuf]) -> Result<Vec<Option<IStorageItem>>, String> {
    let mut items = Vec::with_capacity(paths.len());
    for path in paths {
        let cant = |e: &dyn std::fmt::Display| format!("{} can't be shared: {e}", path.display());
        let operation =
            StorageFile::GetFileFromPathAsync(&HSTRING::from(path.as_os_str())).map_err(|e| cant(&e.message()))?;
        let deadline = Instant::now() + OPEN_DEADLINE;
        // (Started 0, Completed 1, Canceled 2, Error 3)
        loop {
            match operation.Status().map_err(|e| cant(&e.message()))?.0 {
                0 if Instant::now() < deadline => std::thread::sleep(Duration::from_millis(5)),
                1 => break,
                0 => {
                    let _ = operation.Cancel();
                    return Err(cant(&"it took too long to open"));
                }
                _ => {
                    let why = operation.ErrorCode().map(|c| ::windows::core::Error::from_hresult(c).message());
                    return Err(cant(&why.unwrap_or_default()));
                }
            }
        }
        let file = operation.GetResults().map_err(|e| cant(&e.message()))?;
        items.push(Some(file.cast::<IStorageItem>().map_err(|e| cant(&e.message()))?));
    }
    Ok(items)
}

impl ShareBackend for ShareSheet {
    fn is_available(&self) -> bool {
        DataTransferManager::IsSupported().unwrap_or(false)
    }

    fn share(&self, request: ShareRequest, done: ShareDone) {
        let hwnd = match request.window {
            Some(NativeWindow::Win32 { hwnd }) if hwnd != 0 => HWND(hwnd as *mut _),
            // SAFETY: no arguments; the calling thread's active window, or null.
            _ => unsafe { GetActiveWindow() },
        };
        if hwnd.0.is_null() {
            return done(Err(ShareError::Failed("there is no window to show the share sheet over".into())));
        }
        let title = title_of(&request);
        *PENDING.lock().unwrap_or_else(|e| e.into_inner()) =
            Some(Pending { files: request.files.into_iter().map(|f| f.path).collect(), texts: request.texts, title });
        let shown = (|| {
            manager(hwnd)?;
            let interop = ::windows::core::factory::<DataTransferManager, IDataTransferManagerInterop>()?;
            // SAFETY: a live window of this process's, on its thread, whose manager was got above.
            unsafe { interop.ShowShareUIForWindow(hwnd) }
        })();
        if shown.is_err() {
            PENDING.lock().unwrap_or_else(|e| e.into_inner()).take();
        }
        done(shown.map_err(failed));
    }
}

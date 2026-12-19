//! The dialogs FileKit shows ([`FileDialogs`]: the platform's own, set as it starts by this library's start hook, or
//! a test's), and a dialog shown and waited for: its answer (from any thread, once) handed to the coroutine waiting.

use crate::file_dialog::{FileDialogDone, FileDialogRequest, FileDialogResult};
use kompoz_ui::platform::PlatformCallbacks;
use std::cell::RefCell;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};

/// What shows FileKit's dialogs: each platform's own (this library's, set as the platform starts: the desktop
/// portal's, zenity's or kdialog's on Linux, the common item dialogs on Windows, NSOpenPanel / NSSavePanel on macOS,
/// the document and photo pickers on Android, the browser's pickers on the web), or a test's.
pub trait FileDialogs {
    /// `request` shown over the window of `platform` (the host the launcher or the coroutine is composed in: its
    /// [`native_window`](PlatformCallbacks::native_window) or
    /// [`portal_parent_window`](PlatformCallbacks::portal_parent_window) names it), modal to it: `done` called
    /// once, from any thread, with the files chosen (none: closed without a choice) or why it couldn't be shown.
    fn show(&self, platform: &dyn PlatformCallbacks, request: &FileDialogRequest, done: FileDialogDone);
}

kompoz_runtime::tls::thread_local! {
    /// This UI thread's dialogs.
    static DIALOGS: RefCell<Option<Rc<dyn FileDialogs>>> = const { RefCell::new(None) };
}

/// Sets this UI thread's dialogs (the platform's, as it starts; a test's own; none: there are none, and a dialog
/// asked for fails at once saying so).
pub fn set_file_dialogs(dialogs: Option<Rc<dyn FileDialogs>>) {
    DIALOGS.with(|d| *d.borrow_mut() = dialogs);
}

/// This UI thread's dialogs, if set.
pub fn file_dialogs() -> Option<Rc<dyn FileDialogs>> {
    DIALOGS.with(|d| d.borrow().clone())
}

#[derive(Default)]
struct Shared {
    result: Option<FileDialogResult>,
    answered: bool,
    waker: Option<Waker>,
}

/// The dialog's answer, once the platform gives it.
pub(crate) struct DialogAnswer(Arc<Mutex<Shared>>);

impl Future for DialogAnswer {
    type Output = FileDialogResult;
    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<FileDialogResult> {
        let mut s = self.0.lock().unwrap_or_else(|e| e.into_inner());
        match s.result.take() {
            Some(r) => Poll::Ready(r),
            None => {
                s.waker = Some(cx.waker().clone());
                Poll::Pending
            }
        }
    }
}

/// `request` shown by this thread's dialogs over `platform`'s window (a host's): what they answer (the first answer
/// only, from whatever thread); at once that there are none without them.
pub(crate) fn show_dialog(platform: &dyn PlatformCallbacks, request: &FileDialogRequest) -> DialogAnswer {
    let shared = Arc::new(Mutex::new(Shared::default()));
    let s = shared.clone();
    let done: FileDialogDone = Box::new(move |result| {
        let waker = {
            let mut s = s.lock().unwrap_or_else(|e| e.into_inner());
            if s.answered {
                return;
            }
            s.answered = true;
            s.result = Some(result);
            s.waker.take()
        };
        if let Some(w) = waker {
            w.wake();
        }
    });
    match file_dialogs() {
        Some(dialogs) => dialogs.show(platform, request, done),
        None => done(FileDialogResult::failed("kompoz: there are no file dialogs here")),
    }
    DialogAnswer(shared)
}

//! A dialog shown and waited for: the platform's answer (from any thread, once) handed to the coroutine waiting.

use kompoz_ui::file_dialog::{FileDialogRequest, FileDialogResult};
use kompoz_ui::platform::PlatformCallbacks;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};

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

/// `request` shown by `platform` (a host's): what it answers (the first answer only, from whatever thread).
pub(crate) fn show_dialog(platform: &dyn PlatformCallbacks, request: &FileDialogRequest) -> DialogAnswer {
    let shared = Arc::new(Mutex::new(Shared::default()));
    let s = shared.clone();
    platform.file_dialog(
        request,
        Box::new(move |result| {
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
        }),
    );
    DialogAnswer(shared)
}

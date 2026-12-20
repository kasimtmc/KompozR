//! What brings what other threads hear (a D-Bus thread's method calls, SMTC's button presses, the remote command
//! center's handlers on the main queue, Android's session callbacks) to the UI thread, in order: a queue any thread
//! sends into, read by a coroutine on the UI thread's dispatcher (Nucleus's `NucleusUiThread.post`). The UI thread's
//! state (Rc, MutableState) is then touched only where it lives.

use kompoz_coroutines::{CoroutineContext, CoroutineScope, Dispatcher};
use std::collections::VecDeque;
use std::sync::{Arc, Mutex, MutexGuard};
use std::task::{Poll, Waker};

struct Inner<T> {
    items: VecDeque<T>,
    waker: Option<Waker>,
    closed: bool,
}

struct Shared<T>(Mutex<Inner<T>>);

impl<T> Shared<T> {
    fn lock(&self) -> MutexGuard<'_, Inner<T>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// The sending end: cheap to clone, any thread.
pub struct UiSender<T>(Arc<Shared<T>>);

impl<T> Clone for UiSender<T> {
    fn clone(&self) -> Self {
        UiSender(self.0.clone())
    }
}

impl<T> UiSender<T> {
    /// Queues `item` for the UI thread and wakes its reader; false once the queue is closed (nothing reads it).
    pub fn send(&self, item: T) -> bool {
        let waker = {
            let mut inner = self.0.lock();
            if inner.closed {
                return false;
            }
            inner.items.push_back(item);
            inner.waker.take()
        };
        if let Some(waker) = waker {
            waker.wake();
        }
        true
    }

    /// Whether the queue was closed.
    pub fn is_closed(&self) -> bool {
        self.0.lock().closed
    }
}

/// A queue whose items are handled on the UI thread, one at a time, in the order they were sent: by a coroutine of
/// the dispatcher it was started on, until [`close`](Self::close) (or the dispatcher goes).
pub struct UiQueue<T> {
    shared: Arc<Shared<T>>,
    scope: Option<CoroutineScope>,
}

impl<T: 'static> UiQueue<T> {
    /// A queue handled by `handler` on `dispatcher` (the UI thread's: [`Dispatcher::main`]); none handles it without
    /// one (what is sent is then dropped as it comes).
    pub fn start(dispatcher: Option<&Dispatcher>, handler: impl Fn(T) + 'static) -> UiQueue<T> {
        let shared = Arc::new(Shared(Mutex::new(Inner { items: VecDeque::new(), waker: None, closed: false })));
        let scope = dispatcher.map(|d| {
            let scope = CoroutineScope::new_supervisor(d, CoroutineContext::new());
            let reader = shared.clone();
            scope.launch(async move {
                loop {
                    let next = std::future::poll_fn(|cx| {
                        let mut inner = reader.lock();
                        if let Some(item) = inner.items.pop_front() {
                            return Poll::Ready(Some(item));
                        }
                        if inner.closed {
                            return Poll::Ready(None);
                        }
                        inner.waker = Some(cx.waker().clone());
                        Poll::Pending
                    })
                    .await;
                    match next {
                        Some(item) => handler(item),
                        None => return,
                    }
                }
            });
            scope
        });
        if scope.is_none() {
            shared.lock().closed = true;
        }
        UiQueue { shared, scope }
    }

    /// What other threads send with.
    pub fn sender(&self) -> UiSender<T> {
        UiSender(self.shared.clone())
    }

    /// Nothing is handled any more; what is queued is dropped.
    pub fn close(&self) {
        let waker = {
            let mut inner = self.shared.lock();
            inner.closed = true;
            inner.items.clear();
            inner.waker.take()
        };
        drop(waker);
        if let Some(scope) = &self.scope {
            scope.cancel();
        }
    }
}

impl<T> Drop for UiQueue<T> {
    fn drop(&mut self) {
        let mut inner = self.shared.lock();
        inner.closed = true;
        inner.items.clear();
        inner.waker = None;
        drop(inner);
        if let Some(scope) = &self.scope {
            scope.cancel();
        }
    }
}

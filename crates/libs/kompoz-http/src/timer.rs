//! Waiting a time: on the coroutine's dispatcher's clock (a test's virtual one) where the call runs in a KompozR
//! coroutine, else on the wall clock (an executor of the app's own) — `HttpRequestRetry`'s delays and the request
//! timeout of an engine that doesn't keep it.

use std::future::Future;
use std::pin::{Pin, pin};
use std::task::Poll;
use std::time::Duration;

/// Waits `duration`.
pub(crate) async fn sleep(duration: Duration) {
    if duration.is_zero() {
        return;
    }
    if kompoz_coroutines::Dispatcher::try_current().is_some() {
        kompoz_coroutines::delay(duration).await;
        return;
    }
    wall::Sleep::after(duration).await;
}

/// `work`, given up after `limit` (none then).
pub(crate) async fn within<T>(limit: Duration, work: impl Future<Output = T>) -> Option<T> {
    let mut work = pin!(work);
    let mut timer: Pin<Box<dyn Future<Output = ()>>> = Box::pin(sleep(limit));
    std::future::poll_fn(|cx| {
        if let Poll::Ready(v) = work.as_mut().poll(cx) {
            return Poll::Ready(Some(v));
        }
        if timer.as_mut().poll(cx).is_ready() {
            return Poll::Ready(None);
        }
        Poll::Pending
    })
    .await
}

#[cfg(not(target_family = "wasm"))]
mod wall {
    use std::sync::{Arc, Mutex, mpsc};
    use std::task::{Poll, Waker};
    use std::time::Duration;

    /// A wait on the wall clock: a thread of its own waits it out, gone as soon as the wait is dropped.
    pub(super) struct Sleep {
        state: Arc<Mutex<(bool, Option<Waker>)>>,
        _stop: mpsc::Sender<()>,
    }

    impl Sleep {
        pub(super) fn after(duration: Duration) -> Sleep {
            let state = Arc::new(Mutex::new((false, None::<Waker>)));
            let (stop, stopped) = mpsc::channel::<()>();
            let s = state.clone();
            let waited = std::thread::Builder::new().name("kompoz-http-timer".into()).spawn(move || {
                if stopped.recv_timeout(duration) == Err(mpsc::RecvTimeoutError::Timeout) {
                    let waker = {
                        let mut s = s.lock().unwrap_or_else(|e| e.into_inner());
                        s.0 = true;
                        s.1.take()
                    };
                    if let Some(w) = waker {
                        w.wake();
                    }
                }
            });
            if waited.is_err() {
                state.lock().unwrap_or_else(|e| e.into_inner()).0 = true;
            }
            Sleep { state, _stop: stop }
        }
    }

    impl std::future::Future for Sleep {
        type Output = ();
        fn poll(self: std::pin::Pin<&mut Self>, cx: &mut std::task::Context<'_>) -> Poll<()> {
            let mut s = self.state.lock().unwrap_or_else(|e| e.into_inner());
            if s.0 {
                return Poll::Ready(());
            }
            s.1 = Some(cx.waker().clone());
            Poll::Pending
        }
    }
}

#[cfg(target_family = "wasm")]
mod wall {
    use std::time::Duration;

    /// The web's page has one thread, KompozR's dispatcher's: a wait outside a coroutine there has no clock to
    /// wait on, and ends at once.
    pub(super) struct Sleep;

    impl Sleep {
        pub(super) fn after(_: Duration) -> Sleep {
            Sleep
        }
    }

    impl std::future::Future for Sleep {
        type Output = ();
        fn poll(self: std::pin::Pin<&mut Self>, _: &mut std::task::Context<'_>) -> std::task::Poll<()> {
            std::task::Poll::Ready(())
        }
    }
}

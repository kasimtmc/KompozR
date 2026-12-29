//! A lock for the client's futures, any thread's (kotlinx's `Mutex`, which the coroutines' own is only for one
//! thread): what `Auth` refreshes a provider's tokens under (one refresh while every request waiting on it waits) and
//! `HttpCookies` runs its `default { }` block under (once).
//!
//! Fair: the lock is handed on in the order it was asked for. A future dropped while it waits leaves the queue.

use std::collections::VecDeque;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex, MutexGuard};
use std::task::{Context, Poll, Waker};

#[derive(Default)]
struct State {
    locked: bool,
    /// Who waits, in order: a ticket and its waker.
    waiters: VecDeque<(u64, Option<Waker>)>,
    next_ticket: u64,
}

/// A lock of the client's futures (clones are the same lock).
#[derive(Clone, Default)]
pub(crate) struct AsyncLock {
    state: Arc<Mutex<State>>,
}

impl AsyncLock {
    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The lock, once it is this caller's turn: held until the guard is dropped.
    pub(crate) fn lock(&self) -> Acquire {
        Acquire { lock: self.clone(), ticket: None, done: false }
    }

    /// Whether it is held now.
    #[cfg(test)]
    pub(crate) fn is_locked(&self) -> bool {
        self.state().locked
    }
}

/// The lock being waited for.
pub(crate) struct Acquire {
    lock: AsyncLock,
    ticket: Option<u64>,
    done: bool,
}

impl Future for Acquire {
    type Output = AsyncLockGuard;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<AsyncLockGuard> {
        let lock = self.lock.clone();
        let mut s = lock.state();
        let first = match self.ticket {
            None => s.waiters.is_empty(),
            Some(t) => s.waiters.front().is_some_and(|(f, _)| *f == t),
        };
        if !s.locked && first {
            s.locked = true;
            if self.ticket.is_some() {
                s.waiters.pop_front();
            }
            drop(s);
            self.done = true;
            return Poll::Ready(AsyncLockGuard { lock });
        }
        match self.ticket {
            Some(t) => {
                if let Some(w) = s.waiters.iter_mut().find(|(f, _)| *f == t) {
                    w.1 = Some(cx.waker().clone());
                }
            }
            None => {
                let t = s.next_ticket;
                s.next_ticket += 1;
                s.waiters.push_back((t, Some(cx.waker().clone())));
                drop(s);
                self.ticket = Some(t);
            }
        }
        Poll::Pending
    }
}

impl Drop for Acquire {
    fn drop(&mut self) {
        if self.done {
            return;
        }
        let Some(t) = self.ticket else { return };
        let mut s = self.lock.state();
        let was_first = s.waiters.front().is_some_and(|(f, _)| *f == t);
        s.waiters.retain(|(f, _)| *f != t);
        // (the next in line told, where this one was in its way)
        let next = if was_first && !s.locked { s.waiters.front_mut().and_then(|w| w.1.take()) } else { None };
        drop(s);
        if let Some(w) = next {
            w.wake();
        }
    }
}

/// The lock held: unlocked, and the next waiter woken, as it is dropped.
pub(crate) struct AsyncLockGuard {
    lock: AsyncLock,
}

impl Drop for AsyncLockGuard {
    fn drop(&mut self) {
        let mut s = self.lock.state();
        s.locked = false;
        let next = s.waiters.front_mut().and_then(|w| w.1.take());
        drop(s);
        if let Some(w) = next {
            w.wake();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::block_on;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn one_holder_at_a_time_across_threads() {
        let lock = AsyncLock::default();
        let inside = Arc::new(AtomicUsize::new(0));
        let most = Arc::new(AtomicUsize::new(0));
        let threads: Vec<_> = (0..8)
            .map(|_| {
                let (lock, inside, most) = (lock.clone(), inside.clone(), most.clone());
                std::thread::spawn(move || {
                    for _ in 0..50 {
                        block_on(async {
                            let _g = lock.lock().await;
                            let now = inside.fetch_add(1, Ordering::SeqCst) + 1;
                            most.fetch_max(now, Ordering::SeqCst);
                            std::thread::yield_now();
                            inside.fetch_sub(1, Ordering::SeqCst);
                        });
                    }
                })
            })
            .collect();
        for t in threads {
            t.join().unwrap();
        }
        assert_eq!(most.load(Ordering::SeqCst), 1);
        assert!(!lock.is_locked());
    }

    #[test]
    fn a_waiter_dropped_hands_the_turn_on() {
        let lock = AsyncLock::default();
        let held = block_on(lock.lock());
        let waker = Waker::noop();
        let mut cx = Context::from_waker(waker);
        // (`first` boxed: dropped while `second` waits; `second` pinned where it is)
        let mut first = Box::pin(lock.lock());
        let mut second = std::pin::pin!(lock.lock());
        assert!(first.as_mut().poll(&mut cx).is_pending());
        assert!(second.as_mut().poll(&mut cx).is_pending());
        drop(held);
        drop(first);
        assert!(second.as_mut().poll(&mut cx).is_ready());
    }
}

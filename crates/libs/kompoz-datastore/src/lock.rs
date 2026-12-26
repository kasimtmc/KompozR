//! A store's transaction lock: what serializes its reads of the file and its read-modify-writes (DataStore's write
//! actor and file mutex). Fair (first come, first served) and `Send`: a store is shared by threads, and its guard goes
//! to the worker that writes, so the next transaction starts only once the write landed, even if the coroutine that
//! asked for it was cancelled meanwhile.

use std::collections::VecDeque;
use std::future::Future;
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};

#[derive(Default)]
struct Slot {
    granted: bool,
    waker: Option<Waker>,
}

#[derive(Default)]
struct State {
    locked: bool,
    queue: VecDeque<Arc<Mutex<Slot>>>,
}

/// The lock; clones are the same lock.
#[derive(Clone, Default)]
pub(crate) struct AsyncLock(Arc<Mutex<State>>);

impl AsyncLock {
    /// The lock, once the transactions before have let go of it.
    pub(crate) fn lock(&self) -> Locking {
        Locking { lock: self.clone(), slot: None, taken: false }
    }

    /// Whether a transaction holds it.
    #[cfg(test)]
    pub(crate) fn is_locked(&self) -> bool {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).locked
    }

    /// Let go: handed to the first waiting, else unlocked.
    fn release(&self) {
        let waker = {
            // (granted under the state's lock: a waiter dropping meanwhile sees it, and hands the lock on)
            let mut s = self.0.lock().unwrap_or_else(|e| e.into_inner());
            match s.queue.pop_front() {
                Some(next) => {
                    let mut slot = next.lock().unwrap_or_else(|e| e.into_inner());
                    slot.granted = true;
                    slot.waker.take()
                }
                None => {
                    s.locked = false;
                    None
                }
            }
        };
        if let Some(w) = waker {
            w.wake();
        }
    }
}

/// The lock held: let go when dropped (on any thread).
pub(crate) struct LockGuard(AsyncLock);

impl Drop for LockGuard {
    fn drop(&mut self) {
        self.0.release();
    }
}

/// Waiting for the lock; dropped while waiting, it leaves the queue (handed the lock meanwhile, it hands it on).
pub(crate) struct Locking {
    lock: AsyncLock,
    slot: Option<Arc<Mutex<Slot>>>,
    taken: bool,
}

impl Future for Locking {
    type Output = LockGuard;
    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<LockGuard> {
        let this = &mut *self;
        match &this.slot {
            None => {
                let mut s = this.lock.0.lock().unwrap_or_else(|e| e.into_inner());
                if !s.locked {
                    s.locked = true;
                    this.taken = true;
                    return Poll::Ready(LockGuard(this.lock.clone()));
                }
                let slot = Arc::new(Mutex::new(Slot { granted: false, waker: Some(cx.waker().clone()) }));
                s.queue.push_back(slot.clone());
                this.slot = Some(slot);
                Poll::Pending
            }
            Some(slot) => {
                let mut slot = slot.lock().unwrap_or_else(|e| e.into_inner());
                if slot.granted {
                    drop(slot);
                    this.taken = true;
                    Poll::Ready(LockGuard(this.lock.clone()))
                } else {
                    slot.waker = Some(cx.waker().clone());
                    Poll::Pending
                }
            }
        }
    }
}

impl Drop for Locking {
    fn drop(&mut self) {
        if self.taken {
            return;
        }
        let Some(slot) = self.slot.take() else { return };
        let granted = {
            // (the state's lock first, as `release` takes them: a grant can't land between the two reads)
            let mut s = self.lock.0.lock().unwrap_or_else(|e| e.into_inner());
            let granted = slot.lock().unwrap_or_else(|e| e.into_inner()).granted;
            if !granted {
                s.queue.retain(|q| !Arc::ptr_eq(q, &slot));
            }
            granted
        };
        if granted {
            self.lock.release();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::task::Waker;

    fn poll<F: Future + Unpin>(f: &mut F) -> Poll<F::Output> {
        Pin::new(f).poll(&mut Context::from_waker(Waker::noop()))
    }

    #[test]
    fn the_lock_is_handed_on_in_the_order_asked_and_by_dropped_waiters() {
        let lock = AsyncLock::default();
        let Poll::Ready(first) = poll(&mut lock.lock()) else { panic!("free") };
        let (mut second, mut third, mut fourth) = (lock.lock(), lock.lock(), lock.lock());
        assert!(poll(&mut second).is_pending() && poll(&mut third).is_pending() && poll(&mut fourth).is_pending());
        drop(first);
        // (handed to the second; the third, dropped while waiting, leaves the queue)
        drop(third);
        let Poll::Ready(second_guard) = poll(&mut second) else { panic!("handed") };
        assert!(poll(&mut fourth).is_pending());
        drop(second_guard);
        // (the fourth was handed it; dropped before it saw that, it hands it on: free again)
        drop(fourth);
        assert!(!lock.is_locked());
        let Poll::Ready(_again) = poll(&mut lock.lock()) else { panic!("free again") };
        assert!(lock.is_locked());
    }
}

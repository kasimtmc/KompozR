//! Threads a decoder keeps from frame to frame, used as [`std::thread::scope`] uses threads it starts.
//!
//! A frame's threads wait for each other (a row for the row above, the filter for the rows it filters), so each
//! job gets a thread of its own, as `std::thread::scope` gives it; but the threads are not started anew for every
//! frame. That matters where the scheduler places threads by their past load: Android's starts a new thread on a
//! slow core, and a frame's threads, each new, were slower together than one thread (measured on an 8-core
//! phone). Threads kept from frame to frame keep their load history and run on the fast cores.

use kompoz_thread::JoinHandle;
use std::collections::VecDeque;
use std::marker::PhantomData;
use std::panic::AssertUnwindSafe;
use std::sync::{Arc, Condvar, Mutex, MutexGuard};

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

/// A scope's count of jobs not done, and its signal.
type Running = Arc<(Mutex<usize>, Condvar)>;

/// A job: runs, drops all it holds, and gives back its scope's count, told it's done only once its thread is free
/// again (so the next scope finds it idle, not a thread more).
type Job = Box<dyn FnOnce() -> Running + Send + 'static>;

/// A decoder's threads (none until a scope first spawns a job; as many as the most jobs a scope runs at once).
#[derive(Default)]
pub(crate) struct Workers {
    shared: Arc<Shared>,
    threads: Vec<JoinHandle<()>>,
}

#[derive(Default)]
struct Shared {
    state: Mutex<State>,
    cv: Condvar,
}

#[derive(Default)]
struct State {
    queue: VecDeque<Job>,
    /// Threads free to take a job (or about to be: started for one).
    idle: usize,
    shutdown: bool,
}

impl Shared {
    fn work(&self) {
        let mut s = lock(&self.state);
        loop {
            if let Some(job) = s.queue.pop_front() {
                s.idle -= 1;
                drop(s);
                // A job catches its own panics (`Scope::spawn`).
                let running = job();
                s = lock(&self.state);
                s.idle += 1;
                drop(s);
                // Done, its thread free: its scope may end now.
                let (count, cv) = &*running;
                *lock(count) -= 1;
                cv.notify_all();
                drop(running);
                s = lock(&self.state);
                continue;
            }
            if s.shutdown {
                return;
            }
            s = self.cv.wait(s).unwrap_or_else(|e| e.into_inner());
        }
    }
}

impl Workers {
    /// Runs `f`, which may spawn jobs on the decoder's threads that borrow what outlives the call; returns once
    /// every job is done, as [`std::thread::scope`] does.
    pub fn scope<'env, F, R>(&'env mut self, f: F) -> R
    where
        F: for<'scope> FnOnce(&'scope Scope<'scope, 'env>) -> R,
    {
        let scope = Scope { workers: Mutex::new(self), running: Arc::default(), _env: PhantomData };
        let r = std::panic::catch_unwind(AssertUnwindSafe(|| f(&scope)));
        // Every job done (each has dropped what it borrowed) before anything it borrowed can go.
        let (count, cv) = &*scope.running;
        let mut n = lock(count);
        while *n > 0 {
            n = cv.wait(n).unwrap_or_else(|e| e.into_inner());
        }
        drop(n);
        r.unwrap_or_else(|p| std::panic::resume_unwind(p))
    }

    /// Queues `job`, starting a thread for it if every thread is busy.
    fn push(&mut self, job: Job) {
        let mut s = lock(&self.shared.state);
        s.queue.push_back(job);
        if s.queue.len() > s.idle {
            let shared = self.shared.clone();
            let t = kompoz_thread::Builder::new()
                .name("kompoz-vpx".into())
                .stack_size(8 << 20)
                .spawn(move || shared.work())
                .expect("a decoder thread");
            self.threads.push(t);
            s.idle += 1;
        }
        drop(s);
        self.shared.cv.notify_one();
    }
}

impl Drop for Workers {
    fn drop(&mut self) {
        lock(&self.shared.state).shutdown = true;
        self.shared.cv.notify_all();
        for t in self.threads.drain(..) {
            let _ = t.join();
        }
    }
}

/// A scope's jobs: spawn them with [`Scope::spawn`].
pub(crate) struct Scope<'scope, 'env: 'scope> {
    workers: Mutex<&'env mut Workers>,
    /// Jobs not done yet.
    running: Running,
    _env: PhantomData<&'scope mut &'env ()>,
}

/// A job's result, once done.
pub(crate) struct ScopedJoinHandle<'scope, T> {
    slot: Arc<(Mutex<Option<std::thread::Result<T>>>, Condvar)>,
    _scope: PhantomData<&'scope ()>,
}

impl<'scope, 'env> Scope<'scope, 'env> {
    /// Runs `f` on a thread of its own (one of the decoder's).
    pub fn spawn<F, T>(&'scope self, f: F) -> ScopedJoinHandle<'scope, T>
    where
        F: FnOnce() -> T + Send + 'scope,
        T: Send + 'scope,
    {
        let slot: Arc<(Mutex<Option<std::thread::Result<T>>>, Condvar)> = Arc::default();
        let running = self.running.clone();
        *lock(&running.0) += 1;
        let out = slot.clone();
        let job: Box<dyn FnOnce() -> Running + Send + 'scope> = Box::new(move || {
            let r = std::panic::catch_unwind(AssertUnwindSafe(f));
            *lock(&out.0) = Some(r);
            out.1.notify_all();
            drop(out);
            // Everything the job held is dropped by now; its thread counts it done once free again.
            running
        });
        // SAFETY: the job borrows only what outlives 'scope, and `Workers::scope` does not return (nor unwind)
        // before every job spawned in it has run to its end, which drops all it holds (the count above is
        // decremented by its thread after the job has returned, `f`, its result's slot clone and the rest gone; the
        // result stays in the slot, shared with the handle, which lives no longer than 'scope; the count given
        // back is an `Arc`, 'static). Its `'static` is never relied on past that.
        let job: Job = unsafe { std::mem::transmute::<Box<dyn FnOnce() -> Running + Send + 'scope>, Job>(job) };
        lock(&self.workers).push(job);
        ScopedJoinHandle { slot, _scope: PhantomData }
    }
}

impl<T> ScopedJoinHandle<'_, T> {
    /// Waits for the job; its result, or its panic.
    pub fn join(self) -> std::thread::Result<T> {
        let (m, cv) = &*self.slot;
        let mut r = lock(m);
        loop {
            if let Some(r) = r.take() {
                return r;
            }
            r = cv.wait(r).unwrap_or_else(|e| e.into_inner());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    #[test]
    fn jobs_borrow_wait_for_each_other_and_reuse_threads() {
        let mut w = Workers::default();
        let mut data = [0u32; 8];
        for round in 0..3u32 {
            let ready = AtomicUsize::new(0);
            let (first, rest) = data.split_at_mut(1);
            let sum = w.scope(|s| {
                // Every job waits until all have started: each needs a thread of its own.
                let hs: Vec<_> = rest
                    .iter_mut()
                    .map(|x| {
                        let ready = &ready;
                        s.spawn(move || {
                            ready.fetch_add(1, Ordering::SeqCst);
                            while ready.load(Ordering::SeqCst) < 7 {
                                std::thread::yield_now();
                            }
                            *x += round + 1;
                            *x
                        })
                    })
                    .collect();
                first[0] += 1;
                hs.into_iter().map(|h| h.join().unwrap()).sum::<u32>()
            });
            assert_eq!(sum, 7 * (1..=round + 1).sum::<u32>());
        }
        assert_eq!(w.threads.len(), 7);
        assert_eq!(data[0], 3);
    }

    #[test]
    fn panics_are_results_and_unjoined_jobs_end_first() {
        let mut w = Workers::default();
        let done = AtomicUsize::new(0);
        let r = w.scope(|s| {
            let bad = s.spawn(|| panic!("a failing job"));
            // Never joined: the scope still waits for it.
            s.spawn(|| {
                std::thread::yield_now();
                done.fetch_add(1, Ordering::SeqCst);
            });
            bad.join().is_err()
        });
        assert!(r);
        assert_eq!(done.load(Ordering::SeqCst), 1);
        // The scope's own panic comes out after its jobs are done.
        let caught = std::panic::catch_unwind(AssertUnwindSafe(|| {
            w.scope(|s| {
                s.spawn(|| {
                    std::thread::yield_now();
                    done.fetch_add(1, Ordering::SeqCst);
                });
                panic!("the scope fails")
            })
        }));
        assert!(caught.is_err());
        assert_eq!(done.load(Ordering::SeqCst), 2);
    }
}

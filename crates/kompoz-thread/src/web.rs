//! The threads of the web's threaded module: Web Workers the decoding worker started (its script,
//! kompoz-platform's web/decoder-worker.js, is the other side of the exports here).
//!
//! The worker makes each thread's place first ([`kompoz_thread_slot`]: its stack, its thread-locals' block, and the
//! slot a job is handed through), then a Worker instantiating the module over the same memory, which sets its stack
//! pointer to the stack's top, initializes its thread-locals there (`__wasm_init_tls`) and calls
//! [`kompoz_thread_main`]: free from then on, it runs the jobs [`Builder::spawn`] hands it.

use std::alloc::{Layout, alloc_zeroed};
use std::io;
use std::num::NonZero;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, OnceLock};
use std::thread::{Result, Thread};

fn lock<T>(m: &Mutex<T>) -> MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|e| e.into_inner())
}

type Job = Box<dyn FnOnce() + Send + 'static>;

/// A thread's place: what the worker's script reads first (`stack_top`, `tls`: two u32 at the slot's address), then
/// the job handed to it.
#[repr(C)]
pub struct Slot {
    stack_top: u32,
    tls: u32,
    stack_size: usize,
    state: Mutex<SlotState>,
    cv: Condvar,
}

#[derive(Default)]
struct SlotState {
    /// Its Worker waits for jobs (`kompoz_thread_main` entered).
    ready: bool,
    /// A job handed to it, not done yet.
    busy: bool,
    job: Option<Job>,
}

/// Every thread's place (made once each, kept for good: a Worker's thread is never ended).
static SLOTS: Mutex<Vec<&'static Slot>> = Mutex::new(Vec::new());

/// The machine's cores (`navigator.hardwareConcurrency`, the script's): 0 until it says.
static CORES: AtomicUsize = AtomicUsize::new(0);

/// (the decoding worker's script) The machine has `cores` cores.
#[unsafe(no_mangle)]
pub extern "C" fn kompoz_thread_cores(cores: u32) {
    CORES.store(cores as usize, Ordering::Relaxed);
}

/// (the decoding worker's script) A thread's place: `stack_size` bytes of stack, a block of `tls_size` bytes
/// aligned to `tls_align` for its thread-locals (the module's `__tls_size` and `__tls_align`). Its address: the
/// stack's top and the block's address are the two u32 there.
#[unsafe(no_mangle)]
pub extern "C" fn kompoz_thread_slot(stack_size: usize, tls_size: usize, tls_align: usize) -> *const Slot {
    let block = |size: usize, align: usize| {
        let layout = Layout::from_size_align(size.max(16), align.max(16)).ok()?;
        // SAFETY: the layout's size isn't zero.
        let p = unsafe { alloc_zeroed(layout) };
        (!p.is_null()).then_some(p as usize)
    };
    let (Some(stack), Some(tls)) = (block(stack_size, 16), block(tls_size, tls_align)) else {
        return std::ptr::null();
    };
    let slot: &'static Slot = Box::leak(Box::new(Slot {
        stack_top: (stack + stack_size) as u32,
        tls: tls as u32,
        stack_size,
        state: Mutex::new(SlotState::default()),
        cv: Condvar::new(),
    }));
    lock(&SLOTS).push(slot);
    slot
}

/// (a thread's Worker, once its stack and thread-locals are set) Runs the jobs handed to the thread at `slot`, one
/// after another; never returns.
///
/// # Safety
/// `slot` is what [`kompoz_thread_slot`] returned, and no other thread runs it.
#[unsafe(no_mangle)]
pub unsafe extern "C" fn kompoz_thread_main(slot: *const Slot) {
    // SAFETY: the caller's.
    let slot = unsafe { &*slot };
    let mut s = lock(&slot.state);
    s.ready = true;
    loop {
        if let Some(job) = s.job.take() {
            drop(s);
            // (a job catches its own panics: `Builder::spawn`'s)
            job();
            s = lock(&slot.state);
            s.busy = false;
            continue;
        }
        s = slot.cv.wait(s).unwrap_or_else(|e| e.into_inner());
    }
}

/// (the decoding worker's script) How many threads are free: waiting for a job.
#[unsafe(no_mangle)]
pub extern "C" fn kompoz_thread_free() -> u32 {
    lock(&SLOTS).iter().filter(|s| matches!(&*lock(&s.state), SlotState { ready: true, busy: false, .. })).count()
        as u32
}

/// (the decoding worker's script) How many threads run a job.
#[unsafe(no_mangle)]
pub extern "C" fn kompoz_thread_busy() -> u32 {
    lock(&SLOTS).iter().filter(|s| lock(&s.state).busy).count() as u32
}

/// How many threads a decoder may use: the machine's cores, at most as many as are free (1 where the module has
/// none: the script hasn't started them, or every one is taken).
pub fn available_parallelism() -> io::Result<NonZero<usize>> {
    let cores = CORES.load(Ordering::Relaxed);
    NonZero::new(cores.min(kompoz_thread_free() as usize))
        .ok_or_else(|| io::Error::new(io::ErrorKind::Unsupported, "no thread free in the decoding worker"))
}

/// A thread's settings, as std's `Builder`: its stack's size (at most a thread's: 8 MiB); its name isn't kept.
#[derive(Debug, Default)]
pub struct Builder {
    stack_size: Option<usize>,
}

impl Builder {
    pub fn new() -> Builder {
        Builder::default()
    }

    pub fn name(self, _name: String) -> Builder {
        self
    }

    pub fn stack_size(mut self, size: usize) -> Builder {
        self.stack_size = Some(size);
        self
    }

    /// Runs `f` on a free thread; an error where none is free (with a stack as large as asked).
    pub fn spawn<F, T>(self, f: F) -> io::Result<JoinHandle<T>>
    where
        F: FnOnce() -> T + Send + 'static,
        T: Send + 'static,
    {
        let size = self.stack_size.unwrap_or(2 << 20);
        let packet: Arc<Packet<T>> =
            Arc::new(Packet { thread: OnceLock::new(), result: Mutex::new(None), cv: Condvar::new() });
        let theirs = packet.clone();
        let job: Job = Box::new(move || {
            let _ = theirs.thread.set(std::thread::current());
            drop(lock(&theirs.result));
            theirs.cv.notify_all();
            let r = catch_unwind(AssertUnwindSafe(f));
            *lock(&theirs.result) = Some(r);
            theirs.cv.notify_all();
        });
        let slots = lock(&SLOTS);
        for slot in slots.iter() {
            let mut s = lock(&slot.state);
            if s.ready && !s.busy && slot.stack_size >= size {
                s.busy = true;
                s.job = Some(job);
                drop(s);
                slot.cv.notify_all();
                return Ok(JoinHandle { packet });
            }
        }
        Err(io::Error::new(io::ErrorKind::WouldBlock, "no thread free in the decoding worker"))
    }
}

struct Packet<T> {
    /// The thread running it (set as it starts).
    thread: OnceLock<Thread>,
    result: Mutex<Option<Result<T>>>,
    cv: Condvar,
}

/// A spawned job's handle, as std's: [`JoinHandle::join`] waits for its result.
pub struct JoinHandle<T> {
    packet: Arc<Packet<T>>,
}

impl<T> JoinHandle<T> {
    /// Its thread (waited for until the job starts there).
    pub fn thread(&self) -> &Thread {
        if let Some(t) = self.packet.thread.get() {
            return t;
        }
        let mut r = lock(&self.packet.result);
        loop {
            if let Some(t) = self.packet.thread.get() {
                return t;
            }
            r = self.packet.cv.wait(r).unwrap_or_else(|e| e.into_inner());
        }
    }

    pub fn is_finished(&self) -> bool {
        lock(&self.packet.result).is_some()
    }

    /// Waits for the job to end: what it returned, or its panic.
    pub fn join(self) -> Result<T> {
        let mut r = lock(&self.packet.result);
        loop {
            if let Some(r) = r.take() {
                return r;
            }
            r = self.packet.cv.wait(r).unwrap_or_else(|e| e.into_inner());
        }
    }
}

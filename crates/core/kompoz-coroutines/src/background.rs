//! Work off the UI thread: `with_background(|| …).await` (Compose's `withContext(Dispatchers.IO / Default)`).
//!
//! Natively a few worker threads take it in turn. On the web (one thread) the work waits in a queue and runs on the
//! UI thread when a dispatcher next runs what is ready ([`Dispatcher::run_ready`](crate::Dispatcher::run_ready)):
//! after what gave it went on, as it would with a thread, never inside it; giving it wakes the main dispatcher's
//! host, as a coroutine woken does. The work is the same either way (decoding, a file read): only where it runs
//! differs.

#[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
use parking_lot::Condvar;
use parking_lot::Mutex;
use std::collections::VecDeque;
use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;
#[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::task::{Context, Poll, Waker};

static IN_FLIGHT: AtomicUsize = AtomicUsize::new(0);

type Work = Box<dyn FnOnce() + Send>;

/// The web's: the work given and not run yet, in order.
#[cfg(all(target_family = "wasm", target_os = "unknown"))]
static QUEUED: std::sync::Mutex<VecDeque<Work>> = std::sync::Mutex::new(VecDeque::new());

/// Runs `work` on the UI thread when the dispatcher next runs what is ready (the web: no threads).
#[cfg(all(target_family = "wasm", target_os = "unknown"))]
pub fn run_in_background(work: impl FnOnce() + Send + 'static) {
    IN_FLIGHT.fetch_add(1, Ordering::AcqRel);
    QUEUED.lock().unwrap_or_else(|e| e.into_inner()).push_back(Box::new(work));
    if let Some(main) = crate::Dispatcher::try_main() {
        main.notify_host();
    }
}

/// Runs the work given to the background on the web ([`run_in_background`]) and not run yet, and what it gives
/// meanwhile, now; whether there was any (what waits for it without a dispatcher: Kotlin's `runBlocking`).
#[cfg(all(target_family = "wasm", target_os = "unknown"))]
pub fn run_queued_background_work() -> bool {
    run_queued_work()
}

/// Whether work given to the background waits for the dispatcher to run it: on the web alone.
pub(crate) fn has_queued_work() -> bool {
    #[cfg(all(target_family = "wasm", target_os = "unknown"))]
    {
        !QUEUED.lock().unwrap_or_else(|e| e.into_inner()).is_empty()
    }
    #[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
    false
}

/// [`run_queued_background_work`] on the web; natively there never is any (the workers run it).
pub(crate) fn run_queued_work() -> bool {
    #[cfg(all(target_family = "wasm", target_os = "unknown"))]
    {
        let mut ran = false;
        loop {
            // (one at a time, the queue unlocked while it runs: work may give more)
            let next = QUEUED.lock().unwrap_or_else(|e| e.into_inner()).pop_front();
            let Some(work) = next else { break };
            work();
            IN_FLIGHT.fetch_sub(1, Ordering::AcqRel);
            ran = true;
        }
        ran
    }
    #[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
    false
}

/// A few workers taking work in turn; never torn down (they may still be busy as the app ends).
#[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
struct Pool {
    queue: Mutex<VecDeque<Work>>,
    ready: Condvar,
}

#[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
fn pool() -> &'static Pool {
    static POOL: OnceLock<&'static Pool> = OnceLock::new();
    POOL.get_or_init(|| {
        let pool: &'static Pool =
            Box::leak(Box::new(Pool { queue: Mutex::new(VecDeque::new()), ready: Condvar::new() }));
        let n = std::thread::available_parallelism().map_or(2, |n| n.get() / 2).clamp(2, 4);
        for i in 0..n {
            std::thread::Builder::new()
                .name(format!("kompoz-background-{i}"))
                .spawn(move || {
                    loop {
                        let work = {
                            let mut q = pool.queue.lock();
                            while q.is_empty() {
                                pool.ready.wait(&mut q);
                            }
                            q.pop_front().unwrap()
                        };
                        // (A work that panics ends alone, its panic reported: the worker goes on with the next,
                        // and it no longer counts as in flight.)
                        let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work));
                        IN_FLIGHT.fetch_sub(1, Ordering::AcqRel); // after it handed its result over
                    }
                })
                .expect("kompoz: a background worker");
        }
        pool
    })
}

/// Runs `work` on one of a few worker threads.
#[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
pub fn run_in_background(work: impl FnOnce() + Send + 'static) {
    IN_FLIGHT.fetch_add(1, Ordering::AcqRel);
    let p = pool();
    p.queue.lock().push_back(Box::new(work));
    p.ready.notify_one();
}

/// How much background work is running or waiting (what a test waits for, and a headless script's next frame): the
/// workers' ([`run_in_background`]) and what threads of their own do while a [`BackgroundWork`] of theirs lasts.
pub fn background_work_in_flight() -> usize {
    IN_FLIGHT.load(Ordering::Acquire)
}

/// (stage 20) Work a thread of its own does that counts as background work while this lasts
/// ([`background_work_in_flight`]), as the workers' does: a media opened, its first picture decoded. A test's
/// `wait_for_idle` and a headless script's frames wait for it in real time, so what it brings is there at the same
/// frame however long the machine takes. Begun with [`BackgroundWork::begin`], done when dropped. Only for work that
/// ends by itself: what runs for as long as something plays is not waited for.
#[must_use = "the work is done when this is dropped"]
pub struct BackgroundWork(());

impl BackgroundWork {
    /// Background work begun (counted until this is dropped).
    pub fn begin() -> BackgroundWork {
        IN_FLIGHT.fetch_add(1, Ordering::AcqRel);
        BackgroundWork(())
    }
}

impl Drop for BackgroundWork {
    fn drop(&mut self) {
        IN_FLIGHT.fetch_sub(1, Ordering::AcqRel);
    }
}

impl std::fmt::Debug for BackgroundWork {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("BackgroundWork")
    }
}

struct Shared<T> {
    result: Option<std::thread::Result<T>>,
    waker: Option<Waker>,
}

/// `with_background(|| load()).await`: `work` runs on a worker thread (files, decoding, heavy sums), the coroutine
/// carrying on on the UI thread with what it gave; a panic in it panics again here. Cancelled meanwhile, the work
/// still runs to its end and what it gives is dropped. It may write states, and reads them in a snapshot.
pub fn with_background<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> Background<T> {
    let shared = Arc::new(Mutex::new(Shared { result: None, waker: None }));
    let s = shared.clone();
    run_in_background(move || {
        let r = std::panic::catch_unwind(std::panic::AssertUnwindSafe(work));
        let waker = {
            let mut g = s.lock();
            g.result = Some(r);
            g.waker.take()
        };
        if let Some(w) = waker {
            w.wake();
        }
    });
    Background { shared }
}

pub struct Background<T> {
    shared: Arc<Mutex<Shared<T>>>,
}

impl<T> Future for Background<T> {
    type Output = T;
    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<T> {
        let mut g = self.shared.lock();
        match g.result.take() {
            Some(Ok(v)) => Poll::Ready(v),
            Some(Err(panic)) => {
                drop(g);
                std::panic::resume_unwind(panic)
            }
            None => {
                g.waker = Some(cx.waker().clone());
                Poll::Pending
            }
        }
    }
}

// ---- Kotlin's `withContext(Dispatchers.IO) { … }` (stage 16 K5) ----

/// Kotlin's `Dispatchers`, as `withContext` is given them: `IO` and `Default` run the block — a suspending one, as
/// Kotlin's is — on a worker thread ([`with_context_background`]), `Main` runs it here ([`with_context_main`]: a
/// KompozR coroutine runs on the UI thread already).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dispatchers;

/// Kotlin's `Dispatchers.IO` / `Dispatchers.Default`: the workers' (a few threads taking work in turn; on the web,
/// which has one thread, the UI thread's, as Kotlin/JS's `Default` is its event loop).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct BackgroundDispatcher;

/// Kotlin's `Dispatchers.Main` (and `Dispatchers.Main.immediate`, `Dispatchers.Unconfined`): the UI thread's, where a
/// coroutine runs.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MainDispatcher;

#[allow(non_upper_case_globals)]
impl Dispatchers {
    /// The workers' (files, the network: blocking calls).
    pub const IO: BackgroundDispatcher = BackgroundDispatcher;
    /// The workers' (heavy sums).
    pub const Default: BackgroundDispatcher = BackgroundDispatcher;
    /// The UI thread's.
    pub const Main: MainDispatcher = MainDispatcher;
    /// Kotlin's `Dispatchers.Unconfined`: where the coroutine is, the UI thread.
    pub const Unconfined: MainDispatcher = MainDispatcher;
}

impl MainDispatcher {
    /// Kotlin's `Dispatchers.Main.immediate`: the UI thread's, as `Main` is here (the coroutine is on it already).
    pub fn immediate(&self) -> MainDispatcher {
        MainDispatcher
    }
}

/// `withContext(Dispatchers.IO) { … }` (or `Default`): `block`, a suspending block as Kotlin's, runs on a worker
/// thread — its own coroutine there, on a dispatcher of that thread whose clock is the real time (`delay` in it
/// waits that long, as on Kotlin's IO threads), what it launches in a `coroutineScope { }` beside it — while the
/// coroutine awaiting it is suspended; that coroutine goes on, on the UI thread, with what the block gives. A panic in
/// the block (Kotlin's exception) is thrown again in the awaiting coroutine; the awaiting coroutine cancelled (the
/// future dropped), the block is cancelled at its next suspension, as Kotlin's child job is. What the block captures
/// goes to another thread: Rust wants it `Send` (a `String`, numbers, an `Arc`; not an object of the Kotlin syntax's
/// classes, which are the UI thread's); what it makes there (its suspending calls' state) needn't be.
///
/// The worker is held while the block is suspended (a `delay` in it keeps its thread), unlike Kotlin's IO threads,
/// which take other work meanwhile: the block is the worker's until it is done, as a blocking call in it is anyway.
///
/// Kotlin: `withContext(context: CoroutineDispatcher, block: suspend CoroutineScope.() -> T): T`
#[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
pub fn with_context_background<T, F, Fut>(context: BackgroundDispatcher, block: F) -> WithContextBackground<T>
where
    T: Send + 'static,
    F: FnOnce() -> Fut + Send + 'static,
    Fut: Future<Output = T> + 'static,
{
    let _ = context;
    let shared = Arc::new(BlockShared {
        state: Mutex::new(BlockState { result: None, waker: None, cancelled: false, woken: false }),
        changed: Condvar::new(),
    });
    let s = shared.clone();
    run_in_background(move || run_block(block, &s));
    WithContextBackground { shared }
}

/// On the web (one thread): `block` run here, as Kotlin/JS's `Dispatchers.Default` runs it on the one event loop.
#[cfg(all(target_family = "wasm", target_os = "unknown"))]
pub async fn with_context_background<T, F, Fut>(context: BackgroundDispatcher, block: F) -> T
where
    T: Send + 'static,
    F: FnOnce() -> Fut + Send + 'static,
    Fut: Future<Output = T> + 'static,
{
    let _ = context;
    block().await
}

/// `withContext(Dispatchers.Main) { … }`: `block` run here — a coroutine of KompozR's is on the UI thread (Kotlin's
/// `withContext` of the dispatcher it is on runs the block without dispatching it).
///
/// Kotlin: `withContext(context: MainCoroutineDispatcher, block: suspend CoroutineScope.() -> T): T`
pub async fn with_context_main<T>(context: MainDispatcher, block: impl Future<Output = T>) -> T {
    let _ = context;
    block.await
}

/// What the awaiting coroutine and the worker running a block share.
#[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
struct BlockShared<T> {
    state: Mutex<BlockState<T>>,
    /// The worker waits on it: for the block's coroutine woken, for its next timer, or for the block cancelled.
    changed: Condvar,
}

#[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
struct BlockState<T> {
    result: Option<std::thread::Result<T>>,
    waker: Option<Waker>,
    cancelled: bool,
    /// The block's coroutine was woken since the worker last ran it.
    woken: bool,
}

/// The worker's part: the block as a coroutine of a dispatcher of its own, run until it is done (or cancelled).
#[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
fn run_block<T: Send + 'static, Fut: Future<Output = T> + 'static>(
    block: impl FnOnce() -> Fut + 'static,
    shared: &Arc<BlockShared<T>>,
) {
    use std::cell::RefCell;
    use std::rc::Rc;
    let dispatcher = crate::Dispatcher::new();
    let s = shared.clone();
    dispatcher.set_notify(move || {
        s.state.lock().woken = true;
        s.changed.notify_one();
    });
    let scope = crate::CoroutineScope::new(&dispatcher);
    let slot: Rc<RefCell<Option<std::thread::Result<T>>>> = Rc::default();
    let out = slot.clone();
    let start = std::time::Instant::now();
    let clock = move || i64::try_from(start.elapsed().as_nanos()).unwrap_or(i64::MAX);
    scope.0.launch(
        Box::pin(async move {
            // (the block's coroutine made here: what it holds across its suspensions is this thread's)
            let r = CatchUnwind(Box::pin(block())).await;
            *out.borrow_mut() = Some(r);
        }),
        false,
        false,
        crate::CoroutineStart::UNDISPATCHED,
    );
    loop {
        dispatcher.run_timers(clock());
        if slot.borrow().is_some() {
            break;
        }
        let mut g = shared.state.lock();
        if g.cancelled {
            drop(g);
            // (Kotlin's child job cancelled with its parent: the block stops at its suspension, never resumed)
            scope.cancel();
            dispatcher.run_ready();
            return;
        }
        if !g.woken {
            match dispatcher.next_deadline() {
                Some(when) => {
                    let wait = when.saturating_sub(clock()).max(0) as u64;
                    shared.changed.wait_for(&mut g, std::time::Duration::from_nanos(wait));
                }
                None => shared.changed.wait(&mut g),
            }
        }
        g.woken = false;
    }
    let result = slot.borrow_mut().take().expect("the block's result");
    let waker = {
        let mut g = shared.state.lock();
        g.result = Some(result);
        g.waker.take()
    };
    if let Some(w) = waker {
        w.wake();
    }
}

/// A future polled with its panics caught (a Kotlin exception thrown in the block: given to the awaiting coroutine).
#[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
struct CatchUnwind<F>(Pin<Box<F>>);

#[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
impl<F: Future> Future for CatchUnwind<F> {
    type Output = std::thread::Result<F::Output>;
    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let f = &mut self.0;
        match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| f.as_mut().poll(cx))) {
            Ok(Poll::Ready(v)) => Poll::Ready(Ok(v)),
            Ok(Poll::Pending) => Poll::Pending,
            Err(panic) => Poll::Ready(Err(panic)),
        }
    }
}

/// [`with_context_background`]'s: awaited for the block's value. Dropped before (the awaiting coroutine cancelled), the
/// block is cancelled.
#[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
pub struct WithContextBackground<T> {
    shared: Arc<BlockShared<T>>,
}

#[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
impl<T> Future for WithContextBackground<T> {
    type Output = T;
    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<T> {
        let mut g = self.shared.state.lock();
        match g.result.take() {
            Some(Ok(v)) => Poll::Ready(v),
            Some(Err(panic)) => {
                drop(g);
                std::panic::resume_unwind(panic)
            }
            None => {
                g.waker = Some(cx.waker().clone());
                Poll::Pending
            }
        }
    }
}

#[cfg(not(all(target_family = "wasm", target_os = "unknown")))]
impl<T> Drop for WithContextBackground<T> {
    fn drop(&mut self) {
        let mut g = self.shared.state.lock();
        if g.result.is_none() {
            g.cancelled = true;
            self.shared.changed.notify_one();
        }
    }
}

//! Android's `BroadcastReceiver` and its registration (`ContextCompat.registerReceiver`, `Context.registerReceiver`,
//! `Context.unregisterReceiver`), the receivers registered on the UI thread, and what a backend delivers to them
//! ([`deliver_broadcast`]).

use crate::intent::{Intent, IntentFilter, IntentFilterData};
use kompoz_lifecycle::Bundle;
use kompoz_ui::configuration::Context;
use std::cell::RefCell;
use std::fmt;
use std::rc::Rc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, RwLock};

/// What a receiver does with a broadcast (Kotlin's abstract `onReceive` of the abstract class `BroadcastReceiver`, a
/// subclass's override): given the receiver (Kotlin's `this`: its `resultCode`, `setResultExtras(…)`,
/// `abortBroadcast()` in the body are the receiver's), the context it was registered with and the intent. It runs on
/// the UI thread, where the app's state is: what it reads of the state is the state's value now, and what it sets as
/// the receiver's result goes back to the broadcast's sender as `onReceive` returns. The Kotlin syntax's
/// `object : BroadcastReceiver() { override fun onReceive(context: Context, intent: Intent) { … } }` is a
/// [`BroadcastReceiver`] of an implementation of it.
///
/// Kotlin: `abstract class BroadcastReceiver()`
pub trait BroadcastReceiverCallbacks: kompoz_runtime::kt::KtClassOf + 'static {
    /// A broadcast came (on the UI thread; answer before returning: Android gives a receiver on screen 10 s).
    fn on_receive(&self, receiver: &BroadcastReceiver, context: &Context, intent: &Intent);
}

/// A closure as a receiver's `onReceive` ([`BroadcastReceiver::from_fn`]).
struct FnReceiver<F>(F);

impl<F: Fn(&BroadcastReceiver, &Context, &Intent) + 'static> BroadcastReceiverCallbacks for FnReceiver<F> {
    fn on_receive(&self, receiver: &BroadcastReceiver, context: &Context, intent: &Intent) {
        (self.0)(receiver, context, intent)
    }
}

/// An ordered broadcast's result as a receiver leaves it (its code, data and extras, and whether it ended the
/// broadcast there): what the next receiver is given, and the sender gets after the last.
#[derive(Clone, Default, PartialEq, Debug)]
pub struct BroadcastResult {
    pub code: i32,
    pub data: Option<String>,
    pub extras: Option<Bundle>,
    /// It was aborted (`abortBroadcast()`): no receiver after this one gets it.
    pub aborted: bool,
}

/// The broadcast a receiver is in its `onReceive` of (Android's `PendingResult`).
struct Pending {
    result: BroadcastResult,
    ordered: bool,
    initial_sticky: bool,
}

struct Core {
    id: u64,
    callbacks: Box<dyn BroadcastReceiverCallbacks>,
    pending: RefCell<Option<Pending>>,
}

static NEXT_ID: AtomicU64 = AtomicU64::new(1);

/// A receiver of broadcasts (Android's abstract class `android.content.BroadcastReceiver`): what it does
/// ([`BroadcastReceiverCallbacks`]: its `onReceive`), and, during its `onReceive`, the broadcast's result it gives
/// back — `resultCode`, `resultData`, `resultExtras`, `abortBroadcast()` — for an ordered broadcast. Registered
/// with [`ContextCompat::register_receiver`] (or [`ContextReceivers::register_receiver`]) and unregistered with
/// [`ContextReceivers::unregister_receiver`], as Compose's code does in a `DisposableEffect` or a
/// `LifecycleResumeEffect`. A clone is the same receiver (Kotlin's reference).
///
/// Android's `goAsync()` isn't there: a KompozR receiver answers in its `onReceive`, from the state on the UI thread.
pub struct BroadcastReceiver(Rc<Core>);

impl Clone for BroadcastReceiver {
    fn clone(&self) -> Self {
        BroadcastReceiver(self.0.clone())
    }
}

impl PartialEq for BroadcastReceiver {
    /// The same receiver (Kotlin's `==` of an object that doesn't override `equals`: its identity).
    fn eq(&self, other: &Self) -> bool {
        Rc::ptr_eq(&self.0, &other.0)
    }
}

impl fmt::Debug for BroadcastReceiver {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "BroadcastReceiver#{}", self.0.id)
    }
}

/// Android's IllegalStateException of a result asked for outside `onReceive`.
#[track_caller]
fn not_pending() -> ! {
    panic!("IllegalStateException: Call while result is not pending")
}

impl BroadcastReceiver {
    /// A receiver doing what `callbacks` says (the Kotlin syntax's `object : BroadcastReceiver() { … }`).
    pub fn new(callbacks: impl BroadcastReceiverCallbacks) -> BroadcastReceiver {
        BroadcastReceiver(Rc::new(Core {
            id: NEXT_ID.fetch_add(1, Ordering::Relaxed),
            callbacks: Box::new(callbacks),
            pending: RefCell::new(None),
        }))
    }

    /// A receiver whose `onReceive` is `on_receive` (Rust's way to write the Kotlin's `object : BroadcastReceiver()`).
    pub fn from_fn(on_receive: impl Fn(&BroadcastReceiver, &Context, &Intent) + 'static) -> BroadcastReceiver {
        BroadcastReceiver::new(FnReceiver(on_receive))
    }

    /// Its id among the process's receivers (what a backend registers it by).
    pub fn id(&self) -> u64 {
        self.0.id
    }

    /// Checks that a result can be set now (Android's `checkSynchronousHint`): during `onReceive`; an ordered
    /// broadcast's (a plain broadcast's result is logged, and goes nowhere).
    #[track_caller]
    fn settable(&self) -> std::cell::RefMut<'_, Pending> {
        let pending = std::cell::RefMut::filter_map(self.0.pending.borrow_mut(), Option::as_mut)
            .unwrap_or_else(|_| not_pending());
        if !pending.ordered && !pending.initial_sticky {
            kompoz_platform_sys::system::log(
                "kompoz: BroadcastReceiver trying to return result during a non-ordered broadcast",
            );
        }
        pending
    }

    fn read<R>(&self, f: impl FnOnce(&Pending) -> R) -> Option<R> {
        self.0.pending.borrow().as_ref().map(f)
    }

    /// The result code of the broadcast it is in now (Android's `getResultCode()`: the sender's, or the receiver's
    /// before; 0 outside `onReceive`).
    pub fn result_code(&self) -> i32 {
        self.read(|p| p.result.code).unwrap_or(0)
    }

    /// Sets the result code (Android's `setResultCode`: `Activity.RESULT_OK`, …).
    ///
    /// # Panics
    /// Outside `onReceive` (Android's IllegalStateException "Call while result is not pending").
    #[track_caller]
    pub fn set_result_code(&self, code: i32) {
        self.settable().result.code = code;
    }

    /// The result data (Android's `getResultData()`: a string; none outside `onReceive`).
    pub fn result_data(&self) -> Option<String> {
        self.read(|p| p.result.data.clone()).flatten()
    }

    /// Sets the result data (Android's `setResultData`).
    ///
    /// # Panics
    /// Outside `onReceive`.
    #[track_caller]
    pub fn set_result_data(&self, data: Option<String>) {
        self.settable().result.data = data;
    }

    /// The result extras (Android's `getResultExtras(makeMap)`): the bundle itself — what is put in it is the
    /// result's —, a new empty one set as the result's where there is none and `make_map` asks for it; none outside
    /// `onReceive`.
    pub fn get_result_extras(&self, make_map: bool) -> Option<Bundle> {
        let mut pending = self.0.pending.borrow_mut();
        let p = pending.as_mut()?;
        if p.result.extras.is_none() && make_map {
            p.result.extras = Some(Bundle::new());
        }
        p.result.extras.clone()
    }

    /// Sets the result extras (Android's `setResultExtras`: `bundleOf("…" to arrayListOf(…))`).
    ///
    /// # Panics
    /// Outside `onReceive`.
    #[track_caller]
    pub fn set_result_extras(&self, extras: Option<Bundle>) {
        self.settable().result.extras = extras;
    }

    /// Sets the result's code, data and extras at once (Android's `setResult`).
    ///
    /// # Panics
    /// Outside `onReceive`.
    #[track_caller]
    pub fn set_result(&self, code: i32, data: Option<String>, extras: Option<Bundle>) {
        let mut p = self.settable();
        p.result.code = code;
        p.result.data = data;
        p.result.extras = extras;
    }

    /// Ends the ordered broadcast here (Android's `abortBroadcast()`): no receiver after this one gets it, the
    /// sender gets this one's result.
    ///
    /// # Panics
    /// Outside `onReceive`.
    #[track_caller]
    pub fn abort_broadcast(&self) {
        self.settable().result.aborted = true;
    }

    /// Whether it ended the broadcast (Android's `getAbortBroadcast()`).
    pub fn get_abort_broadcast(&self) -> bool {
        self.read(|p| p.result.aborted).unwrap_or(false)
    }

    /// Lets the broadcast go on after all (Android's `clearAbortBroadcast()`).
    pub fn clear_abort_broadcast(&self) {
        if let Some(p) = self.0.pending.borrow_mut().as_mut() {
            p.result.aborted = false;
        }
    }

    /// Whether the broadcast it is in is an ordered one (Android's `isOrderedBroadcast()`: its result goes on).
    pub fn is_ordered_broadcast(&self) -> bool {
        self.read(|p| p.ordered).unwrap_or(false)
    }

    /// Whether the broadcast is the sticky one its registration gave (Android's `isInitialStickyBroadcast()`).
    pub fn is_initial_sticky_broadcast(&self) -> bool {
        self.read(|p| p.initial_sticky).unwrap_or(false)
    }
}

// ---- Registration ----

/// A receiver's flags at its registration (Android's `Context.RECEIVER_*`, ContextCompat's).
const RECEIVER_VISIBLE_TO_INSTANT_APPS: i32 = 0x1;
const RECEIVER_EXPORTED: i32 = 0x2;
const RECEIVER_NOT_EXPORTED: i32 = 0x4;

/// A platform's broadcasts: the receivers registered with the system and unregistered (the process's, called on
/// the UI thread). It delivers what comes through [`deliver_broadcast`], on the UI thread, and gives each ordered
/// broadcast's result back to the system as that returns. Android's (`Context.registerReceiver`) is the one; the
/// desktops and the web have none (nothing is delivered there); a test sets a [`FakeBroadcasts`](crate::FakeBroadcasts).
pub trait PlatformBroadcastReceivers: Send + Sync {
    /// Registers the receiver `id` for `filter` (a second filter for the same receiver adds to the first), only
    /// senders holding `broadcast_permission` reaching it, `flags` Android's `RECEIVER_*`; the sticky intent the
    /// filter matches, if the system holds one.
    fn register(
        &self,
        id: u64,
        filter: &IntentFilterData,
        broadcast_permission: Option<&str>,
        flags: i32,
    ) -> Option<Intent>;
    /// Unregisters the receiver `id` (every filter of it).
    fn unregister(&self, id: u64);
}

static BACKEND: RwLock<Option<Arc<dyn PlatformBroadcastReceivers>>> = RwLock::new(None);

/// The platform's broadcasts (set as it starts: Android's as the app's library loads; a test's).
pub fn set_broadcast_receivers_backend(backend: Option<Arc<dyn PlatformBroadcastReceivers>>) {
    *BACKEND.write().unwrap_or_else(|e| e.into_inner()) = backend;
}

/// The platform's broadcasts, if it has them.
pub fn broadcast_receivers_backend() -> Option<Arc<dyn PlatformBroadcastReceivers>> {
    BACKEND.read().unwrap_or_else(|e| e.into_inner()).clone()
}

/// A receiver registered on this thread (the UI thread): what it is given as it gets a broadcast.
struct Registration {
    receiver: BroadcastReceiver,
    context: Context,
}

kompoz_runtime::tls::thread_local! {
    /// The receivers registered on this thread, by their ids, in their order.
    static REGISTERED: RefCell<Vec<Registration>> = const { RefCell::new(Vec::new()) };
}

/// Whether `receiver` is registered now (on this thread: the UI thread).
pub fn is_receiver_registered(receiver: &BroadcastReceiver) -> bool {
    REGISTERED.with(|r| r.borrow().iter().any(|reg| reg.receiver == *receiver))
}

#[track_caller]
fn register(
    context: &Context,
    receiver: &BroadcastReceiver,
    filter: &IntentFilter,
    broadcast_permission: Option<&str>,
    flags: i32,
) -> Option<Intent> {
    if flags & RECEIVER_EXPORTED != 0 && flags & RECEIVER_NOT_EXPORTED != 0 {
        panic!(
            "IllegalArgumentException: Receiver can't specify both RECEIVER_EXPORTED and RECEIVER_NOT_EXPORTED flag"
        );
    }
    REGISTERED.with(|r| {
        let mut r = r.borrow_mut();
        match r.iter_mut().find(|reg| reg.receiver == *receiver) {
            Some(reg) => reg.context = context.clone(),
            None => r.push(Registration { receiver: receiver.clone(), context: context.clone() }),
        }
    });
    broadcast_receivers_backend()?.register(receiver.id(), &filter.to_data(), broadcast_permission, flags)
}

/// Android's `Context.registerReceiver` and `unregisterReceiver` on KompozR's [`Context`] (`LocalContext.current`'s):
/// `context.unregisterReceiver(receiver)` in a `DisposableEffect`'s `onDispose` or a `LifecycleResumeEffect`'s
/// `onPauseOrDispose`.
pub trait ContextReceivers {
    /// Registers `receiver` for the broadcasts `filter` takes (Android's `registerReceiver(receiver, filter,
    /// flags)`: `flags` Android's `Context.RECEIVER_EXPORTED`, `RECEIVER_NOT_EXPORTED`, …); the sticky intent the
    /// filter matches, if the system holds one. A receiver registered again keeps the filters it has and takes
    /// this one too.
    ///
    /// # Panics
    /// Both `RECEIVER_EXPORTED` and `RECEIVER_NOT_EXPORTED` (Android's IllegalArgumentException).
    ///
    /// Kotlin: `registerReceiver(receiver: BroadcastReceiver, filter: IntentFilter, flags: Int = 0): Intent?`
    fn register_receiver(&self, receiver: &BroadcastReceiver, filter: &IntentFilter, flags: i32) -> Option<Intent>;

    /// Registers `receiver` for the broadcasts `filter` takes from senders holding `broadcast_permission` (Android's
    /// `registerReceiver(receiver, filter, broadcastPermission, scheduler, flags)`); `scheduler` none, or the main
    /// looper's handler: `onReceive` runs on the UI thread (KompozR's, Android's main thread).
    ///
    /// # Panics
    /// Both `RECEIVER_EXPORTED` and `RECEIVER_NOT_EXPORTED` (Android's IllegalArgumentException).
    ///
    /// Kotlin: `registerReceiver(receiver: BroadcastReceiver, filter: IntentFilter, broadcastPermission: String?, scheduler: Handler?, flags: Int = 0): Intent?`
    fn register_receiver_with_permission(
        &self,
        receiver: &BroadcastReceiver,
        filter: &IntentFilter,
        broadcast_permission: Option<&str>,
        scheduler: Option<&Handler>,
        flags: i32,
    ) -> Option<Intent>;

    /// Unregisters `receiver` (Android's `unregisterReceiver`: every filter it was registered for); it gets no
    /// broadcast after this.
    ///
    /// # Panics
    /// `receiver` isn't registered (Android's IllegalArgumentException "Receiver not registered").
    fn unregister_receiver(&self, receiver: &BroadcastReceiver);
}

impl ContextReceivers for Context {
    #[track_caller]
    fn register_receiver(&self, receiver: &BroadcastReceiver, filter: &IntentFilter, flags: i32) -> Option<Intent> {
        register(self, receiver, filter, None, flags)
    }

    #[track_caller]
    fn register_receiver_with_permission(
        &self,
        receiver: &BroadcastReceiver,
        filter: &IntentFilter,
        broadcast_permission: Option<&str>,
        scheduler: Option<&Handler>,
        flags: i32,
    ) -> Option<Intent> {
        let _ = scheduler;
        register(self, receiver, filter, broadcast_permission, flags)
    }

    #[track_caller]
    fn unregister_receiver(&self, receiver: &BroadcastReceiver) {
        let found = REGISTERED.with(|r| {
            let mut r = r.borrow_mut();
            let before = r.len();
            r.retain(|reg| reg.receiver != *receiver);
            r.len() != before
        });
        if !found {
            panic!("IllegalArgumentException: Receiver not registered: {receiver:?}");
        }
        if let Some(backend) = broadcast_receivers_backend() {
            backend.unregister(receiver.id());
        }
    }
}

/// androidx.core's `ContextCompat`: a receiver's registration with its exported flag checked on every version.
pub struct ContextCompat;

impl ContextCompat {
    /// The receiver is reached by instant apps too (Android's `RECEIVER_VISIBLE_TO_INSTANT_APPS`).
    pub const RECEIVER_VISIBLE_TO_INSTANT_APPS: i32 = RECEIVER_VISIBLE_TO_INSTANT_APPS;
    /// The receiver is reached by other apps' broadcasts (Android's `RECEIVER_EXPORTED`: what a broadcast from
    /// another app, as Konrul's `FLUNG`, needs).
    pub const RECEIVER_EXPORTED: i32 = RECEIVER_EXPORTED;
    /// The receiver is reached by the system's and the app's own broadcasts only (Android's
    /// `RECEIVER_NOT_EXPORTED`).
    pub const RECEIVER_NOT_EXPORTED: i32 = RECEIVER_NOT_EXPORTED;

    /// Registers `receiver` for the broadcasts `filter` takes (androidx's `ContextCompat.registerReceiver(context,
    /// receiver, filter, flags)`); the sticky intent the filter matches, if the system holds one.
    ///
    /// # Panics
    /// Neither `RECEIVER_EXPORTED` nor `RECEIVER_NOT_EXPORTED`, or both (androidx's IllegalArgumentException).
    ///
    /// Kotlin: `registerReceiver(context: Context, receiver: BroadcastReceiver, filter: IntentFilter, flags: Int): Intent?`
    #[track_caller]
    pub fn register_receiver(
        context: &Context,
        receiver: &BroadcastReceiver,
        filter: &IntentFilter,
        flags: i32,
    ) -> Option<Intent> {
        Self::register_receiver_with_permission(context, receiver, filter, None, None, flags)
    }

    /// Registers `receiver` for the broadcasts `filter` takes from senders holding `broadcast_permission`
    /// (androidx's `ContextCompat.registerReceiver(context, receiver, filter, broadcastPermission, scheduler,
    /// flags)`: Konrul's `FLUNG` with its signature permission and `RECEIVER_EXPORTED`); `scheduler` none, or the
    /// main looper's handler: `onReceive` runs on the UI thread.
    ///
    /// # Panics
    /// Neither `RECEIVER_EXPORTED` nor `RECEIVER_NOT_EXPORTED`, or both (androidx's IllegalArgumentException).
    ///
    /// Kotlin: `registerReceiver(context: Context, receiver: BroadcastReceiver, filter: IntentFilter, broadcastPermission: String?, scheduler: Handler?, flags: Int): Intent?`
    #[track_caller]
    pub fn register_receiver_with_permission(
        context: &Context,
        receiver: &BroadcastReceiver,
        filter: &IntentFilter,
        broadcast_permission: Option<&str>,
        scheduler: Option<&Handler>,
        flags: i32,
    ) -> Option<Intent> {
        let exported = flags & RECEIVER_EXPORTED != 0;
        let not_exported = flags & RECEIVER_NOT_EXPORTED != 0;
        if !exported && !not_exported {
            panic!("IllegalArgumentException: One of either RECEIVER_EXPORTED or RECEIVER_NOT_EXPORTED is required");
        }
        if exported && not_exported {
            panic!("IllegalArgumentException: Cannot specify both RECEIVER_EXPORTED and RECEIVER_NOT_EXPORTED");
        }
        context.register_receiver_with_permission(receiver, filter, broadcast_permission, scheduler, flags)
    }
}

/// Android's `android.os.Looper`: a thread's message loop. KompozR's UI thread is the main looper's (Android's main
/// thread); a receiver's `onReceive` runs there.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Looper(());

impl Looper {
    /// The main thread's looper (Android's `Looper.getMainLooper()`): KompozR's UI thread's.
    pub fn get_main_looper() -> Looper {
        Looper(())
    }
}

/// Android's `android.os.Handler`: where a registered receiver's `onReceive` runs — the main looper's, KompozR's UI
/// thread, the only one there is for a receiver here.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Handler {
    looper: Looper,
}

impl Handler {
    /// A handler of `looper`'s thread (Android's `Handler(Looper)`).
    ///
    /// Kotlin: `Handler(looper: Looper)`
    pub fn new(looper: Looper) -> Handler {
        Handler { looper }
    }

    /// Its looper (Android's `getLooper()`).
    pub fn looper(&self) -> Looper {
        self.looper
    }
}

// ---- Delivery ----

/// Clears a receiver's broadcast where its `onReceive` panics.
struct ClearOnUnwind<'a>(&'a BroadcastReceiver);

impl Drop for ClearOnUnwind<'_> {
    fn drop(&mut self) {
        self.0.0.pending.borrow_mut().take();
    }
}

/// Delivers `intent` to the receiver `id` registered on this thread — the UI thread, where a backend calls this —,
/// its `onReceive` run with `initial` as the broadcast's result so far (an ordered broadcast's: `ordered`); the result
/// it leaves, as `onReceive` returns. None where no receiver of that id is registered on this thread (unregistered
/// before the broadcast came, or called on another thread: a backend delivers on the UI thread only).
pub fn deliver_broadcast(
    id: u64,
    intent: &Intent,
    initial: BroadcastResult,
    ordered: bool,
    initial_sticky: bool,
) -> Option<BroadcastResult> {
    let (receiver, context) = REGISTERED.with(|r| {
        r.borrow().iter().find(|reg| reg.receiver.id() == id).map(|reg| (reg.receiver.clone(), reg.context.clone()))
    })?;
    if receiver.0.pending.borrow().is_some() {
        // (Android never delivers to a receiver inside its own onReceive)
        return None;
    }
    *receiver.0.pending.borrow_mut() =
        Some(Pending { result: BroadcastResult { aborted: false, ..initial }, ordered, initial_sticky });
    let guard = ClearOnUnwind(&receiver);
    receiver.0.callbacks.on_receive(&receiver, &context, intent);
    let result = receiver.0.pending.borrow_mut().take().map(|p| p.result);
    drop(guard);
    result
}
